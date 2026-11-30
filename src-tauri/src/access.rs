//! Independent live access policies. This module never saves Config or stops services.
use argon2::{
    password_hash::{PasswordHash, SaltString},
    Argon2, PasswordHasher,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

const MAX_SHARES: usize = 1000;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TargetKind {
    File,
    Directory,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetBinding {
    pub mapping_id: String,
    pub root_path: String,
    pub relative: String,
    pub kind: TargetKind,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewShare {
    pub name: String,
    pub mapping_id: String,
    pub relative: String,
    pub expires_at: Option<u64>,
    pub password: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordChange {
    Keep,
    Clear,
    Set(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateShare {
    pub name: String,
    pub expires_at: Option<u64>,
    pub password_change: PasswordChange,
}

/// Only this view may cross IPC. Internal snapshots deliberately do not implement Serialize.
#[derive(Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShareView {
    pub id: String,
    pub token: String,
    pub name: String,
    pub binding: TargetBinding,
    pub created_at: u64,
    pub expires_at: Option<u64>,
    pub revoked: bool,
    pub password_protected: bool,
}
impl std::fmt::Debug for ShareView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShareView")
            .field("id", &self.id)
            .field("token", &"[REDACTED]")
            .field("revoked", &self.revoked)
            .field("password_protected", &self.password_protected)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AdminSnapshot {
    pub username: String,
    pub password_hash: String,
    pub revision: u64,
}
#[derive(Clone, PartialEq, Eq)]
pub struct ShareSnapshot {
    pub view: ShareView,
    pub password_hash: Option<String>,
    pub revision: u64,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AccessSnapshot {
    pub revision: u64,
    pub admin: Option<AdminSnapshot>,
    pub shares: Vec<ShareSnapshot>,
}
// Avoid accidentally logging credentials through Debug, including assert_eq! failures.
impl std::fmt::Debug for AccessSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessSnapshot")
            .field("revision", &self.revision)
            .field("configured", &self.admin.is_some())
            .field("share_count", &self.shares.len())
            .finish()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredAdmin {
    username: String,
    password_hash: String,
    revision: u64,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredShare {
    id: String,
    token: String,
    name: String,
    binding: TargetBinding,
    created_at: u64,
    expires_at: Option<u64>,
    revoked: bool,
    password_hash: Option<String>,
    revision: u64,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredAccess {
    schema_version: u32,
    revision: u64,
    admin: Option<StoredAdmin>,
    shares: Vec<StoredShare>,
}
impl StoredAccess {
    fn from_snapshot(s: &AccessSnapshot) -> Self {
        Self {
            schema_version: 1,
            revision: s.revision,
            admin: s.admin.as_ref().map(|a| StoredAdmin {
                username: a.username.clone(),
                password_hash: a.password_hash.clone(),
                revision: a.revision,
            }),
            shares: s
                .shares
                .iter()
                .map(|r| StoredShare {
                    id: r.view.id.clone(),
                    token: r.view.token.clone(),
                    name: r.view.name.clone(),
                    binding: r.view.binding.clone(),
                    created_at: r.view.created_at,
                    expires_at: r.view.expires_at,
                    revoked: r.view.revoked,
                    password_hash: r.password_hash.clone(),
                    revision: r.revision,
                })
                .collect(),
        }
    }
    fn into_snapshot(self) -> Result<AccessSnapshot> {
        if self.schema_version != 1 || self.shares.len() > MAX_SHARES {
            return Err("权限文件版本或记录数量无效".into());
        }
        let valid_revision = |r| r > 0 && r <= self.revision;
        let admin = self
            .admin
            .map(|a| -> Result<_> {
                validate_username(&a.username)?;
                // A hash contains no plaintext length/control-character information.
                // Loading validates username/hash structure, not historical wire usability;
                // older unusable credentials must be reset through the management API.
                validate_hash(&a.password_hash)?;
                if !valid_revision(a.revision) {
                    return Err("权限版本无效".into());
                }
                Ok(AdminSnapshot {
                    username: a.username,
                    password_hash: a.password_hash,
                    revision: a.revision,
                })
            })
            .transpose()?;
        let mut ids = HashSet::new();
        let mut tokens = HashSet::new();
        let mut shares = Vec::new();
        for r in self.shares {
            validate_name(&r.name)?;
            validate_binding(&r.binding)?;
            if !crate::config::segment(&r.id)
                || !ids.insert(r.id.clone())
                || !tokens.insert(r.token.clone())
                || URL_SAFE_NO_PAD
                    .decode(&r.token)
                    .map(|v| v.len() != 32)
                    .unwrap_or(true)
                || !valid_revision(r.revision)
                || r.expires_at.is_some_and(|t| t <= r.created_at)
            {
                return Err("分享记录无效".into());
            }
            if let Some(h) = &r.password_hash {
                validate_hash(h)?;
            }
            shares.push(ShareSnapshot {
                view: ShareView {
                    id: r.id,
                    token: r.token,
                    name: r.name,
                    binding: r.binding,
                    created_at: r.created_at,
                    expires_at: r.expires_at,
                    revoked: r.revoked,
                    password_protected: r.password_hash.is_some(),
                },
                password_hash: r.password_hash,
                revision: r.revision,
            });
        }
        Ok(AccessSnapshot {
            revision: self.revision,
            admin,
            shares,
        })
    }
}

pub struct AccessStore {
    web_grant: Option<(
        crate::web_sessions::AuthorizedSession,
        Arc<dyn Fn() -> bool + Send + Sync>,
    )>,
    pub(crate) auth: Arc<crate::access_auth::AuthLimiter>,
    path: PathBuf,
    state: Arc<RwLock<AccessSnapshot>>,
    updates: Arc<tokio::sync::Mutex<()>>,
    #[cfg(test)]
    pub(crate) transaction_pause:
        Arc<std::sync::Mutex<Option<Arc<crate::management_test_hooks::BlockingPause>>>>,
}
impl AccessStore {
    /// A scoped facade over the SAME transaction mutex and state, never a reload.
    pub(crate) fn with_web_grant(
        &self,
        grant: crate::web_sessions::AuthorizedSession,
        live: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            web_grant: Some((grant, live)),
            auth: self.auth.clone(),
            path: self.path.clone(),
            state: self.state.clone(),
            updates: self.updates.clone(),
            #[cfg(test)]
            transaction_pause: self.transaction_pause.clone(),
        })
    }
    /// One shared instance per path; IPC and HTTP must clone the returned Arc.
    pub fn load(path: PathBuf) -> Result<Arc<Self>> {
        let state = match File::open(&path) {
            Ok(file) => {
                let meta = std::fs::symlink_metadata(&path).map_err(|_| "无法读取权限文件")?;
                if !meta.is_file() {
                    return Err("权限文件必须为普通文件".into());
                }
                let mut bytes = Vec::new();
                file.take(MAX_FILE_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| "无法读取权限文件")?;
                if bytes.len() as u64 > MAX_FILE_BYTES {
                    return Err("权限文件过大".into());
                }
                let stored: StoredAccess =
                    serde_json::from_slice(&bytes).map_err(|_| "权限文件损坏，未修改原文件")?;
                stored
                    .into_snapshot()
                    .map_err(|_| "权限文件记录无效，未修改原文件")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // A dangling symlink is not an absent policy file.
                if std::fs::symlink_metadata(&path).is_ok() {
                    return Err("权限文件无效".into());
                }
                AccessSnapshot::default()
            }
            Err(_) => return Err("无法读取权限文件".into()),
        };
        Ok(Arc::new(Self {
            web_grant: None,
            auth: Default::default(),
            path,
            state: Arc::new(RwLock::new(state)),
            updates: Arc::new(tokio::sync::Mutex::new(())),
            #[cfg(test)]
            transaction_pause: Default::default(),
        }))
    }
    pub fn snapshot(&self) -> AccessSnapshot {
        self.state.read().unwrap().clone()
    }
    pub fn admin_revision_is_current(&self, revision: u64) -> bool {
        self.state
            .read()
            .unwrap()
            .admin
            .as_ref()
            .is_some_and(|a| a.revision == revision)
    }
    /// Recheck after password work / before responding, including expiry and revocation.
    pub fn share_revision_is_current(&self, token: &str, revision: u64, now: u64) -> bool {
        self.state.read().unwrap().shares.iter().any(|r| {
            r.view.token == token
                && r.revision == revision
                && !r.view.revoked
                && r.view.expires_at.is_none_or(|t| now < t)
        })
    }
    async fn change<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut AccessSnapshot) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let guard = self.updates.clone().lock_owned().await;
        let state = self.state.clone();
        let path = self.path.clone();
        let web_grant = self.web_grant.clone();
        #[cfg(test)]
        let pause = self.transaction_pause.lock().unwrap().clone();
        // The worker owns the transaction guard: cancellation cannot publish disk but not memory,
        // or let a later transaction overtake an in-flight rename. Hashing and I/O stay off Tokio.
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let mut next = state.read().unwrap().clone();
            let authorized = |snapshot: &AccessSnapshot| -> Result<()> {
                if web_grant.as_ref().is_some_and(|(g, live)| {
                    !live()
                        || !g.permits_admin(
                            snapshot.admin.as_ref().map(|a| a.revision),
                            crate::access_auth::now(),
                        )
                }) {
                    return Err("管理员授权已失效".into());
                }
                Ok(())
            };
            // updates is held through f/hash, persist rename and memory publication.
            // Native set_admin takes this same mutex: revocation cannot overtake us.
            authorized(&next)?;
            next.revision = next.revision.checked_add(1).ok_or("权限版本已耗尽")?;
            let result = f(&mut next)?;
            #[cfg(test)]
            if let Some(pause) = pause {
                pause.wait();
            }
            authorized(&next)?;
            persist(&path, &next)?;
            *state.write().unwrap() = next;
            Ok(result)
        })
        .await
        .map_err(|_| "权限更新任务失败")?
    }
    pub async fn set_admin(&self, username: String, password: String) -> Result<()> {
        validate_username(&username)?;
        crate::credentials::validate_password(&username, &password)?;
        self.change(move |s| {
            s.admin = Some(AdminSnapshot {
                username,
                password_hash: hash_password(&password)?,
                revision: s.revision,
            });
            Ok(())
        })
        .await
    }
    pub async fn create(
        &self,
        input: NewShare,
        binding: TargetBinding,
        now: u64,
    ) -> Result<ShareView> {
        validate_name(&input.name)?;
        validate_expiry(input.expires_at, now)?;
        validate_binding(&binding)?;
        if input.mapping_id != binding.mapping_id || input.relative != binding.relative {
            return Err("分享目标与保存映射不一致".into());
        }
        if let Some(p) = &input.password {
            crate::credentials::validate_password(crate::credentials::SHARE_USERNAME, p)?;
        }
        self.change(move |s| {
            if s.shares.len() >= MAX_SHARES {
                return Err("分享记录最多1000条，请先删除旧记录".into());
            }
            let token = random_token()?;
            if s.shares.iter().any(|r| r.view.token == token) {
                return Err("生成分享凭据失败，请重试".into());
            }
            let view = ShareView {
                id: uuid::Uuid::new_v4().to_string(),
                token,
                name: input.name,
                binding,
                created_at: now,
                expires_at: input.expires_at,
                revoked: false,
                password_protected: input.password.is_some(),
            };
            s.shares.push(ShareSnapshot {
                view: view.clone(),
                password_hash: input.password.as_deref().map(hash_password).transpose()?,
                revision: s.revision,
            });
            Ok(view)
        })
        .await
    }
    pub async fn update(&self, id: &str, input: UpdateShare, now: u64) -> Result<ShareView> {
        validate_name(&input.name)?;
        validate_expiry(input.expires_at, now)?;
        if let PasswordChange::Set(p) = &input.password_change {
            crate::credentials::validate_password(crate::credentials::SHARE_USERNAME, p)?;
        }
        let id = id.to_owned();
        self.change(move |s| {
            let r = s
                .shares
                .iter_mut()
                .find(|r| r.view.id == id)
                .ok_or("分享不存在")?;
            if r.view.revoked {
                return Err("已撤销分享不可恢复，请新建分享".into());
            }
            // Clock rollback must not create a record that the loader would reject.
            validate_expiry(input.expires_at, r.view.created_at.max(now))?;
            match input.password_change {
                PasswordChange::Keep => {}
                PasswordChange::Clear => r.password_hash = None,
                PasswordChange::Set(p) => r.password_hash = Some(hash_password(&p)?),
            }
            r.view.name = input.name;
            r.view.expires_at = input.expires_at;
            r.view.password_protected = r.password_hash.is_some();
            r.revision = s.revision;
            Ok(r.view.clone())
        })
        .await
    }
    pub async fn revoke(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.change(move |s| {
            let r = s
                .shares
                .iter_mut()
                .find(|r| r.view.id == id)
                .ok_or("分享不存在")?;
            r.view.revoked = true;
            r.revision = s.revision;
            Ok(())
        })
        .await
    }
    pub async fn delete(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.change(move |s| {
            let index = s
                .shares
                .iter()
                .position(|r| r.view.id == id)
                .ok_or("分享不存在")?;
            s.shares.remove(index);
            Ok(())
        })
        .await
    }
}

fn validate_username(s: &str) -> Result<()> {
    if s.trim().is_empty()
        || s.chars().count() > 120
        || s.contains(':')
        || s.chars().any(char::is_control)
    {
        return Err("管理员用户名无效".into());
    }
    Ok(())
}
fn validate_name(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.chars().count() > 120 || s.chars().any(char::is_control) {
        return Err("分享名称须为1至120个字符".into());
    }
    Ok(())
}
fn validate_expiry(t: Option<u64>, now: u64) -> Result<()> {
    if t.is_some_and(|t| t <= now) {
        return Err("到期时间必须晚于当前时间".into());
    }
    Ok(())
}
fn validate_binding(b: &TargetBinding) -> Result<()> {
    // Bindings contain literal filesystem names, never URL input. Validate actual
    // components only: `%2e` is not `.`, and must survive persistence unchanged.
    // HTTP validates URL escapes and decodes once before secure handle traversal.
    if !crate::config::segment(&b.mapping_id)
        || b.mapping_id.len() > 120
        || !Path::new(&b.root_path).is_absolute()
        || b.root_path.len() > 16384
        || b.root_path.chars().any(char::is_control)
        || b.relative.len() > 16384
        || b.relative.chars().any(char::is_control)
        || b.relative.contains(['\\', ':'])
        || b.relative.starts_with('/')
        || b.relative
            .split('/')
            .any(|p| p == "." || p == ".." || (p.is_empty() && !b.relative.is_empty()))
        || (b.relative.is_empty() && b.kind == TargetKind::File)
    {
        return Err("分享目标路径无效".into());
    }
    Ok(())
}
fn validate_hash(h: &str) -> Result<()> {
    let parsed = PasswordHash::new(h).map_err(|_| "密码哈希无效")?;
    // Only the application's Argon2id v1.3 format: explicit m/t/p and 32-byte output.
    // Params conversion checks algorithm constraints without allocating hashing memory.
    // Bound each cost independently (64 MiB, 4 passes, 4 lanes); authentication must
    // still impose its own worker/concurrency and input limits before verification.
    if parsed.algorithm.as_str() != "argon2id"
        || parsed.version != Some(19)
        || parsed.hash.as_ref().map(|v| v.len()) != Some(32)
        || parsed.params.iter().count() != 3
        || ["m", "t", "p"]
            .iter()
            .any(|key| parsed.params.get_str(*key).is_none())
    {
        return Err("密码哈希无效".into());
    }
    let params = argon2::Params::try_from(&parsed).map_err(|_| "密码哈希参数无效")?;
    if params.m_cost() > 65536 || params.t_cost() > 4 || params.p_cost() > 4 {
        return Err("密码哈希参数超出安全上限".into());
    }
    let salt = parsed.salt.ok_or("密码哈希无效")?;
    let mut decoded = [0u8; 64];
    let salt = salt.decode_b64(&mut decoded).map_err(|_| "密码盐无效")?;
    if salt.len() != 16 {
        return Err("密码哈希无效".into());
    }
    Ok(())
}
fn hash_password(p: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(p.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| "密码计算失败".into())
}
fn random_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| "安全随机源不可用")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn persist(path: &Path, s: &AccessSnapshot) -> Result<()> {
    let bytes =
        serde_json::to_vec_pretty(&StoredAccess::from_snapshot(s)).map_err(|_| "权限编码失败")?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("权限文件超出大小限制".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = parent.join(format!(".access-{}.tmp", random_token()?));
    let result = (|| -> std::io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        crate::platform::set_private_file(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|_| "保存访问权限失败，原状态未变".into())
}
