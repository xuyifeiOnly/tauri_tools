//! Windows implementation of the same held-handle boundary as Unix openat.
//! cap-std uses NtCreateFile relative to the directory handle. Every call below
//! passes exactly one name and OPEN_REPARSE_POINT, then checks the opened handle.
use super::{denied, OpenedResource};
use std::{
    ffi::OsStr,
    fs::{File, Metadata},
    io,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, Prefix},
};

// WinNT.h / WinBase.h; kept local so no extra native dependency is required.
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const SHARE_READ_WRITE: u32 = 0x0000_0003;
const ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const ATTRIBUTE_DEVICE: u32 = 0x0000_0040;

pub(super) fn check_metadata(metadata: &Metadata) -> io::Result<()> {
    if metadata.file_attributes() & (ATTRIBUTE_REPARSE_POINT | ATTRIBUTE_DEVICE) != 0 {
        return Err(denied());
    }
    Ok(())
}

/// Reject Windows namespace aliases, not merely Unix traversal. Short DOS names
/// (~) could otherwise bypass the caller's hidden/sensitive-file name filter.
fn component_name(name: &OsStr) -> io::Result<&str> {
    validate_component(name, false)
}

fn validate_component(name: &OsStr, configured_root: bool) -> io::Result<&str> {
    let value = name.to_str().ok_or_else(denied)?;
    if value.is_empty()
        || value.ends_with(['.', ' '])
        || value
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c) || c == '~' && !configured_root)
    {
        return Err(denied());
    }
    let stem = value.split('.').next().unwrap().trim_end().to_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if device {
        return Err(denied());
    }
    Ok(value)
}

pub(super) fn open_root(path: &Path) -> io::Result<OpenedResource> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(denied());
    };
    let drive = match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) if drive.is_ascii_alphabetic() => drive,
        // UNC, device namespaces and drive-relative paths are not local roots.
        _ => return Err(denied()),
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(denied());
    }
    // Only the drive root is opened by an ambient path. All user-selected
    // components, including ancestors of the configured root, are handle-relative.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
        .open(format!("{}:\\", drive as char))?;
    let mut root = OpenedResource::new(file, String::new())?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(denied());
        };
        // Windows TEMP/user profile paths may contain a DOS short ancestor
        // (RUNNER~1). The explicitly selected root may use that name; untrusted
        // relative names still cannot use short aliases to bypass file filters.
        root = open_named(&root.file, validate_component(name, true)?, true)?;
    }
    if !root.metadata.is_dir() {
        return Err(denied());
    }
    Ok(root)
}

pub(super) fn open_component(
    parent: &File,
    name: &OsStr,
    directory: bool,
) -> io::Result<OpenedResource> {
    let value = component_name(name)?;
    open_named(parent, value, directory)
}

fn open_named(parent: &File, value: &str, directory: bool) -> io::Result<OpenedResource> {
    use cap_std::fs::{Dir, OpenOptions, OpenOptionsExt};
    let mut options = OpenOptions::new();
    options
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS);
    // No FILE_SHARE_DELETE: cap-std requires a stable parent when performing
    // sandboxed lookups. Cloning a handle retains the original sharing mode.
    let parent = Dir::from_std_file(parent.try_clone()?);
    let file = parent.open_with(value, &options)?.into_std();
    let resource = OpenedResource::new(file, value.into())?;
    if directory && !resource.metadata.is_dir() {
        return Err(denied());
    }
    Ok(resource)
}

#[cfg(test)]
#[path = "secure_fs_windows_tests.rs"]
mod tests;
