//! Thin Tauri shell. It owns no behaviour: it holds one `Engine`, plugs the real adapters into
//! it, exposes it to the UI (`commands`) and runs its clocks (`sync`, the Orchestrator's wakes).

pub mod agent_sandbox;
pub mod board_mcp;
mod browser;
pub mod claude_runner;
mod clone;
mod commands;
mod dpaperwork;
mod dpaperwork_sign_in;
mod file_store;
pub mod gate_hook;
mod gh_cli;
pub mod card_folders;
pub mod git_worktrees;
mod host;
mod jobs;
mod keychain;
mod local_repos;
#[cfg(unix)]
mod login_path;
mod oauth_http;
mod process_tree;
mod orchestrator;
mod platform;
mod proof_folder;
mod installed_skills;
pub mod repo_files;
mod sync;
mod updates;

use std::sync::Arc;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::Factories;
use tauri::Manager;

use claude_runner::ClaudeRunner;
use file_store::{FileFactoryStore, LocalIssues};
use gh_cli::GhCli;
use git_worktrees::GitWorktrees;
use host::{publish, AppEngine};
use sync::{run_exchange, run_sync_pass, snapshot_of, SyncShared};

pub(crate) fn github_slug(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.strip_prefix("https://github.com/"))
        .or_else(|| url.strip_prefix("http://github.com/"))?;
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    (!owner.is_empty() && !name.is_empty() && parts.next().is_none()).then(|| format!("{owner}/{name}"))
}

