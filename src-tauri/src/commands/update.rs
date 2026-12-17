//! A newer build on the website: ask for it, and on the founder's click replace this app with it.
//! The download is refused unless it is signed with the key whose public half is in
//! `tauri.conf.json`.

use factory_board_engine::Status;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::UpdaterExt;

use crate::host::AppEngine;

#[derive(Serialize)]
pub struct UpdateInfo {
    current: String,
    /// The newer version on the website, if there is one.
    available: Option<String>,
    notes: Option<String>,
}

#[tauri::command(async)]
pub async fn check_for_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let found = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    Ok(UpdateInfo {
        current,
        available: found.as_ref().map(|u| u.version.clone()),
        notes: found.and_then(|u| u.body),
    })
}

/// Download, check the signature, replace the app and start it again. Refused while a card is
/// running, since restarting would cut its agent off.
#[tauri::command(async)]
pub async fn install_update(app: AppHandle, engine: State<'_, AppEngine>) -> Result<(), String> {
    if engine.lock().state().cards.iter().any(|c| c.status == Status::Running) {
        return Err("A card is running. Wait for it to finish or stop it, then install.".into());
    }
    let found = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let Some(update) = found else { return Err("This is already the newest version.".into()) };
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    app.restart()
}
