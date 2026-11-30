use crate::access::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

fn new_share() -> NewShare {
    NewShare {
        name: "分享".into(),
        mapping_id: "docs".into(),
        relative: "sub/file.txt".into(),
        expires_at: Some(200),
        password: None,
    }
}
fn binding() -> TargetBinding {
    TargetBinding {
        mapping_id: "docs".into(),
        // Native absolute directory, owned by the repository rather than a dropped TempDir.
        root_path: std::env::current_dir()
            .unwrap()
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
            .into(),
        relative: "sub/file.txt".into(),
        kind: TargetKind::File,
    }
}
fn edit() -> UpdateShare {
    UpdateShare {
        name: "修改".into(),
        expires_at: Some(300),
        password_change: PasswordChange::Keep,
    }
}

#[test]
fn missing_is_unconfigured() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let store = AccessStore::load(p.clone()).unwrap();
    assert!(store.snapshot().admin.is_none());
    assert!(store.snapshot().shares.is_empty());
    assert!(!p.exists());
}

#[test]
fn corrupt_file_is_preserved() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    for bytes in [b"broken".as_slice(), br#"{"schemaVersion":2}"#] {
        std::fs::write(&p, bytes).unwrap();
        assert!(AccessStore::load(p.clone()).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
    }
}

#[tokio::test]
async fn private_atomic_persistence() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    s.set_admin("admin".into(), "password".into())
        .await
        .unwrap();
    let a = s.create(new_share(), binding(), 100).await.unwrap();
    let b = s.create(new_share(), binding(), 100).await.unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(&a.token).unwrap().len(), 32);
    assert_ne!(a.token, b.token);
    assert_eq!(
        AccessStore::load(p.clone())
            .unwrap()
            .snapshot()
            .shares
            .len(),
        2
    );
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[tokio::test]
async fn save_failure_keeps_snapshot() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    let a = s.create(new_share(), binding(), 100).await.unwrap();
    let before = s.snapshot();
    // A directory at the destination reliably rejects rename even when tests run as root.
    std::fs::remove_file(&p).unwrap();
    std::fs::create_dir(&p).unwrap();
    assert!(s.update(&a.id, edit(), 100).await.is_err());
    assert_eq!(s.snapshot(), before);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn roundtrip_never_exposes_hash() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    s.set_admin("admin".into(), "password".into())
        .await
        .unwrap();
    let mut n = new_share();
    n.password = Some("secret123".into());
    let a = s.create(n, binding(), 100).await.unwrap();
    let loaded = AccessStore::load(p.clone()).unwrap();
    assert_eq!(s.snapshot(), loaded.snapshot());
    let snap = loaded.snapshot();
    let admin = snap.admin.as_ref().unwrap();
    assert!(admin.password_hash.starts_with("$argon2id$"));
    assert!(snap.shares[0]
        .password_hash
        .as_ref()
        .unwrap()
        .starts_with("$argon2id$"));
    assert!(s.admin_revision_is_current(admin.revision));
    assert!(s.share_revision_is_current(&a.token, snap.shares[0].revision, 199));
    assert!(!s.share_revision_is_current(&a.token, snap.shares[0].revision, 200));
    let view = serde_json::to_value(&a).unwrap();
    assert_eq!(view["passwordProtected"], true);
    assert!(view.get("password").is_none());
    assert!(view.get("passwordHash").is_none());
    assert!(!view.to_string().contains("secret123"));
    let disk = std::fs::read_to_string(p).unwrap();
    assert!(!disk.contains("secret123"));
    assert!(!disk.contains("\"password\""));
    let old_rev = admin.revision;
    s.set_admin("admin2".into(), "newpass12".into())
        .await
        .unwrap();
    assert!(!s.admin_revision_is_current(old_rev));
    s.update(&a.id, edit(), 100).await.unwrap();
    assert!(!s.share_revision_is_current(&a.token, snap.shares[0].revision, 100));
}

