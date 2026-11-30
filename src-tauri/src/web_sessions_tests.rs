use crate::{access::*, access_auth::AuthScope, web_sessions::*};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::sync::Arc;

async fn fixture() -> (tempfile::TempDir, Arc<AccessStore>, ShareView) {
    let dir = tempfile::tempdir().unwrap();
    let access = AccessStore::load(dir.path().join("access.json")).unwrap();
    access
        .set_admin("admin".into(), "password".into())
        .await
        .unwrap();
    let share = access
        .create(
            NewShare {
                name: "test".into(),
                mapping_id: "docs".into(),
                relative: "".into(),
                expires_at: Some(100_000),
                password: None,
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: dir.path().to_str().unwrap().into(),
                relative: "".into(),
                kind: TargetKind::Directory,
            },
            100,
        )
        .await
        .unwrap();
    (dir, access, share)
}

#[tokio::test]
async fn random_scope_cookie_restart_and_debug() {
    let (_dir, access, share) = fixture().await;
    let store = WebSessions::new();
    let scope = AuthScope::Share(share.token.clone());
    let revision = access.snapshot().shares[0].revision;
    let a = store
        .issue_session(scope.clone(), revision, None, &access, 100)
        .unwrap();
    let b = store
        .issue_session(scope.clone(), revision, None, &access, 100)
        .unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(&a.value).unwrap().len(), 32);
    assert_ne!(a.value, b.value);
    assert!(!a.name.contains(&share.token));
    assert!(a.name.contains(&share.id));
    assert_eq!(a.name, b.name);
    let header = a.header(100);
    assert!(header.contains("Path=/; HttpOnly; SameSite=Strict"));
    assert!(!header.contains("Secure") && !header.contains("Domain"));
    let grant = store
        .validate_session(&a.value, &scope, &access, 100)
        .unwrap();
    assert_eq!(grant.revision, revision);
    assert!(grant.is_current(&access, 100));
    assert!(!grant.is_current(&access, 28_900));
    let admin_rev = access.snapshot().admin.unwrap().revision;
    let admin = store
        .issue_session(AuthScope::Admin, admin_rev, None, &access, 100)
        .unwrap();
    assert_ne!(admin.name, a.name);
    assert!(store
        .validate_session(&admin.value, &scope, &access, 100)
        .is_none());
    for wrong in [AuthScope::Admin, AuthScope::Share("other".into())] {
        assert!(store
            .validate_session(&a.value, &wrong, &access, 100)
            .is_none());
    }
    assert!(store
        .validate_session("attacker-fixed", &scope, &access, 100)
        .is_none());
    assert!(WebSessions::new()
        .validate_session(&a.value, &scope, &access, 100)
        .is_none());
    for debug in [format!("{a:?}"), format!("{grant:?}"), format!("{store:?}")] {
        assert!(!debug.contains(&a.value) && !debug.contains(&share.token));
    }
}

