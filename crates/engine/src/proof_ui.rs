//! UI proof: before and after screenshots from the project's fixed recipe.
//!
//! The recipe is `[[proof.screenshot]]` in the project file: the page, seed data, viewport (phone
//! width by default), themes (light and dark) and role (Member). Before images are taken on a
//! checkout of the base branch, after images in the card's worktree, each as a PNG kept in the
//! run's proof folder under `ui/`. A base that cannot be captured is reported, never replaced by
//! an invented before. At most [`MAX_PAIRS`] before-and-after pairs are taken per Ticket.

use crate::config::ScreenshotRecipe;
use crate::ports::{BrowserShot, LoginRequest, ScreenshotRequest};
use crate::proof_behaviour::shell_quote;
use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::{EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

pub const MAX_PAIRS: usize = 8;
/// How long the board waits for `ready_url` when the recipe does not say.
const DEFAULT_READY_SECS: u64 = 60;

pub struct UiProof;

fn item(name: &str, status: ResultStatus, summary: String, files: Vec<String>) -> ProofItem {
    let failure = (status == ResultStatus::Failed).then_some(FailureClass::Wrong);
    ProofItem { kind: ProofKind::Ui, name: name.into(), status, summary, files, failure }
}

fn environment_item(name: &str, summary: String, files: Vec<String>) -> ProofItem {
    ProofItem { failure: Some(FailureClass::Environment), ..item(name, ResultStatus::Failed, summary, files) }
}

fn file_slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// What one served or captured round gave: the PNGs made so far, and why it stopped early.
type Shots = (Vec<(String, Vec<u8>)>, Option<EngineError>);

/// Take `themes` of one recipe, on the base branch or in the worktree. A custom `capture`
/// command is run once per theme as it always was; otherwise the app is served once and the
/// board's browser opens it per theme.
fn take(ctx: &ProofContext, recipe: &ScreenshotRecipe, base: Option<&str>, themes: &[&str]) -> Shots {
    let mut shots: Vec<(String, Vec<u8>)> = vec![];
    if let Some(command) = &recipe.capture {
        for theme in themes {
            let request = ScreenshotRequest {
                scenario: recipe.name.clone(),
                url: recipe.url.clone(),
                serve: recipe.serve.clone(),
                seed: recipe.seed.clone(),
                command: command.clone(),
                viewport: recipe.viewport.clone(),
                theme: (*theme).into(),
                role: recipe.role.clone(),
            };
            match ctx.worktrees.capture_screenshot(ctx.worktree, base, &request, ctx.env) {
                Ok(bytes) if is_png(&bytes) => shots.push(((*theme).into(), bytes)),
                Ok(_) => return (shots, Some(EngineError::Invalid("the capture command did not write a PNG".into()))),
                Err(e) => return (shots, Some(e)),
            }
        }
        return (shots, None);
    }
    let sql: Vec<&str> = recipe.login.iter().filter_map(|s| s.sql.as_deref()).collect();
    let login: Vec<LoginRequest> = recipe
        .login
        .iter()
        .filter_map(|s| {
            s.request.as_ref().map(|url| LoginRequest { method: s.method.clone().unwrap_or_else(|| "POST".into()), url: url.clone(), body: s.body.clone() })
        })
        .collect();
    let ready = recipe.ready_url.as_deref().unwrap_or_default();
    let serve = recipe.serve.as_deref().unwrap_or("true");
    let mut stopped = None;
    let served = ctx.worktrees.with_served_app(
        ctx.worktree,
        base,
        serve,
        ready,
        recipe.ready_timeout_secs.unwrap_or(DEFAULT_READY_SECS),
        ctx.env,
        &mut |dir| {
            for statement in &sql {
                let command = format!("psql {{db}} -v ON_ERROR_STOP=1 -c {}", shell_quote(statement));
                let command = crate::runs::expand(&command, ctx.card, ctx.database);
                let out = ctx.worktrees.run_check(dir, &command, ctx.env)?;
                if !out.success {
                    return Err(EngineError::Invalid(format!("a login step failed: {}", out.output.lines().last().unwrap_or("").trim())));
                }
            }
            for theme in themes {
                let shot = BrowserShot { url: recipe.url.clone(), viewport: recipe.viewport.clone(), theme: (*theme).into(), login: login.clone() };
                match ctx.browser.capture(&shot) {
                    Ok(bytes) if is_png(&bytes) => shots.push(((*theme).into(), bytes)),
                    Ok(_) => {
                        stopped = Some(EngineError::Invalid("the browser did not return a PNG".into()));
                        return Ok(());
                    }
                    Err(e) => {
                        stopped = Some(e);
                        return Ok(());
                    }
                }
            }
            Ok(())
        },
    );
    (shots, served.err().or(stopped))
}

impl ProofRunner for UiProof {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }

    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let recipes = &ctx.config.proof.screenshot;
        if recipes.is_empty() {
            return Ok(ProofOutcome {
                items: vec![environment_item(
                    "screenshots",
                    "The plan asks for UI proof but factory.toml has no [[proof.screenshot]] recipe. Fix: add one with `name`, `url` and `capture`.".into(),
                    vec![],
                )],
                evidence: vec![],
            });
        }
        let base = ctx.config.repo.base_branch.as_str();
        let mut items = vec![];
        let mut evidence = vec![];
        let mut pairs = 0;
        let mut ignored: Vec<String> = vec![];
        let mut all_passed = true;

        for recipe in recipes {
            let name = &recipe.name;
            let slug = file_slug(name);
            let mut files = vec![];
            let mut before_error: Option<String> = None;
            let mut after_error: Option<String> = None;
            let mut environment = false;
            let mut taken: Vec<&str> = vec![];
            for theme in &recipe.themes {
                if pairs >= MAX_PAIRS {
                    ignored.push(format!("{name} ({theme})"));
                    continue;
                }
                pairs += 1;
                taken.push(theme);
            }
            if taken.is_empty() {
                continue;
            }
            let browser_path = recipe.capture.is_none() && recipe.ready_url.is_some();
            if recipe.capture.is_none() && !browser_path {
                items.push(environment_item(
                    name,
                    format!("The recipe \"{name}\" has neither a `capture` command nor `serve` with `ready_url`, so no screenshot can be taken. Fix: add `serve` and `ready_url` (the board's browser takes the shot), or a `capture` command that writes a PNG to $FACTORY_SHOT_OUT."),
                    vec![],
                ));
                all_passed = false;
                continue;
            }
            if browser_path && !ctx.browser.status().installed {
                items.push(environment_item(
                    name,
                    "The board's browser is not installed. Fix: Install the browser in Settings, then run Proving again.".into(),
                    vec![],
                ));
                all_passed = false;
                continue;
            }
            // Before: on the base branch, before anything of the card is in play.
            for (place, base_branch, kind) in [("before", Some(base), &mut before_error), ("after", None, &mut after_error)] {
                let (shots, error) = take(ctx, recipe, base_branch, &taken);
                for (theme, bytes) in shots {
                    files.push(ctx.folder.write(&format!("ui/{slug}-{place}-{theme}.png"), &bytes)?);
                }
                if let Some(e) = error {
                    environment |= matches!(e, EngineError::Environment(_));
                    *kind = Some(e.to_string());
                }
            }
            if let Some(e) = after_error {
                all_passed = false;
                let summary = format!("The after screenshot could not be taken: {e}");
                items.push(if environment { environment_item(name, summary, files) } else { item(name, ResultStatus::Failed, summary, files) });
            } else if let Some(e) = before_error {
                // Say so; never invent a before.
                items.push(item(
                    name,
                    ResultStatus::Skipped,
                    format!("The before screenshot could not be captured on {base}: {e}. Only after images are stored."),
                    files,
                ));
            } else {
                items.push(item(
                    name,
                    ResultStatus::Passed,
                    format!("Before and after, {} at {} as {}.", taken.join(" and "), recipe.viewport, recipe.role),
                    files,
                ));
            }
        }
        if !ignored.is_empty() {
            items.push(item(
                "screenshot limit",
                ResultStatus::Skipped,
                format!("At most {MAX_PAIRS} before-and-after pairs are taken per Ticket. Ignored: {}.", ignored.join(", ")),
                vec![],
            ));
        }
        if all_passed && items.iter().all(|i| i.status == ResultStatus::Passed || i.name == "screenshot limit") {
            for recipe in recipes {
                let slug = file_slug(&recipe.name);
                if let Some(link) = items
                    .iter()
                    .find(|i| i.name == recipe.name)
                    .and_then(|i| i.files.iter().find(|f| f.contains(&format!("{slug}-after-"))))
                {
                    evidence.push((Some(recipe.name.clone()), link.clone()));
                }
            }
        }
        Ok(ProofOutcome { items, evidence })
    }
}
