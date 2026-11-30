use crate::{access::*, access_commands::*, config::Mapping, *};

fn state(dir: &std::path::Path) -> AppState {
    let mapping = Mapping {
        id: "docs".into(),
        name: "Docs".into(),
        local_path: dir.to_str().unwrap().into(),
        route: "docs".into(),
        enabled: true,
        allow_lan: false,
        username: String::new(),
        password_hash: String::new(),
    };
    AppState {
        access: AccessStore::load(dir.join("access.json")),
        data: dir.to_owned(),
        config: Mutex::new(Config {
            mappings: vec![mapping],
            ..Config::default()
        }),
        runtime: tokio::sync::Mutex::new(runtime::Runtime::default()),
        pending_host: Mutex::new(None),
        exiting: AtomicBool::new(false),
        exit_ready: AtomicBool::new(false),
    }
}
fn input(relative: &str) -> NewShare {
    NewShare {
        name: "Test".into(),
        mapping_id: "docs".into(),
        relative: relative.into(),
        expires_at: None,
        password: None,
    }
}

#[tokio::test]
async fn status_missing_corrupt_and_redacted_views() {
    let d = tempfile::tempdir().unwrap();
    let mut s = state(d.path());
    assert!(!status_core(&s).configured);
    assert!(status_core(&s).error.is_none());
    assert!(list_core(&s).unwrap().is_empty());
    let status = set_admin_core(&s, "admin".into(), "password123".into())
        .await
        .unwrap();
    assert!(status.configured);
    assert_eq!(status.username.as_deref(), Some("admin"));
    std::fs::write(d.path().join("access.json"), "bad").unwrap();
    s.access = AccessStore::load(d.path().join("access.json"));
    assert!(status_core(&s).error.is_some());
    assert!(list_core(&s).is_err());
    let error = set_admin_core(&s, "a".into(), "password123".into())
        .await
        .unwrap_err();
    assert!(!error.contains(d.path().to_str().unwrap()));
    assert_eq!(std::fs::read(d.path().join("access.json")).unwrap(), b"bad");
}

#[tokio::test]
async fn binds_saved_enabled_targets_and_treats_percent_as_literal() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("中文 # %20.txt"), "ok").unwrap();
    std::fs::create_dir(d.path().join("folder")).unwrap();
    std::os::unix::fs::symlink("/etc", d.path().join("escape")).unwrap();
    let s = state(d.path());
    let file = create_core(&s, input("中文 # %20.txt")).await.unwrap();
    assert_eq!(file.binding.kind, TargetKind::File);
    assert_eq!(file.binding.root_path, d.path().to_str().unwrap());
    assert_eq!(file.binding.relative, "中文 # %20.txt");
    assert_eq!(
        create_core(&s, input("folder")).await.unwrap().binding.kind,
        TargetKind::Directory
    );
    assert_eq!(
        create_core(&s, input("")).await.unwrap().binding.kind,
        TargetKind::Directory
    );
    let json = serde_json::to_string(&list_core(&s).unwrap()).unwrap();
    assert!(!json.contains("passwordHash"));
    assert!(!json.contains("argon2"));
    for path in [
        "/etc/passwd",
        "../outside",
        "folder/../folder",
        "C:\\secret",
        "folder//x",
        "folder/",
        "%2e%2e/outside",
        "escape/passwd",
    ] {
        assert!(create_core(&s, input(path)).await.is_err(), "{path}");
    }
    let mut unsaved = input("");
    unsaved.mapping_id = "draft".into();
    assert!(create_core(&s, unsaved).await.is_err());
    s.config.lock().unwrap().mappings[0].enabled = false;
    assert!(create_core(&s, input("")).await.is_err());
}

