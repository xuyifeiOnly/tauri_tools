//! Confined, read-only handles. No verified path is subsequently reopened.
use std::{
    fs::{File, Metadata},
    io,
    path::Path,
};

#[cfg(windows)]
#[path = "secure_fs_windows.rs"]
mod windows;

pub struct SecureRoot {
    directory: OpenedResource,
}
pub struct OpenedResource {
    pub file: File,
    pub metadata: Metadata,
    pub name: String,
}
pub struct SecureEntry {
    pub name: String,
    pub metadata: Metadata,
}

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "资源不可访问")
}

fn allowed(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', '\0', ':'])
        && !lower.ends_with(".pem")
        && !lower.ends_with(".key")
        && !lower.starts_with("id_rsa")
        && !lower.starts_with("id_ed25519")
}

impl SecureRoot {
    #[cfg(unix)]
    pub fn open(path: &Path) -> io::Result<Self> {
        use std::{os::unix::fs::OpenOptionsExt, path::Component};
        if !path.is_absolute() {
            return Err(denied());
        }
        // Only these OS-owned aliases are trusted, not arbitrary user symlinks.
        // Do not canonicalize a user root: that would accept a replaced root symlink.
        #[cfg(target_os = "macos")]
        let trusted_path = ["/var", "/tmp", "/etc"].iter().find_map(|alias| {
            path.strip_prefix(alias).ok().map(|tail| {
                Path::new("/private")
                    .join(alias.trim_start_matches('/'))
                    .join(tail)
            })
        });
        #[cfg(target_os = "macos")]
        let path = trusted_path.as_deref().unwrap_or(path);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open("/")?;
        let mut directory = OpenedResource::new(file, String::new())?;
        for part in path.components() {
            match part {
                Component::RootDir => {}
                Component::Normal(name) => {
                    directory = directory.open_component(name, true)?;
                }
                _ => return Err(denied()),
            }
        }
        Ok(Self { directory })
    }

    #[cfg(windows)]
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            directory: windows::open_root(path)?,
        })
    }

    #[cfg(not(any(unix, windows)))]
    pub fn open(_: &Path) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "此平台尚不支持安全句柄遍历，文件共享与目录浏览已拒绝",
        ))
    }

    pub fn open_relative(&self, relative: &str) -> io::Result<OpenedResource> {
        self.directory.open_relative(relative)
    }
}

impl OpenedResource {
    fn new(file: File, name: String) -> io::Result<Self> {
        let metadata = file.metadata()?;
        #[cfg(windows)]
        windows::check_metadata(&metadata)?;
        if !metadata.is_file() && !metadata.is_dir() {
            return Err(denied());
        }
        Ok(Self {
            file,
            metadata,
            name,
        })
    }

    pub fn open_relative(&self, relative: &str) -> io::Result<Self> {
        if !self.metadata.is_dir() {
            return Err(denied());
        }
        if relative.starts_with('/') {
            return Err(denied());
        }
        let relative = relative.strip_suffix('/').unwrap_or(relative);
        if relative.is_empty() {
            return Self::new(self.file.try_clone()?, self.name.clone());
        }
        let parts: Vec<_> = relative.split('/').collect();
        if parts.iter().any(|name| !allowed(name)) {
            return Err(denied());
        }
        let mut current = Self::new(self.file.try_clone()?, self.name.clone())?;
        for (index, name) in parts.iter().enumerate() {
            current =
                current.open_component(std::ffi::OsStr::new(name), index + 1 < parts.len())?;
        }
        Ok(current)
    }

    #[cfg(unix)]
    fn open_component(&self, name: &std::ffi::OsStr, directory: bool) -> io::Result<Self> {
        use std::os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        };
        let c_name = std::ffi::CString::new(name.as_bytes()).map_err(|_| denied())?;
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if directory { libc::O_DIRECTORY } else { 0 };
        // Each name is one component, relative to a live directory descriptor.
        let fd = unsafe { libc::openat(self.file.as_raw_fd(), c_name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let file = unsafe { File::from_raw_fd(fd) };
        Self::new(file, name.to_string_lossy().into_owned())
    }

    #[cfg(windows)]
    fn open_component(&self, name: &std::ffi::OsStr, directory: bool) -> io::Result<Self> {
        windows::open_component(&self.file, name, directory)
    }

    #[cfg(not(any(unix, windows)))]
    fn open_component(&self, _: &std::ffi::OsStr, _: bool) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "安全句柄遍历不可用",
        ))
    }

    pub fn entries(&self) -> io::Result<Vec<SecureEntry>> {
        if !self.metadata.is_dir() {
            return Err(denied());
        }
        let dir = cap_std::fs::Dir::from_std_file(self.file.try_clone()?);
        let mut result = Vec::new();
        for entry in dir.entries()? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !allowed(&name) {
                continue;
            }
            // DirEntry metadata may follow links; open from the held directory instead.
            let Ok(opened) = self.open_relative(&name) else {
                continue;
            };
            result.push(SecureEntry {
                name,
                metadata: opened.metadata,
            });
            if result.len() > 5000 {
                return Err(io::Error::other("此目录超过5000项，请拆分目录后浏览"));
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
#[path = "secure_fs_tests.rs"]
mod tests;
