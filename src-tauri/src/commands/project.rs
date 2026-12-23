//! The connect dialog's folder side: what a folder is, its project file, and the picker.

use factory_board_engine::ConfigFile;
use tauri::{AppHandle, State};

use crate::github_slug;
use crate::host::AppEngine;

/// What the connect dialog needs to know about a folder: its GitHub remote (as `owner/name`) and
/// whether it already has a valid project file. Read-only.
#[derive(serde::Serialize)]
pub struct RepoInspection {
    github: Option<String>,
    has_config: bool,
    config_error: Option<String>,
}

#[tauri::command(async)]
pub fn inspect_repo(engine: State<AppEngine>, folder: String) -> Result<RepoInspection, String> {
    let path = std::path::Path::new(folder.trim());
    if !path.is_dir() {
        return Err(format!("{} is not a folder on this computer. Check the path and try again.", folder.trim()));
    }
    let out = std::process::Command::new("git")
        .args(["-C", folder.trim(), "remote", "get-url", "origin"])
        .output()
        .map_err(|e| format!("could not run git ({e}). Install git and try again."))?;
    let github = out.status.success().then(|| github_slug(&String::from_utf8_lossy(&out.stdout))).flatten();
    let has_config = path.join("project.toml").is_file() || path.join("factory.toml").is_file();
    let config_error = if has_config {
        engine.lock().project_config(folder.trim()).err().map(|e| e.to_string())
    } else {
        None
    };
    Ok(RepoInspection { github, has_config, config_error })
}