#[tokio::test]
async fn session_boundaries_revision_revocation_and_current_expiry() {
    let (_dir, access, share) = fixture().await;
    let store = WebSessions::new();
    let rev = access.snapshot().admin.unwrap().revision;
    let admin = store
        .issue_session(AuthScope::Admin, rev, None, &access, 100)
        .unwrap();
    assert!(store
        .validate_session(&admin.value, &AuthScope::Admin, &access, 28_899)
        .is_some());
    assert!(store
        .validate_session(&admin.value, &AuthScope::Admin, &access, 28_900)
        .is_none());
    let admin = store
        .issue_session(AuthScope::Admin, rev, None, &access, 100)
        .unwrap();
    access
        .set_admin("admin".into(), "changed-password".into())
        .await
        .unwrap();
    assert!(store
        .validate_session(&admin.value, &AuthScope::Admin, &access, 101)
        .is_none());
    assert_eq!(
        store
            .issue_session(AuthScope::Admin, rev, None, &access, 101)
            .unwrap_err(),
        SessionError::Invalid
    );
    let scope = AuthScope::Share(share.token.clone());
    let rev = access.snapshot().shares[0].revision;
    let cookie = store
        .issue_session(scope.clone(), rev, Some(105), &access, 100)
        .unwrap();
    assert!(store
        .validate_session(&cookie.value, &scope, &access, 104)
        .is_some());
    assert!(store
        .validate_session(&cookie.value, &scope, &access, 105)
        .is_none());
    let cookie = store
        .issue_session(scope.clone(), rev, None, &access, 99_999)
        .unwrap();
    assert_eq!(cookie.expires_at, 100_000);
    assert!(store
        .validate_session(&cookie.value, &scope, &access, 100_000)
        .is_none());
    let cookie = store
        .issue_session(scope.clone(), rev, None, &access, 100)
        .unwrap();
    let grant = store
        .validate_session(&cookie.value, &scope, &access, 100)
        .unwrap();
    access
        .update(
            &share.id,
            UpdateShare {
                name: "test".into(),
                expires_at: Some(102),
                password_change: PasswordChange::Keep,
            },
            101,
        )
        .await
        .unwrap();
    assert!(!grant.is_current(&access, 101));
    assert!(store
        .validate_session(&cookie.value, &scope, &access, 101)
        .is_none());
    let rev = access.snapshot().shares[0].revision;
    let cookie = store
        .issue_session(scope.clone(), rev, None, &access, 101)
        .unwrap();
    access.revoke(&share.id).await.unwrap();
    assert!(store
        .validate_session(&cookie.value, &scope, &access, 101)
        .is_none());
}

#[test]
fn challenge_binding_single_use_and_time_boundary() {
    let store = WebSessions::new();
    let paths = ReturnPaths::new("/my_mac").unwrap();
    let scope = AuthScope::Share("a".repeat(43));
    let path = format!("/my_mac/_share/{}/image.png?download=1", "a".repeat(43));
    let a = store
        .issue_challenge(scope.clone(), &path, &paths, 100)
        .unwrap();
    assert_eq!(a.expires_at, 700);
    assert!(WebSessions::new()
        .consume_challenge(&a.token, &a.cookie, &scope, 101)
        .is_err());
    assert_eq!(URL_SAFE_NO_PAD.decode(&a.token).unwrap().len(), 32);
    assert_eq!(URL_SAFE_NO_PAD.decode(&a.cookie).unwrap().len(), 32);
    assert_ne!(a.token, a.cookie);
    assert!(store
        .consume_challenge(&a.token, &a.cookie, &AuthScope::Admin, 101)
        .is_err());
    assert!(store
        .consume_challenge(&a.token, &a.cookie, &AuthScope::Share("b".repeat(43)), 101)
        .is_err());
    assert!(store
        .consume_challenge(&a.token, "wrong", &scope, 101)
        .is_err());
    assert_eq!(
        store
            .consume_challenge(&a.token, &a.cookie, &scope, 699)
            .unwrap(),
        path
    );
    assert!(store
        .consume_challenge(&a.token, &a.cookie, &scope, 699)
        .is_err());
    let b = store
        .issue_challenge(scope.clone(), &path, &paths, 100)
        .unwrap();
    assert!(store
        .consume_challenge(&b.token, &b.cookie, &scope, 700)
        .is_err());
    let debug = format!("{b:?}");
    assert!(!debug.contains(&b.token) && !debug.contains(&b.cookie) && !debug.contains(&path));
}

#[test]
fn strict_same_scope_return_paths_and_aliases() {
    let token = "a".repeat(43);
    let scope = AuthScope::Share(token.clone());
    for base in ["/my_mac", "/_share", "/中文"] {
        let paths = ReturnPaths::new(base).unwrap();
        let encoded = base;
        for path in [
            format!("/_share/{token}/"),
            format!("{encoded}/_share/{token}/a%20b.png?raw=1"),
        ] {
            assert!(paths.validate(&scope, &path));
            assert!(!paths.validate(&AuthScope::Admin, &path));
        }
        for bad in [
            "//evil.test/".into(),
            "https://evil.test/".into(),
            "/docs/../_share/a".into(),
            format!("/_share/{token}evil/a"),
            format!("/_share/{}/a", "b".repeat(43)),
            format!("/_share/{token}/%2e%2e/x"),
            format!("/_share/{token}/%2f%2fevil"),
            format!("/_share/{token}/%5cx"),
            format!("/_share/{token}/a?x=%0d%0aLocation:evil"),
            format!("/_share/{token}/a#fragment"),
            format!("/_share/{token}/a\n"),
            format!("/_share/{token}/%GG"),
            format!("/_share/{token}/a?x=%GG"),
        ] {
            assert!(!paths.validate(&scope, &bad), "accepted unsafe return path");
        }
        assert!(paths.validate(&AuthScope::Admin, "/docs/index.html?raw=1"));
    }
    for bad in ["//host", "relative", "/../x", "/x\\y", "/x?y"] {
        assert!(ReturnPaths::new(bad).is_err());
    }
}

