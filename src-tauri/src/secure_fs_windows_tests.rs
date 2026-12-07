use super::*;
use crate::secure_fs::SecureRoot;
use std::io::Read;

#[test]
fn regular_roots_unicode_enumeration_and_verbatim_paths() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("中文 目录")).unwrap();
    std::fs::write(d.path().join("中文 目录/100%2e#.txt"), "authorized").unwrap();
    std::fs::write(d.path().join(".hidden"), "secret").unwrap();
    std::fs::write(d.path().join("private.KEY"), "secret").unwrap();
    for path in [d.path().to_path_buf(), d.path().canonicalize().unwrap()] {
        let root = SecureRoot::open(&path).unwrap();
        let entries = root.open_relative("").unwrap().entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "中文 目录");
        let mut opened = root.open_relative("中文 目录/100%2e#.txt").unwrap();
        let mut text = String::new();
        opened.file.read_to_string(&mut text).unwrap();
        assert_eq!(text, "authorized");
        assert_eq!(
            root.open_relative("中文 目录")
                .unwrap()
                .entries()
                .unwrap()
                .len(),
            1
        );
    }
}

#[test]
fn device_ads_and_ambiguous_names_are_denied() {
    // Windows CI and user profiles may express an explicitly selected root
    // ancestor as RUNNER~1; that is separate from untrusted relative filenames.
    assert!(validate_component(OsStr::new("RUNNER~1"), true).is_ok());
    assert!(component_name(OsStr::new("RUNNER~1")).is_err());
    for name in [
        "NUL",
        "nul.txt",
        "CON ",
        "conin$",
        "LPT1.doc",
        "COM¹",
        "LPT².txt",
        "x:stream",
        "x.",
        "x ",
        "ID_ED2~1",
        "a/b",
        "a\\b",
        ".",
        "..",
        "a\0b",
        "a?b",
    ] {
        assert!(component_name(OsStr::new(name)).is_err(), "{name:?}");
    }
    for name in ["中文 空格.txt", "100%2e#.txt", "COM10.txt", "normal"] {
        assert!(component_name(OsStr::new(name)).is_ok(), "{name}");
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("safe"), "ok").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    for name in [
        "safe:stream",
        "safe.",
        "safe ",
        "NUL",
        "SAFE~1",
        "../safe",
        "a\\safe",
    ] {
        assert!(root.open_relative(name).is_err(), "{name}");
    }
    for path in [
        "C:relative",
        "relative",
        "\\\\server\\share",
        "\\\\.\\C:\\",
        "\\\\?\\GLOBALROOT\\Device\\HarddiskVolume1",
        "\\\\?\\UNC\\server\\share",
    ] {
        assert!(SecureRoot::open(Path::new(path)).is_err(), "{path}");
    }
}

fn junction(link: &Path, target: &Path) {
    let result = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result);
}

#[test]
fn junction_root_ancestor_and_child_are_denied_and_filtered() {
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(outside.path().join("sub")).unwrap();
    std::fs::write(outside.path().join("sub/value"), "OUTSIDE_MARKER").unwrap();
    let link = d.path().join("junction");
    junction(&link, outside.path());
    assert!(SecureRoot::open(&link).is_err());
    assert!(SecureRoot::open(&link.join("sub")).is_err());
    let root = SecureRoot::open(d.path()).unwrap();
    assert!(root.open_relative("junction").is_err());
    assert!(root.open_relative("junction/sub/value").is_err());
    assert!(root
        .open_relative("")
        .unwrap()
        .entries()
        .unwrap()
        .is_empty());
    std::fs::remove_dir(link).unwrap();
}

#[test]
fn file_and_directory_symlinks_are_denied_when_creation_is_available() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("value"), "ok").unwrap();
    let file_link = d.path().join("file-link");
    match std::os::windows::fs::symlink_file(d.path().join("value"), &file_link) {
        Err(e) if e.raw_os_error() == Some(1314) => {
            eprintln!("SKIP symlink creation: Windows privilege 1314; mandatory junction test remains enabled");
            return;
        }
        result => result.unwrap(),
    }
    let dir_link = d.path().join("dir-link");
    std::os::windows::fs::symlink_dir(d.path(), &dir_link).unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    assert!(root.open_relative("file-link").is_err());
    assert!(root.open_relative("dir-link/value").is_err());
    assert!(SecureRoot::open(&dir_link).is_err());
    std::fs::remove_file(file_link).unwrap();
    std::fs::remove_dir(dir_link).unwrap();
}

#[test]
fn held_handles_block_root_child_and_file_replacement() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("root");
    std::fs::create_dir_all(path.join("child")).unwrap();
    std::fs::write(path.join("child/value"), "authorized").unwrap();
    let root = SecureRoot::open(&path).unwrap();
    let child = root.open_relative("child").unwrap();
    let mut file = child.open_relative("value").unwrap();
    assert!(std::fs::rename(&path, d.path().join("moved")).is_err());
    assert!(std::fs::rename(path.join("child"), path.join("moved")).is_err());
    assert!(std::fs::rename(path.join("child/value"), path.join("saved")).is_err());
    assert!(std::fs::remove_file(path.join("child/value")).is_err());
    let mut text = String::new();
    file.file.read_to_string(&mut text).unwrap();
    assert_eq!(text, "authorized");
    assert_eq!(child.entries().unwrap()[0].name, "value");
    drop(file);
    drop(child);
    drop(root);
    std::fs::rename(&path, d.path().join("moved")).unwrap();
}
