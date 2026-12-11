//! The board's browser: what Settings shows and the one-time download. No behaviour here.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::browser::{BrowserInfo, ChromeBrowser};

#[tauri::command]
pub async fn browser_status(browser: State<'_, Arc<ChromeBrowser>>) -> Result<BrowserInfo, String> {
    Ok(browser.info())
}

/// Download the browser in the background. The UI hears `browser-status` when it ends.
#[tauri::command]
pub async fn install_browser(app: AppHandle, browser: State<'_, Arc<ChromeBrowser>>) -> Result<BrowserInfo, String> {
    let browser = browser.inner().clone();
    if browser.begin_install() {
        let job = browser.clone();
        std::thread::spawn(move || {
            job.install();
            let _ = app.emit("browser-status", job.info());
        });
    }
    Ok(browser.info())
}
