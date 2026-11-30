use super::*;
use std::{sync::Arc, time::Duration};

#[tokio::test]
async fn session_expiry_at_pre_persist_aborts_without_publication() {
    let d = tempfile::tempdir().unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let now = crate::access_auth::now();
    let original = store
        .create(
            crate::access::NewShare {
                mapping_id: "docs".into(),
                relative: String::new(),
                name: "before".into(),
                password: None,
                expires_at: None,
            },
            crate::access::TargetBinding {
                mapping_id: "docs".into(),
                root_path: d.path().to_string_lossy().into(),
                relative: String::new(),
                kind: crate::access::TargetKind::Directory,
            },
            now,
        )
        .await
        .unwrap();
    let sessions = WebSessions::new();
    let revision = store.snapshot().admin.unwrap().revision;
    let cookie = sessions
        .issue_session(AuthScope::Admin, revision, Some(now + 1), &store, now)
        .unwrap();
    let grant = sessions
        .validate_session(&cookie.value, &AuthScope::Admin, &store, now)
        .unwrap();
    let web = store.with_web_grant(grant, Arc::new(|| true));
    let bytes = std::fs::read(d.path().join("access.json")).unwrap();
    let pause = Arc::new(crate::management_test_hooks::BlockingPause::default());
    *store.transaction_pause.lock().unwrap() = Some(pause.clone());
    let task = tokio::spawn(async move { web.revoke(&original.id).await });
    pause.entered.notified().await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    pause.resume();
    assert!(task.await.unwrap().is_err());
    assert!(!store.snapshot().shares[0].view.revoked);
    assert_eq!(std::fs::read(d.path().join("access.json")).unwrap(), bytes);
}

#[tokio::test]
async fn sixteen_readers_reject_seventeenth_and_cancel_releases_all() {
    let d = tempfile::tempdir().unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let auth = Arc::new(crate::web_auth::WebAuth::new(store));
    let mut workers = Vec::new();
    let mut writers = Vec::new();
    for _ in 0..16 {
        let (reader, writer) = tokio::io::duplex(64);
        writers.push(writer);
        let auth = auth.clone();
        workers.push(tokio::spawn(async move {
            let mut r = Request::new(Body::from_stream(tokio_util::io::ReaderStream::new(reader)));
            auth.read_body(&mut r).await
        }));
    }
    tokio::time::timeout(Duration::from_secs(2), async {
        while auth.test_readers() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let mut r = Request::new(Body::empty());
    assert_eq!(auth.read_body(&mut r).await.unwrap_err().status(), 503);
    for worker in workers {
        worker.abort();
        let _ = worker.await;
    }
    assert_eq!(auth.test_readers(), 16);
    assert!(auth.read_body(&mut r).await.is_ok());
}

#[tokio::test]
async fn actual_http_queued_create_is_rejected_after_native_admin_change() {
    use std::future::IntoFuture;
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("file"), "data").unwrap();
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
    let service = crate::share_management::ShareManagement::new(c.clone(), store.clone());
    let validation = Arc::new(crate::management_test_hooks::Pause::default());
    service.pause_after_validation(validation.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{base}/?{}", crate::web_management::QUERY);
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router_with_management(c, "test".into(), store.clone(), service.clone())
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
    let session = login(&client, &base).await;
    let command = serde_json::json!({"operation":"create","mappingId":"docs","relative":"file"});
    let response = client
        .get(&url)
        .header("cookie", &session)
        .header("x-suixiang-management", "1")
        .header("x-suixiang-command", command.to_string())
        .send()
        .await
        .unwrap();
    let csrf = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let challenge: serde_json::Value =
        serde_json::from_str(&response.text().await.unwrap()).unwrap();
    let body = serde_json::json!({"challenge":challenge["challenge"],"command":command,"input":{"new":{"mappingId":"docs","relative":"file","name":"old grant","password":null,"expiresAt":null}}});
    let request = client
        .post(&url)
        .header("cookie", format!("{session}; {csrf}"))
        .header("x-suixiang-management", "1")
        .header("origin", &base)
        .header("content-type", "application/json")
        .body(body.to_string());
    let http = tokio::spawn(async move { request.send().await.unwrap() });
    validation.entered.notified().await;
    let pause = Arc::new(crate::management_test_hooks::BlockingPause::default());
    *store.transaction_pause.lock().unwrap() = Some(pause.clone());
    let native = {
        let store = store.clone();
        tokio::spawn(async move { store.set_admin("admin".into(), "changed123".into()).await })
    };
    pause.entered.notified().await;
    validation.release.notify_one();
    tokio::task::yield_now().await;
    pause.resume();
    native.await.unwrap().unwrap();
    assert_eq!(http.await.unwrap().status(), 401);
    assert!(store.snapshot().shares.is_empty());
    service.shutdown().await;
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
