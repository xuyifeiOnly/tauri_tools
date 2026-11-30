use crate::{
    access::*,
    config::{Config, Mapping},
    share_management::ShareManagement,
};

use crate::management_test_hooks::{BlockingPause, Pause};

fn fixture() -> (tempfile::TempDir, Config, std::sync::Arc<AccessStore>) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("literal%2e#?.txt"), "hello").unwrap();
    let mut c = Config::default();
    c.mappings.push(Mapping {
        id: "docs".into(),
        name: "Documents".into(),
        local_path: d.path().to_string_lossy().into(),
        route: "docs".into(),
        enabled: true,
        allow_lan: false,
        username: String::new(),
        password_hash: String::new(),
    });
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    (d, c, store)
}
fn input(relative: &str) -> NewShare {
    NewShare {
        name: "test".into(),
        mapping_id: "docs".into(),
        relative: relative.into(),
        expires_at: None,
        password: None,
    }
}

#[tokio::test]
async fn literal_target_web_dto_crud_and_old_tokens() {
    let (d, c, store) = fixture();
    let service = ShareManagement::new(c, store.clone());
    let view = service.create(input("literal%2e#?.txt")).await.unwrap();
    let original = store.snapshot().shares[0].view.clone();
    assert_eq!(view.relative, "literal%2e#?.txt");
    assert_eq!(view.mapping_name, "Documents");
    let json = serde_json::to_string(&view).unwrap();
    for secret in [
        d.path().to_str().unwrap(),
        "rootPath",
        "passwordHash",
        "session",
    ] {
        assert!(!json.contains(secret));
    }
    assert!(view
        .share_url
        .ends_with(&format!("/_share/{}/", original.token)));
    for change in [
        PasswordChange::Set("password123".into()),
        PasswordChange::Keep,
        PasswordChange::Clear,
    ] {
        let updated = service
            .update(
                &view.id,
                UpdateShare {
                    name: "edited".into(),
                    expires_at: Some(crate::access_auth::now() + 100),
                    password_change: change,
                },
            )
            .await
            .unwrap();
        assert_eq!(updated.share_url, view.share_url);
        assert_eq!(store.snapshot().shares[0].view.token, original.token);
    }
    service.revoke(&view.id).await.unwrap();
    assert!(service.list().unwrap()[0].revoked);
    service.delete(&view.id).await.unwrap();
    assert!(service.list().unwrap().is_empty());
    assert!(d.path().join("literal%2e#?.txt").exists());
}

#[tokio::test]
async fn stopped_service_rejects_all_new_work() {
    let (_d, c, store) = fixture();
    let service = ShareManagement::new(c, store.clone());
    service.shutdown().await;
    service.shutdown().await;
    assert!(service.create(input("")).await.is_err());
    assert!(service.list().is_err());
    assert!(store.snapshot().shares.is_empty());
}

#[tokio::test]
async fn validation_shutdown_cancellation_and_repeat_stop_drain_without_runtime_lock() {
    let (_d, c, store) = fixture();
    let service = ShareManagement::new(c, store.clone());
    let pause = std::sync::Arc::new(Pause::default());
    service.pause_after_validation(pause.clone());
    let worker = tokio::spawn({
        let s = service.clone();
        async move { s.create(input("")).await }
    });
    pause.entered.notified().await;
    worker.abort(); // supervisor must retain its lease after request cancellation
    let stopping = tokio::spawn({
        let s = service.clone();
        async move { s.shutdown().await }
    });
    tokio::task::yield_now().await;
    assert!(!stopping.is_finished());
    assert!(service.create(input("")).await.is_err());
    stopping.abort(); // shutdown cancellation cannot reopen or lose drain state
    let stopping = tokio::spawn({
        let s = service.clone();
        async move { s.shutdown().await }
    });
    pause.release.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(2), stopping)
        .await
        .unwrap()
        .unwrap();
    service.shutdown().await;
    assert!(store.snapshot().shares.is_empty());
}

