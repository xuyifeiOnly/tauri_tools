//! Return targets use the RAW files/share dispatcher; resource tails decode once.
use super::SessionError;
use crate::{access_auth::AuthScope, config::Config};

pub struct ReturnPaths {
    base: String,
    shares_available: bool,
}
impl ReturnPaths {
    /// Use this constructor for actual routing, including legacy _share conflicts.
    pub fn from_config(config: &Config) -> Result<Self, SessionError> {
        let mut paths = Self::new(&config.base_path)?;
        paths.shares_available = crate::config::ensure_share_route_available(config).is_ok();
        Ok(paths)
    }

    /// Explicit alias for isolated store use; assumes no legacy mapping conflict.
    pub fn new(base_path: &str) -> Result<Self, SessionError> {
        if !base_path.is_empty()
            && (!base_path.starts_with('/')
                || base_path.starts_with("//")
                || base_path.contains(['\\', '?', '#', '%', ':'])
                || base_path.chars().any(char::is_control)
                || (base_path != "/"
                    && (base_path.ends_with('/')
                        || base_path
                            .split('/')
                            .skip(1)
                            .any(|p| p.is_empty() || p == "." || p == ".."))))
        {
            return Err(SessionError::Invalid);
        }
        Ok(Self {
            base: base_path.into(),
            shares_available: true,
        })
    }

    pub fn validate(&self, scope: &AuthScope, target: &str) -> bool {
        if target.len() > 8192
            || target.contains(['#', '\\'])
            || target.chars().any(|c| c.is_control() || c == ' ')
        {
            return false;
        }
        // Query never participates in route scope. Validate wire syntax/control
        // bytes only, preserving the original string stored in the challenge.
        let (raw, query) = target
            .split_once('?')
            .map_or((target, None), |(p, q)| (p, Some(q)));
        if query.is_some_and(|q| decode(q).is_none()) {
            return false;
        }
        if !raw.starts_with('/') || raw.starts_with("//") {
            return false;
        }

        // Exact replica of files::deliver's RAW dispatch, including priority of
        // complete direct shares, base roots/health and historical route conflicts.
        let direct = raw
            .strip_prefix("/_share/")
            .is_some_and(|p| valid_token(p.split('/').next().unwrap_or("")));
        let prefix = if !direct && raw.starts_with(&(self.base.clone() + "/")) {
            self.base.as_str()
        } else {
            ""
        };
        let local = raw.strip_prefix(prefix).unwrap_or(raw);
        let health = raw == "/_health" || raw == format!("{}/_health", self.base);
        let sharing = self.shares_available
            && !health
            && raw != self.base
            && raw != format!("{}/", self.base)
            && (local == "/_share" || local.starts_with("/_share/"));
        if sharing {
            let Some(rest) = local.strip_prefix("/_share/") else {
                return false;
            };
            let (token, tail) = rest.split_once('/').unwrap_or((rest, ""));
            if !valid_token(token) || !safe_tail(tail) {
                return false;
            }
            matches!(scope, AuthScope::Share(expected) if expected == token)
        } else {
            matches!(scope, AuthScope::Admin) && safe_tail(raw.trim_start_matches('/'))
        }
    }
}
fn valid_token(token: &str) -> bool {
    token.len() == 43
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
fn safe_tail(raw: &str) -> bool {
    // Encoded slash is not a filename and can change routing structure. Literal
    // percent names (%252e etc.) are ordinary bytes after this ONE decode.
    if raw
        .as_bytes()
        .windows(3)
        .any(|w| w.eq_ignore_ascii_case(b"%2f"))
    {
        return false;
    }
    let Some(tail) = decode(raw) else {
        return false;
    };
    !tail.starts_with('/')
        && !tail.contains(['\\', ':'])
        && !tail.contains("//")
        && !tail.split('/').any(|p| p == "." || p == "..")
}
fn decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() || !bytes[i + 1..=i + 2].iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    let decoded = percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .ok()?;
    if decoded.chars().any(char::is_control) {
        return None;
    }
    Some(decoded.into_owned())
}
