//! AppState-free sharing core. A service is bound to one saved Config generation.
//! HTTP must never acquire Runtime: stop holds Runtime while draining this gate.
use crate::{access::*, config::Config, secure_fs::SecureRoot};
use serde::Serialize;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tokio::sync::RwLock;

type Result<T> = std::result::Result<T, String>;
const CLOSED: &str = "共享服务已停止，请重新打开工作台";
const FAILED: &str = "访问权限更新失败，请检查输入、记录状态与存储权限后重试";

#[derive(Clone)]
pub(crate) struct ShareManagement {
    config: Arc<Config>,
    store: Arc<AccessStore>,
    gate: Arc<Gate>,
}
struct Gate {
    closed: AtomicBool,
    leases: Arc<RwLock<()>>,
    #[cfg(test)]
    validation_hook: std::sync::Mutex<Option<Arc<crate::management_test_hooks::Pause>>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WebShareView {
    pub id: String,
    pub name: String,
    pub mapping_id: String,
    pub mapping_name: String,
    pub relative: String,
    pub kind: TargetKind,
    pub created_at: u64,
    pub expires_at: Option<u64>,
    pub revoked: bool,
    pub password_protected: bool,
    pub status: &'static str,
    pub share_url: String,
}

impl ShareManagement {
    pub(crate) fn with_grant(&self, grant: crate::web_sessions::AuthorizedSession) -> Self {
        let gate = self.gate.clone();
        Self {
            config: self.config.clone(),
            store: self
                .store
                .with_web_grant(grant, Arc::new(move || !gate.closed.load(Ordering::SeqCst))),
            gate: self.gate.clone(),
        }
    }
    pub(crate) fn new(config: Config, store: Arc<AccessStore>) -> Self {
        Self {
            config: Arc::new(config),
            store,
            gate: Arc::new(Gate {
                closed: AtomicBool::new(false),
                leases: Arc::new(RwLock::new(())),
                #[cfg(test)]
                validation_hook: Default::default(),
            }),
        }
    }
    fn current(&self) -> Result<()> {
        if self.gate.closed.load(Ordering::SeqCst) {
            Err(CLOSED.into())
        } else {
            Ok(())
        }
    }
    /// Close admission synchronously, then drain EVERY worker, including a worker
    /// whose requesting future was dropped. Repeated/cancelled shutdown is safe:
    /// the gate stays closed and a subsequent shutdown still waits for all leases.
    pub(crate) async fn shutdown(&self) {
        self.close();
        let _drained = self.gate.leases.write().await;
    }
    pub(crate) fn close(&self) {
        self.gate.closed.store(true, Ordering::SeqCst);
    }
    pub(crate) fn matches_config(&self, config: &Config) -> bool {
        self.config.as_ref() == config
    }

    async fn run<T: Send + 'static, F: std::future::Future<Output = Result<T>> + Send + 'static>(
        &self,
        operation: impl FnOnce(Self) -> F + Send + 'static,
    ) -> Result<T> {
        self.current()?;
        let lease = self.gate.leases.clone().read_owned().await;
        self.current()?;
        let service = self.clone();
        // This supervisor is deliberately private and NOT aborted with the request.
        // It retains the lease across AccessStore's cancellation-independent worker.
        tokio::spawn(async move {
            let _lease = lease;
            operation(service).await
        })
        .await
        .map_err(|_| FAILED.to_string())?
    }