#[tauri::command(async)]
pub fn read_config(engine: State<AppEngine>, folder: String) -> Result<ConfigFile, String> {
    engine.lock().config_file(folder.trim()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn check_config(engine: State<AppEngine>, text: String) -> Vec<String> {
    engine.lock().config_problems(&text)
}

#[tauri::command(async)]
pub fn config_outline_of(engine: State<AppEngine>, text: String) -> factory_board_engine::ConfigOutline {
    engine.lock().config_outline_of(&text)
}

#[tauri::command(async)]
pub fn edit_config_text(engine: State<AppEngine>, text: String, change: factory_board_engine::ConfigChange) -> Result<String, String> {
    engine.lock().edit_config_text(&text, &change)
}

#[tauri::command(async)]
pub fn check_blueprint(engine: State<AppEngine>, folder: String) -> Option<String> {
    engine.lock().blueprint_problem(folder.trim())
}

#[tauri::command(async)]
pub fn read_blueprint(engine: State<AppEngine>, folder: String) -> Result<ConfigFile, String> {
    engine.lock().blueprint_source(folder.trim()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn blueprint_outline(engine: State<AppEngine>, folder: String) -> factory_board_engine::BlueprintOutline {
    engine.lock().blueprint_outline(folder.trim())
}

#[tauri::command(async)]
pub fn blueprint_outline_of(engine: State<AppEngine>, text: String, folder: Option<String>) -> factory_board_engine::BlueprintOutline {
    match folder.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        Some(folder) => engine.lock().blueprint_outline_in(folder, &text),
        None => engine.lock().blueprint_outline_of(&text),
    }
}

#[tauri::command(async)]
pub fn step_reshape(engine: State<AppEngine>, folder: String, blueprint: String, step: String, how: factory_board_engine::StepMove) -> Result<factory_board_engine::StepChange, String> {
    engine.lock().step_reshape(folder.trim(), &blueprint, &step, how).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn checks_change(engine: State<AppEngine>, folder: String, blueprint: String, pick: factory_board_engine::blueprint::AgentPick) -> Result<factory_board_engine::StepChange, String> {
    engine.lock().checks_change(folder.trim(), &blueprint, &pick).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn step_change(engine: State<AppEngine>, folder: String, edit: factory_board_engine::StepEdit) -> Result<factory_board_engine::StepChange, String> {
    engine.lock().step_change(folder.trim(), &edit).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn blueprint_templates(engine: State<AppEngine>) -> Vec<factory_board_engine::TemplateSummary> {
    engine.lock().blueprint_templates()
}

#[tauri::command(async)]
pub fn check_blueprint_text(engine: State<AppEngine>, text: String) -> Vec<String> {
    engine.lock().blueprint_text_problems(&text)
}

pub(super) fn home_dir() -> Result<std::path::PathBuf, String> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from).ok_or_else(|| "Could not find your home folder.".to_string())
}

/// Where Clone puts repos unless the founder picks another folder.
#[tauri::command(async)]
pub fn default_clone_parent() -> Result<String, String> {
    Ok(home_dir()?.join("factory-board").join("repos").to_string_lossy().into_owned())
}

/// The native folder picker. `None` when the founder cancels. The dialog is opened from Rust,
/// so the window needs no dialog permission of its own.
#[tauri::command]
pub async fn choose_folder(app: AppHandle, start: Option<String>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file().set_title("Choose a folder");
        if let Some(dir) = start.filter(|s| std::path::Path::new(s).is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_pick_folder().map(|p| p.to_string())
    })
    .await
    .map_err(|e| e.to_string())
}

/// Hand a web address or a folder to whatever this system opens it with, and say whether it did.
pub(crate) fn open_with_system(what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<bool> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let status = std::process::Command::new(opener).arg(what).status()?;
    // explorer reports 1 even when it opened.
    Ok(cfg!(windows) || status.success())
}

/// Open a page in the founder's browser. Only the few GitHub pages the board links to are
/// allowed (the device-code page, app settings, the setup steps), all on github.com over HTTPS.
#[tauri::command(async)]
pub fn open_in_browser(url: String) -> Result<(), String> {
    let allowed = [
        "https://github.com/login/device",
        "https://github.com/settings/applications",
        "https://github.com/settings/developers",
        "https://github.com/samjoshuva/factory-board#sign-in-with-github",
    ];
    let ok = allowed.iter().any(|a| url == *a || url.strip_prefix(a).is_some_and(|r| r.starts_with('?')));
    if !ok {
        return Err("The board only opens GitHub's sign-in and settings pages from here.".into());
    }
    open_with_system(&url).map_err(|e| format!("could not open the browser ({e})"))?;
    Ok(())
}

/// Open a link on a card (a pull request, an issue, evidence) in the default browser. Web
/// addresses only: no `file:`, no app schemes. The URL is one argument, never a shell line.
#[tauri::command(async)]
pub fn open_link(url: String) -> Result<(), String> {
    if !is_web_link(&url) {
        return Err("Only http and https links can be opened.".into());
    }
    let opened = open_with_system(&url).map_err(|e| format!("could not open the browser ({e})"))?;
    if !opened {
        return Err("the browser did not open".into());
    }
    Ok(())
}

fn is_web_link(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

#[cfg(test)]
mod link_tests {
    use super::is_web_link;

    #[test]
    fn only_web_addresses_open() {
        assert!(is_web_link("https://github.com/o/r/pull/1"));
        assert!(is_web_link("http://localhost:3000/shot.png"));
        for url in ["file:///etc/passwd", "javascript:alert(1)", "x-apple.systempreferences:", "-a Calculator", "/Applications"] {
            assert!(!is_web_link(url), "{url}");
        }
    }
}

#[tauri::command(async)]
pub fn export_blueprint(engine: State<AppEngine>, folder: String, blueprint: String) -> Result<String, String> {
    engine.lock().export_blueprint(folder.trim(), &blueprint).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn preview_blueprint_import(engine: State<AppEngine>, folder: String, text: String) -> factory_board_engine::BlueprintImportPreview {
    engine.lock().preview_blueprint_import(folder.trim(), &text)
}

#[tauri::command(async)]
pub fn command_approvals(engine: State<AppEngine>, folder: String) -> Vec<factory_board_engine::PhaseCommands> {
    engine.lock().command_approvals(folder.trim())
}

/// The secrets the Blueprints name and whether each is stored. Never the value.
#[tauri::command(async)]
pub fn secrets(engine: State<AppEngine>, folder: String) -> Vec<factory_board_engine::SecretStatus> {
    engine.lock().secrets(folder.trim())
}

/// The Project's skills (folders with a SKILL.md), each with its problems and the phases using it.
#[tauri::command(async)]
pub fn skills(engine: State<AppEngine>, folder: String) -> Result<Vec<factory_board_engine::Skill>, String> {
    engine.lock().skills(folder.trim()).map_err(|e| e.to_string())
}

/// The Orchestrator's instructions for each Blueprint of the Project. Create and edit them with
/// the `save_orchestrator_instructions` command through `dispatch`.
#[tauri::command(async)]
pub fn orchestrator_instructions(engine: State<AppEngine>, folder: String) -> Result<Vec<factory_board_engine::BlueprintInstructions>, String> {
    engine.lock().orchestrator_instructions(folder.trim()).map_err(|e| e.to_string())
}

/// The skills installed on this machine that can be copied into the Project. Reads only.
#[tauri::command(async)]
pub fn installed_skills(engine: State<AppEngine>, folder: String) -> Vec<factory_board_engine::InstalledSkill> {
    engine.lock().installed_skills(folder.trim())
}

/// Open a skill's folder in the machine's file manager or default editor. The engine names the
/// folder, so only a skill folder of the project can be opened.
#[tauri::command(async)]
pub fn open_skill_folder(engine: State<AppEngine>, folder: String, name: String) -> Result<(), String> {
    let path = engine.lock().skill_folder(folder.trim(), &name).map_err(|e| e.to_string())?;
    if !open_with_system(&path).map_err(|e| format!("could not open the folder ({e})"))? {
        return Err("the folder did not open".into());
    }
    Ok(())
}
