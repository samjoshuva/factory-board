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
    let has_config = path.join("factory.toml").is_file();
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
pub fn check_workflow(engine: State<AppEngine>, folder: String) -> Option<String> {
    engine.lock().workflow_problem(folder.trim())
}

#[tauri::command(async)]
pub fn read_workflow(engine: State<AppEngine>, folder: String) -> Result<ConfigFile, String> {
    engine.lock().workflow_source(folder.trim()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn workflow_outline(engine: State<AppEngine>, folder: String) -> factory_board_engine::WorkflowOutline {
    engine.lock().workflow_outline(folder.trim())
}

#[tauri::command(async)]
pub fn workflow_outline_of(engine: State<AppEngine>, text: String, folder: Option<String>) -> factory_board_engine::WorkflowOutline {
    match folder.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        Some(folder) => engine.lock().workflow_outline_in(folder, &text),
        None => engine.lock().workflow_outline_of(&text),
    }
}

#[tauri::command(async)]
pub fn edit_workflow_text(engine: State<AppEngine>, text: String, edit: factory_board_engine::PhaseEdit) -> Result<String, String> {
    engine.lock().edit_workflow_text(&text, &edit)
}

#[tauri::command(async)]
pub fn edit_workflow_shape(engine: State<AppEngine>, text: String, edit: factory_board_engine::ShapeEdit) -> Result<String, String> {
    engine.lock().edit_workflow_shape(&text, &edit)
}

#[tauri::command(async)]
pub fn workflow_templates(engine: State<AppEngine>) -> Vec<factory_board_engine::TemplateSummary> {
    engine.lock().workflow_templates()
}

#[tauri::command(async)]
pub fn add_workflow_from_template(engine: State<AppEngine>, text: String, template: String) -> Result<factory_board_engine::TemplateAdded, String> {
    engine.lock().add_workflow_from_template(&text, &template)
}

#[tauri::command(async)]
pub fn check_workflow_text(engine: State<AppEngine>, text: String) -> Vec<String> {
    engine.lock().workflow_text_problems(&text)
}

pub(super) fn home_dir() -> Result<std::path::PathBuf, String> {
    std::env::var_os("HOME").map(std::path::PathBuf::from).ok_or_else(|| "Could not find your home folder.".to_string())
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
    std::process::Command::new("open").arg(&url).status().map_err(|e| format!("could not open the browser ({e})"))?;
    Ok(())
}

/// Open a link on a card (a pull request, an issue, evidence) in the default browser. Web
/// addresses only: no `file:`, no app schemes. The URL is one argument, never a shell line.
#[tauri::command(async)]
pub fn open_link(url: String) -> Result<(), String> {
    if !is_web_link(&url) {
        return Err("Only http and https links can be opened.".into());
    }
    let status = std::process::Command::new("open").arg(&url).status().map_err(|e| format!("could not open the browser ({e})"))?;
    if !status.success() {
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
pub fn export_workflow(engine: State<AppEngine>, folder: String, workflow: String) -> Result<String, String> {
    engine.lock().export_workflow(folder.trim(), &workflow).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn preview_workflow_import(engine: State<AppEngine>, folder: String, text: String) -> factory_board_engine::WorkflowImportPreview {
    engine.lock().preview_workflow_import(folder.trim(), &text)
}

#[tauri::command(async)]
pub fn command_approvals(engine: State<AppEngine>, folder: String) -> Vec<factory_board_engine::PhaseCommands> {
    engine.lock().command_approvals(folder.trim())
}

/// The secrets the Workflows name and whether each is stored. Never the value.
#[tauri::command(async)]
pub fn secrets(engine: State<AppEngine>, folder: String) -> Vec<factory_board_engine::SecretStatus> {
    engine.lock().secrets(folder.trim())
}

/// The Project's skills (folders with a SKILL.md), each with its problems and the phases using it.
#[tauri::command(async)]
pub fn skills(engine: State<AppEngine>, folder: String) -> Result<Vec<factory_board_engine::Skill>, String> {
    engine.lock().skills(folder.trim()).map_err(|e| e.to_string())
}

/// The Orchestrator's instructions for each Workflow of the Project. Create and edit them with
/// the `save_orchestrator_instructions` command through `dispatch`.
#[tauri::command(async)]
pub fn orchestrator_instructions(engine: State<AppEngine>, folder: String) -> Result<Vec<factory_board_engine::WorkflowInstructions>, String> {
    engine.lock().orchestrator_instructions(folder.trim()).map_err(|e| e.to_string())
}

/// The skills installed on this machine that can be copied into the Project. Reads only.
#[tauri::command(async)]
pub fn installed_skills(engine: State<AppEngine>, folder: String) -> Vec<factory_board_engine::InstalledSkill> {
    engine.lock().installed_skills(folder.trim())
}

/// The workflow text with one phase's old-style skill moved over to the Project's skills. Writes nothing.
#[tauri::command(async)]
pub fn move_skill_over_text(engine: State<AppEngine>, folder: String, text: String, workflow: String, phase: usize) -> Result<String, String> {
    engine.lock().move_skill_over_text(folder.trim(), &text, &workflow, phase)
}

/// Open a skill's folder in the machine's file manager or default editor. The engine names the
/// folder, so only a skill folder of the project can be opened.
#[tauri::command(async)]
pub fn open_skill_folder(engine: State<AppEngine>, folder: String, name: String) -> Result<(), String> {
    let path = engine.lock().skill_folder(folder.trim(), &name).map_err(|e| e.to_string())?;
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let status = std::process::Command::new(opener).arg(&path).status().map_err(|e| format!("could not open the folder ({e})"))?;
    // explorer reports 1 even when it opened the folder.
    if cfg!(target_os = "windows") {
        return Ok(());
    }
    if !status.success() {
        return Err("the folder did not open".into());
    }
    Ok(())
}
