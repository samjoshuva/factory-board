//! UI proof: before and after screenshots from the project's fixed recipe.
//!
//! The recipe is `[[proof.screenshot]]` in the project file: the page, seed data, viewport (phone
//! width by default), themes (light and dark) and role (Member). Before images are taken on a
//! checkout of the base branch, after images in the card's worktree, each as a PNG kept in the
//! run's proof folder under `ui/`. A base that cannot be captured is reported, never replaced by
//! an invented before. At most [`MAX_PAIRS`] before-and-after pairs are taken per Ticket.

use crate::ports::ScreenshotRequest;
use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::{EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

pub const MAX_PAIRS: usize = 8;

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
            let Some(command) = recipe.capture.clone() else {
                items.push(environment_item(
                    name,
                    format!("The recipe \"{name}\" has no `capture` command, so no screenshot can be taken. Fix: add `capture` (for example a Playwright script that writes a PNG to $FACTORY_SHOT_OUT)."),
                    vec![],
                ));
                all_passed = false;
                continue;
            };
            let request = |theme: &str| ScreenshotRequest {
                scenario: name.clone(),
                url: recipe.url.clone(),
                serve: recipe.serve.clone(),
                seed: recipe.seed.clone(),
                command: command.clone(),
                viewport: recipe.viewport.clone(),
                theme: theme.into(),
                role: recipe.role.clone(),
            };
            // Before: on the base branch, before anything of the card is in play.
            for theme in &taken {
                match ctx.worktrees.capture_screenshot(ctx.worktree, Some(base), &request(theme), ctx.env) {
                    Ok(bytes) if is_png(&bytes) => {
                        files.push(ctx.folder.write(&format!("ui/{slug}-before-{theme}.png"), &bytes)?);
                    }
                    Ok(_) => before_error = Some("the capture command did not write a PNG".into()),
                    Err(e) => {
                        environment |= matches!(e, EngineError::Environment(_));
                        before_error = Some(e.to_string());
                    }
                }
                if before_error.is_some() {
                    break;
                }
            }
            for theme in &taken {
                match ctx.worktrees.capture_screenshot(ctx.worktree, None, &request(theme), ctx.env) {
                    Ok(bytes) if is_png(&bytes) => {
                        files.push(ctx.folder.write(&format!("ui/{slug}-after-{theme}.png"), &bytes)?);
                    }
                    Ok(_) => after_error = Some("the capture command did not write a PNG".into()),
                    Err(e) => {
                        environment |= matches!(e, EngineError::Environment(_));
                        after_error = Some(e.to_string());
                    }
                }
                if after_error.is_some() {
                    break;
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