pub fn run() {
    // Before any thread: an app opened from Finder cannot find `claude`, `gh` or `bun` without it.
    #[cfg(unix)]
    login_path::adopt();
    // In dev, read the repo-root `.env` (see `.env.example`). Missing is fine, and variables
    // already set in the real environment win. An empty value counts as not set.
    if cfg!(debug_assertions) {
        let _ = dotenvy::from_path("../.env");
        let _ = dotenvy::dotenv();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let mut ports = Fakes::new().ports(0);
            ports.before_build = factory_board_engine::config::BeforeBuild::Hold;
            // The OAuth token lives only in the Keychain; the gh adapter reads it per command.
            // An expiring token is renewed as it is read.
            ports.auth = Arc::new(oauth_http::HttpGitHubAuth::default());
            let tokens: Arc<dyn factory_board_engine::ports::TokenStore> =
                Arc::new(factory_board_engine::auth::RefreshingTokenStore::new(
                    Arc::new(keychain::KeychainTokenStore::new()),
                    ports.auth.clone(),
                    Arc::new(SystemClock),
                ));
            ports.tokens = tokens.clone();
            // Delivery secrets live only in the Keychain too.
            ports.secrets = Arc::new(keychain::KeychainSecretStore);
            ports.sources = Arc::new(dpaperwork::Dpaperwork::default());
            ports.env_client_id = std::env::var(factory_board_engine::auth::CLIENT_ID_ENV).ok();
            let gh = Arc::new(GhCli::new(LocalIssues::new(dir.join("issue-counter")), tokens));
            ports.github = gh.clone();
            app.manage(gh);
            app.manage(Arc::new(clone::CloneJob::default()));
            ports.repo = Arc::new(repo_files::FsRepoFiles);
            ports.installed = Arc::new(installed_skills::FsInstalledSkills::new());
            ports.clock = Arc::new(SystemClock);
            let runner = Arc::new(ClaudeRunner::with_sandbox(agent_sandbox::DockerSandbox::from_env(dir.join("sandboxes"), app.path().resource_dir().ok())));
            ports.agent = runner.clone();
            ports.worktrees = Arc::new(GitWorktrees);
            // Downloaded once into the app data folder; Settings shows and installs it.
            let chrome = Arc::new(browser::ChromeBrowser::new(&dir));
            ports.browser = chrome.clone();
            app.manage(chrome);
            ports.folders = Arc::new(card_folders::FsCardFolders);
            // Proof lives in the app data folder, never in a project repo.
            ports.proof = Arc::new(proof_folder::FsProofFolder::new(dir.join("proof")));
            app.manage(runner);
            // Each Factory's board is saved on its own; a `board.json` from before is read once.
            let mut factories = Factories::new(ports, Arc::new(FileFactoryStore::new(dir.clone())))?;
            let engine = factories.engine_mut();
            app.manage(engine.github_auth());
            app.manage(Arc::new(factory_board_engine::sign_in::SourceSignInService::new(
                Arc::new(dpaperwork_sign_in::HttpSourceSignIn::default()),
                Arc::new(keychain::KeychainSecretStore),
                Arc::new(SystemClock),
                dpaperwork::device().to_string(),
            )));
            let initial = snapshot_of(engine, false);
            app.manage(SyncShared::new(initial));
            app.manage(engine.github());
            // Looks for a newer version at launch and about once a day; the engine is not involved.
            app.manage(updates::Updates::new(&app.package_info().version.to_string(), &dir));
            updates::spawn_clock(app.handle().clone());
            app.manage(AppEngine::new(factories));
            // Pull loop: once a minute, sync if a repo is connected. A failure is recorded in the
            // board (and shown in the sidebar) by the same path as the Sync now button; nothing
            // is retried faster than the interval. The UI hears `sync-status` after every pass.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
                run_sync_pass(&handle, false);
            });
            // Every ten seconds at most: show a Source that takes replies where each card is, and
            // apply what the person answered there.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                for tick in 0u64.. {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    run_exchange(&handle, tick);
                }
            });
            // Every 30 seconds (the first a few seconds after start): announce Cards the engine has
            // newly put in Needs you or Failed (a crash recovery, for one), then wake the
            // Orchestrator if something it should hear about is waiting.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                loop {
                    let notices = handle.state::<AppEngine>().lock().needs_you_events();
                    for e in &notices {
                        publish(&handle, e);
                    }
                    // Work the usage limit held, a Spec's next child, and the Orchestrator: wakes
                    // the app kept from before it closed, or that a turn left behind.
                    jobs::settle(&handle);
                    std::thread::sleep(std::time::Duration::from_secs(30));
                }
            });
            Ok(())
        })
        // Closing the window must not end the agents. On a Mac it hides until the Dock icon is
        // clicked; elsewhere it minimises while work is running. Quit still quits.
        .on_window_event(|window, event| {
            let tauri::WindowEvent::CloseRequested { api, .. } = event else { return };
            if cfg!(target_os = "macos") {
                api.prevent_close();
                let _ = window.hide();
            } else if jobs::working() {
                api.prevent_close();
                let _ = window.minimize();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::board::dispatch,
            commands::factories::factory_dispatch,
            commands::factories::factory_draft,
            commands::factories::factory_draft_setup,
            commands::factories::factory_first_visit,
            commands::factories::factory_draft_owns,
            commands::factories::factories_list,
            commands::factories::factory_preview_bundle,
            commands::factories::factory_export,
            commands::factories::factory_open,
            commands::factories::factory_remove,
            commands::board::add_codebase,
            commands::board::codebases,
            commands::board::merge_in_background,
            commands::board::waits_on,
            commands::board::morning_review,
            commands::board::specs,
            commands::board::as_written_candidates,
            commands::board::kanban,
            commands::board::timeline,
            commands::board::card_page,
            commands::board::activity,
            commands::board::delivery_figures,
            commands::board::proof_text,
            commands::board::proof_bytes,
            commands::project::inspect_repo,
            commands::project::read_config,
            commands::project::check_config,
            commands::project::config_outline_of,
            commands::project::edit_config_text,
            commands::project::check_blueprint,
            commands::project::read_blueprint,
            commands::project::check_blueprint_text,
            commands::project::blueprint_outline,
            commands::project::blueprint_outline_of,
            commands::project::step_change,
            commands::project::checks_change,
            commands::project::step_reshape,
            commands::project::blueprint_templates,
            commands::project::command_approvals,
            commands::project::skills,
            commands::project::orchestrator_instructions,
            commands::project::installed_skills,
            commands::project::open_skill_folder,
            commands::project::secrets,
            commands::project::export_blueprint,
            commands::project::preview_blueprint_import,
            commands::project::default_clone_parent,
            commands::project::choose_folder,
            commands::project::open_in_browser,
            commands::project::open_link,
            commands::github::list_repos,
            commands::github::find_local_clones,
            commands::github::clone_repo,
            commands::github::cancel_clone,
            commands::github::github_auth_status,
            commands::github::github_login_start,
            commands::github::github_login_poll,
            commands::github::github_login_cancel,
            commands::github::github_sign_out,
            commands::github::set_github_client_id,
            commands::browser::browser_status,
            commands::browser::install_browser,
            commands::readiness::project_readiness,
            commands::readiness::try_project,
            commands::readiness::stop_try,
            commands::readiness::start_anyway,
            commands::readiness::ask_for_fix,
            commands::readiness::make_repair_ticket,
            commands::setup::setup_view,
            commands::setup::way_of_working,
            commands::setup::draft_setup,
            commands::setup::stop_setup,
            commands::runs::start_run,
            commands::runs::plan_card,
            commands::runs::run_retro,
            commands::runs::ship_retro_changes,
            commands::runs::run_proving,
            commands::runs::decide_gate,
            commands::runs::stop_run,
            commands::runs::teardown_run,
            orchestrator::wake_orchestrator,
            orchestrator::orchestrator_status,
            orchestrator::orchestrator_agents,
            orchestrator::find_agents,
            sync::sync_status,
            sync::sync_now,
            sync::source_projects,
            commands::github::dpaperwork_sign_in_start,
            commands::github::dpaperwork_sign_in_poll,
            commands::github::dpaperwork_sign_in_cancel,
            commands::github::feedback_preview,
            commands::github::feedback_send,
            sync::exchange_now,
            sync::refresh_sync_status,
            sync::repo_labels,
            sync::import_preview,
            updates::update_status,
            updates::check_for_update,
            updates::install_update,
            updates::decline_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Factory")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                if let Some(window) = _app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });
}

struct SystemClock;

impl factory_board_engine::ports::Clock for SystemClock {
    fn now_unix(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    #[cfg(windows)]
    fn utc_offset_secs(&self) -> i64 {
        platform::utc_offset_secs()
    }

    #[cfg(unix)]
    fn utc_offset_secs(&self) -> i64 {
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .and_then(|o| parse_offset(String::from_utf8_lossy(&o.stdout).trim()))
            .unwrap_or(0)
    }
}

/// `+0530` as seconds.
#[cfg(unix)]
fn parse_offset(z: &str) -> Option<i64> {
    let n: i64 = z.get(1..)?.parse().ok()?;
    let secs = (n / 100) * 3600 + (n % 100) * 60;
    Some(if z.starts_with('-') { -secs } else { secs })
}

#[cfg(test)]
mod inspect_tests {
    use super::github_slug;

    #[test]
    fn reads_the_owner_and_name_from_common_remote_forms() {
        for url in [
            "https://github.com/samjoshuva/factory-board.git\n",
            "git@github.com:samjoshuva/factory-board.git",
            "ssh://git@github.com/samjoshuva/factory-board",
            "https://github.com/samjoshuva/factory-board/",
        ] {
            assert_eq!(github_slug(url).as_deref(), Some("samjoshuva/factory-board"), "{url}");
        }
        assert_eq!(github_slug("https://gitlab.com/a/b.git"), None);
        assert_eq!(github_slug("https://github.com/only-owner"), None);
    }
}