#[tokio::test]
async fn bounded_concurrent_sessions_and_expired_cleanup() {
    let (_dir, access, _) = fixture().await;
    let rev = access.snapshot().admin.unwrap().revision;
    let store = Arc::new(WebSessions::new());
    let first = store
        .issue_session(AuthScope::Admin, rev, None, &access, 100)
        .unwrap();
    let successes: usize = std::thread::scope(|threads| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let (store, access) = (store.clone(), access.clone());
                threads.spawn(move || {
                    (0..600)
                        .filter(|_| {
                            store
                                .issue_session(AuthScope::Admin, rev, None, &access, 100)
                                .is_ok()
                        })
                        .count()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert_eq!(successes, 4095);
    assert_eq!(
        store
            .issue_session(AuthScope::Admin, rev, None, &access, 100)
            .unwrap_err(),
        SessionError::Full
    );
    assert!(store
        .validate_session(&first.value, &AuthScope::Admin, &access, 101)
        .is_some());
    assert!(store
        .issue_session(AuthScope::Admin, rev, None, &access, 28_900)
        .is_ok());
}

#[test]
fn bounded_concurrent_challenges_and_expired_cleanup() {
    let store = Arc::new(WebSessions::new());
    let paths = ReturnPaths::new("/my_mac").unwrap();
    let first = store
        .issue_challenge(AuthScope::Admin, "/docs/", &paths, 100)
        .unwrap();
    let successes: usize = std::thread::scope(|threads| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let (store, paths) = (store.clone(), &paths);
                threads.spawn(move || {
                    (0..600)
                        .filter(|_| {
                            store
                                .issue_challenge(AuthScope::Admin, "/docs/", paths, 100)
                                .is_ok()
                        })
                        .count()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert_eq!(successes, 4095);
    assert_eq!(
        store
            .issue_challenge(AuthScope::Admin, "/docs/", &paths, 100)
            .unwrap_err(),
        SessionError::Full
    );
    assert_eq!(
        store
            .consume_challenge(&first.token, &first.cookie, &AuthScope::Admin, 101)
            .unwrap(),
        "/docs/"
    );
    assert!(store
        .issue_challenge(AuthScope::Admin, "/docs/", &paths, 101)
        .is_ok());
    assert!(store
        .issue_challenge(AuthScope::Admin, "/docs/", &paths, 700)
        .is_ok());
}

#[test]
fn concurrent_consumption_is_exactly_once_and_bad_paths_allocate_nothing() {
    let store = Arc::new(WebSessions::new());
    let paths = ReturnPaths::new("/my_mac").unwrap();
    for _ in 0..4100 {
        assert_eq!(
            store
                .issue_challenge(AuthScope::Admin, "//evil", &paths, 100)
                .unwrap_err(),
            SessionError::Invalid
        );
    }
    let challenge = store
        .issue_challenge(AuthScope::Admin, "/docs/a?raw=1", &paths, 100)
        .unwrap();
    assert!(store
        .consume_challenge(&challenge.token, &challenge.cookie, &AuthScope::Admin, 99)
        .is_err());
    let successes: usize = std::thread::scope(|threads| {
        let handles: Vec<_> = (0..16)
            .map(|_| {
                let (store, challenge) = (store.clone(), &challenge);
                threads.spawn(move || {
                    usize::from(
                        store
                            .consume_challenge(
                                &challenge.token,
                                &challenge.cookie,
                                &AuthScope::Admin,
                                100,
                            )
                            .is_ok(),
                    )
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert_eq!(successes, 1);
}
