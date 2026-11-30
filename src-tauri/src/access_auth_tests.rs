use crate::{access::AccessStore, access_auth::*};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{future::IntoFuture, net::IpAddr, sync::Arc};

#[tokio::test]
async fn stored_passwords_fit_strict_basic_boundary() {
    let (dir, access) = fixture().await;
    // Largest decoded payload is 3066 bytes: Basic prefix 6 + base64 4088 = 4094.
    for (username, password) in [("a", "a".repeat(3064)), ("中文", "密".repeat(1019) + "ab")] {
        assert_eq!(basic(username, &password).len(), 4094);
        access
            .set_admin(username.into(), password.clone())
            .await
            .unwrap();
        let reloaded = AccessStore::load(dir.path().join("access.json")).unwrap();
        assert!(authorize(
            &reloaded,
            AuthScope::Admin,
            Some(&basic(username, &password)),
            peer(),
            0
        )
        .await
        .is_ok());
        let bytes = std::fs::read(dir.path().join("access.json")).unwrap();
        let snapshot = access.snapshot();
        for bad in [
            password.clone() + "x",
            "valid\npassword".into(),
            "valid\u{0085}password".into(),
        ] {
            assert!(access.set_admin(username.into(), bad).await.is_err());
            assert_eq!(access.snapshot(), snapshot);
            assert_eq!(
                std::fs::read(dir.path().join("access.json")).unwrap(),
                bytes
            );
        }
        // Changing the username changes the encoded credential length too.
        assert!(access
            .set_admin(format!("{username}x"), password)
            .await
            .is_err());
        assert_eq!(access.snapshot(), snapshot);
    }
}

#[tokio::test]
async fn share_password_boundary_create_update_and_preserved_state() {
    use crate::access::{NewShare, PasswordChange, TargetBinding, TargetKind, UpdateShare};
    let (dir, access) = fixture().await;
    let password = "密".repeat(1020); // share: is 6 bytes, password is 3060 bytes.
    assert_eq!(basic("share", &password).len(), 4094);
    let input = |password| NewShare {
        name: "fixture".into(),
        mapping_id: "docs".into(),
        relative: "".into(),
        expires_at: None,
        password: Some(password),
    };
    let binding = TargetBinding {
        mapping_id: "docs".into(),
        root_path: dir.path().to_string_lossy().into(),
        relative: "".into(),
        kind: TargetKind::Directory,
    };
    let share = access
        .create(input(password.clone()), binding.clone(), 1)
        .await
        .unwrap();
    assert!(authorize(
        &access,
        AuthScope::Share(share.token.clone()),
        Some(&basic("share", &password)),
        peer(),
        2
    )
    .await
    .is_ok());
    let snapshot = access.snapshot();
    let bytes = std::fs::read(dir.path().join("access.json")).unwrap();
    for bad in [
        password.clone() + "x",
        "valid\npassword".into(),
        "valid\u{007f}password".into(),
    ] {
        assert!(access
            .create(input(bad.clone()), binding.clone(), 2)
            .await
            .is_err());
        assert!(access
            .update(
                &share.id,
                UpdateShare {
                    name: "new".into(),
                    expires_at: None,
                    password_change: PasswordChange::Set(bad)
                },
                2
            )
            .await
            .is_err());
        assert_eq!(access.snapshot(), snapshot);
        assert_eq!(
            std::fs::read(dir.path().join("access.json")).unwrap(),
            bytes
        );
    }
    let changed = "b".repeat(3060);
    access
        .update(
            &share.id,
            UpdateShare {
                name: "new".into(),
                expires_at: None,
                password_change: PasswordChange::Set(changed.clone()),
            },
            2,
        )
        .await
        .unwrap();
    let reloaded = AccessStore::load(dir.path().join("access.json")).unwrap();
    assert!(authorize(
        &reloaded,
        AuthScope::Share(share.token),
        Some(&basic("share", &changed)),
        peer(),
        3
    )
    .await
    .is_ok());
}

