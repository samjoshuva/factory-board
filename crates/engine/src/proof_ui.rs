//! UI proof: before and after screenshots from the project's fixed recipe.
//!
//! The recipe is `[[proof.screenshot]]` in the project file: how to run the app and reach a page,
//! seed data, viewport (phone width by default), themes (light and dark) and role (Member). Which
//! pages are opened is the approved plan's call: a criterion names its page, and the recipe opens
//! that one in place of its own. A plan that names none gets every recipe's own page. Before images are taken on a
//! checkout of the base branch, after images in the card's worktree, each as a PNG kept in the
//! run's proof folder under `ui/`. A base that cannot be captured is reported, never replaced by
//! an invented before. At most [`MAX_PAIRS`] before-and-after pairs are taken per Ticket.

use crate::config::ScreenshotRecipe;
use crate::ports::{Browser, BrowserShot, CommandEnv, LoginRequest, ScreenshotRequest, Worktrees};
use crate::proof_behaviour::shell_quote;
use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::{CriterionPlan, EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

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

/// The path of a page as a plan may name it, or `None` when it is not one: it starts at `/` and
/// cannot lead to another host.
pub(crate) fn page_path(page: &str) -> Option<String> {
    let page = page.trim();
    let plain = page.starts_with('/') && !page.starts_with("//") && !page.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\');
    plain.then(|| page.to_string())
}

/// `http://host` and the path of a recipe's address.
fn split_url(url: &str) -> (&str, &str) {
    let host = url.find("://").map_or(0, |i| i + 3);
    let at = url[host..].find('/').map_or(url.len(), |i| host + i);
    (&url[..at], if at == url.len() { "/" } else { &url[at..] })
}

/// The recipe that shows a criterion and the page it opens there; no page is the recipe's own.
/// `None` when the plan names neither.
fn target<'a>(c: &CriterionPlan, recipes: &'a [ScreenshotRecipe]) -> Option<(&'a ScreenshotRecipe, Option<String>)> {
    let page = c.page.as_deref().and_then(page_path);
    let named = c.recipe.as_ref().and_then(|r| recipes.iter().find(|x| x.name == *r));
    let recipe = named.or_else(|| page.as_ref().and(recipes.first()))?;
    let page = page.filter(|p| p != split_url(&recipe.url).1);
    Some((recipe, page))
}

fn shot_name(recipe: &ScreenshotRecipe, page: Option<&str>) -> String {
    page.map_or_else(|| recipe.name.clone(), |p| format!("{} {p}", recipe.name))
}

/// The name of the screenshot that shows a criterion, as it is in [`ProofOutcome::evidence`].
pub(crate) fn shot_of(c: &CriterionPlan, recipes: &[ScreenshotRecipe]) -> Option<String> {
    target(c, recipes).map(|(recipe, page)| shot_name(recipe, page.as_deref())).or_else(|| c.recipe.clone())
}

/// One page to take before and after, in some themes.
struct Page {
    name: String,
    slug: String,
    url: String,
    themes: Vec<String>,
}

/// The pages to open with a recipe.
fn pages_of(ctx: &ProofContext, recipe: &ScreenshotRecipe) -> Vec<Option<String>> {
    let recipes = &ctx.config.proof.screenshot;
    let wanted: Vec<_> = ctx.criteria.iter().filter(|c| c.proof == ProofKind::Ui).filter_map(|c| target(c, recipes)).collect();
    if wanted.iter().all(|(_, page)| page.is_none()) {
        return vec![None];
    }
    let mut pages = vec![];
    for (_, page) in wanted.into_iter().filter(|(r, _)| r.name == recipe.name) {
        if !pages.contains(&page) {
            pages.push(page);
        }
    }
    pages
}

/// What one page gave on one side: the PNGs made, and why it stopped early.
#[derive(Default)]
struct Taken {
    shots: Vec<(String, Vec<u8>)>,
    error: Option<String>,
    environment: bool,
}

impl Taken {
    fn stop(&mut self, e: &EngineError) {
        self.environment = e.gave_no_result();
        self.error = Some(e.to_string());
    }

    /// Keep a capture's PNG. `false` when there is none, and this page is over.
    fn keep(&mut self, theme: &str, result: Result<Vec<u8>, EngineError>, not_png: &str) -> bool {
        match result {
            Ok(bytes) if is_png(&bytes) => self.shots.push((theme.into(), bytes)),
            Ok(_) => self.stop(&EngineError::Invalid(not_png.into())),
            Err(e) => self.stop(&e),
        }
        self.error.is_none()
    }
}

