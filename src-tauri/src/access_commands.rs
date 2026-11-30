//! Native-only management. No HTTP management endpoint, Config save or runtime stop.
use crate::{access::*, ensure_not_exiting, share_management::ShareManagement, AppState, Result};
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

const STORE_UNAVAILABLE: &str = "访问权限存储不可用，原文件未修改，请检查权限文件后重启应用";
const UPDATE_FAILED: &str = "访问权限更新失败，请检查输入、记录状态与存储权限后重试";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessStatus {
    pub configured: bool,
    pub username: Option<String>,
    pub error: Option<String>,
}

fn store(s: &AppState) -> Result<Arc<AccessStore>> {
    s.access
        .as_ref()
        .cloned()
        .map_err(|_| STORE_UNAVAILABLE.into())
}

pub(crate) fn status_core(s: &AppState) -> AccessStatus {
    match store(s) {
        Ok(store) => {
            let snapshot = store.snapshot();
            AccessStatus {
                configured: snapshot.admin.is_some(),
                username: snapshot.admin.map(|a| a.username),
                error: None,
            }
        }
        Err(error) => AccessStatus {
            configured: false,
            username: None,
            error: Some(error),
        },
    }
}

pub(crate) fn list_core(s: &AppState) -> Result<Vec<ShareView>> {
    // Return the store's explicit view, never serialize internal snapshots. rootPath is
    // the management-side binding (already available via load_config), necessary to
    // detect a retargeted mapping before copying links. It is never an error detail.
    Ok(store(s)?
        .snapshot()
        .shares
        .into_iter()
        .map(|r| r.view)
        .collect())
}

// Lock order for every mutation: runtime coordination -> short Config snapshot ->
// AccessStore update lock. persist_config/set_password use the same runtime lock.
// No std Mutex guard survives await; HTTP never acquires the runtime lock.
// This lock is coordination ONLY: none of these operations call Runtime::stop.
pub(crate) async fn set_admin_core(
    s: &AppState,
    username: String,
    password: String,
) -> Result<AccessStatus> {
    let _coordination = s.runtime.lock().await;
    ensure_not_exiting(s)?;
    store(s)?
        .set_admin(username, password)
        .await
        .map_err(|_| UPDATE_FAILED)?;
    Ok(status_core(s))
}

pub(crate) async fn create_core(s: &AppState, input: NewShare) -> Result<ShareView> {
    let mut coordination = s.runtime.lock().await;
    ensure_not_exiting(s)?;
    native_service(s, &mut coordination)
        .await?
        .create_native(input)
        .await
}

async fn native_service(
    s: &AppState,
    runtime: &mut crate::runtime::Runtime,
) -> Result<ShareManagement> {
    let config = s.config.lock().unwrap().clone();
    if let Some(service) = &runtime.management {
        if service.matches_config(&config) {
            return Ok(service.clone());
        }
        service.shutdown().await;
    }
    let service = ShareManagement::new(config, store(s)?);
    runtime.management = Some(service.clone());
    Ok(service)
}

pub(crate) async fn update_core(s: &AppState, id: &str, input: UpdateShare) -> Result<ShareView> {
    let mut coordination = s.runtime.lock().await;
    ensure_not_exiting(s)?;
    native_service(s, &mut coordination)
        .await?
        .update_native(id, input)
        .await
}
pub(crate) async fn revoke_core(s: &AppState, id: &str) -> Result<()> {
    let mut coordination = s.runtime.lock().await;
    ensure_not_exiting(s)?;
    native_service(s, &mut coordination).await?.revoke(id).await
}
pub(crate) async fn delete_core(s: &AppState, id: &str) -> Result<()> {
    let mut coordination = s.runtime.lock().await;
    ensure_not_exiting(s)?;
    native_service(s, &mut coordination).await?.delete(id).await
}

#[tauri::command]
pub fn access_status(s: State<AppState>) -> AccessStatus {
    status_core(&s)
}
#[tauri::command]
pub async fn set_admin_access(
    s: State<'_, AppState>,
    username: String,
    password: String,
) -> Result<AccessStatus> {
    set_admin_core(&s, username, password).await
}
#[tauri::command]
pub fn list_shares(s: State<AppState>) -> Result<Vec<ShareView>> {
    list_core(&s)
}
#[tauri::command]
pub async fn create_share(s: State<'_, AppState>, input: NewShare) -> Result<ShareView> {
    create_core(&s, input).await
}
#[tauri::command]
pub async fn update_share(
    s: State<'_, AppState>,
    id: String,
    input: UpdateShare,
) -> Result<ShareView> {
    update_core(&s, &id, input).await
}
#[tauri::command]
pub async fn revoke_share(s: State<'_, AppState>, id: String) -> Result<()> {
    revoke_core(&s, &id).await
}
#[tauri::command]
pub async fn delete_share(s: State<'_, AppState>, id: String) -> Result<()> {
    delete_core(&s, &id).await
}
