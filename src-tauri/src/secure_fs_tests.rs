use super::*;
use std::io::Read;

#[test]
fn traversal_and_sensitive_names_denied() {
    let d = tempfile::tempdir().unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    for name in [
        "../outside",
        "/",
        "/etc/passwd",
        "a\\b",
        ".secret",
        "x.pem",
        "X.KEY",
        "id_rsa",
        "id_ed25519.pub",
        "a/../b",
        "a//b",
        "a/%2e%2e/b",
    ] {
        assert!(root.open_relative(name).is_err(), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn root_symlink_denied() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("real")).unwrap();
    std::os::unix::fs::symlink("real", d.path().join("alias")).unwrap();
    assert!(SecureRoot::open(&d.path().join("alias")).is_err());
    assert!(SecureRoot::open(&d.path().join("alias/sub")).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn trusted_system_alias_keeps_user_path_compatible() {
    let d = tempfile::tempdir().unwrap();
    let canonical = d.path().canonicalize().unwrap();
    let alias = Path::new("/").join(canonical.strip_prefix("/private").unwrap());
    std::fs::write(canonical.join("100%.txt"), "ok").unwrap();
    assert!(SecureRoot::open(&alias)
        .unwrap()
        .open_relative("100%.txt")
        .is_ok());
}

#[cfg(unix)]
#[test]
fn held_root_survives_root_replacement() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("root")).unwrap();
    std::fs::write(d.path().join("root/ok"), "authorized").unwrap();
    let root = SecureRoot::open(&d.path().join("root")).unwrap();
    std::fs::rename(d.path().join("root"), d.path().join("moved")).unwrap();
    std::os::unix::fs::symlink("/etc", d.path().join("root")).unwrap();
    let mut opened = root.open_relative("ok").unwrap();
    let mut text = String::new();
    opened.file.read_to_string(&mut text).unwrap();
    assert_eq!(text, "authorized");
    assert!(SecureRoot::open(&d.path().join("root")).is_err());
}

#[cfg(unix)]
#[test]
fn final_symlink_and_special_files_are_denied_and_filtered() {
    use std::os::unix::ffi::OsStrExt;
    let d = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("/etc/passwd", d.path().join("link")).unwrap();
    let fifo = std::ffi::CString::new(d.path().join("pipe").as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    std::fs::write(d.path().join("private.KEY"), "secret").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    assert!(root.open_relative("link").is_err());
    assert!(root.open_relative("pipe").is_err());
    assert!(root
        .open_relative("")
        .unwrap()
        .entries()
        .unwrap()
        .is_empty());
}

#[cfg(unix)]
#[test]
fn opened_file_remains_same_after_rename() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("ok"), "authorized").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    let mut opened = root.open_relative("ok").unwrap();
    std::fs::rename(d.path().join("ok"), d.path().join("old")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", d.path().join("ok")).unwrap();
    let mut text = String::new();
    opened.file.read_to_string(&mut text).unwrap();
    assert_eq!(text, "authorized");
    assert!(root.open_relative("ok").is_err());
}

#[cfg(unix)]
#[test]
fn directory_enumeration_uses_handle() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("dir")).unwrap();
    std::fs::write(d.path().join("dir/ok"), "ok").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    let opened = root.open_relative("dir").unwrap();
    std::fs::rename(d.path().join("dir"), d.path().join("moved")).unwrap();
    std::os::unix::fs::symlink("/etc", d.path().join("dir")).unwrap();
    let entries = opened.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "ok");
    assert_eq!(opened.entries().unwrap().len(), 1);
    assert!(root.open_relative("dir").is_err());
}

#[cfg(unix)]
#[test]
fn component_symlink_swap_never_reads_outside() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("value"), "OUTSIDE_MARKER").unwrap();
    std::fs::create_dir(d.path().join("dir")).unwrap();
    std::fs::write(d.path().join("dir/value"), "authorized").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let path = d.path().to_owned();
    let target = outside.path().to_owned();
    let worker = std::thread::spawn(move || {
        while !signal.load(Ordering::Relaxed) {
            std::fs::rename(path.join("dir"), path.join("saved")).unwrap();
            std::os::unix::fs::symlink(&target, path.join("dir")).unwrap();
            std::fs::remove_file(path.join("dir")).unwrap();
            std::fs::rename(path.join("saved"), path.join("dir")).unwrap();
        }
    });
    for _ in 0..2000 {
        if let Ok(mut opened) = root.open_relative("dir/value") {
            let mut text = String::new();
            opened.file.read_to_string(&mut text).unwrap();
            assert_eq!(text, "authorized");
        }
    }
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
}

#[cfg(unix)]
#[test]
fn final_component_swap_never_reads_outside() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("value"), "OUTSIDE_MARKER").unwrap();
    std::fs::write(d.path().join("value"), "authorized").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let path = d.path().to_owned();
    let target = outside.path().join("value");
    let worker = std::thread::spawn(move || {
        while !signal.load(Ordering::Relaxed) {
            std::fs::rename(path.join("value"), path.join("saved")).unwrap();
            std::os::unix::fs::symlink(&target, path.join("value")).unwrap();
            std::fs::remove_file(path.join("value")).unwrap();
            std::fs::rename(path.join("saved"), path.join("value")).unwrap();
        }
    });
    for _ in 0..2000 {
        if let Ok(mut opened) = root.open_relative("value") {
            let mut text = String::new();
            opened.file.read_to_string(&mut text).unwrap();
            assert_eq!(text, "authorized");
        }
    }
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
}

#[cfg(windows)]
#[test]
fn windows_reparse_and_regular_roots_fail_closed() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(
        SecureRoot::open(d.path()).err().unwrap().kind(),
        std::io::ErrorKind::Unsupported
    );
    let junction = d.path().join("junction");
    let result = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(d.path())
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(
        SecureRoot::open(&junction).err().unwrap().kind(),
        std::io::ErrorKind::Unsupported
    );
    std::fs::remove_dir(junction).unwrap();
}