#[tokio::test]
async fn legacy_hash_load_cannot_claim_plaintext_is_wire_compatible() {
    use argon2::{password_hash::SaltString, Argon2, PasswordHasher};
    let (dir, access) = fixture().await;
    let path = dir.path().join("access.json");
    let mut stored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let bad = "valid\npassword";
    stored["admin"]["passwordHash"] = Argon2::default()
        .hash_password(bad.as_bytes(), &SaltString::generate(&mut rand_core::OsRng))
        .unwrap()
        .to_string()
        .into();
    std::fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let loaded = AccessStore::load(path.clone()).unwrap();
    assert!(loaded.snapshot().admin.is_some());
    assert!(matches!(
        authorize(
            &loaded,
            AuthScope::Admin,
            Some(&basic("admin", bad)),
            peer(),
            1
        )
        .await,
        Err(AuthFailure::Unauthorized)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    // Reset remains the recovery operation; loading never silently rewrites old hashes.
    loaded
        .set_admin("admin".into(), "valid-password".into())
        .await
        .unwrap();
    assert!(authorize(
        &loaded,
        AuthScope::Admin,
        Some(&basic("admin", "valid-password")),
        peer(),
        2
    )
    .await
    .is_ok());
    drop(access);
}

fn basic(user: &str, pass: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{pass}")))
}
fn peer() -> IpAddr {
    "127.0.0.1".parse().unwrap()
}
pub(crate) async fn trusted_fixture() -> Arc<AccessStore> {
    static STORE: tokio::sync::OnceCell<(tempfile::TempDir, Arc<AccessStore>)> =
        tokio::sync::OnceCell::const_new();
    STORE
        .get_or_init(|| async {
            let dir = tempfile::tempdir().unwrap();
            let access = AccessStore::load(dir.path().join("access.json")).unwrap();
            access
                .set_admin("admin".into(), "password123".into())
                .await
                .unwrap();
            (dir, access)
        })
        .await
        .1
        .clone()
}
pub(crate) fn fixture_header() -> String {
    basic("admin", "password123")
}
async fn fixture() -> (tempfile::TempDir, Arc<AccessStore>) {
    let dir = tempfile::tempdir().unwrap();
    let access = AccessStore::load(dir.path().join("access.json")).unwrap();
    access
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    (dir, access)
}

#[tokio::test]
async fn unconfigured_or_corrupt_access_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("access.json");
    let access = AccessStore::load(path.clone()).unwrap();
    assert!(matches!(
        authorize(&access, AuthScope::Admin, None, peer(), 0).await,
        Err(AuthFailure::Unconfigured)
    ));
    std::fs::write(&path, "broken").unwrap();
    assert!(AccessStore::load(path.clone()).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "broken");
    // An unconfigured store is allowed to serve the probe but never content.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router(crate::config::Config::default(), "probe".into(), access)
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .into_future(),
    );
    let client = reqwest::Client::new();
    for path in ["/", "/my_mac", "/my_mac/", "/docs/a.md?download=1"] {
        let r = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(r.status(), 503);
        assert_eq!(
            r.text().await.unwrap(),
            "尚未配置访问认证，请在随享桌面端设置管理员用户名和密码"
        );
    }
    assert_eq!(
        client
            .get(format!("{base}/_health"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "probe"
    );
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn strict_basic_and_immediate_bounded_backoff() {
    let (_dir, access) = fixture().await;
    for (i, value) in [
        "Bearer x".into(),
        "Basic !!!".into(),
        basic("admin", "bad"),
        "x".repeat(4097),
    ]
    .iter()
    .enumerate()
    {
        let ip = format!("127.0.0.{}", i + 1).parse().unwrap();
        assert!(matches!(
            authorize(&access, AuthScope::Admin, Some(value), ip, 10).await,
            Err(AuthFailure::Unauthorized)
        ));
        assert!(matches!(
            authorize(
                &access,
                AuthScope::Admin,
                Some(&basic("admin", "password123")),
                ip,
                10
            )
            .await,
            Err(AuthFailure::Throttled(1))
        ));
    }
    assert!(authorize(
        &access,
        AuthScope::Admin,
        Some(&basic("admin", "password123")),
        peer(),
        11
    )
    .await
    .is_ok());
    // Missing credentials are challenges, not failed password attempts.
    for _ in 0..20 {
        assert!(matches!(
            authorize(&access, AuthScope::Admin, None, peer(), 12).await,
            Err(AuthFailure::Unauthorized)
        ));
    }
}

#[tokio::test]
async fn authorization_revision_is_rechecked() {
    let (_dir, access) = fixture().await;
    let grant = authorize(
        &access,
        AuthScope::Admin,
        Some(&basic("admin", "password123")),
        peer(),
        0,
    )
    .await
    .unwrap();
    access
        .set_admin("admin".into(), "new-password".into())
        .await
        .unwrap();
    assert!(!grant.is_current(&access, 0));
}

#[tokio::test]
async fn revision_change_during_hash_rejects() {
    let (_dir, access) = fixture().await;
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let entered = std::sync::Mutex::new(Some(entered_tx));
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = std::sync::Mutex::new(release_rx);
    *access.auth.hook.lock().unwrap() = Some(Arc::new(move || {
        entered.lock().unwrap().take().unwrap().send(()).unwrap();
        release.lock().unwrap().recv().unwrap();
    }));
    let a = access.clone();
    let pending = tokio::spawn(async move {
        authorize(
            &a,
            AuthScope::Admin,
            Some(&basic("admin", "password123")),
            peer(),
            1,
        )
        .await
    });
    entered_rx.await.unwrap();
    access
        .set_admin("admin".into(), "new-password".into())
        .await
        .unwrap();
    release_tx.send(()).unwrap();
    assert!(matches!(
        pending.await.unwrap(),
        Err(AuthFailure::Unauthorized)
    ));
}

#[tokio::test]
async fn auth_load_is_bounded_and_cancellation_keeps_worker_permit() {
    let (_dir, access) = fixture().await;
    let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = std::sync::Mutex::new(release_rx);
    *access.auth.hook.lock().unwrap() = Some(Arc::new(move || {
        entered_tx.send(()).unwrap();
        release.lock().unwrap().recv().unwrap();
    }));
    let mut tasks = Vec::new();
    for i in 1..=2 {
        let a = access.clone();
        tasks.push(tokio::spawn(async move {
            authorize(
                &a,
                AuthScope::Admin,
                Some(&basic("admin", "wrong")),
                format!("127.0.0.{i}").parse().unwrap(),
                20,
            )
            .await
        }));
    }
    entered_rx.recv().await.unwrap();
    entered_rx.recv().await.unwrap();
    assert_eq!(WORKERS.available_permits(), 0);
    tasks[0].abort();
    assert!(matches!(
        authorize(
            &access,
            AuthScope::Admin,
            Some(&basic("admin", "password123")),
            peer(),
            20
        )
        .await,
        Err(AuthFailure::Busy)
    ));
    assert_eq!(WORKERS.available_permits(), 0);
    release_tx.send(()).unwrap();
    release_tx.send(()).unwrap();
    tasks.pop().unwrap().await.unwrap().err().unwrap();
    // Observable worker completion, not a fixed sleep.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while WORKERS.available_permits() != 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        authorize(
            &access,
            AuthScope::Admin,
            Some(&basic("admin", "password123")),
            peer(),
            20
        )
        .await,
        Err(AuthFailure::Throttled(1))
    ));
}