#[tokio::test]
async fn runtime_stop_waits_for_cancelled_hash_transaction_before_config_generation_changes() {
    let (_d, mut c, store) = fixture();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    c.local_port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut runtime = crate::runtime::Runtime::default();
    runtime
        .start_with_access(c.clone(), store.clone())
        .await
        .unwrap();
    let old = runtime.management.as_ref().unwrap().clone();
    let pause = std::sync::Arc::new(BlockingPause::default());
    *store.transaction_pause.lock().unwrap() = Some(pause.clone());
    let create = tokio::spawn({
        let s = old.clone();
        async move {
            let mut value = input("");
            value.password = Some("password123".into());
            s.create(value).await
        }
    });
    pause.entered.notified().await;
    create.abort();
    let stopping = tokio::spawn(async move {
        runtime.stop().await.unwrap();
        runtime
    });
    tokio::task::yield_now().await;
    assert!(!stopping.is_finished());
    pause.resume();
    let mut runtime = tokio::time::timeout(std::time::Duration::from_secs(3), stopping)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(store.snapshot().shares.len(), 1);
    *store.transaction_pause.lock().unwrap() = None;
    let new_root = tempfile::tempdir().unwrap();
    c.mappings[0].local_path = new_root.path().to_string_lossy().into();
    runtime.start_with_access(c, store.clone()).await.unwrap();
    assert_eq!(
        runtime.management.as_ref().unwrap().list().unwrap()[0].status,
        "unavailable"
    );
    assert!(old.create(input("")).await.is_err());
    runtime.stop().await.unwrap();
    runtime.stop().await.unwrap();
    assert_eq!(store.snapshot().shares.len(), 1);
}

#[tokio::test]
async fn targets_mapping_conflicts_and_failed_persistence_remain_closed() {
    let (d, c, store) = fixture();
    let service = ShareManagement::new(c.clone(), store.clone());
    for relative in [
        "../escape",
        "/absolute",
        "a/../literal%2e#?.txt",
        ".",
        "a\\b",
    ] {
        assert!(service.create(input(relative)).await.is_err(), "{relative}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.path().join("literal%2e#?.txt"), d.path().join("link"))
            .unwrap();
        assert!(service.create(input("link")).await.is_err());
    }
    for mode in 0..3 {
        let mut changed = c.clone();
        match mode {
            0 => changed.mappings[0].enabled = false,
            1 => changed.mappings.clear(),
            _ => changed.mappings[0].route = "_share".into(),
        }
        assert!(ShareManagement::new(changed, store.clone())
            .create(input(""))
            .await
            .is_err());
    }
    let created = service.create(input("")).await.unwrap();
    let before = store.snapshot();
    std::fs::remove_file(d.path().join("access.json")).unwrap();
    std::fs::create_dir(d.path().join("access.json")).unwrap();
    assert!(service.create(input("")).await.is_err());
    assert!(service
        .update(
            &created.id,
            UpdateShare {
                name: "bad".into(),
                expires_at: None,
                password_change: PasswordChange::Set("password456".into())
            }
        )
        .await
        .is_err());
    assert!(service.revoke(&created.id).await.is_err());
    assert!(service.delete(&created.id).await.is_err());
    assert_eq!(store.snapshot(), before);
}

#[tokio::test]
async fn config_save_and_exit_drain_old_management_before_return() {
    for exiting in [false, true] {
        let (d, c, store) = fixture();
        let mut runtime = crate::runtime::Runtime::default();
        let service = ShareManagement::new(c.clone(), store.clone());
        runtime.management = Some(service.clone());
        let state = std::sync::Arc::new(crate::AppState {
            access: Ok(store.clone()),
            data: d.path().to_owned(),
            config: std::sync::Mutex::new(c.clone()),
            runtime: tokio::sync::Mutex::new(runtime),
            pending_host: Default::default(),
            exiting: false.into(),
            exit_ready: false.into(),
        });
        let pause = std::sync::Arc::new(BlockingPause::default());
        *store.transaction_pause.lock().unwrap() = Some(pause.clone());
        let create = tokio::spawn({
            let service = service.clone();
            async move { service.create(input("")).await }
        });
        pause.entered.notified().await;
        let stop = tokio::spawn({
            let state = state.clone();
            async move {
                if exiting {
                    state
                        .exiting
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    state.runtime.lock().await.stop().await.unwrap();
                } else {
                    let mut changed = c;
                    changed.base_path = "/new-prefix".into();
                    crate::persist_config(&state, &mut changed).await.unwrap();
                }
            }
        });
        tokio::task::yield_now().await;
        assert!(!stop.is_finished());
        assert!(!d.path().join("config.json").exists());
        pause.resume();
        create.await.unwrap().unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), stop)
            .await
            .unwrap()
            .unwrap();
        assert!(service.create(input("")).await.is_err());
        assert_eq!(store.snapshot().shares.len(), 1);
        assert_eq!(d.path().join("config.json").exists(), !exiting);
        if exiting {
            assert!(crate::access_commands::create_core(&state, input(""))
                .await
                .is_err());
        }
    }
}
