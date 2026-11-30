use super::*;
use std::time::Duration;

#[tokio::test]
async fn retry_format_errors_preserve_server_bound_query_admin_and_share() {
    use crate::access::{NewShare, TargetBinding, TargetKind};
    let (_policy, access) = access_fixture().await;
    let share = access
        .create(
            NewShare {
                name: "hidden".into(),
                mapping_id: "docs".into(),
                relative: String::new(),
                password: Some("password123".into()),
                expires_at: None,
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: "/fixture".into(),
                relative: String::new(),
                kind: TargetKind::Directory,
            },
            access_auth::now(),
        )
        .await
        .unwrap();
    let auth = WebAuth::new(access);
    let config = Config::default();
    for (scope, path, invalid) in [
        (
            AuthScope::Admin,
            "/docs/private-sibling.txt".to_owned(),
            "username=bad%3Aname&password=password123",
        ),
        (
            AuthScope::Share(share.token.clone()),
            format!("/_share/{}/a.png", share.token),
            "password=bad%00password",
        ),
    ] {
        let target = format!("{path}?download=1&marker=preserve%2523");
        let (cookie, body) = form(&auth, &config, scope.clone(), &target).await;
        let mut r = post(
            &path,
            &cookie,
            format!(
                "operation=suixiang-login&challenge={}&{invalid}",
                hidden(&body, "challenge")
            ),
        );
        let response = auth
            .authorize(&config, &mut r, scope.clone(), &access_auth::now)
            .await
            .err()
            .unwrap();
        assert_eq!(response.status(), 400);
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
        let mut r = post(&path, &cookie, fields(&body, "password123"));
        let response = auth
            .authorize(&config, &mut r, scope, &access_auth::now)
            .await
            .err()
            .unwrap();
        assert_eq!(response.status(), 303);
        assert_eq!(response.headers()[header::LOCATION], target);
    }
}

#[tokio::test]
async fn http_format_retry_preserves_encoded_query() {
    use crate::{
        access::{NewShare, TargetBinding, TargetKind},
        config::Mapping,
    };
    let (_policy, access) = access_fixture().await;
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    let root = dir.path().to_string_lossy().to_string();
    config.mappings.push(Mapping {
        id: "docs".into(),
        route: "docs".into(),
        name: "private".into(),
        local_path: root.clone(),
        enabled: true,
        allow_lan: false,
        username: String::new(),
        password_hash: String::new(),
    });
    let share = access
        .create(
            NewShare {
                name: "hidden".into(),
                mapping_id: "docs".into(),
                relative: String::new(),
                password: Some("password123".into()),
                expires_at: None,
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: root,
                relative: String::new(),
                kind: TargetKind::Directory,
            },
            access_auth::now(),
        )
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router(config, "fixture".into(), access)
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
    for (path, invalid) in [
        (
            "/docs/private-sibling.txt".to_owned(),
            "username=bad%3Aname&password=password123",
        ),
        (
            format!("/_share/{}/a.png", share.token),
            "password=bad%00password",
        ),
    ] {
        let target = format!("{path}?download=1&marker=preserve%2523");
        let response = client
            .get(format!("{base}{target}"))
            .header("Accept", "text/html")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let body = response.text().await.unwrap();
        let response = client
            .post(format!("{base}{path}"))
            .header("Cookie", cookie)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Sec-Fetch-Site", "same-origin")
            .body(format!(
                "operation=suixiang-login&challenge={}&{invalid}",
                hidden(&body, "challenge")
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
        assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let body = response.text().await.unwrap();
        let response = client
            .post(format!("{base}{path}"))
            .header("Cookie", cookie)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Sec-Fetch-Site", "same-origin")
            .body(fields(&body, "password123"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 303);
        assert_eq!(response.headers()[header::LOCATION], target);
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

fn slow_body() -> (Body, tokio::io::DuplexStream) {
    let (reader, writer) = tokio::io::duplex(64);
    (
        Body::from_stream(tokio_util::io::ReaderStream::new(reader)),
        writer,
    )
}

#[tokio::test]
async fn missing_csrf_rejects_before_polling_body() {
    let (_policy, access) = access_fixture().await;
    let auth = WebAuth::new(access);
    let mut r = post("/docs/", "unrelated=value", String::new());
    let (body, _writer) = slow_body();
    *r.body_mut() = body;
    let response = tokio::time::timeout(
        Duration::from_millis(100),
        auth.authorize(
            &Config::default(),
            &mut r,
            AuthScope::Admin,
            &access_auth::now,
        ),
    )
    .await
    .expect("missing cookie must not read body")
    .err()
    .unwrap();
    assert_eq!(response.status(), 403);
}

#[tokio::test]
async fn slow_body_deadline_capacity_and_cancellation_release_permits() {
    let (_policy, access) = access_fixture().await;
    let mut auth = WebAuth::new(access);
    auth.body_deadline = Duration::from_millis(40);
    let config = Config::default();
    let (cookie, _) = form(&auth, &config, AuthScope::Admin, "/docs/").await;
    let mut r = post("/docs/", &cookie, String::new());
    let (body, _writer) = slow_body();
    *r.body_mut() = body;
    let response = auth
        .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 408);
    let html = String::from_utf8(
        to_bytes(response.into_body(), 20000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("请求读取超时"));
    assert!(!html.contains("<form"));
    assert_eq!(auth.body_readers.available_permits(), 16);
    // Saturation is immediate, with no queued permit wait and no body read.
    let all = auth.body_readers.try_acquire_many(16).unwrap();
    let mut r = post("/docs/", &cookie, String::new());
    let (body, _writer2) = slow_body();
    *r.body_mut() = body;
    let response = auth
        .authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), 503);
    drop(all);
    let mut r = post("/docs/", &cookie, String::new());
    let (body, _writer3) = slow_body();
    *r.body_mut() = body;
    // Cancelling the request future releases its read permit without waiting for deadline.
    assert!(tokio::time::timeout(
        Duration::from_millis(5),
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
    )
    .await
    .is_err());
    assert_eq!(auth.body_readers.available_permits(), 16);
    let mut r = post("/docs/", &cookie, "x".repeat(16385));
    assert_eq!(
        auth.authorize(&config, &mut r, AuthScope::Admin, &access_auth::now)
            .await
            .err()
            .unwrap()
            .status(),
        413
    );
    assert_eq!(auth.body_readers.available_permits(), 16);
}

#[tokio::test]
async fn random_loopback_slow_post_is_early_rejected_or_times_out() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (_policy, access) = access_fixture().await;
    let mut auth = WebAuth::new(access);
    auth.body_deadline = Duration::from_millis(40);
    let auth = Arc::new(auth);
    let config = Config::default();
    let (cookie, _) = form(&auth, &config, AuthScope::Admin, "/docs/").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_auth = auth.clone();
    let app = axum::Router::new().fallback(move |mut r: Request| {
        let auth = server_auth.clone();
        async move {
            auth.authorize(
                &Config::default(),
                &mut r,
                AuthScope::Admin,
                &access_auth::now,
            )
            .await
            .err()
            .unwrap()
        }
    });
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .into_future(),
    );
    for (cookie, status) in [("".to_owned(), "403"), (cookie, "408")] {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        // Advertise a full body, but send only one byte and never complete it.
        let request = format!("POST /docs/ HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/x-www-form-urlencoded\r\nCookie: {cookie}\r\nSec-Fetch-Site: same-origin\r\nContent-Length: 1024\r\nConnection: close\r\n\r\nx");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut bytes = vec![0; 1024];
        let n = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        let response = std::str::from_utf8(&bytes[..n]).unwrap();
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status}")),
            "{response}"
        );
        drop(stream);
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    assert_eq!(auth.body_readers.available_permits(), 16);
}