/// Where a recipe is run, and how its commands are filled in: a card's worktree, or the checkout a
/// waiting plan's proof is tried in.
pub(crate) struct Place<'a> {
    pub worktrees: &'a dyn Worktrees,
    pub browser: &'a dyn Browser,
    pub worktree: &'a str,
    pub env: &'a CommandEnv,
    pub expand: &'a dyn Fn(&str) -> String,
}

/// Why a recipe cannot take a picture whatever the work is, with the fix.
fn unusable(recipe: &ScreenshotRecipe, browser: &dyn Browser) -> Option<String> {
    if recipe.capture.is_some() {
        return None;
    }
    if recipe.ready_url.is_none() {
        return Some(format!("The recipe \"{}\" has neither a `capture` command nor `serve` with `ready_url`, so no screenshot can be taken. Fix: add `serve` and `ready_url` (the board's browser takes the shot), or a `capture` command that writes a PNG to $FACTORY_SHOT_OUT.", recipe.name));
    }
    (!browser.status().installed).then(|| "The board's browser is not installed. Fix: Install the browser in Settings.".to_string())
}

/// Take the recipe's own page once, in its first theme, with nothing kept.
pub(crate) fn try_recipe(at: &Place, recipe: &ScreenshotRecipe) -> Result<(), String> {
    if let Some(why) = unusable(recipe, at.browser) {
        return Err(why);
    }
    let theme = recipe.themes.first().cloned().unwrap_or_else(|| "light".into());
    let page = Page { name: recipe.name.clone(), slug: String::new(), url: (at.expand)(&recipe.url), themes: vec![theme] };
    match take(at, recipe, None, &[page]).remove(0).error {
        Some(e) => Err(format!("{e}. Fix: repair the recipe in the Codebase file, or the script it runs.")),
        None => Ok(()),
    }
}

