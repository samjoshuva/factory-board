//! Sign in with GitHub, the repo picker, local clones and cloning.

use std::sync::Arc;

use factory_board_engine::auth::{GithubAuthService, GithubAuthStatus, LoginPoll, LoginStart};
use factory_board_engine::ports::GitHub;
use factory_board_engine::{repo_choices, Command, RepoChoice};
use tauri::{AppHandle, Emitter, State};

use super::project::{default_clone_parent, home_dir};
use crate::gh_cli::GhCli;
use crate::host::AppEngine;
use crate::{clone, github_slug, local_repos};

/// The repos the founder can choose from, filtered by `query`. Read-only. It makes up to three
/// GitHub calls, so it asks the adapter without holding the engine.
#[tauri::command]
pub async fn list_repos(github: State<'_, Arc<dyn GitHub>>, query: Option<String>) -> Result<Vec<RepoChoice>, String> {
    let github = (*github).clone();
    tauri::async_runtime::spawn_blocking(move || {
        repo_choices(github.as_ref(), query.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Clones of `full_name` already on this computer: a bounded, read-only look at the usual
/// project folders, matching each repo's origin.
#[tauri::command]
pub async fn find_local_clones(full_name: String) -> Result<Vec<local_repos::LocalClone>, String> {
    let home = home_dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        local_repos::find_clones(&full_name, &local_repos::default_roots(&home), &github_slug)
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Clone, serde::Serialize)]
struct CloneProgress {
    full_name: String,
    stage: String,
    percent: Option<u8>,
}

/// Clone `full_name` into `<dest_parent>/<name>` as the founder, in the background. Progress
/// arrives on `clone-progress`. Refuses a folder that already has files in it. Resolves with the
/// new folder's path.
#[tauri::command]
pub async fn clone_repo(
    app: AppHandle,
    gh: State<'_, Arc<GhCli>>,
    job: State<'_, Arc<clone::CloneJob>>,
    full_name: String,
    dest_parent: Option<String>,
) -> Result<String, String> {
    let (_, name) = clone::valid_slug(&full_name)
        .ok_or_else(|| format!("{full_name} is not a GitHub repo name like owner/name."))?;
    let parent = match dest_parent.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::PathBuf::from(default_clone_parent()?),
    };
    if !parent.is_absolute() {
        return Err("Choose a folder by its full path.".to_string());
    }
    let dest = clone::destination(&parent, name)?;
    std::fs::create_dir_all(&parent).map_err(|e| format!("Could not create {}. {e}", parent.display()))?;
    let cancel = job.begin().ok_or("A clone is already running. Wait for it, or cancel it first.")?;
    let token = gh.token();
    let (job, name_for_events, path) = ((*job).clone(), full_name.clone(), dest.clone());
    let result = tauri::async_runtime::spawn_blocking(move || {
        let outcome = clone::run_clone(&name_for_events, &path, token.as_deref(), &cancel, &mut |stage, percent| {
            let _ = app.emit(
                "clone-progress",
                CloneProgress { full_name: name_for_events.clone(), stage: stage.to_string(), percent },
            );
        });
        job.end();
        outcome
    })
    .await
    .map_err(|e| e.to_string())?;
    result.map(|_| dest.to_string_lossy().into_owned())
}

/// Stop the running clone and remove what it had written.
#[tauri::command]
pub fn cancel_clone(job: State<Arc<clone::CloneJob>>) -> bool {
    job.cancel()
}

/// Who the board acts as on GitHub. Answered from the shared auth service, not the engine, so
/// asking `gh` who it is never holds up the board.
#[tauri::command(async)]
pub fn github_auth_status(auth: State<Arc<GithubAuthService>>) -> GithubAuthStatus {
    auth.status()
}

/// Start Sign in with GitHub: returns the one-time code to type on GitHub.
#[tauri::command(async)]
pub fn github_login_start(auth: State<Arc<GithubAuthService>>) -> Result<LoginStart, String> {
    auth.start().map_err(|e| e.to_string())
}

/// Poll the sign-in once. The network call happens here, outside the engine lock.
#[tauri::command(async)]
pub fn github_login_poll(auth: State<Arc<GithubAuthService>>) -> Result<LoginPoll, String> {
    auth.poll().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn github_login_cancel(auth: State<Arc<GithubAuthService>>) {
    auth.cancel();
}

/// Remove the OAuth token from the Keychain. The gh login is untouched.
#[tauri::command(async)]
pub fn github_sign_out(auth: State<Arc<GithubAuthService>>) -> Result<GithubAuthStatus, String> {
    auth.sign_out().map_err(|e| e.to_string())?;
    Ok(auth.status())
}

/// Save the OAuth App's public client id (empty clears it).
#[tauri::command(async)]
pub fn set_github_client_id(engine: State<AppEngine>, client_id: String) -> Result<(), String> {
    engine.lock()
        .dispatch(Command::SetGithubClientId { client_id })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Start Sign in with dpaperwork: ask the host for a code, and open the page where it is approved.
/// The page comes from the host that was asked, and the shell opens web links only.
#[tauri::command(async)]
pub fn dpaperwork_sign_in_start(
    sign_in: State<Arc<factory_board_engine::sign_in::SourceSignInService>>,
    host: String,
) -> Result<factory_board_engine::sign_in::SignInStart, String> {
    let start = sign_in.start(&host).map_err(|e| e.to_string())?;
    // The page is opened for them; if that fails the code and link are still shown.
    let _ = std::process::Command::new("open").arg(&start.url).status();
    Ok(start)
}

/// Poll the sign-in once. The network call happens here, outside the engine lock.
#[tauri::command(async)]
pub fn dpaperwork_sign_in_poll(
    sign_in: State<Arc<factory_board_engine::sign_in::SourceSignInService>>,
) -> Result<factory_board_engine::sign_in::SignInState, String> {
    sign_in.poll().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn dpaperwork_sign_in_cancel(sign_in: State<Arc<factory_board_engine::sign_in::SourceSignInService>>) {
    sign_in.cancel();
}

/// What a piece of feedback would file, so the person reads it first. Sends nothing.
#[tauri::command(async)]
pub fn feedback_preview(app: tauri::AppHandle, kind: factory_board_engine::feedback::FeedbackKind, message: String) -> Result<factory_board_engine::feedback::FeedbackIssue, String> {
    factory_board_engine::feedback::compose(kind, &message, &app.package_info().version.to_string()).map_err(|e| e.to_string())
}

/// File the feedback as an issue on Factory's repo, as the person's own GitHub sign-in. Runs off
/// the UI thread and without the engine, so nothing waits on GitHub.
#[tauri::command]
pub async fn feedback_send(
    app: tauri::AppHandle,
    github: State<'_, Arc<dyn GitHub>>,
    kind: factory_board_engine::feedback::FeedbackKind,
    message: String,
) -> Result<String, String> {
    let github = github.inner().clone();
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || factory_board_engine::feedback::file(github.as_ref(), kind, &message, &version).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}