#[tokio::test]
async fn password_and_time_validation() {
    let d = tempfile::tempdir().unwrap();
    let s = AccessStore::load(d.path().join("access.json")).unwrap();
    for user in ["", " ", "a:b", "a\nb", "a\u{7f}b"] {
        assert!(s.set_admin(user.into(), "password".into()).await.is_err());
    }
    assert!(s.set_admin("admin".into(), "1234567".into()).await.is_err());
    s.set_admin("admin".into(), "12345678".into())
        .await
        .unwrap();
    for expiry in [0, 99, 100] {
        let mut n = new_share();
        n.expires_at = Some(expiry);
        assert!(s.create(n, binding(), 100).await.is_err());
    }
    let mut n = new_share();
    n.password = Some("1234567".into());
    assert!(s.create(n, binding(), 100).await.is_err());
    for relative in [
        "../bad", "/abs", "a/../b", "a\\b", "a//b", "./a", "C:/x", ".", "..", "a\0b",
    ] {
        let mut n = new_share();
        n.relative = relative.into();
        let mut b = binding();
        b.relative = relative.into();
        assert!(s.create(n, b, 100).await.is_err(), "{relative}");
    }
    for name in ["".into(), " ".into(), "x".repeat(121)] {
        let mut n = new_share();
        n.name = name;
        assert!(s.create(n, binding(), 100).await.is_err());
    }
    let mut b = binding();
    b.mapping_id = "other".into();
    assert!(s.create(new_share(), b, 100).await.is_err());
    let a = s.create(new_share(), binding(), 100).await.unwrap();
    let mut e = edit();
    e.expires_at = Some(100);
    assert!(s.update(&a.id, e, 100).await.is_err());
    let mut e = edit();
    e.password_change = PasswordChange::Set("1234567".into());
    assert!(s.update(&a.id, e, 100).await.is_err());
}

#[tokio::test]
async fn revoked_cannot_revive() {
    let d = tempfile::tempdir().unwrap();
    let s = AccessStore::load(d.path().join("access.json")).unwrap();
    let a = s.create(new_share(), binding(), 100).await.unwrap();
    let rev = s.snapshot().shares[0].revision;
    s.revoke(&a.id).await.unwrap();
    assert!(!s.share_revision_is_current(&a.token, rev, 100));
    assert!(s.update(&a.id, edit(), 100).await.is_err());
    s.revoke(&a.id).await.unwrap();
    assert!(s.snapshot().shares[0].view.revoked);
    s.delete(&a.id).await.unwrap();
    assert!(s.snapshot().shares.is_empty());
}

#[tokio::test]
async fn concurrent_updates_keep_both_records() {
    let d = tempfile::tempdir().unwrap();
    let s = AccessStore::load(d.path().join("access.json")).unwrap();
    let (a, b) = tokio::join!(
        s.create(new_share(), binding(), 100),
        s.create(new_share(), binding(), 100)
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    let (r1, r2) = tokio::join!(s.update(&a.id, edit(), 100), s.update(&b.id, edit(), 100));
    r1.unwrap();
    r2.unwrap();
    assert!(s.snapshot().shares.iter().all(|r| r.view.name == "修改"));
    assert_eq!(s.snapshot().shares.len(), 2);
    assert_ne!(
        s.snapshot().shares[0].revision,
        s.snapshot().shares[1].revision
    );
}

#[tokio::test]
async fn record_limit_and_corrupt_records_fail_closed() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    s.create(new_share(), binding(), 100).await.unwrap();
    let mut disk: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    let first = disk["shares"][0].clone();
    disk["shares"] = serde_json::Value::Array(
        (0..1000)
            .map(|i| {
                let mut record = first.clone();
                record["id"] = format!("share-{i}").into();
                let mut token = [0u8; 32];
                token[..8].copy_from_slice(&(i as u64).to_be_bytes());
                record["token"] = URL_SAFE_NO_PAD.encode(token).into();
                record
            })
            .collect(),
    );
    std::fs::write(&p, serde_json::to_vec(&disk).unwrap()).unwrap();
    let full = AccessStore::load(p.clone()).unwrap();
    let before = full.snapshot();
    assert!(full.create(new_share(), binding(), 100).await.is_err());
    assert_eq!(full.snapshot(), before);
    disk["shares"][0]["passwordHash"] = "not-a-hash".into();
    let bytes = serde_json::to_vec(&disk).unwrap();
    std::fs::write(&p, &bytes).unwrap();
    assert!(AccessStore::load(p.clone()).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
}

#[tokio::test]
async fn password_changes_and_expired_record_edits() {
    use argon2::{Argon2, PasswordHash, PasswordVerifier};
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    let a = s.create(new_share(), binding(), 100).await.unwrap();
    let mut e = edit();
    e.password_change = PasswordChange::Set("secret123".into());
    assert!(s.update(&a.id, e, 100).await.unwrap().password_protected);
    let hash = s.snapshot().shares[0].password_hash.clone().unwrap();
    assert!(Argon2::default()
        .verify_password(b"secret123", &PasswordHash::new(&hash).unwrap())
        .is_ok());
    s.update(&a.id, edit(), 100).await.unwrap();
    assert_eq!(
        s.snapshot().shares[0].password_hash.as_ref().unwrap(),
        &hash
    );
    let mut e = edit();
    e.password_change = PasswordChange::Clear;
    e.expires_at = None;
    assert!(!s.update(&a.id, e, 301).await.unwrap().password_protected);
    let snapshot = s.snapshot();
    assert!(s.share_revision_is_current(&a.token, snapshot.shares[0].revision, u64::MAX));
    assert_eq!(snapshot, AccessStore::load(p).unwrap().snapshot());
}

#[cfg(unix)]
#[test]
fn policy_symlinks_are_not_missing_or_valid_files() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    symlink(d.path().join("missing"), &p).unwrap();
    assert!(AccessStore::load(p.clone()).is_err());
    std::fs::remove_file(&p).unwrap();
    let target = d.path().join("other.json");
    std::fs::write(
        &target,
        br#"{"schemaVersion":1,"revision":0,"admin":null,"shares":[]}"#,
    )
    .unwrap();
    symlink(&target, &p).unwrap();
    assert!(AccessStore::load(p).is_err());
}

