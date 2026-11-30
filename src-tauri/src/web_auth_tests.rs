use super::*;
#[path = "web_auth_retry_tests.rs"]
mod retry_tests;
use axum::{body::to_bytes, extract::ConnectInfo};
use std::future::IntoFuture;
async fn access_fixture() -> (tempfile::TempDir, Arc<AccessStore>) {
    let dir = tempfile::tempdir().unwrap();
    let access = AccessStore::load(dir.path().join("access.json")).unwrap();
    access
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    (dir, access)
}

fn request(method: &str, accept: &str) -> Request {
    let mut r = Request::builder()
        .method(method)
        .uri("/docs/a.png?raw=1")
        .header(header::ACCEPT, accept)
        .body(Body::empty())
        .unwrap();
    r.extensions_mut().insert(ConnectInfo(
        "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
    ));
    r
}

fn hidden(body: &str, name: &str) -> String {
    body.split(&format!("name=\"{name}\" value=\""))
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .into()
}
async fn form(auth: &WebAuth, config: &Config, scope: AuthScope, target: &str) -> (String, String) {
    let mut r = request("GET", "text/html");
    *r.uri_mut() = target.parse().unwrap();
    let response = auth
        .authorize(config, &mut r, scope, &access_auth::now)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
    let cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let body = String::from_utf8(
        to_bytes(response.into_body(), 20000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    (cookie, body)
}
fn encode(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}
fn post(target: &str, cookie: &str, body: String) -> Request {
    let mut r = request("POST", "text/html");
    *r.uri_mut() = target.parse().unwrap();
    r.headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        "application/x-www-form-urlencoded".parse().unwrap(),
    );
    r.headers_mut()
        .insert("sec-fetch-site", "same-origin".parse().unwrap());
    *r.body_mut() = Body::from(body);
    r
}
fn fields(body: &str, password: &str) -> String {
    format!(
        "operation=suixiang-login&challenge={}&username=admin&password={}",
        hidden(body, "challenge"),
        encode(password)
    )
}
#[tokio::test]
async fn csrf_rotation_cookie_scope_and_restart() {
    let (_policy, access) = access_fixture().await;
    let auth = WebAuth::new(access.clone());
    let config = Config::default();
    let target = "/docs/a%252e.txt?raw=1&next=https%3A%2F%2Fevil.example";
    let (csrf, body) = form(&auth, &config, AuthScope::Admin, target).await;
    let payload = fields(&body, "password123");
    let mut r = post("/docs/a%252e.txt", &csrf, payload.clone());
    let response = auth
        .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 303);
    assert_eq!(response.headers()[header::LOCATION], target);
    let session = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .next()
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert!(!session.ends_with(csrf.split('=').nth(1).unwrap()));
    for (method, accept) in [("GET", "image/png"), ("HEAD", "*/*")] {
        let mut r = request(method, accept);
        r.headers_mut()
            .insert(header::COOKIE, session.parse().unwrap());
        assert!(auth
            .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .is_ok());
        let other = WebAuth::new(access.clone());
        assert_ne!(
            auth.names(&AuthScope::Admin).unwrap().0,
            other.names(&AuthScope::Admin).unwrap().0
        );
        assert_eq!(
            other
                .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
                .await
                .err()
                .unwrap()
                .status(),
            401
        );
    }
    let mut r = post("/docs/a%252e.txt", &csrf, payload);
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        403
    );
    let mut r = request("GET", "image/png");
    r.headers_mut().append(
        header::COOKIE,
        format!("{session}; {session}").parse().unwrap(),
    );
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        400
    );
    access
        .set_admin("changed".into(), "changed123".into())
        .await
        .unwrap();
    let mut r = request("GET", "image/png");
    r.headers_mut()
        .insert(header::COOKIE, session.parse().unwrap());
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        401
    );
}
#[tokio::test]
async fn post_boundary_cross_site_wrong_password_and_duplicate_cookies() {
    let (_policy, access) = access_fixture().await;
    let auth = WebAuth::new(access.clone());
    let config = Config::default();
    let (csrf, body) = form(&auth, &config, AuthScope::Admin, "/docs/").await;
    for (key, value) in [
        ("origin", "https://evil.example"),
        ("origin", "null"),
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
    ] {
        let mut r = post("/docs/", &csrf, fields(&body, "password123"));
        r.headers_mut()
            .insert(header::HOST, "localhost:1234".parse().unwrap());
        r.headers_mut().insert(
            axum::http::HeaderName::from_bytes(key.as_bytes()).unwrap(),
            value.parse().unwrap(),
        );
        if key == "origin" {
            // Fetch Metadata must never override an opaque/sandbox or foreign Origin.
            r.headers_mut()
                .insert("sec-fetch-site", "same-origin".parse().unwrap());
        }
        let response = auth
            .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap();
        assert_eq!(response.status(), 403);
        assert!(!response.headers().contains_key(header::SET_COOKIE));
    }
    // Missing Origin remains compatible only with the full challenge + cookie gate.
    for (cookie, payload) in [
        ("", fields(&body, "password123")),
        (
            &*csrf,
            "operation=suixiang-login&password=password123".into(),
        ),
    ] {
        let mut r = post("/docs/", cookie, payload);
        r.headers_mut()
            .insert("sec-fetch-site", "same-origin".parse().unwrap());
        let response = auth
            .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap();
        assert_eq!(response.status(), 403);
        assert!(!response.headers().contains_key(header::LOCATION));
        assert!(response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .all(|c| { c.to_str().unwrap().starts_with("suixiang_csrf_") }));
    }
    let mut r = post(
        "/docs/",
        &format!("{csrf}; {csrf}"),
        fields(&body, "password123"),
    );
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        400
    );
    let mut r = post("/docs/", &csrf, "x".repeat(16385));
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        413
    );
    let mut r = post("/docs/", &csrf, fields(&body, "password123"));
    r.headers_mut()
        .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        415
    );
    let mut r = post("/docs/", &csrf, fields(&body, "secret-wrong"));
    r.headers_mut()
        .insert(header::HOST, "localhost:1234".parse().unwrap());
    r.headers_mut()
        .insert(header::ORIGIN, "http://localhost:1234".parse().unwrap());
    let response = auth
        .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 401);
    assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
    let new_csrf = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .to_owned();
    assert_ne!(new_csrf.split(';').next().unwrap(), csrf);
    let text = String::from_utf8(
        to_bytes(response.into_body(), 20000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert_ne!(hidden(&text, "challenge"), hidden(&body, "challenge"));
    assert!(!text.contains("secret-wrong"));
}

#[tokio::test]
async fn real_router_admin_and_password_only_share_cover_resources_and_aliases() {
    use crate::{
        access::{NewShare, PasswordChange, TargetBinding, TargetKind, UpdateShare},
        config::Mapping,
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("html")).unwrap();
    std::fs::write(dir.path().join("a.png"), "abcdef").unwrap();
    std::fs::write(
        dir.path().join("html/index.html"),
        "<script>window.trusted=true</script>",
    )
    .unwrap();
    let (_policy, access) = access_fixture().await;
    let mut config = Config::default();
    config.base_path = "/_share".into();
    config.mappings.push(Mapping {
        id: "docs".into(),
        route: "docs".into(),
        name: "private marker".into(),
        local_path: dir.path().to_string_lossy().into(),
        enabled: true,
        allow_lan: false,
        username: String::new(),
        password_hash: String::new(),
    });
    async fn share(
        access: &AccessStore,
        root: &str,
        relative: &str,
        password: Option<&str>,
    ) -> crate::access::ShareView {
        access
            .create(
                NewShare {
                    name: "secret share name".into(),
                    mapping_id: "docs".into(),
                    relative: relative.into(),
                    password: password.map(Into::into),
                    expires_at: None,
                },
                TargetBinding {
                    mapping_id: "docs".into(),
                    root_path: root.into(),
                    relative: relative.into(),
                    kind: TargetKind::Directory,
                },
                access_auth::now(),
            )
            .await
            .unwrap()
    }
    let s = share(
        &access,
        &config.mappings[0].local_path,
        "",
        Some("password123"),
    )
    .await;
    let other = share(
        &access,
        &config.mappings[0].local_path,
        "",
        Some("password123"),
    )
    .await;
    let html = share(&access, &config.mappings[0].local_path, "html", None).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router(config, "fixture".into(), access.clone())
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .into_future(),
    );
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    async fn login(client: &reqwest::Client, url: &str, admin: bool) -> (String, String) {
        let response = client
            .get(url)
            .header("Accept", "text/html")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(!response.headers().contains_key("www-authenticate"));
        assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
        let csrf = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let body = response.text().await.unwrap();
        assert_eq!(body.contains("name=\"username\""), admin);
        assert!(!body.contains("secret share name"));
        assert!(!body.contains("private marker"));
        let mut payload = format!(
            "operation=suixiang-login&challenge={}&password=password123",
            hidden(&body, "challenge")
        );
        if admin {
            payload.push_str("&username=admin");
        }
        let response = client
            .post(url.split('?').next().unwrap())
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Cookie", csrf)
            .header("Sec-Fetch-Site", "same-origin")
            .header(
                "Origin",
                url.split('/').take(3).collect::<Vec<_>>().join("/"),
            )
            .body(payload)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 303);
        let location = response.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .to_owned();
        let cookie = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .next()
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        (cookie, location)
    }
    let target = format!("/_share/_share/{}/a.png?raw=1", s.token);
    let (share_cookie, location) = login(&client, &format!("{base}{target}"), false).await;
    assert_eq!(location, target);
    let (admin_cookie, location) = login(
        &client,
        &format!("{base}/_share/docs/a.png?download=1"),
        true,
    )
    .await;
    assert_eq!(location, "/_share/docs/a.png?download=1");
    for prefix in ["", "/_share"] {
        for (cookie, path) in [
            (&share_cookie, format!("{prefix}/_share/{}/a.png", s.token)),
            (&admin_cookie, format!("{prefix}/docs/a.png")),
        ] {
            for query in ["", "?raw=1", "?download=1"] {
                let url = format!("{base}{path}{query}");
                let response = client
                    .get(&url)
                    .header("Cookie", cookie)
                    .header("Range", "bytes=1-3")
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 206);
                assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
                assert_eq!(response.text().await.unwrap(), "bcd");
                let response = client
                    .head(&url)
                    .header("Cookie", cookie)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 200);
                assert!(response.bytes().await.unwrap().is_empty());
            }
        }
        let url = format!("{base}{prefix}/_share/{}/", html.token);
        let response = client.get(&url).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert!(!response.headers().contains_key("content-disposition"));
        assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
        assert!(!response.headers().contains_key("content-security-policy"));
        assert_eq!(
            response.text().await.unwrap(),
            "<script>window.trusted=true</script>"
        );
    }
    for (cookie, path) in [
        (&admin_cookie, format!("/_share/{}/a.png", s.token)),
        (&share_cookie, "/docs/a.png".into()),
        (&share_cookie, format!("/_share/{}/a.png", other.token)),
    ] {
        assert_eq!(
            client
                .get(format!("{base}{path}"))
                .header("Cookie", cookie)
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
    }
    access
        .update(
            &s.id,
            UpdateShare {
                name: s.name.clone(),
                password_change: PasswordChange::Set("changed-password".into()),
                expires_at: None,
            },
            access_auth::now(),
        )
        .await
        .unwrap();
    assert_eq!(
        client
            .get(format!("{base}{target}"))
            .header("Cookie", &share_cookie)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    access.revoke(&s.id).await.unwrap();
    let response = client
        .get(format!("{base}{target}"))
        .header("Accept", "text/html")
        .header("Cookie", &share_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    assert!(!response.text().await.unwrap().contains("name=\"password\""));
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn expiry_during_form_password_work_never_issues_session() {
    use crate::access::{NewShare, TargetBinding, TargetKind};
    use std::sync::atomic::{AtomicU64, Ordering};
    let (_policy, access) = access_fixture().await;
    let s = access
        .create(
            NewShare {
                name: "private name".into(),
                mapping_id: "docs".into(),
                relative: String::new(),
                password: Some("password123".into()),
                expires_at: Some(200),
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: "/fixture".into(),
                relative: String::new(),
                kind: TargetKind::Directory,
            },
            100,
        )
        .await
        .unwrap();
    let auth = WebAuth::new(access.clone());
    let config = Config::default();
    let scope = AuthScope::Share(s.token.clone());
    let target = format!("/_share/{}/", s.token);
    let time = Arc::new(AtomicU64::new(100));
    let clock = || time.load(Ordering::SeqCst);
    let mut r = request("GET", "text/html");
    *r.uri_mut() = target.parse().unwrap();
    let response = auth
        .authorize(&config, &mut r, scope.clone(), &clock)
        .await
        .err()
        .unwrap();
    let csrf = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let body = String::from_utf8(
        to_bytes(response.into_body(), 20000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    let worker_time = time.clone();
    *access.auth.hook.lock().unwrap() = Some(Arc::new(move || {
        worker_time.store(200, Ordering::SeqCst);
    }));
    let mut r = post(&target, &csrf, fields(&body, "password123"));
    let response = auth
        .authorize(&config, &mut r, scope, &clock)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 404);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    assert!(!response.headers().contains_key(header::LOCATION));
}

#[test]
fn hostile_form_headers_and_encoding_fail_closed() {
    let mut h = HeaderMap::new();
    h.insert(header::HOST, "localhost:1234".parse().unwrap());
    h.insert(header::ORIGIN, "http://localhost:1234".parse().unwrap());
    h.insert("sec-fetch-site", "same-origin".parse().unwrap());
    h.insert("x-forwarded-host", "evil.example".parse().unwrap());
    h.insert("x-forwarded-proto", "https".parse().unwrap());
    assert!(same_site(&h));
    h.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    assert!(!same_site(&h));
    h.insert(header::ORIGIN, "null".parse().unwrap());
    assert!(!same_site(&h));
    h.insert("sec-fetch-site", "same-origin".parse().unwrap());
    assert!(!same_site(&h));
    for input in ["x=%", "x=%0", "x=%GG", "x=%ff", "x=1&x=2", "x"] {
        assert!(parse_form(input.as_bytes()).is_none());
    }
    h.append(header::COOKIE, "session=a".parse().unwrap());
    h.append(header::COOKIE, "session=b".parse().unwrap());
    assert!(unique_cookie(&h, "session").is_err());
}
#[tokio::test]
async fn navigation_form_is_not_a_basic_challenge_or_image() {
    let (_policy, access) = access_fixture().await;
    let auth = WebAuth::new(access);
    let config = Config::default();
    let mut r = request("GET", "text/html");
    let response = auth
        .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(!response.headers().contains_key(header::WWW_AUTHENTICATE));
    let body = String::from_utf8(
        to_bytes(response.into_body(), 20000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("name=\"username\""));
    assert!(body.contains("name=\"password\""));
    for (method, accept) in [("HEAD", "text/html"), ("GET", "image/png"), ("GET", "*/*")] {
        let mut r = request(method, accept);
        let response = auth
            .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap();
        assert_eq!(response.status(), 401);
        assert!(!response.headers().contains_key(header::WWW_AUTHENTICATE));
    }
}