#[tokio::test]
async fn share_scope_is_separate_and_live_without_installing_share_routes() {
    use crate::access::{NewShare, PasswordChange, TargetBinding, TargetKind, UpdateShare};
    let (dir, access) = fixture().await;
    let share = access
        .create(
            NewShare {
                name: "fixture".into(),
                mapping_id: "docs".into(),
                relative: "".into(),
                expires_at: Some(100),
                password: Some("share-pass".into()),
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: dir.path().to_string_lossy().into(),
                relative: "".into(),
                kind: TargetKind::Directory,
            },
            1,
        )
        .await
        .unwrap();
    let scope = AuthScope::Share(share.token.clone());
    assert!(matches!(
        authorize(
            &access,
            scope.clone(),
            Some(&basic("admin", "password123")),
            peer(),
            2
        )
        .await,
        Err(AuthFailure::Unauthorized)
    ));
    let grant = authorize(
        &access,
        scope.clone(),
        Some(&basic("share", "share-pass")),
        peer(),
        3,
    )
    .await
    .unwrap();
    assert!(grant.is_current(&access, 99));
    assert!(!grant.is_current(&access, 100));
    access
        .update(
            &share.id,
            UpdateShare {
                name: "new".into(),
                expires_at: Some(90),
                password_change: PasswordChange::Set("new-share-pass".into()),
            },
            3,
        )
        .await
        .unwrap();
    assert!(!grant.is_current(&access, 3));
    let next = authorize(
        &access,
        scope.clone(),
        Some(&basic("share", "new-share-pass")),
        peer(),
        4,
    )
    .await
    .unwrap();
    access.revoke(&share.id).await.unwrap();
    assert!(!next.is_current(&access, 4));
    assert!(matches!(
        authorize(&access, scope, None, peer(), 4).await,
        Err(AuthFailure::NotFound)
    ));
}

