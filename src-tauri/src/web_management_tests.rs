use crate::{access::AccessStore, access_auth::AuthScope, web_sessions::WebSessions};
#[path = "web_management_compat_tests.rs"]
mod compat;
#[path = "web_management_concurrency_tests.rs"]
mod concurrency;
#[path = "web_management_lan_tests.rs"]
mod lan;
#[path = "windows_sharing_http_tests.rs"]
mod windows_sharing;
use axum::{
    body::Body,
    extract::{ConnectInfo, Request},
    http::StatusCode,
};

async fn login(client: &reqwest::Client, base: &str) -> String {
    let page = client
        .get(format!("{base}/"))
        .header("accept", "text/html")
        .send()
        .await
        .unwrap();
    let cookie = page.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let html = page.text().await.unwrap();
    let token = html
        .split("name=\"challenge\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let response = client
        .post(format!("{base}/"))
        .header("cookie", cookie)
        .header("origin", base)
        .form(&[
            ("operation", "suixiang-login"),
            ("challenge", token),
            ("username", "admin"),
            ("password", "password123"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 303);
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .next()
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .into()
}
#[tokio::test]
async fn real_router_login_challenge_crud_and_replay() {
    use std::future::IntoFuture;
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("%2e#?.txt"), "original").unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let mut config = crate::config::Config::default();
    config.mappings.push(crate::config::Mapping {
        id: "docs".into(),
        name: "Docs".into(),
        local_path: d.path().to_string_lossy().into(),
        route: "docs".into(),
        enabled: true,
        allow_lan: true,
        username: String::new(),
        password_hash: String::new(),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router(config, "test".into(), store.clone())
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
    let url = format!("{base}/?{}", crate::web_management::QUERY);
    assert_eq!(
        client
            .get(&url)
            .header("x-suixiang-management", "1")
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let session = login(&client, &base).await;
    let session_b = login(&client, &base).await;
    let command =
        serde_json::json!({"operation":"create","mappingId":"docs","relative":"%2e#?.txt"});
    let challenge = client
        .get(&url)
        .header("x-suixiang-management", "1")
        .header("cookie", &session)
        .header("x-suixiang-command", command.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(challenge.status(), 200);
    let csrf = challenge.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let challenge: serde_json::Value =
        serde_json::from_str(&challenge.text().await.unwrap()).unwrap();
    let body = serde_json::json!({"challenge":challenge["challenge"],"command":command,"input":{"new":{"mappingId":"docs","relative":"%2e#?.txt","name":"test","password":null,"expiresAt":null}}});
    let post = |cookie: String, origin: String, body: serde_json::Value| {
        client
            .post(&url)
            .header("x-suixiang-management", "1")
            .header("cookie", cookie)
            .header("origin", origin)
            .header("content-type", "application/json")
            .body(body.to_string())
    };
    let login_form = client
        .get(format!("{base}/"))
        .header("accept", "text/html")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let login_token = login_form
        .split("name=\"challenge\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let mut login_substitute = body.clone();
    login_substitute["challenge"] = serde_json::json!(login_token);
    assert_eq!(
        post(format!("{session}; {csrf}"), base.clone(), login_substitute)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        post(format!("{session_b}; {csrf}"), base.clone(), body.clone())
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        post(format!("{session}; {csrf}"), "null".into(), body.clone())
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let mut tampered = body.clone();
    tampered["command"]["relative"] = serde_json::json!("other.txt");
    assert_eq!(
        post(format!("{session}; {csrf}"), base.clone(), tampered)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let mut tampered = body.clone();
    tampered["command"] = serde_json::json!({"operation":"delete","id":"other"});
    assert_eq!(
        post(format!("{session}; {csrf}"), base.clone(), tampered)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let response = post(format!("{session}; {csrf}"), base.clone(), body.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let result: serde_json::Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
    let share_url = result["result"]["shareUrl"].as_str().unwrap();
    let resource = client
        .get(format!("{base}{share_url}"))
        .send()
        .await
        .unwrap();
    assert_eq!(resource.status(), 307, "{result}");
    let location = resource.headers()["location"].to_str().unwrap();
    assert!(location.contains("%252e%23%3F"));
    assert_eq!(
        client
            .get(format!("{base}{location}"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "original"
    );
    assert_eq!(
        post(format!("{session}; {csrf}"), base.clone(), body)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let list = client
        .get(&url)
        .header("x-suixiang-management", "1")
        .header("cookie", &session)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!list.contains("rootPath") && !list.contains("passwordHash"));
    assert!(!list.contains(d.path().to_str().unwrap()));
    let id = result["result"]["id"].as_str().unwrap();
    for password in [
        serde_json::json!("keep"),
        serde_json::json!({"set":"secret123"}),
        serde_json::json!("clear"),
    ] {
        let edited = mutate(&client,&base,&url,&session,serde_json::json!({"operation":"update","id":id}),
            serde_json::json!({"update":{"name":"edited","expiresAt":crate::access_auth::now()+600,"passwordChange":password}})).await;
        assert_eq!(edited["result"]["shareUrl"], share_url);
        assert_eq!(edited["result"]["passwordProtected"], password.is_object());
    }
    mutate(
        &client,
        &base,
        &url,
        &session,
        serde_json::json!({"operation":"revoke","id":id}),
        serde_json::Value::Null,
    )
    .await;
    assert_eq!(
        client
            .get(format!("{base}{share_url}"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    mutate(
        &client,
        &base,
        &url,
        &session,
        serde_json::json!({"operation":"delete","id":id}),
        serde_json::Value::Null,
    )
    .await;
    assert!(store.snapshot().shares.is_empty());
    assert_eq!(
        std::fs::read_to_string(d.path().join("%2e#?.txt")).unwrap(),
        "original"
    );
    store
        .set_admin("admin".into(), "changed123".into())
        .await
        .unwrap();
    assert_eq!(
        client
            .get(&url)
            .header("x-suixiang-management", "1")
            .header("cookie", &session)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

async fn mutate(
    client: &reqwest::Client,
    base: &str,
    url: &str,
    session: &str,
    command: serde_json::Value,
    input: serde_json::Value,
) -> serde_json::Value {
    let response = client
        .get(url)
        .header("x-suixiang-management", "1")
        .header("cookie", session)
        .header("x-suixiang-command", command.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let csrf = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let challenge: serde_json::Value =
        serde_json::from_str(&response.text().await.unwrap()).unwrap();
    let mut body = serde_json::json!({"challenge":challenge["challenge"],"command":command});
    if !input.is_null() {
        body["input"] = input;
    }
    let response = client
        .post(url)
        .header("x-suixiang-management", "1")
        .header("cookie", format!("{session}; {csrf}"))
        .header("origin", base)
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    serde_json::from_str(&response.text().await.unwrap()).unwrap()
}

#[tokio::test]
async fn lan_and_query_collision_gate() {
    let d = tempfile::tempdir().unwrap();
    let access = AccessStore::load(d.path().join("access.json")).unwrap();
    let c = crate::config::Config::default();
    let auth = crate::web_auth::WebAuth::new(access.clone());
    let service = crate::share_management::ShareManagement::new(c.clone(), access.clone());
    for method in ["GET", "POST", "HEAD"] {
        let mut r = Request::builder()
            .method(method)
            .uri("/?__suixiang=management-v1")
            .header("x-suixiang-management", "1")
            .header("x-forwarded-for", "127.0.0.1")
            .body(Body::empty())
            .unwrap();
        r.extensions_mut().insert(ConnectInfo(
            "192.168.1.2:1234".parse::<std::net::SocketAddr>().unwrap(),
        ));
        assert_eq!(
            crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
                .await
                .status(),
            if method == "HEAD" {
                StatusCode::METHOD_NOT_ALLOWED
            } else {
                StatusCode::UNAUTHORIZED
            }
        );
    }
    for uri in [
        "/?__suixiang=shares",
        "/docs/a?__suixiang=management-v1",
        "/?__suixiang=management-v1&raw=1",
        "/?raw=1&__suixiang=management-v1",
    ] {
        let r = Request::builder()
            .uri(uri)
            .header("x-suixiang-management", "1")
            .body(Body::empty())
            .unwrap();
        assert!(!crate::web_management::matches(&c, &r));
    }
    let r = Request::builder()
        .uri("/?__suixiang=management-v1")
        .body(Body::empty())
        .unwrap();
    assert!(!crate::web_management::matches(&c, &r));
    for base in ["/my_mac", "/_share", "/literal%#?"] {
        let mut c = c.clone();
        c.base_path = base.into();
        let endpoint = crate::web_management::endpoint(&c);
        let r = Request::builder()
            .uri(&endpoint)
            .header("x-suixiang-management", "1")
            .body(Body::empty())
            .unwrap();
        assert!(crate::web_management::matches(&c, &r));
        let nav = crate::web_management::workspace_url(&c);
        assert!(nav.ends_with("/#suixiang-shares"));
        assert!(!nav.contains("__suixiang"));
    }
}

#[tokio::test]
async fn management_header_body_and_cookie_fail_closed() {
    let d = tempfile::tempdir().unwrap();
    let access = AccessStore::load(d.path().join("access.json")).unwrap();
    access
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let c = crate::config::Config::default();
    let mut auth = crate::web_auth::WebAuth::new(access.clone());
    let service = crate::share_management::ShareManagement::new(c.clone(), access.clone());
    let session = auth.test_management_session();
    let csrf_name = auth.management_cookie();
    fn request(method: &str, cookie: &str, body: Body) -> Request {
        let mut r = Request::builder()
            .method(method)
            .uri("/?__suixiang=management-v1")
            .header("host", "localhost")
            .header("origin", "http://localhost")
            .header("cookie", cookie)
            .header("content-type", "application/json")
            .body(body)
            .unwrap();
        r.extensions_mut().insert(ConnectInfo(
            "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
        ));
        r
    }
    let cookies = format!("{session}; {csrf_name}=test");
    for (mut r, expected) in [
        (request("HEAD", &session, Body::empty()), 405),
        (request("POST", &session, Body::empty()), 403),
        (
            request("POST", &format!("{session}; {session}"), Body::empty()),
            400,
        ),
        (
            request(
                "POST",
                &format!("{cookies}; {csrf_name}=duplicate"),
                Body::empty(),
            ),
            400,
        ),
        (
            request("POST", &cookies, Body::from("x".repeat(16385))),
            413,
        ),
        (
            request(
                "POST",
                &cookies,
                Body::from(
                    r#"{"challenge":"x","challenge":"y","command":{"operation":"delete","id":"x"}}"#,
                ),
            ),
            400,
        ),
        (
            request(
                "POST",
                &cookies,
                Body::from(
                    r#"{"challenge":"login-token","command":{"operation":"delete","id":"x"}}"#,
                ),
            ),
            403,
        ),
    ] {
        assert_eq!(
            crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
                .await
                .status()
                .as_u16(),
            expected
        );
    }
    for (key, value, status) in [
        ("origin", "null", 403),
        ("sec-fetch-site", "cross-site", 403),
        ("content-type", "text/plain", 415),
        ("authorization", "Basic YTpi", 401),
    ] {
        let mut r = request("POST", &cookies, Body::empty());
        r.headers_mut().insert(key, value.parse().unwrap());
        assert_eq!(
            crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
                .await
                .status()
                .as_u16(),
            status
        );
    }
    auth.test_body_budget(0, std::time::Duration::from_millis(20));
    let mut r = request("POST", &cookies, Body::empty());
    assert_eq!(
        crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
            .await
            .status(),
        503
    );
    auth.test_body_budget(16, std::time::Duration::from_millis(20));
    let (reader, _writer) = tokio::io::duplex(64);
    let mut r = request(
        "POST",
        &cookies,
        Body::from_stream(tokio_util::io::ReaderStream::new(reader)),
    );
    assert_eq!(
        crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
            .await
            .status(),
        408
    );
    // A timed-out reader released its slot, and parsing proceeds again.
    let mut r = request("POST", &cookies, Body::empty());
    assert_eq!(
        crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
            .await
            .status(),
        400
    );
    auth.test_body_budget(16, std::time::Duration::from_secs(10));
    let (reader, _writer) = tokio::io::duplex(64);
    let mut r = request(
        "POST",
        &cookies,
        Body::from_stream(tokio_util::io::ReaderStream::new(reader)),
    );
    assert!(tokio::time::timeout(
        std::time::Duration::from_millis(5),
        crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
    )
    .await
    .is_err());
    let mut r = request("POST", &cookies, Body::empty());
    assert_eq!(
        crate::web_management::dispatch(&c, &access, &auth, &service, &mut r)
            .await
            .status(),
        400
    );
}

#[tokio::test]
async fn queued_old_admin_cannot_commit() {
    let d = tempfile::tempdir().unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let sessions = WebSessions::new();
    let rev = store.snapshot().admin.unwrap().revision;
    let cookie = sessions
        .issue_session(
            AuthScope::Admin,
            rev,
            None,
            &store,
            crate::access_auth::now(),
        )
        .unwrap();
    let grant = sessions
        .validate_session(
            &cookie.value,
            &AuthScope::Admin,
            &store,
            crate::access_auth::now(),
        )
        .unwrap();
    let web = store.with_web_grant(grant, std::sync::Arc::new(|| true));
    let pause = std::sync::Arc::new(crate::management_test_hooks::BlockingPause::default());
    *store.transaction_pause.lock().unwrap() = Some(pause.clone());
    let native = {
        let store = store.clone();
        tokio::spawn(async move { store.set_admin("admin".into(), "changed123".into()).await })
    };
    pause.entered.notified().await;
    let queued = {
        let web = web.clone();
        tokio::spawn(async move { web.delete("missing").await })
    };
    tokio::task::yield_now().await;
    pause.resume();
    native.await.unwrap().unwrap();
    assert!(queued.await.unwrap().unwrap_err().contains("授权"));
    assert!(web.delete("missing").await.unwrap_err().contains("授权"));
}

#[tokio::test]
async fn web_commit_serializes_before_native_revocation_and_cancelled_stop_drains() {
    use std::sync::Arc;
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("file.txt"), "data").unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let mut c = crate::config::Config::default();
    c.mappings.push(crate::config::Mapping {
        id: "docs".into(),
        name: "docs".into(),
        local_path: d.path().to_string_lossy().into(),
        route: "docs".into(),
        enabled: true,
        allow_lan: false,
        username: String::new(),
        password_hash: String::new(),
    });
    let service = crate::share_management::ShareManagement::new(c, store.clone());
    let auth = crate::web_auth::WebAuth::new(store.clone());
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("cookie", auth.test_management_session().parse().unwrap());
    let grant = auth.management_session(&headers).unwrap().0;
    let web = service.with_grant(grant);
    let pause = Arc::new(crate::management_test_hooks::BlockingPause::default());
    *store.transaction_pause.lock().unwrap() = Some(pause.clone());
    let task = {
        let web = web.clone();
        tokio::spawn(async move {
            web.create(crate::access::NewShare {
                mapping_id: "docs".into(),
                relative: "file.txt".into(),
                name: "first".into(),
                password: None,
                expires_at: None,
            })
            .await
        })
    };
    pause.entered.notified().await;
    // Native revocation must wait, not publish a revision while this commit is in flight.
    let native = {
        let store = store.clone();
        tokio::spawn(async move { store.set_admin("admin".into(), "changed123".into()).await })
    };
    tokio::task::yield_now().await;
    assert!(!native.is_finished());
    pause.resume();
    let created = task.await.unwrap().unwrap();
    native.await.unwrap().unwrap();
    assert_eq!(store.snapshot().shares[0].view.id, created.id);
    assert!(web.delete(&created.id).await.is_err());

    // A fresh grant reaches pre-persist; close/caller cancellation must not drop its lease.
    let grant = auth
        .management_session(&{
            let mut h = axum::http::HeaderMap::new();
            h.insert("cookie", auth.test_management_session().parse().unwrap());
            h
        })
        .unwrap()
        .0;
    let web = service.with_grant(grant);
    let pause = Arc::new(crate::management_test_hooks::BlockingPause::default());
    *store.transaction_pause.lock().unwrap() = Some(pause.clone());
    let task = {
        let web = web.clone();
        let id = created.id.clone();
        tokio::spawn(async move { web.revoke(&id).await })
    };
    pause.entered.notified().await;
    task.abort();
    let _ = task.await;
    service.close();
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), service.shutdown())
            .await
            .is_err()
    );
    pause.resume();
    service.shutdown().await;
    assert!(!store.snapshot().shares[0].view.revoked);
    assert!(web.delete(&created.id).await.is_err());
}

#[tokio::test]
async fn share_sessions_never_manage_and_failed_persist_does_not_publish() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("access.json");
    let store = AccessStore::load(path.clone()).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    for name in ["A", "B"] {
        store
            .create(
                crate::access::NewShare {
                    mapping_id: "docs".into(),
                    relative: String::new(),
                    name: name.into(),
                    password: None,
                    expires_at: None,
                },
                crate::access::TargetBinding {
                    mapping_id: "docs".into(),
                    root_path: d.path().to_string_lossy().into(),
                    relative: String::new(),
                    kind: crate::access::TargetKind::Directory,
                },
                crate::access_auth::now(),
            )
            .await
            .unwrap();
    }
    let auth = crate::web_auth::WebAuth::new(store.clone());
    let c = crate::config::Config::default();
    let service = crate::share_management::ShareManagement::new(c.clone(), store.clone());
    for share in store.snapshot().shares {
        let cookie = auth.test_share_session(&share.view.token, share.revision);
        for method in ["GET", "POST"] {
            let mut r = Request::builder()
                .method(method)
                .uri("/")
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap();
            r.extensions_mut().insert(ConnectInfo(
                "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
            ));
            assert_eq!(
                crate::web_management::dispatch(&c, &store, &auth, &service, &mut r)
                    .await
                    .status(),
                401
            );
        }
    }
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("cookie", auth.test_management_session().parse().unwrap());
    let web = service.with_grant(auth.management_session(&headers).unwrap().0);
    let id = store.snapshot().shares[0].view.id.clone();
    let bytes = std::fs::read(&path).unwrap();
    let saved = d.path().join("saved.json");
    std::fs::rename(&path, &saved).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(web.revoke(&id).await.is_err());
    assert!(!store.snapshot().shares[0].view.revoked);
    assert_eq!(std::fs::read(&saved).unwrap(), bytes);
}
