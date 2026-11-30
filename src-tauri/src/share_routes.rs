//! Scoped virtual roots. Never resolves an authorized resource through an absolute path again.
use crate::{
    access::{AccessStore, TargetKind},
    access_auth::AuthScope,
    config::Config,
    secure_fs::SecureRoot,
};
use axum::{
    body::Body,
    extract::{ConnectInfo, Request},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use std::path::Path;
#[cfg(test)]
use std::sync::Arc;

/// Clock is evaluated at admission and again immediately before releasing a response.
#[cfg(test)]
pub(crate) async fn deliver_with_clock(
    config: &Config,
    access: &Arc<AccessStore>,
    request: Request,
    public_prefix: &str,
    lan: bool,
    clock: impl Fn() -> u64 + Sync,
) -> Response {
    let auth = crate::web_auth::WebAuth::new(access.clone());
    deliver_authenticated(config, access, &auth, request, public_prefix, lan, &clock).await
}
pub(crate) async fn deliver_authenticated(
    config: &Config,
    access: &AccessStore,
    auth: &crate::web_auth::WebAuth,
    request: Request,
    public_prefix: &str,
    lan: bool,
    clock: &(impl Fn() -> u64 + Sync),
) -> Response {
    let head = request.method() == "HEAD";
    let page_request = crate::web_auth::navigation(&request)
        && !request.headers().contains_key(header::AUTHORIZATION);
    let mut response = scoped(config, access, auth, request, public_prefix, lan, clock).await;
    if page_request {
        response = crate::auth_page::present_error(response, true);
    }
    for (key, value) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        response.headers_mut().insert(key, value.parse().unwrap());
    }
    // Auth forms explicitly select same-origin. All other share responses
    // (including redirects and closed errors) retain the no-referrer default.
    response
        .headers_mut()
        .entry(header::REFERRER_POLICY)
        .or_insert("no-referrer".parse().unwrap());
    if head {
        *response.body_mut() = Body::empty();
    }
    response
}
fn missing() -> Response {
    (StatusCode::NOT_FOUND, "分享不存在或已失效").into_response()
}

async fn scoped(
    config: &Config,
    access: &AccessStore,
    auth: &crate::web_auth::WebAuth,
    mut r: Request,
    prefix: &str,
    lan: bool,
    clock: &(impl Fn() -> u64 + Sync),
) -> Response {
    if r.method() != "GET" && r.method() != "HEAD" && r.method() != "POST" {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    if crate::config::ensure_share_route_available(config).is_err() {
        return missing();
    }
    let raw_path = r.uri().path().to_owned();
    let Some(path) = raw_path
        .as_str()
        .strip_prefix(prefix)
        .and_then(|p| p.strip_prefix("/_share/"))
    else {
        return missing();
    };
    let (token, tail) = path.split_once('/').unwrap_or((path, ""));
    if token.len() != 43
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return missing();
    }
    // percent_decode_str leaves malformed escapes untouched. Validate the wire syntax
    // first, then decode exactly once; a decoded '%' is an ordinary filename byte.
    let bytes = tail.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() || !bytes[i + 1..=i + 2].iter().all(u8::is_ascii_hexdigit) {
                return missing();
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    let Ok(tail) = percent_encoding::percent_decode_str(tail).decode_utf8() else {
        return missing();
    };
    // SecureRoot validates actual path components, never URL-decodes them again.
    if tail.contains(['\\', ':'])
        || tail.starts_with('/')
        || tail.split('/').any(|p| p == "." || p == "..")
    {
        return missing();
    }
    let Some(share) = access.snapshot().shares.into_iter().find(|s| {
        s.view.token == token && !s.view.revoked && s.view.expires_at.is_none_or(|t| clock() < t)
    }) else {
        return missing();
    };
    let binding = &share.view.binding;
    let mut mappings = config
        .mappings
        .iter()
        .filter(|m| m.id == binding.mapping_id);
    let Some(mapping) = mappings.next() else {
        return missing();
    };
    if mappings.next().is_some()
        || !mapping.enabled
        || mapping.local_path != binding.root_path
        || (lan && !mapping.allow_lan)
    {
        return missing();
    }
    let Some(_peer) = r.extensions().get::<ConnectInfo<std::net::SocketAddr>>() else {
        return missing();
    };
    let scope = AuthScope::Share(token.into());
    let grant = match auth.authorize(config, &mut r, scope.clone(), clock).await {
        Ok(g) => g,
        Err(response) => return response,
    };
    // Bind the target snapshot to the authenticated revision too, not just the latest grant.
    if grant.revision() != share.revision {
        return missing();
    }
    let response = match SecureRoot::open(Path::new(&binding.root_path))
        .and_then(|root| root.open_relative(&binding.relative))
    {
        Ok(target) => {
            let root_url = format!("{prefix}/_share/{token}/");
            match binding.kind {
                TargetKind::File if target.metadata.is_file() => {
                    if tail.is_empty() {
                        redirect(format!(
                            "{root_url}{}{}",
                            crate::listing::encoded(&target.name),
                            r.uri().query().map(|q| format!("?{q}")).unwrap_or_default()
                        ))
                    } else if tail == target.name {
                        crate::files::respond_resource(target, &r, true).await
                    } else {
                        missing()
                    }
                }
                TargetKind::Directory if target.metadata.is_dir() => {
                    match target.open_relative(&tail) {
                        Ok(resource) if resource.metadata.is_dir() => {
                            if !r.uri().path().ends_with('/') {
                                redirect(format!(
                                    "{}/{}",
                                    r.uri().path(),
                                    r.uri().query().map(|q| format!("?{q}")).unwrap_or_default()
                                ))
                            } else {
                                if let Ok(index) = resource.open_relative("index.html") {
                                    if index.metadata.is_file() {
                                        let response =
                                            crate::files::respond_resource(index, &r, true).await;
                                        return if grant.is_current(access, clock()) {
                                            response
                                        } else {
                                            missing()
                                        };
                                    }
                                }
                                match resource.entries() {
                                    Ok(entries) => crate::listing::share_directory(
                                        &share.view.name,
                                        &root_url,
                                        &tail,
                                        entries,
                                        r.method() == "HEAD",
                                    ),
                                    Err(_) => missing(),
                                }
                            }
                        }
                        Ok(resource) => crate::files::respond_resource(resource, &r, true).await,
                        Err(_) => missing(),
                    }
                }
                _ => missing(),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
            (StatusCode::NOT_IMPLEMENTED, "此平台尚不支持安全文件读取").into_response()
        }
        Err(_) => missing(),
    };
    if grant.is_current(access, clock()) {
        response
    } else {
        missing()
    }
}
fn redirect(location: String) -> Response {
    (
        StatusCode::TEMPORARY_REDIRECT,
        [(header::LOCATION, location)],
    )
        .into_response()
}
