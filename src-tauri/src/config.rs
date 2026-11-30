use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Mapping {
    pub id: String,
    pub name: String,
    pub local_path: String,
    pub route: String,
    pub enabled: bool,
    #[serde(default)]
    pub allow_lan: bool,
    pub username: String,
    #[serde(default)]
    pub password_hash: String,
}
/// A loopback port exposed under `{base_path}/_app/{route}/`.
/// The upstream port is the ONLY source of the proxy target: it is never read
/// from the request, so a crafted path cannot reach an unconfigured port.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PortMapping {
    pub id: String,
    pub name: String,
    pub local_port: u16,
    pub route: String,
    pub enabled: bool,
    #[serde(default)]
    pub allow_lan: bool,
    /// Share ticket: empty keeps the app administrator-only. A non-empty value is a
    /// bearer secret that buys a cookie scoped to this app's own path, so the person
    /// you share with never needs the administrator credentials.
    #[serde(default)]
    pub access_key: String,
    /// Unix seconds. `None` means the ticket never expires. Ignored when `access_key`
    /// is empty, so clearing the key is enough to revoke every shared link.
    #[serde(default)]
    pub expires_at: Option<u64>,
}
pub const APP_PREFIX: &str = "_app";
const MAX_APPS: usize = 20;
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub host: String,
    pub ssh_port: u16,
    pub user: String,
    pub local_port: u16,
    pub remote_port: u16,
    pub public_origin: String,
    pub base_path: String,
    pub key_id: String,
    pub mappings: Vec<Mapping>,
    #[serde(default)]
    pub apps: Vec<PortMapping>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            host: String::new(),
            ssh_port: 22,
            user: "image-tunnel".into(),
            local_port: 20005,
            remote_port: 18790,
            public_origin: String::new(),
            base_path: "/my_mac".into(),
            key_id: String::new(),
            mappings: vec![],
            apps: vec![],
        }
    }
}
pub fn segment(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
impl Config {
    /// Runtime/load validation deliberately accepts historical `_share` mappings.
    /// Editors must reject even edits of a historical reserved mapping until renamed.
    pub fn validate_edit(&self, old: &Config) -> Result<(), String> {
        self.validate()?;
        for (reserved, label) in [("_share", "分享"), (APP_PREFIX, "端口映射")] {
            for m in self.mappings.iter().filter(|m| m.route == reserved) {
                if !old.mappings.iter().any(|previous| previous == m) {
                    return Err(format!("{reserved} 为{label}保留路径，请手动修改目录地址"));
                }
            }
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.local_port < 1024 || self.remote_port < 1024 || self.ssh_port == 0 {
            return Err("端口必须有效，本地和转发端口须 ≥1024".into());
        }
        if !self.host.is_empty()
            && (!self
                .host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
                || self.host.starts_with('-'))
        {
            return Err("服务器地址不合法".into());
        }
        if !segment(&self.user)
            || !segment(self.base_path.trim_start_matches('/'))
            || !self.base_path.starts_with('/')
        {
            return Err("账号或访问前缀不合法（仅允许字母数字、横线、下划线）".into());
        }
        if !self.key_id.is_empty() && !segment(&self.key_id) {
            return Err("密钥标识不合法".into());
        }
        if !self.public_origin.is_empty() {
            let u = reqwest::Url::parse(&self.public_origin).map_err(|_| "公网源站不合法")?;
            if !["https", "http"].contains(&u.scheme())
                || u.host_str().is_none()
                || u.path() != "/"
                || !u.username().is_empty()
                || u.password().is_some()
                || u.query().is_some()
                || u.fragment().is_some()
            {
                return Err("公网地址只能填写 http(s) 源站，不含路径或凭据".into());
            }
        }
        let mut routes = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for m in &self.mappings {
            if !segment(&m.id)
                || !ids.insert(&m.id)
                || !segment(&m.route)
                || !routes.insert(&m.route)
                || m.route == "_health"
            {
                return Err("目录路径和ID必须唯一且合法".into());
            }
            if m.enabled && !Path::new(&m.local_path).is_dir() {
                return Err(format!("目录不存在：{}", m.name));
            }
            if !m.password_hash.is_empty() && (m.username.is_empty() || m.username.contains(':')) {
                return Err("受保护目录需要有效用户名".into());
            }
        }
        if self.apps.len() > MAX_APPS {
            return Err(format!("端口映射最多{MAX_APPS}条"));
        }
        let mut app_ids = std::collections::HashSet::new();
        let mut app_routes = std::collections::HashSet::new();
        for a in &self.apps {
            // A route that duplicated the gateway's own port would loop forever.
            if a.local_port == 0 || a.local_port == self.local_port {
                return Err("端口映射目标端口无效或与本地服务端口相同".into());
            }
            if !segment(&a.id)
                || !app_ids.insert(&a.id)
                || !segment(&a.route)
                || !app_routes.insert(&a.route)
            {
                return Err("端口映射ID和地址必须唯一且合法".into());
            }
            if ["_health", "_share", APP_PREFIX].contains(&a.route.as_str()) {
                return Err("端口映射地址为保留路径，请更换".into());
            }
            if a.name.trim().is_empty()
                || a.name.chars().count() > 120
                || a.name.chars().any(char::is_control)
            {
                return Err("端口映射名称须为1至120个字符".into());
            }
            // The ticket travels in a URL, so keep it to the URL-safe alphabet and
            // refuse short keys: a guessable ticket would be a password-less door.
            if !a.access_key.is_empty() {
                let ok = (24..=128).contains(&a.access_key.len())
                    && a.access_key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
                if !ok {
                    return Err("端口映射分享密钥须为24至128位URL安全字符".into());
                }
            }
        }
        Ok(())
    }
}
pub fn save(path: &Path, c: &Config) -> Result<(), String> {
    c.validate()?;
    let tmp = path.with_extension("tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    crate::platform::set_private_file(&tmp).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, path).map_err(|e| e.to_string())
}

/// Call before Task5 share creation; never silently rename existing addresses.
pub fn ensure_share_route_available(c: &Config) -> Result<(), String> {
    if c.mappings.iter().any(|m| m.route == "_share") {
        Err("已有 _share 目录地址与分享保留路径冲突，请先手动改名".into())
    } else {
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn validate_defaults_and_injection() {
        let mut c = Config::default();
        assert!(c.validate().is_ok());
        c.host = "x;touch /tmp/test".into();
        assert!(c.validate().is_err());
        c.host = "example.com".into();
        c.local_port = 80;
        assert!(c.validate().is_err())
    }
    #[test]
    fn port_mapping_is_validated_and_reserved() {
        let mut c = Config::default();
        c.apps.push(PortMapping {
            id: "web".into(),
            name: "本地网页".into(),
            local_port: 3000,
            route: "web".into(),
            enabled: true,
            allow_lan: false,
            access_key: String::new(),
            expires_at: None,
        });
        assert!(c.validate().is_ok());
        // Proxying to the gateway's own port would loop forever.
        let mut looped = c.clone();
        looped.apps[0].local_port = looped.local_port;
        assert!(looped.validate().is_err());
        let mut duplicate = c.clone();
        duplicate.apps.push(c.apps[0].clone());
        assert!(duplicate.validate().is_err());
        let mut reserved = c.clone();
        reserved.apps[0].route = "_app".into();
        assert!(reserved.validate().is_err());
        // Historical `_app` directories stay loadable, new ones are rejected.
        let old = c.clone();
        let mut edit = c.clone();
        edit.mappings.push(Mapping {
            id: "d".into(),
            name: "d".into(),
            local_path: "/tmp".into(),
            route: "_app".into(),
            enabled: false,
            allow_lan: false,
            username: "".into(),
            password_hash: "".into(),
        });
        assert!(edit.validate_edit(&old).is_err());
    }
    #[test]
    fn share_key_must_be_url_safe_and_unpredictable() {
        let mut c = Config::default();
        c.apps.push(PortMapping {
            id: "web".into(),
            name: "本地网页".into(),
            local_port: 3000,
            route: "web".into(),
            enabled: true,
            allow_lan: false,
            access_key: String::new(),
            expires_at: None,
        });
        assert!(c.validate().is_ok());
        // A guessable ticket would be a password-less door.
        c.apps[0].access_key = "short".into();
        assert!(c.validate().is_err());
        c.apps[0].access_key = format!("{}!", "a".repeat(42));
        assert!(c.validate().is_err());
        c.apps[0].access_key = "a".repeat(43);
        assert!(c.validate().is_ok());
        // Expiry is optional and never blocks saving.
        c.apps[0].expires_at = Some(4_102_444_800);
        assert!(c.validate().is_ok());
        // Clearing the key is the supported way to revoke every shared link.
        c.apps[0].access_key = String::new();
        assert!(c.validate().is_ok());
    }
    #[test]
    fn save_private() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        save(&p, &Config::default()).unwrap();
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        #[cfg(not(unix))]
        assert!(p.exists());
    }
}
