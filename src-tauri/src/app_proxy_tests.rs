use super::*;
use crate::config::{Config, PortMapping};
use axum::{
    extract::State,
    http::{header, StatusCode},
    routing::get,
    Router,
};
use std::{net::SocketAddr, sync::Arc};

async fn echo(r: Request) -> Response {
    let text = |key: &str| {
        r.headers()
            .get(key)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    let body = format!(
        "{} {} host={} auth={} cookie={} fwd={}",
        r.method(),
        r.uri(),
        text("host"),
        r.headers().contains_key(header::AUTHORIZATION),
        text("cookie"),
        text("x-forwarded-prefix")
    );
    (
        [
            (header::CONTENT_TYPE, "text/plain"),
            (header::CACHE_CONTROL, "public, max-age=60"),
        ],
        body,
    )
        .into_response()
}

async fn spawn_upstream() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Router::new()
        .route(
            "/redirect",
            get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/next?q=1")]) }),
        )
        .route(
            "/cookie",
            get(|| async {
                (
                    [(
                        header::SET_COOKIE,
                        "sid=1; Path=/; HttpOnly, theme=dark; Path=/api; Secure",
                    )],
                    "ok",
                )
            }),
        )
        .fallback(echo);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    port
}

fn config(port: u16) -> Config {
    let mut c = Config::default();
    c.base_path = "/my_mac".into();
    c.apps.push(PortMapping {
        id: "demo".into(),
        name: "本地演示".into(),
        local_port: port,
        route: "demo".into(),
        enabled: true,
        allow_lan: true,
        access_key: String::new(),
        expires_at: None,
    });
    c
}

fn request(uri: &str, peer: &str) -> Request {
    let mut r = Request::builder()
        .uri(uri)
        .header(
            header::AUTHORIZATION,
            crate::access_auth_tests::fixture_header(),
        )
        .header(
            header::COOKIE,
            "other=1; suixiang_ns_session=secret; share_x=2",
        )
        .body(Body::empty())
        .unwrap();
    r.extensions_mut().insert(axum::extract::ConnectInfo(
        peer.parse::<SocketAddr>().unwrap(),
    ));
    r
}

async fn deliver(config: Config, uri: &str, peer: &str) -> Response {
    let access = crate::access_auth_tests::trusted_fixture().await;
    crate::files::deliver(
        State(Arc::new((config, "test".into(), access))),
        request(uri, peer),
    )
    .await
}