/// Take a recipe's pages on the base branch or in the worktree, one answer per page. A custom
/// `capture` command is run once per page and theme; otherwise the app is served once and the
/// board's browser opens every page. A page that fails does not stop the others.
fn take(at: &Place, recipe: &ScreenshotRecipe, base: Option<&str>, pages: &[Page]) -> Vec<Taken> {
    let mut all: Vec<Taken> = pages.iter().map(|_| Taken::default()).collect();
    let expand = at.expand;
    if let Some(command) = &recipe.capture {
        for (page, taken) in pages.iter().zip(&mut all) {
            for theme in &page.themes {
                let request = ScreenshotRequest {
                    scenario: page.name.clone(),
                    url: page.url.clone(),
                    serve: recipe.serve.as_deref().map(expand),
                    seed: recipe.seed.clone(),
                    command: command.clone(),
                    viewport: recipe.viewport.clone(),
                    theme: theme.clone(),
                    role: recipe.role.clone(),
                };
                let shot = at.worktrees.capture_screenshot(at.worktree, base, &request, at.env);
                if !taken.keep(theme, shot, "the capture command did not write a PNG") {
                    break;
                }
            }
        }
        return all;
    }
    let sql: Vec<&str> = recipe.login.iter().filter_map(|s| s.sql.as_deref()).collect();
    let login: Vec<LoginRequest> = recipe
        .login
        .iter()
        .filter_map(|s| {
            s.request.as_ref().map(|url| LoginRequest { method: s.method.clone().unwrap_or_else(|| "POST".into()), url: expand(url), body: s.body.clone() })
        })
        .collect();
    let served = at.worktrees.with_served_app(
        at.worktree,
        base,
        &expand(recipe.serve.as_deref().unwrap_or("true")),
        &expand(recipe.ready_url.as_deref().unwrap_or_default()),
        recipe.ready_timeout_secs.unwrap_or(DEFAULT_READY_SECS),
        at.env,
        &mut |dir| {
            for statement in &sql {
                let command = expand(&format!("psql {{db}} -v ON_ERROR_STOP=1 -c {}", shell_quote(statement)));
                let out = at.worktrees.run_check(dir, &command, at.env)?;
                if !out.success {
                    return Err(EngineError::Invalid(format!("a login step failed: {}", out.output.lines().last().unwrap_or("").trim())));
                }
            }
            for (page, taken) in pages.iter().zip(&mut all) {
                for theme in &page.themes {
                    let shot = BrowserShot { url: page.url.clone(), viewport: recipe.viewport.clone(), theme: theme.clone(), login: login.clone() };
                    if !taken.keep(theme, at.browser.capture(&shot), "the browser did not return a PNG") {
                        break;
                    }
                }
            }
            Ok(())
        },
    );
    if let Err(e) = served {
        all.iter_mut().for_each(|t| t.stop(&e));
    }
    all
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
                    "screenshot recipe",
                    "The plan asks for UI proof but the Codebase file has no [[proof.screenshot]] recipe, so the board does not know how to run this app. Fix: add one with `name`, `url`, `serve` and `ready_url`.".into(),
                    vec![],
                )],
                evidence: vec![],
            });
        }
        let base = ctx.config.repo.base_branch.as_str();
        let expand = |text: &str| crate::runs::expand(text, ctx.card, ctx.database);
        let place = Place { worktrees: ctx.worktrees, browser: ctx.browser, worktree: ctx.worktree, env: ctx.env, expand: &expand };
        let mut items: Vec<ProofItem> = vec![];
        let mut evidence = vec![];
        let mut pairs = 0;
        let mut ignored: Vec<String> = vec![];
        let mut slugs: Vec<String> = vec![];

        for recipe in recipes {
            let mut pages: Vec<Page> = vec![];
            for path in pages_of(ctx, recipe) {
                let name = shot_name(recipe, path.as_deref());
                let mut themes = vec![];
                for theme in &recipe.themes {
                    if pairs >= MAX_PAIRS {
                        ignored.push(format!("{name} ({theme})"));
                        continue;
                    }
                    pairs += 1;
                    themes.push(theme.clone());
                }
                if themes.is_empty() {
                    continue;
                }
                // `/a-b` and `/a/b` make the same file name, and one must not replace the other.
                let mut slug = file_slug(&name);
                while slugs.contains(&slug) {
                    slug.push_str("-2");
                }
                slugs.push(slug.clone());
                let url = path.map_or_else(|| recipe.url.clone(), |p| format!("{}{p}", split_url(&recipe.url).0));
                pages.push(Page { name, slug, url: crate::runs::expand(&url, ctx.card, ctx.database), themes });
            }
            if pages.is_empty() {
                continue;
            }
            let name = &recipe.name;
            if let Some(why) = unusable(recipe, ctx.browser) {
                items.push(environment_item(name, why, vec![]));
                continue;
            }
            // Before: on the base branch, before anything of the card is in play.
            let before = take(&place, recipe, Some(base), &pages);
            let after = take(&place, recipe, None, &pages);
            for ((page, before), after) in pages.iter().zip(before).zip(after) {
                let mut files = vec![];
                for (place, taken) in [("before", &before), ("after", &after)] {
                    for (theme, bytes) in &taken.shots {
                        files.push(ctx.folder.write(&format!("ui/{}-{place}-{theme}.png", page.slug), bytes)?);
                    }
                }
                let name = &page.name;
                let unreachable = |t: &Taken| t.error.as_deref().is_some_and(crate::services::says_unreachable);
                items.push(match (&before.error, &after.error) {
                    (_, Some(e)) if unreachable(&before) && unreachable(&after) => environment_item(
                        "service",
                        format!("The app could not reach a service it needs, with or without the change: {e}. {}", crate::services::unreachable_fix(ctx.config)),
                        files,
                    ),
                    // It cannot be taken without the change either, so the change did not break it.
                    (Some(_), Some(e)) => environment_item(
                        name,
                        format!("No screenshot could be taken, with or without the change: {e}. Fix: repair the recipe \"{}\" in the Codebase file, or the script it runs.", recipe.name),
                        files,
                    ),
                    (_, Some(e)) => {
                        let summary = format!("The after screenshot could not be taken: {e}");
                        if after.environment { environment_item(name, summary, files) } else { item(name, ResultStatus::Failed, summary, files) }
                    }
                    // Say so; never invent a before.
                    (Some(e), None) => item(
                        name,
                        ResultStatus::Skipped,
                        format!("The before screenshot could not be captured on {base}: {e}. Only after images are stored."),
                        files,
                    ),
                    (None, None) => {
                        if let Some(link) = files.iter().find(|f| f.contains("-after-")) {
                            evidence.push((Some(name.clone()), link.clone()));
                        }
                        item(
                            name,
                            ResultStatus::Passed,
                            format!("Before and after, {} at {} as {}.", page.themes.join(" and "), recipe.viewport, recipe.role),
                            files,
                        )
                    }
                });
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
        Ok(ProofOutcome { items, evidence })
    }
}
