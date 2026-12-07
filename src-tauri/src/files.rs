use crate::config::Config;
#[cfg(test)]
use crate::config::Mapping;
use crate::secure_fs::SecureRoot;
use crate::{
    access::AccessStore,
    access_auth::{self, AuthScope},
};
use axum::{
    body::Body,
    extract::{Request, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Router,
};
use std::{path::Path, sync::Arc};

#[cfg(test)]
#[path = "markdown_http_tests.rs"]
mod markdown_http_tests;

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod lan_tests {
    use super::*;
    #[tokio::test]
    async fn non_loopback_cannot_access_private_mapping_or_health() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("中文 #.txt"), "hello").unwrap();
        let mut c = Config::default();
        c.mappings.push(Mapping {
            id: "docs".into(),
            name: "docs".into(),
            local_path: d.path().to_string_lossy().into(),
            route: "docs".into(),
            enabled: true,
            allow_lan: false,
            username: "".into(),
            password_hash: "".into(),
        });
        async fn request(c: Config, url: &str, ip: &str) -> Response {
            let mut r = Request::builder()
                .uri(url)
                .header("X-Forwarded-For", "127.0.0.1")
                .header(
                    header::AUTHORIZATION,
                    crate::access_auth_tests::fixture_header(),
                )
                .body(Body::empty())
                .unwrap();
            r.extensions_mut().insert(axum::extract::ConnectInfo(
                ip.parse::<std::net::SocketAddr>().unwrap(),
            ));
            deliver(
                State(Arc::new((
                    c,
                    "instance".into(),
                    crate::access_auth_tests::trusted_fixture().await,
                ))),
                r,
            )
            .await
        }
        let url = "/my_mac/docs/%E4%B8%AD%E6%96%87%20%23.txt";
        assert_eq!(
            request(c.clone(), url, "192.168.1.2:1234").await.status(),
            404
        );
        assert_eq!(
            request(c.clone(), url, "127.0.0.1:1234").await.status(),
            200
        );
        c.mappings[0].allow_lan = true;
        assert_eq!(
            request(c.clone(), url, "192.168.1.2:1234").await.status(),
            200
        );
        assert_eq!(
            request(c.clone(), "/_health", "192.168.1.2:1234")
                .await
                .status(),
            404
        );
        assert_eq!(
            request(c.clone(), "/my_mac/_health", "192.168.1.2:1234")
                .await
                .status(),
            404
        );
        c.mappings[0].password_hash = "invalid".into();
        // Legacy per-directory password is retained but no longer participates in HTTP auth.
        assert_eq!(request(c, url, "192.168.1.2:1234").await.status(), 200);
    }
}
pub(crate) fn html(body: String, head: bool) -> Response {
    let mut r = Response::new(Body::from(if head { String::new() } else { body }));
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        "text/html; charset=utf-8".parse().unwrap(),
    );
    r.headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    r.headers_mut()
        .insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    r.headers_mut().insert(header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'".parse().unwrap());
    r
}
/// 测试与验收 fixture 的便捷构造：用默认 ShareManagement 建路由。
/// 桌面运行时只走 `router_with_management`（需要注入真实实例），
/// 因此非 test 构建下这层包装没有调用者，属于预期而非遗留代码。
#[cfg_attr(not(test), allow(dead_code))]
pub fn router(c: Config, instance: String, access: Arc<AccessStore>) -> Router {
    let management = crate::share_management::ShareManagement::new(c.clone(), access.clone());
    // 不在这里注入 geo/visits：外层 layer 会覆盖内层同类型 Extension，
    // 桌面运行时与验收 fixture 各自在最外层注入自己的实例。
    router_with_management(c, instance, access, management)
}
pub(crate) fn router_with_management(
    c: Config,
    instance: String,
    access: Arc<AccessStore>,
    management: crate::share_management::ShareManagement,
) -> Router {
    let auth = Arc::new(crate::web_auth::WebAuth::new(access.clone()));
    Router::new()
        .fallback(deliver_context)
        .with_state((Arc::new((c, instance, access)), auth))
        .layer(axum::Extension(management))
}
#[cfg(test)]
pub(crate) async fn deliver(
    State(state): State<Arc<(Config, String, Arc<AccessStore>)>>,
    r: Request,
) -> Response {
    let auth = Arc::new(crate::web_auth::WebAuth::new(state.2.clone()));
    deliver_context(State((state, auth)), r).await
}
async fn deliver_context(
    State((state, auth)): State<(
        Arc<(Config, String, Arc<AccessStore>)>,
        Arc<crate::web_auth::WebAuth>,
    )>,
    mut r: Request,
) -> Response {
    let c = &state.0;
    if crate::web_management::matches(c, &r) {
        let service = r
            .extensions()
            .get::<crate::share_management::ShareManagement>()
            .cloned();
        return match service {
            Some(service) => {
                crate::web_management::dispatch(c, &state.2, &auth, &service, &mut r).await
            }
            None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
    }
    let raw = r.uri().path();
    let health = raw == "/_health" || raw == format!("{}/_health", c.base_path);
    let head = r.method() == "HEAD";
    // A complete unprefixed share wins over base-path stripping, including when
    // base_path itself is /_share. Keep the base root and health routes ordinary.
    let direct_share = raw.strip_prefix("/_share/").is_some_and(|p| {
        let token = p.split('/').next().unwrap_or("");
        token.len() == 43
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    });
    let prefix = if !direct_share && raw.starts_with(&(c.base_path.clone() + "/")) {
        c.base_path.as_str()
    } else {
        ""
    };
    let local = raw.strip_prefix(prefix).unwrap_or(raw);
    // Port mappings keep their own namespace and their own response headers: a
    // proxied app must not inherit the gateway's no-store/nosniff defaults.
    if let Some((route, rest)) = crate::app_proxy::split(local) {
        if let Some(app) = c.apps.iter().find(|a| a.enabled && a.route == route) {
            let lan = r
                .extensions()
                .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .is_none_or(|p| !p.0.ip().is_loopback());
            if lan && !app.allow_lan {
                return StatusCode::NOT_FOUND.into_response();
            }
            // Owned: the request is borrowed mutably by authorize() below.
            let public_prefix = raw[..raw.len() - rest.len()].to_string();
            let rest = rest.to_string();
            // A shared app must never answer with a Basic challenge: the ticket is
            // checked first so a visitor is never prompted for administrator
            // credentials that were deliberately not handed out.
            match crate::app_proxy::share_ticket(app, &mut r, &public_prefix, access_auth::now()) {
                crate::app_proxy::ShareTicket::Admitted => {
                    return crate::app_proxy::forward(app, &public_prefix, &rest, r).await;
                }
                crate::app_proxy::ShareTicket::Issued(response)
                | crate::app_proxy::ShareTicket::Rejected(response) => return response,
                crate::app_proxy::ShareTicket::Fallback => {}
            }
            let grant = auth
                .authorize(c, &mut r, AuthScope::Admin, &access_auth::now)
                .await;
            return match grant {
                Ok(grant) => {
                    let response = crate::app_proxy::forward(app, &public_prefix, &rest, r).await;
                    if grant.is_current(&state.2, access_auth::now()) {
                        response
                    } else {
                        access_auth::AuthFailure::Unauthorized.response(&AuthScope::Admin)
                    }
                }
                Err(response) => response,
            };
        }
    }
    let sharing = crate::config::ensure_share_route_available(c).is_ok()
        && !health
        && raw != c.base_path
        && raw != format!("{}/", c.base_path)
        && (local == "/_share" || local.starts_with("/_share/"));
    let mut response = if sharing {
        let lan = r
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .is_none_or(|p| !p.0.ip().is_loopback());
        let prefix = prefix.to_owned();
        crate::share_routes::deliver_authenticated(
            c,
            &state.2,
            &auth,
            r,
            &prefix,
            lan,
            &access_auth::now,
        )
        .await
    } else if health {
        content(&state, r).await
    } else {
        // Do not issue forms/sessions for private mappings to LAN clients.
        let lan = r
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .is_none_or(|p| !p.0.ip().is_loopback());
        if lan
            && local != "/"
            && raw != c.base_path
            && !c.mappings.iter().any(|m| {
                m.enabled
                    && m.allow_lan
                    && percent_encoding::percent_decode_str(
                        local
                            .trim_start_matches('/')
                            .split('/')
                            .next()
                            .unwrap_or(""),
                    )
                    .decode_utf8()
                    .is_ok_and(|route| route == m.route)
            })
        {
            return StatusCode::NOT_FOUND.into_response();
        }
        let grant = auth
            .authorize(c, &mut r, AuthScope::Admin, &access_auth::now)
            .await;
        match grant {
            Ok(grant) => {
                // Basic stays read-only; only real local/private peers with an
                // administrator session receive the management capability.
                if r.extensions()
                    .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                    .is_some_and(|p| crate::web_management::management_peer(p.0.ip()))
                    && auth.management_session(r.headers()).is_ok()
                {
                    r.extensions_mut().insert(ManagementEnabled);
                }
                let response = content(&state, r).await;
                if grant.is_current(&state.2, access_auth::now()) {
                    response
                } else {
                    access_auth::AuthFailure::Unauthorized.response(&AuthScope::Admin)
                }
            }
            Err(response) => response,
        }
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
        .headers_mut()
        .insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    response
        .headers_mut()
        // Preserve the auth renderer's native-form policy; content defaults to no-referrer.
        .entry(header::REFERRER_POLICY)
        .or_insert("no-referrer".parse().unwrap());
    if head {
        *response.body_mut() = Body::empty();
    }
    response
}
#[derive(Clone)]
struct ManagementEnabled;
#[cfg(test)]
mod management_renderer_tests {
    use super::*;
    #[tokio::test]
    async fn shell_requires_local_or_private_admin_session_not_basic() {
        let d = tempfile::tempdir().unwrap();
        let access = AccessStore::load(d.path().join("access.json")).unwrap();
        access
            .set_admin("admin".into(), "password123".into())
            .await
            .unwrap();
        let auth = Arc::new(crate::web_auth::WebAuth::new(access.clone()));
        let cookie = auth.test_management_session();
        let state = Arc::new((Config::default(), "test".into(), access));
        for (peer, basic, expected) in [
            ("127.0.0.1:1", false, true),
            ("192.168.1.2:1", false, true),
            ("8.8.8.8:1", false, false),
            ("127.0.0.1:1", true, false),
        ] {
            let mut builder = Request::builder().uri("/").header("cookie", &cookie);
            if basic {
                builder = builder.header("authorization", "Basic YWRtaW46cGFzc3dvcmQxMjM=");
            }
            let mut r = builder.body(Body::empty()).unwrap();
            r.extensions_mut().insert(axum::extract::ConnectInfo(
                peer.parse::<std::net::SocketAddr>().unwrap(),
            ));
            let response = deliver_context(State((state.clone(), auth.clone())), r).await;
            assert_eq!(response.status(), StatusCode::OK);
            let html = String::from_utf8(
                axum::body::to_bytes(response.into_body(), usize::MAX)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert_eq!(html.contains("id=\"suixiang-management\""), expected);
        }
    }
}
async fn content(state: &(Config, String, Arc<AccessStore>), r: Request) -> Response {
    let c = &state.0;
    let lan = r
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .is_none_or(|peer| !peer.0.ip().is_loopback());
    let head = r.method() == "HEAD";
    let managed = r.extensions().get::<ManagementEnabled>().is_some();
    if r.method() != "GET" && !head {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let raw = r.uri().path();
    let local = if raw == c.base_path {
        "/"
    } else {
        raw.strip_prefix(&(c.base_path.clone() + "/"))
            .map(|s| &raw[raw.len() - s.len() - 1..])
            .unwrap_or(raw)
    };
    if local == "/_health" {
        if lan {
            return StatusCode::NOT_FOUND.into_response();
        }
        return (
            [
                (header::CONTENT_TYPE, "text/plain"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            state.1.clone(),
        )
            .into_response();
    }
    if local == "/" {
        let home = if raw == c.base_path || raw.starts_with(&(c.base_path.clone() + "/")) {
            format!("{}/", c.base_path)
        } else {
            "/".into()
        };
        let targets = c
            .mappings
            .iter()
            .filter(|m| m.enabled && (!lan || m.allow_lan))
            .map(|m| crate::web_management_page::Target {
                href: format!("{home}{}/", crate::listing::encoded(&m.route)),
                mapping_id: m.id.clone(),
                relative: String::new(),
                name: m.name.clone(),
            })
            .collect();
        let links = managed.then(|| crate::web_management_page::ManagementLinks {
            lan,
            endpoint: crate::web_management::endpoint(c),
            workspace: crate::web_management::workspace_url(c),
            current: None,
            targets,
        });
        let entries = c
            .mappings
            .iter()
            .filter(|m| m.enabled && (!lan || m.allow_lan))
            .map(|m| crate::listing::Entry {
                name: m.name.clone(),
                href: format!("{home}{}/", crate::listing::encoded(&m.route)),
                directory: true,
                size: None,
                protected: true,
            })
            .collect();
        return crate::web_management_page::response(
            crate::listing::render(
                "共享目录",
                &[("共享目录".into(), home)],
                None,
                entries,
                true,
            ),
            links.as_ref(),
            head,
        );
    }
    let decoded = match percent_encoding::percent_decode_str(local).decode_utf8() {
        Ok(p) => p,
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    let mut parts = decoded.trim_start_matches('/').splitn(2, '/');
    let route = parts.next().unwrap_or("");
    let relative = parts.next().unwrap_or("");
    let Some(m) = c
        .mappings
        .iter()
        .find(|m| m.enabled && m.route == route && (!lan || m.allow_lan))
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let opened =
        SecureRoot::open(Path::new(&m.local_path)).and_then(|root| root.open_relative(relative));
    if opened
        .as_ref()
        .err()
        .is_some_and(|e| e.kind() == std::io::ErrorKind::Unsupported)
    {
        return (StatusCode::NOT_IMPLEMENTED, "此平台尚不支持安全文件读取").into_response();
    }
    let Ok(mut resource) = opened else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if resource.metadata.is_dir() {
        if !raw.ends_with('/') {
            return (
                StatusCode::TEMPORARY_REDIRECT,
                [(header::LOCATION, format!("{raw}/"))],
            )
                .into_response();
        }
        if let Ok(index) = resource.open_relative("index.html") {
            if index.metadata.is_file() {
                resource = index
            }
        }
        if resource.metadata.is_dir() {
            let Ok(entries) = resource.entries() else {
                return StatusCode::FORBIDDEN.into_response();
            };
            let mut items = vec![];
            let mut targets = vec![];
            for e in entries {
                let name = e.name;
                let metadata = e.metadata;
                let directory = metadata.is_dir();
                targets.push(crate::web_management_page::Target {
                    href: format!(
                        "./{}{}",
                        crate::listing::encoded(&name),
                        if directory { "/" } else { "" }
                    ),
                    mapping_id: m.id.clone(),
                    relative: format!(
                        "{}{}",
                        if relative.is_empty() {
                            String::new()
                        } else {
                            format!("{}/", relative.trim_end_matches('/'))
                        },
                        name
                    ),
                    name: name.clone(),
                });
                items.push(crate::listing::Entry {
                    href: format!(
                        "./{}{}",
                        crate::listing::encoded(&name),
                        if directory { "/" } else { "" }
                    ),
                    name,
                    directory,
                    size: (!directory).then_some(metadata.len()),
                    protected: false,
                });
            }
            let home = if raw.starts_with(&(c.base_path.clone() + "/")) {
                format!("{}/", c.base_path)
            } else {
                "/".into()
            };
            let mut crumbs = vec![
                ("共享目录".into(), home.clone()),
                (
                    m.name.clone(),
                    format!("{home}{}/", crate::listing::encoded(&m.route)),
                ),
            ];
            let mut current = crumbs.last().unwrap().1.clone();
            for part in relative.split('/').filter(|p| !p.is_empty()) {
                current.push_str(&crate::listing::encoded(part));
                current.push('/');
                crumbs.push((part.into(), current.clone()));
            }
            let title = crumbs.last().unwrap().0.clone();
            let parent = crumbs[crumbs.len() - 2].1.clone();
            let links = managed.then(|| crate::web_management_page::ManagementLinks {
                lan,
                endpoint: crate::web_management::endpoint(c),
                workspace: crate::web_management::workspace_url(c),
                current: Some(crate::web_management_page::Target {
                    href: String::new(),
                    mapping_id: m.id.clone(),
                    relative: relative.trim_end_matches('/').into(),
                    name: title.clone(),
                }),
                targets,
            });
            return crate::web_management_page::response(
                crate::listing::render(&title, &crumbs, Some(&parent), items, false),
                links.as_ref(),
                head,
            );
        }
    }
    respond_resource(resource, &r, false).await
}

/// Shared handle-only preview/raw/download dispatch. Sharing uses an inline MIME allowlist.
pub(crate) fn respond_resource(
    resource: crate::secure_fs::OpenedResource,
    r: &Request,
    sharing: bool,
) -> impl std::future::Future<Output = Response> + Send + 'static {
    let mut copy = Request::new(Body::empty());
    *copy.method_mut() = r.method().clone();
    *copy.uri_mut() = r.uri().clone();
    *copy.headers_mut() = r.headers().clone();
    let r = copy;
    async move {
        let head = r.method() == "HEAD";
        let path = Path::new(&resource.name);
        let markdown = path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("md") || s.eq_ignore_ascii_case("markdown"));
        let query = r.uri().query().unwrap_or("");
        let download = query.split('&').any(|s| s == "download=1");
        let raw_source = query.split('&').any(|s| s == "raw=1");
        let tiff = path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("tif") || s.eq_ignore_ascii_case("tiff"));
        if tiff && !download && !raw_source {
            return crate::image_preview::respond_open(resource.file, head).await;
        }
        if markdown && !download && !raw_source {
            return crate::markdown::respond_open(resource.file, resource.name, head).await;
        }
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let passive = matches!(
            mime.essence_str(),
            "text/plain"
                | "image/png"
                | "image/jpeg"
                | "image/gif"
                | "image/webp"
                | "image/avif"
                | "image/bmp"
                | "image/tiff"
                | "audio/mpeg"
                | "audio/wav"
                | "video/mp4"
                | "video/webm"
        );
        // User-approved trusted HTML compatibility, not a general active-MIME exemption.
        let trusted_html = path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("html") || s.eq_ignore_ascii_case("htm"));
        let attachment = ((sharing || markdown || tiff) && download)
            || (sharing && !markdown && !tiff && !passive && !trusted_html);
        let mut response = crate::file_response::respond(resource, &r, attachment).await;
        if sharing && attachment {
            response.headers_mut().insert(
                header::CONTENT_SECURITY_POLICY,
                "sandbox; default-src 'none'; base-uri 'none'; frame-ancestors 'none'"
                    .parse()
                    .unwrap(),
            );
        }
        if markdown {
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                "text/plain; charset=utf-8".parse().unwrap(),
            );
        }
        response
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_boundary() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("ok.txt"), "ok").unwrap();
        let root = SecureRoot::open(d.path()).unwrap();
        assert!(root.open_relative("ok.txt").is_ok());
        assert!(root.open_relative("../secret").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", d.path().join("escape")).unwrap();
            assert!(root.open_relative("escape").is_err());
        }
        assert!(root.open_relative(".ssh").is_err())
    }
}

#[cfg(test)]
mod http_tests {
    use super::*;
    use argon2::{password_hash::SaltString, Argon2, PasswordHasher};
    #[tokio::test]
    async fn serves_local_public_prefix_and_protects_every_resource() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "hello tunnel").unwrap();
        std::fs::write(dir.path().join("image.txt"), "asset").unwrap();
        let mut c = Config::default();
        c.mappings.push(Mapping {
            allow_lan: false,
            id: "test".into(),
            name: "Test".into(),
            local_path: dir.path().to_string_lossy().into(),
            route: "docs".into(),
            enabled: true,
            username: "alice".into(),
            password_hash: Argon2::default()
                .hash_password(b"password123", &SaltString::generate(&mut rand_core::OsRng))
                .unwrap()
                .to_string(),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let access = crate::access_auth_tests::trusted_fixture().await;
        let task = tokio::spawn(async move {
            axum::serve(
                listener,
                router(c, "instance".into(), access)
                    .into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let client = reqwest::Client::new();
        let base = format!("http://127.0.0.1:{port}");
        for path in ["/docs/", "/docs/image.txt", "/my_mac/docs/image.txt"] {
            assert_eq!(
                client
                    .get(format!("{base}{path}"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
        }
        let response = client
            .get(format!("{base}/docs/"))
            .basic_auth("admin", Some("password123"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.text().await.unwrap(), "hello tunnel");
        let response = client
            .get(format!("{base}/my_mac/docs/image.txt"))
            .basic_auth("admin", Some("password123"))
            .header("Range", "bytes=0-1")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(response.text().await.unwrap(), "as");
        assert_eq!(
            client
                .post(format!("{base}/docs/"))
                .send()
                .await
                .unwrap()
                .status(),
            403 // Missing target CSRF cookie is rejected before type/body processing.
        );
        assert_eq!(
            client
                .get(format!("{base}/_health"))
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "instance"
        );
        task.abort();
    }
}