async fn body_text(r: Response) -> String {
    String::from_utf8(
        axum::body::to_bytes(r.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

#[tokio::test]
async fn forwards_path_query_and_strips_authority() {
    let port = spawn_upstream().await;
    let r = deliver(
        config(port),
        "/my_mac/_app/demo/assets/a.js?x=1",
        "127.0.0.1:1",
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    let headers = r.headers().clone();
    let text = body_text(r).await;
    assert!(text.contains("GET /assets/a.js?x=1"), "{text}");
    assert!(text.contains(&format!("host=127.0.0.1:{port}")), "{text}");
    // The administrator's Basic authority and gateway cookies never reach the app.
    assert!(text.contains("auth=false"), "{text}");
    assert!(text.contains("cookie=other=1"), "{text}");
    assert!(!text.contains("suixiang_"), "{text}");
    assert!(!text.contains("share_x"), "{text}");
    assert!(text.contains("fwd=/my_mac/_app/demo"), "{text}");
    // Proxied responses keep the app's own caching, not the gateway's no-store.
    assert_eq!(
        headers.get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=60"
    );
    assert!(!headers.contains_key(header::X_CONTENT_TYPE_OPTIONS));
}

#[tokio::test]
async fn rewrites_location_and_cookie_paths() {
    let port = spawn_upstream().await;
    let r = deliver(config(port), "/my_mac/_app/demo/redirect", "127.0.0.1:1").await;
    assert_eq!(r.status(), StatusCode::FOUND);
    assert_eq!(
        r.headers().get(header::LOCATION).unwrap(),
        "/my_mac/_app/demo/next?q=1"
    );
    let r = deliver(config(port), "/my_mac/_app/demo/cookie", "127.0.0.1:1").await;
    let cookies: Vec<&str> = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert_eq!(cookies.len(), 1);
    assert!(
        cookies[0].contains("sid=1; Path=/my_mac/_app/demo/; HttpOnly"),
        "{}",
        cookies[0]
    );
    assert!(
        cookies[0].contains("theme=dark; Path=/my_mac/_app/demo/api; Secure"),
        "{}",
        cookies[0]
    );
}

#[tokio::test]
async fn unreachable_port_is_502_without_internal_detail() {
    let mut c = Config::default();
    c.apps.push(PortMapping {
        id: "dead".into(),
        name: "dead".into(),
        local_port: 1,
        route: "dead".into(),
        enabled: true,
        allow_lan: true,
        access_key: String::new(),
        expires_at: None,
    });
    let r = deliver(c, "/_app/dead/", "127.0.0.1:1").await;
    assert_eq!(r.status(), StatusCode::BAD_GATEWAY);
    let text = body_text(r).await;
    assert!(text.contains("无法连接本地服务"));
    assert!(!text.contains("127.0.0.1:1"), "{text}");
}

#[tokio::test]
async fn disabled_unknown_and_unconfigured_never_reach_a_port() {
    let port = spawn_upstream().await;
    let mut c = config(port);
    let r = deliver(c.clone(), "/my_mac/_app/other/", "127.0.0.1:1").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    c.apps[0].enabled = false;
    let r = deliver(c.clone(), "/my_mac/_app/demo/", "127.0.0.1:1").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // LAN clients are rejected unless the mapping opts in, before any auth form.
    c.apps[0].enabled = true;
    c.apps[0].allow_lan = false;
    let r = deliver(c, "/my_mac/_app/demo/", "192.168.1.9:5").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn admin_auth_is_required_and_websocket_is_refused() {
    let port = spawn_upstream().await;
    let access = crate::access_auth_tests::trusted_fixture().await;
    let mut r = Request::builder()
        .uri("/my_mac/_app/demo/")
        .body(Body::empty())
        .unwrap();
    r.extensions_mut().insert(axum::extract::ConnectInfo(
        "127.0.0.1:1".parse::<SocketAddr>().unwrap(),
    ));
    let response = crate::files::deliver(
        State(Arc::new((config(port), "test".into(), access.clone()))),
        r,
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let mut r = request("/my_mac/_app/demo/", "127.0.0.1:1");
    r.headers_mut()
        .insert(header::UPGRADE, "websocket".parse().unwrap());
    let response =
        crate::files::deliver(State(Arc::new((config(port), "test".into(), access))), r).await;
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
}

#[test]
fn split_stays_inside_the_app_namespace() {
    assert_eq!(split("/_app/demo/a/b"), Some(("demo", "/a/b")));
    assert_eq!(split("/_app/demo"), Some(("demo", "")));
    assert_eq!(split("/_app/"), None);
    assert_eq!(split("/_app"), None);
    assert_eq!(split("/_share/token/x"), None);
}

#[test]
fn location_rewrite_only_touches_same_origin_paths() {
    let p = "/my_mac/_app/demo";
    assert_eq!(rewrite_location("/next", p), "/my_mac/_app/demo/next");
    assert_eq!(rewrite_location("/", p), "/my_mac/_app/demo/");
    assert_eq!(rewrite_location("//evil.example/x", p), "//evil.example/x");
    assert_eq!(
        rewrite_location("https://evil.example/x", p),
        "https://evil.example/x"
    );
    assert_eq!(
        rewrite_location("/my_mac/_app/demo/a", p),
        "/my_mac/_app/demo/a"
    );
}

#[test]
fn cookie_rewrite_keeps_attributes_and_scopes_path() {
    let p = "/my_mac/_app/demo";
    assert_eq!(
        rewrite_cookie("sid=1; Path=/; HttpOnly; SameSite=Lax", p),
        "sid=1; Path=/my_mac/_app/demo/; HttpOnly; SameSite=Lax"
    );
    assert_eq!(rewrite_cookie("a=1", p), "a=1; Path=/my_mac/_app/demo/");
    assert_eq!(
        rewrite_cookie("a=1; Path=/api", p),
        "a=1; Path=/my_mac/_app/demo/api"
    );
}

const SHARE_KEY: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG";

fn shared(port: u16, expires_at: Option<u64>) -> Config {
    let mut c = config(port);
    c.apps[0].access_key = SHARE_KEY.into();
    c.apps[0].expires_at = expires_at;
    c
}

/// A visitor with no administrator credentials at all: no Authorization header,
/// and nothing but whatever ticket cookie the test hands over.
fn anonymous(uri: &str, cookie: Option<&str>, proto: Option<&str>) -> Request {
    let mut builder = Request::builder().uri(uri);
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    if let Some(proto) = proto {
        builder = builder.header("x-forwarded-proto", proto);
    }
    let mut r = builder.body(Body::empty()).unwrap();
    r.extensions_mut().insert(axum::extract::ConnectInfo(
        "127.0.0.1:5000".parse::<SocketAddr>().unwrap(),
    ));
    r
}

async fn deliver_anon(config: Config, r: Request) -> Response {
    let access = crate::access_auth_tests::trusted_fixture().await;
    crate::files::deliver(State(Arc::new((config, "test".into(), access))), r).await
}

#[tokio::test]
async fn share_link_plants_a_scoped_cookie_and_drops_the_key() {
    let port = spawn_upstream().await;
    let r = deliver_anon(
        shared(port, None),
        anonymous(
            &format!("/my_mac/_app/demo/x.js?k={SHARE_KEY}&v=2"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(r.status(), StatusCode::FOUND);
    let headers = r.headers();
    // The key must not survive in the address bar or in any bookmark.
    assert_eq!(
        headers.get(header::LOCATION).unwrap(),
        "/my_mac/_app/demo/x.js?v=2"
    );
    let cookie = headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        cookie.starts_with(&format!("suixiang_app_demo={SHARE_KEY}")),
        "{cookie}"
    );
    // Scoped to this app's own path: never sent to the gateway or another app.
    assert!(cookie.contains("Path=/my_mac/_app/demo"), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Lax"), "{cookie}");
    assert!(!cookie.contains("Secure"), "{cookie}");
}

#[tokio::test]
async fn share_cookie_marks_secure_only_behind_https() {
    let port = spawn_upstream().await;
    let r = deliver_anon(
        shared(port, None),
        anonymous(
            &format!("/my_mac/_app/demo/?k={SHARE_KEY}"),
            None,
            Some("https"),
        ),
    )
    .await;
    let cookie = r
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(cookie.contains("; Secure"), "{cookie}");
}

#[tokio::test]
async fn share_cookie_admits_without_administrator_credentials() {
    let port = spawn_upstream().await;
    let r = deliver_anon(
        shared(port, None),
        anonymous(
            "/my_mac/_app/demo/assets/a.js?x=1",
            Some(&format!("other=1; suixiang_app_demo={SHARE_KEY}")),
            None,
        ),
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    let text = body_text(r).await;
    assert!(text.contains("GET /assets/a.js?x=1"), "{text}");
    // The ticket is a gateway secret: neither the cookie nor the key reach the app.
    assert!(text.contains("auth=false"), "{text}");
    assert!(text.contains("cookie=other=1"), "{text}");
    assert!(!text.contains("suixiang_"), "{text}");
    assert!(!text.contains(SHARE_KEY), "{text}");
}

#[tokio::test]
async fn share_cookie_is_not_forwarded_even_when_the_key_is_also_in_the_query() {
    let port = spawn_upstream().await;
    let r = deliver_anon(
        shared(port, None),
        anonymous(
            &format!("/my_mac/_app/demo/?k={SHARE_KEY}"),
            Some(&format!("suixiang_app_demo={SHARE_KEY}")),
            None,
        ),
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    let text = body_text(r).await;
    assert!(!text.contains("k="), "{text}");
    assert!(!text.contains(SHARE_KEY), "{text}");
}

#[tokio::test]
async fn wrong_or_expired_key_is_forbidden() {
    let port = spawn_upstream().await;
    let r = deliver_anon(
        shared(port, None),
        anonymous(
            "/my_mac/_app/demo/?k=wrong-key-wrong-key-wrong-key",
            None,
            None,
        ),
    )
    .await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert!(body_text(r).await.contains("无效或已过期"));

    // A live cookie bought earlier dies with the ticket, not with the cookie.
    let r = deliver_anon(
        shared(port, Some(1_000)),
        anonymous(
            "/my_mac/_app/demo/",
            Some(&format!("suixiang_app_demo={SHARE_KEY}")),
            None,
        ),
    )
    .await;
    assert_ne!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn unshared_app_still_requires_the_administrator() {
    let port = spawn_upstream().await;
    let r = deliver_anon(config(port), anonymous("/my_mac/_app/demo/", None, None)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn expired_ticket_does_not_block_the_administrator() {
    let port = spawn_upstream().await;
    let mut c = shared(port, Some(1_000));
    c.apps[0].expires_at = Some(1_000);
    // Administrator path is unchanged: the fixture credential still opens the app.
    let r = deliver(c, "/my_mac/_app/demo/", "127.0.0.1:1").await;
    assert_eq!(r.status(), StatusCode::OK);
}