#[tokio::test]
async fn admin_required_for_all_aliases_and_resources() {
    use crate::config::{Config, Mapping};
    let (dir, access) = fixture().await;
    std::fs::write(dir.path().join("a.md"), "# hello").unwrap();
    std::fs::write(dir.path().join("a.png"), "image").unwrap();
    let mut tiff = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 2)
        .write_to(&mut tiff, image::ImageFormat::Tiff)
        .unwrap();
    std::fs::write(dir.path().join("a.tiff"), tiff.into_inner()).unwrap();
    let mut c = Config::default();
    c.mappings.push(Mapping {
        id: "docs".into(),
        route: "docs".into(),
        name: "private marker".into(),
        local_path: dir.path().to_string_lossy().into(),
        enabled: true,
        allow_lan: false,
        username: "old-user".into(),
        password_hash: "invalid-legacy-hash".into(),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router(c, "instance".into(), access.clone())
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .into_future(),
    );
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    for prefix in ["", "/my_mac"] {
        for path in [
            "/",
            "/docs",
            "/docs/",
            "/docs/a.md",
            "/docs/a.md?raw=1",
            "/docs/a.md?download=1",
            "/docs/a.png",
            "/docs/a.tiff",
            "/docs/a.tiff?raw=1",
            "/docs/a.tiff?download=1",
            "/unknown",
        ] {
            for method in [reqwest::Method::GET, reqwest::Method::HEAD] {
                let url = format!("{base}{prefix}{path}");
                let response = client
                    .request(method.clone(), &url)
                    .header("Range", "bytes=0-1")
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 401, "{url}");
                assert_eq!(response.headers().get("www-authenticate"), None);
                assert_eq!(response.headers()["cache-control"], "no-store");
                assert_eq!(response.headers()["referrer-policy"], "no-referrer");
                let body = response.text().await.unwrap();
                assert!(!body.contains("private marker"));
                if method == reqwest::Method::HEAD {
                    assert!(body.is_empty());
                }
                let response = client
                    .request(method.clone(), &url)
                    .basic_auth("admin", Some("password123"))
                    .send()
                    .await
                    .unwrap();
                let expected = if path == "/unknown" {
                    404
                } else if path == "/docs" {
                    307
                } else {
                    200
                };
                assert_eq!(response.status(), expected, "{url}");
                if method == reqwest::Method::HEAD {
                    assert!(response.bytes().await.unwrap().is_empty());
                }
            }
        }
        let response = client
            .get(format!("{base}{prefix}/_health"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(!response.headers().contains_key("www-authenticate"));
        assert_eq!(response.text().await.unwrap(), "instance");
    }
    for path in ["/my_mac", "/my_mac/"] {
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
        .get(format!("{base}/docs/a.png"))
        .basic_auth("old-user", Some("password123"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    // Advance only the failed peer's limiter clock by using the direct authorization API.
    assert!(authorize(
        &access,
        AuthScope::Admin,
        Some(&basic("admin", "password123")),
        peer(),
        now() + 2
    )
    .await
    .is_ok());
    let response = client
        .get(format!("{base}/docs/a.md?raw=1"))
        .basic_auth("admin", Some("password123"))
        .header("Range", "bytes=0-1")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 206);
    assert_eq!(response.text().await.unwrap(), "# ");
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn runtime_stop_cancels_inflight_auth_without_releasing_worker_early() {
    let (_dir, access) = fixture().await;
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let entered = std::sync::Mutex::new(Some(entered_tx));
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = std::sync::Mutex::new(release_rx);
    *access.auth.hook.lock().unwrap() = Some(Arc::new(move || {
        entered.lock().unwrap().take().unwrap().send(()).unwrap();
        release.lock().unwrap().recv().unwrap();
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut runtime = crate::runtime::Runtime::default();
    let config = crate::config::Config {
        local_port: port,
        ..Default::default()
    };
    runtime.start_with_access(config, access).await.unwrap();
    let request = tokio::spawn(async move {
        reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/"))
            .basic_auth("admin", Some("password123"))
            .send()
            .await
    });
    entered_rx.await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(2), runtime.stop())
        .await
        .unwrap()
        .unwrap();
    assert!(!runtime.status.lock().unwrap().local);
    assert_eq!(WORKERS.available_permits(), 1);
    let result = tokio::time::timeout(std::time::Duration::from_secs(2), request)
        .await
        .unwrap()
        .unwrap();
    // Cancellation can close the connection or return 503, but never return content.
    if let Ok(response) = result {
        assert_eq!(response.status(), 503);
    }
    release_tx.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while WORKERS.available_permits() != 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