#[tokio::test]
async fn update_expiry_survives_clock_rollback_and_reload() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    let a = s.create(new_share(), binding(), 100).await.unwrap();
    let before = s.snapshot();
    let bytes = std::fs::read(&p).unwrap();
    for expiry in [95, 100] {
        let mut input = edit();
        input.expires_at = Some(expiry);
        assert!(s.update(&a.id, input, 90).await.is_err());
        assert_eq!(s.snapshot(), before);
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
    }
    let mut input = edit();
    input.expires_at = Some(101);
    s.update(&a.id, input, 90).await.unwrap();
    assert_eq!(s.snapshot(), AccessStore::load(p).unwrap().snapshot());
}

#[tokio::test]
async fn loaded_hash_parameters_are_valid_and_bounded() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("access.json");
    let s = AccessStore::load(p.clone()).unwrap();
    s.set_admin("admin".into(), "password".into())
        .await
        .unwrap();
    let mut n = new_share();
    n.password = Some("password".into());
    s.create(n, binding(), 100).await.unwrap();
    let disk: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert!(AccessStore::load(p.clone()).is_ok());
    let hash = disk["admin"]["passwordHash"].as_str().unwrap();
    let mut invalid = Vec::new();
    for params in [
        "m=1,t=0,p=0",
        "m=4294967295,t=4294967295,p=1",
        "m=65537,t=2,p=1",
        "m=19456,t=5,p=1",
        "m=19456,t=2,p=5",
        "m=8,t=2,p=2",
    ] {
        invalid.push(hash.replace("m=19456,t=2,p=1", params));
    }
    invalid.push(hash.replace("v=19", "v=16"));
    invalid.push(hash.replace("v=19$", ""));
    let mut parts: Vec<_> = hash.split('$').collect();
    parts[5] = "YWJjZA"; // Four decoded bytes: not the application's 32-byte output.
    invalid.push(parts.join("$"));
    for hash in invalid {
        for admin in [true, false] {
            let mut corrupted = disk.clone();
            if admin {
                corrupted["admin"]["passwordHash"] = hash.clone().into();
            } else {
                corrupted["shares"][0]["passwordHash"] = hash.clone().into();
            }
            let bytes = serde_json::to_vec(&corrupted).unwrap();
            std::fs::write(&p, &bytes).unwrap();
            assert!(
                AccessStore::load(p.clone()).is_err(),
                "unsafe hash was accepted"
            );
            assert_eq!(std::fs::read(&p).unwrap(), bytes);
        }
    }
}

#[tokio::test]
async fn share_debug_redacts_token_and_binding_is_native() {
    let d = tempfile::tempdir().unwrap();
    let s = AccessStore::load(d.path().join("access.json")).unwrap();
    let b = binding();
    assert!(std::path::Path::new(&b.root_path).is_absolute());
    assert!(std::path::Path::new(&b.root_path).is_dir());
    let a = s.create(new_share(), b, 100).await.unwrap();
    assert!(!format!("{a:?}").contains(&a.token));
}