#[tokio::test]
async fn password_failure_busy_and_throttled_retries_keep_original_target() {
    use crate::access::{NewShare, TargetBinding, TargetKind};
    let (_policy, access) = access_fixture().await;
    let share = access
        .create(
            NewShare {
                name: "hidden".into(),
                mapping_id: "docs".into(),
                relative: String::new(),
                password: Some("password123".into()),
                expires_at: None,
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: "/fixture".into(),
                relative: String::new(),
                kind: TargetKind::Directory,
            },
            access_auth::now(),
        )
        .await
        .unwrap();
    let auth = WebAuth::new(access);
    let config = Config::default();
    for (scope, path) in [
        (AuthScope::Admin, "/docs/private-sibling.txt".to_owned()),
        (
            AuthScope::Share(share.token.clone()),
            format!("/_share/{}/a.png", share.token),
        ),
    ] {
        let baseline = access_auth::now();
        for (offset, expected, busy) in [(0, 503, true), (100, 401, false), (100, 429, false)] {
            let target = format!("{path}?download=1&marker=preserve%2523");
            let mut navigation = request("GET", "text/html");
            *navigation.uri_mut() = target.parse().unwrap();
            let (_, csrf_name) = auth.names(&scope).unwrap();
            let response = auth.form(
                &config,
                &navigation,
                &scope,
                &csrf_name,
                "",
                StatusCode::OK,
                access_auth::now(),
            );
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
            let mut r = post(&path, &cookie, fields(&body, "wrong-password"));
            let permit = if busy {
                Some(
                    access_auth::WORKERS
                        .clone()
                        .try_acquire_many_owned(2)
                        .unwrap(),
                )
            } else {
                None
            };
            let now = baseline + offset;
            let response = auth
                .authorize(&config, &mut r, scope.clone(), &|| now)
                .await
                .err()
                .unwrap();
            drop(permit);
            assert_eq!(response.status(), expected);
            let csrf = response.headers()[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .split_once('=')
                .unwrap()
                .1
                .to_owned();
            let body = String::from_utf8(
                to_bytes(response.into_body(), 20000)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert_eq!(
                auth.sessions
                    .consume_challenge(&hidden(&body, "challenge"), &csrf, &scope, now)
                    .unwrap(),
                target
            );
        }
    }
}