    pub(crate) fn list(&self) -> Result<Vec<WebShareView>> {
        self.current()?;
        Ok(self
            .store
            .snapshot()
            .shares
            .into_iter()
            .map(|r| self.web_view(r.view))
            .collect())
    }
    pub(crate) async fn create(&self, input: NewShare) -> Result<WebShareView> {
        let view = self.create_native(input).await?;
        Ok(self.web_view(view))
    }
    pub(crate) async fn create_native(&self, input: NewShare) -> Result<ShareView> {
        self.run(async move |service| {
            crate::config::ensure_share_route_available(&service.config)?;
            let mapping = service
                .config
                .mappings
                .iter()
                .find(|m| m.id == input.mapping_id && m.enabled)
                .ok_or("请选择已保存且启用的目录")?
                .clone();
            let root_path = mapping.local_path.clone();
            let relative = input.relative.clone();
            let kind = tokio::task::spawn_blocking(move || -> Result<TargetKind> {
                let root = SecureRoot::open(Path::new(&root_path)).map_err(target_error)?;
                let opened = root.open_relative(&relative).map_err(target_error)?;
                Ok(if opened.metadata.is_dir() {
                    TargetKind::Directory
                } else {
                    TargetKind::File
                })
            })
            .await
            .map_err(|_| "无法验证分享目标")??;
            #[cfg(test)]
            service.pause_validation().await;
            service.current()?;
            let binding = TargetBinding {
                mapping_id: mapping.id,
                root_path: mapping.local_path,
                relative: input.relative.clone(),
                kind,
            };
            service
                .store
                .create(input, binding, crate::access_auth::now())
                .await
                .map_err(|_| FAILED.into())
        })
        .await
    }
    pub(crate) async fn update(&self, id: &str, input: UpdateShare) -> Result<WebShareView> {
        Ok(self.web_view(self.update_native(id, input).await?))
    }
    pub(crate) async fn update_native(&self, id: &str, input: UpdateShare) -> Result<ShareView> {
        let id = id.to_owned();
        self.run(async move |s| {
            s.current()?;
            s.store
                .update(&id, input, crate::access_auth::now())
                .await
                .map_err(|_| FAILED.into())
        })
        .await
    }
    pub(crate) async fn revoke(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.run(async move |s| {
            s.current()?;
            s.store.revoke(&id).await.map_err(|_| FAILED.into())
        })
        .await
    }
    pub(crate) async fn delete(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.run(async move |s| {
            s.current()?;
            s.store.delete(&id).await.map_err(|_| FAILED.into())
        })
        .await
    }
    fn web_view(&self, v: ShareView) -> WebShareView {
        let mapping = self
            .config
            .mappings
            .iter()
            .find(|m| m.id == v.binding.mapping_id);
        let bound = mapping.is_some_and(|m| m.enabled && m.local_path == v.binding.root_path);
        let status = if v.revoked {
            "revoked"
        } else if !bound {
            "unavailable"
        } else if v.expires_at.is_some_and(|t| t <= crate::access_auth::now()) {
            "expired"
        } else {
            "active"
        };
        WebShareView {
            id: v.id,
            name: v.name,
            mapping_id: v.binding.mapping_id,
            mapping_name: mapping.map(|m| m.name.clone()).unwrap_or_default(),
            relative: v.binding.relative,
            kind: v.binding.kind,
            created_at: v.created_at,
            expires_at: v.expires_at,
            revoked: v.revoked,
            password_protected: v.password_protected,
            status,
            share_url: format!(
                "{}/_share/{}/",
                self.config
                    .base_path
                    .split('/')
                    .map(encoded_prefix_segment)
                    .collect::<Vec<_>>()
                    .join("/"),
                v.token
            ),
        }
    }
    #[cfg(test)]
    pub(crate) fn pause_after_validation(&self, pause: Arc<crate::management_test_hooks::Pause>) {
        *self.gate.validation_hook.lock().unwrap() = Some(pause);
    }
    #[cfg(test)]
    async fn pause_validation(&self) {
        let pause = self.gate.validation_hook.lock().unwrap().clone();
        if let Some(pause) = pause {
            pause.wait().await;
        }
    }
}
pub(crate) fn encoded_prefix_segment(s: &str) -> String {
    crate::listing::encoded(s)
        .replace("%5F", "_")
        .replace("%2D", "-")
        .replace("%2E", ".")
        .replace("%7E", "~")
}
fn target_error(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::Unsupported {
        "此平台尚不支持安全句柄遍历，无法创建分享".into()
    } else {
        "分享目标不可访问，请重新选择已保存目录中的文件或文件夹".into()
    }
}