#[tokio::test]
async fn mutations_are_live_independent_and_persistence_failure_preserves_list() {
    let d = tempfile::tempdir().unwrap();
    let s = state(d.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    s.config.lock().unwrap().local_port = listener.local_addr().unwrap().port();
    drop(listener);
    let old = s.config.lock().unwrap().clone();
    let access = s.access.as_ref().unwrap().clone();
    s.runtime
        .lock()
        .await
        .start_with_access(old.clone(), access)
        .await
        .unwrap();
    // No SSH subprocess is started; the live local listener must survive every mutation.
    set_admin_core(&s, "admin".into(), "password123".into())
        .await
        .unwrap();
    let share = create_core(&s, input("")).await.unwrap();
    let now = crate::access_auth::now();
    let updated = update_core(
        &s,
        &share.id,
        UpdateShare {
            name: "Edited".into(),
            expires_at: Some(now + 3600),
            password_change: PasswordChange::Set("newpass123".into()),
        },
    )
    .await
    .unwrap();
    assert!(updated.password_protected);
    assert_eq!(updated.token, share.token);
    let updated = update_core(
        &s,
        &share.id,
        UpdateShare {
            name: "Edited".into(),
            expires_at: None,
            password_change: PasswordChange::Clear,
        },
    )
    .await
    .unwrap();
    assert!(!updated.password_protected);
    let before = list_core(&s).unwrap();
    std::fs::remove_file(d.path().join("access.json")).unwrap();
    std::fs::create_dir(d.path().join("access.json")).unwrap();
    assert!(revoke_core(&s, &share.id).await.is_err());
    assert_eq!(list_core(&s).unwrap(), before);
    assert!(delete_core(&s, &share.id).await.is_err());
    assert!(create_core(&s, input("")).await.is_err());
    assert!(update_core(
        &s,
        &share.id,
        UpdateShare {
            name: "not saved".into(),
            expires_at: None,
            password_change: PasswordChange::Keep
        }
    )
    .await
    .is_err());
    assert!(
        set_admin_core(&s, "newadmin".into(), "newpassword123".into())
            .await
            .is_err()
    );
    assert_eq!(status_core(&s).username.as_deref(), Some("admin"));
    assert_eq!(list_core(&s).unwrap(), before);
    std::fs::remove_dir(d.path().join("access.json")).unwrap();
    revoke_core(&s, &share.id).await.unwrap();
    assert!(list_core(&s).unwrap()[0].revoked);
    assert!(update_core(
        &s,
        &share.id,
        UpdateShare {
            name: "Revive".into(),
            expires_at: None,
            password_change: PasswordChange::Keep
        }
    )
    .await
    .is_err());
    delete_core(&s, &share.id).await.unwrap();
    assert!(list_core(&s).unwrap().is_empty());
    assert_eq!(*s.config.lock().unwrap(), old);
    assert!(!d.path().join("config.json").exists());
    assert!(s.runtime.lock().await.status.lock().unwrap().local);
    s.runtime.lock().await.stop().await.unwrap();
}

#[tokio::test]
async fn exit_and_reserved_route_reject_mutations() {
    let d = tempfile::tempdir().unwrap();
    let s = state(d.path());
    let share = create_core(&s, input("")).await.unwrap();
    s.config.lock().unwrap().mappings[0].route = "_share".into();
    assert!(create_core(&s, input("")).await.is_err());
    s.exiting.store(true, Ordering::SeqCst);
    assert!(set_admin_core(&s, "admin".into(), "password123".into())
        .await
        .is_err());
    assert!(create_core(&s, input("")).await.is_err());
    assert!(update_core(
        &s,
        &share.id,
        UpdateShare {
            name: "x".into(),
            expires_at: None,
            password_change: PasswordChange::Keep
        }
    )
    .await
    .is_err());
    assert!(revoke_core(&s, &share.id).await.is_err());
    assert!(delete_core(&s, &share.id).await.is_err());
    assert_eq!(list_core(&s).unwrap(), vec![share]);
}

#[tokio::test]
async fn mapping_change_race_never_rebinds_share() {
    let d = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let s = state(d.path());
    let mut changed = s.config.lock().unwrap().clone();
    changed.mappings[0].local_path = other.path().to_str().unwrap().into();
    let (created, saved) =
        tokio::join!(create_core(&s, input("")), persist_config(&s, &mut changed));
    saved.unwrap();
    let created = created.unwrap();
    // join polls create first; it holds coordination while spawn_blocking yields,
    // so save is forced to wait. The new root must never leak into this binding.
    assert_eq!(created.binding.root_path, d.path().to_str().unwrap());
    // Binding is immutable across later saves; no silent retargeting on list refresh.
    let listed = list_core(&s).unwrap();
    assert_eq!(listed[0], created);
    assert_eq!(
        s.config.lock().unwrap().mappings[0].local_path,
        other.path().to_str().unwrap()
    );
    // Opposite ordering: save wins the coordinator and creation sees only new root.
    let mut changed_again = changed.clone();
    changed_again.mappings[0].local_path = d.path().to_str().unwrap().into();
    let (saved, created) = tokio::join!(
        persist_config(&s, &mut changed_again),
        create_core(&s, input(""))
    );
    saved.unwrap();
    assert_eq!(
        created.unwrap().binding.root_path,
        d.path().to_str().unwrap()
    );
}

#[tokio::test]
async fn errors_do_not_echo_untrusted_identifiers_credentials_or_paths() {
    let d = tempfile::tempdir().unwrap();
    let s = state(d.path());
    let marker = "/private/sensitive-token-$argon2id$hash";
    let error = delete_core(&s, marker).await.unwrap_err();
    assert!(!error.contains(marker));
    let error = create_core(&s, input(marker)).await.unwrap_err();
    assert!(!error.contains(marker));
    let error = set_admin_core(&s, marker.into(), "short".into())
        .await
        .unwrap_err();
    assert!(!error.contains(marker));
    assert!(!error.contains("short"));
    let wire = serde_json::json!({"name":"x","mappingId":"docs","relative":"","expiresAt":null,"password":null,"kind":"directory","rootPath":marker});
    assert!(serde_json::from_value::<NewShare>(wire).is_err());
}

#[tokio::test]
async fn literal_percent2e_browser_create_reload_and_http_once_encoded() {
    use axum::http::StatusCode;
    let d = tempfile::tempdir().unwrap();
    let s = state(d.path());
    for name in ["report%2e.txt", "%2e%2e", "ordinary%20.txt"] {
        std::fs::write(d.path().join(name), format!("literal {name}")).unwrap();
    }
    std::fs::create_dir(d.path().join("folder%2e%2e")).unwrap();
    std::fs::write(d.path().join("folder%2e%2e/inside.txt"), "inside").unwrap();
    std::fs::write(d.path().join("outside.txt"), "OUTSIDE_MARKER").unwrap();
    let config = s.config.lock().unwrap().clone();
    let browser =
        serde_json::to_value(crate::browser::entries(&config, "docs", "").unwrap()).unwrap();
    let mut shares = Vec::new();
    for name in ["report%2e.txt", "%2e%2e", "ordinary%20.txt", "folder%2e%2e"] {
        let entry = browser
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == name)
            .unwrap();
        let relative = entry["path"].as_str().unwrap();
        assert_eq!(relative, name);
        shares.push(create_core(&s, input(relative)).await.unwrap());
    }
    let reloaded = AccessStore::load(d.path().join("access.json")).unwrap();
    assert_eq!(reloaded.snapshot(), s.access.as_ref().unwrap().snapshot());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let router = crate::files::router(config.clone(), "percent-fixture".into(), reloaded.clone());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .await
        .unwrap();
    });
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    for share in &shares[..3] {
        let root = format!("{origin}/_share/{}/", share.token);
        let response = client.get(&root).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        let location = response.headers()["location"].to_str().unwrap();
        assert!(location.ends_with(&crate::listing::encoded(&share.binding.relative)));
        let response = client
            .get(format!("{origin}{location}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.text().await.unwrap(),
            format!("literal {}", share.binding.relative)
        );
    }
    let folder = &shares[3];
    let root = format!("{origin}/_share/{}/", folder.token);
    let response = client.get(&root).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert!(body.contains("inside.txt"));
    assert!(!body.contains("outside.txt"));
    let response = client
        .get(format!("{root}inside.txt"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "inside");
    // One URL decode yields actual traversal and is rejected. Two would escape;
    // it must instead remain a literal, nonexistent name under the virtual root.
    for tail in [
        "%2e%2e%2foutside.txt",
        "%252e%252e%252foutside.txt",
        "%2foutside.txt",
        "%5c..%5coutside.txt",
    ] {
        let response = client.get(format!("{root}{tail}")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(!response.text().await.unwrap().contains("OUTSIDE_MARKER"));
    }
    let mut changed = config;
    changed.mappings[0].local_path.push_str("/folder%2e%2e");
    let request = axum::extract::Request::builder()
        .uri(format!("/_share/{}/inside.txt", folder.token))
        .body(axum::body::Body::empty())
        .unwrap();
    let response = crate::files::deliver(
        axum::extract::State(Arc::new((changed, "fixture".into(), reloaded))),
        request,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    stop.send(()).unwrap();
    server.await.unwrap();
}
