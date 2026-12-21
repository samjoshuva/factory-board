use std::sync::Arc;

use crate::config::{self, ProjectConfig};
use crate::approval::Hold;
use crate::placement::Stage;
use crate::connect;
use crate::blueprint::{self, BlueprintFile};
use crate::{ConfigFile, FailRoute, PhaseSummary, BlueprintOutline, BlueprintSummary};
use crate::ports::{AgentRunner, Clock, GitHub, ProofFolder, RepoFiles, Store, Worktrees};
use crate::gates::{DeniedAction, Gate, Grant};
use crate::{
    AsWrittenCandidate, BoardState, BodyChoice, Card, CardId, CardKind, CardPage, Command, Criterion, CriterionProgress, CriterionState,
    EngineError, Event, GateDecision, IssueMirror, IssueState, Kanban, KanbanColumn, MorningReview, Mover, Phase,
    PlanState, RunState, RunSummary, SpecProgress, Status, TimelineEntry, TimelineKind, Write,
};

/// The injected adapters.
#[derive(Clone)]
pub struct Ports {
    pub agent: Arc<dyn AgentRunner>,
    pub github: Arc<dyn GitHub>,
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub proof: Arc<dyn ProofFolder>,
    pub repo: Arc<dyn RepoFiles>,
    /// The skills installed on this machine, which can be copied into a Project.
    pub installed: Arc<dyn crate::ports::InstalledSkills>,
    pub worktrees: Arc<dyn Worktrees>,
    /// The board's own headless browser (UI proof without a capture command).
    pub browser: Arc<dyn crate::ports::Browser>,
    /// The folders a Project without Git gives its Cards.
    pub folders: Arc<dyn crate::ports::CardFolders>,
    /// GitHub OAuth Device Flow (Sign in with GitHub).
    pub auth: Arc<dyn crate::ports::GitHubAuth>,
    /// Where the OAuth token is kept. Only the shell's adapters and the auth service touch it.
    pub tokens: Arc<dyn crate::ports::TokenStore>,
    /// Where the secrets delivery commands need are kept (the OS keychain).
    pub secrets: Arc<dyn crate::ports::SecretStore>,
    /// Opens a Source other than the code host's issues (dpaperwork).
    pub sources: Arc<dyn crate::ports::SourceConnector>,
    /// The OAuth App client id from `FACTORY_BOARD_GITHUB_CLIENT_ID`, read by the shell.
    pub env_client_id: Option<String>,
    /// What a Project does about Readiness when its file says nothing: the app holds a Card for
    /// what is not ready (`Hold`), and the fakes hold nothing, so a test asks for it.
    pub before_build: crate::config::BeforeBuild,
}

/// What [`Engine::new_card`] came to.
pub(crate) enum NewCard {
    Made(CardId, crate::CardOrigin),
    SameName(crate::ports::SourceItem),
}

pub struct Engine {
    pub(crate) ports: Ports,
    pub(crate) state: BoardState,
    /// Proof runners by kind: see `proving.rs`.
    pub(crate) proof_runners: Vec<Arc<dyn crate::ProofRunner>>,
    /// The Source opened with its token, so saving the board does not read the keychain again.
    pub(crate) opened: std::sync::Mutex<Option<(crate::SourceChoice, Arc<dyn crate::ports::Source>)>>,
    /// Whether the GitHub adapter has been pointed at the saved repo in this run.
    connected: bool,
    /// Cards already announced as needing the founder (see `recovery.rs`).
    pub(crate) notified: std::collections::BTreeSet<CardId>,
    /// Cards whose pull request is being pushed right now, with no engine held: no run may start
    /// on them until it is recorded.
    pub(crate) sending_pr: std::collections::BTreeSet<CardId>,
    /// A try of the Project is running as a Job, so no second one is made.
    pub(crate) readiness_running: bool,
    /// Pull requests whose merge has been asked of GitHub and not answered.
    pub(crate) merging: std::collections::BTreeSet<CardId>,
    /// A person stopped the try: held Cards do not start another by themselves.
    pub(crate) readiness_stopped: bool,
    /// The try that is running: when it began, its stop flag and where it is at.
    pub(crate) trying: Option<(u64, std::sync::Arc<std::sync::atomic::AtomicBool>, std::sync::Arc<crate::readiness::TryProgress>)>,
    auth: Arc<crate::auth::GithubAuthService>,
    /// The project folder the last command named, for reading the blueprint file when no command
    /// is at hand (a sync). Not saved.
    pub(crate) project_folder: Option<String>,
    /// The home of the Factory this engine serves (`.factory/` is there). Not saved.
    pub(crate) factory_home: Option<String>,
    /// Workers the Orchestrator asked for in this turn, started once the caller takes them.
    pub(crate) workers: std::sync::Mutex<Vec<crate::WorkerStart>>,
}

impl Engine {
    /// Build an engine, loading saved state from the store.
    pub fn new(mut ports: Ports) -> Result<Self, EngineError> {
        ports.repo = Arc::new(crate::old_names::OldNames(ports.repo.clone()));
        let state = ports.store.load()?;
        // Cards already waiting for the founder are old news; ones recovery fails now are new.
        let notified = crate::recovery::attention(&state);
        let auth = Arc::new(crate::auth::GithubAuthService::new(
            ports.auth.clone(),
            ports.tokens.clone(),
            ports.github.clone(),
            ports.clock.clone(),
            ports.env_client_id.clone(),
            state.github.client_id.clone(),
        ));
        // Its Blueprints are read from the folder, so a restart must know it before any command does.
        // The Orchestrator works without anyone opening the Project, so its checkout counts as known:
        // otherwise its Cards would start on the Blueprint as saved and not as the file has it now.
        let project_folder = state.project.as_ref().map(|p| p.folder.clone()).or_else(|| state.orchestrator.repo.clone());
        let mut engine =
            Self { ports, state, proof_runners: crate::proving::builtin_runners(), connected: false, notified, auth, project_folder, factory_home: None, workers: Default::default(), sending_pr: Default::default(), readiness_running: false, merging: Default::default(), readiness_stopped: false, trying: None, opened: Default::default() };
        // A board saved before cards recorded their Blueprint is brought up to date here; it is
        // written back with the next change.
        let mut migrated = engine.state.clone();
        migrated.settle_origins();
        engine.migrate(&mut migrated);
        engine.place_cards(&mut migrated);
        engine.state = migrated;
        engine.recover()?;
        Ok(engine)
    }

    /// The sign-in service. Shared, so the shell can poll GitHub without holding the engine
    /// (a network call under the engine lock would freeze the board).
    pub fn github_auth(&self) -> Arc<crate::auth::GithubAuthService> {
        self.auth.clone()
    }

    /// Who the board acts as on GitHub: the OAuth token when there is one, else the gh login.
    pub fn github_auth_status(&self) -> crate::auth::GithubAuthStatus {
        self.auth.status()
    }

    /// The repos the founder can pick to connect, filtered by `query`. Read-only; no command.
    /// Repos the founder cannot push to are listed but marked not connectable, with the reason
    /// in plain words: the board pushes branches and opens pull requests as the founder.
    pub fn list_repos(&self, query: Option<&str>) -> Result<Vec<crate::RepoChoice>, EngineError> {
        crate::repos::repo_choices(self.ports.github.as_ref(), query)
    }

    /// What opens a Source, shared so a client can list a token's Projects without holding the
    /// engine. Check the address with [`crate::check_address`] first.
    pub fn sources(&self) -> Arc<dyn crate::ports::SourceConnector> {
        self.ports.sources.clone()
    }

    /// The token Sign in with dpaperwork saved for this address, so a client can list the Projects it
    /// opens. It is used inside the shell and never sent to the page.
    pub fn signed_in_token(&self, address: &str) -> Result<String, EngineError> {
        crate::source::signed_in_token(self.ports.secrets.as_ref(), address, "")
    }

    /// The GitHub adapter, shared so a client can list repos without holding the engine
    /// (see [`crate::repo_choices`]).
    pub fn github(&self) -> Arc<dyn GitHub> {
        self.ports.github.clone()
    }

    pub fn state(&self) -> &BoardState {
        &self.state
    }

    /// Whether the Project is a folder without Git, so its Cards run in folders of their own.
    pub(crate) fn is_card_folder_project(&self, project: &str) -> bool {
        self.ports.folders.is_git_repo(project) == Ok(false)
    }

    /// Load and validate a repo's project file. Problems name their line and the fix.
    pub fn project_config(&self, repo: &str) -> Result<ProjectConfig, EngineError> {
        let own = config::find(self.ports.repo.as_ref(), repo)?.map(|f| f.text);
        // A folder that is not a Git repository needs no project file: there is no branch,
        // merge or worktree for it to describe.
        if own.is_none() && self.is_card_folder_project(repo) {
            return config::parse("[repo]\nbase_branch = \"main\"\n").map_err(|p| EngineError::Invalid(config::describe(&p)));
        }
        let text = own.ok_or_else(|| {
            EngineError::Invalid(format!(
                "The Codebase file ({}) is missing from this repo. Fix: run the connect wizard to draft one, or create it by hand.",
                config::CONFIG_FILE
            ))
        })?;
        config::parse(&text).map_err(|p| EngineError::Invalid(config::describe(&p)))
    }

    /// The repo's `blueprint.toml`, or the built-in default when it has none. An invalid file, or
    /// one asking for what the board cannot do yet, is an error that says what to change.
    pub fn project_blueprints(&self, repo: &str) -> Result<BlueprintFile, EngineError> {
        let own = self.read_blueprint_text(repo)?;
        let text = own.as_deref().unwrap_or(blueprint::DEFAULT_BLUEPRINT);
        let file = blueprint::parse(text).map_err(|p| EngineError::Invalid(p.join("\n")))?;
        let problems = blueprint::not_runnable(&file);
        if problems.is_empty() {
            Ok(file)
        } else {
            Err(EngineError::Invalid(problems.join("\n")))
        }
    }

    /// What is wrong with the repo's `blueprint.toml`, so it can be shown before a run needs it.
    pub fn blueprint_problem(&self, repo: &str) -> Option<String> {
        self.project_blueprints(repo).err().map(|e| e.to_string())
    }

    /// The Project's Blueprints as a list of phases. Reads the file the board runs and writes
    /// nothing. A file that cannot be read lists no Blueprints; one the board cannot run lists them
    /// and the problems.
    pub fn blueprint_outline(&self, repo: &str) -> BlueprintOutline {
        let own = self.read_blueprint_text(repo).ok().flatten();
        let on_disk = own.is_some();
        let mut out = self.blueprint_outline_in(repo, own.as_deref().unwrap_or(blueprint::DEFAULT_BLUEPRINT));
        out.on_disk = on_disk;
        out
    }

    /// The list for text the editor holds, with a problem on each phase that names a skill the
    /// Project does not have or that cannot be used.
    pub fn blueprint_outline_in(&self, repo: &str, text: &str) -> BlueprintOutline {
        let mut out = self.blueprint_outline_of(text);
        for w in &mut out.blueprints {
            for p in &mut w.phases {
                let blockers = self.skill_blockers(repo, &p.skills);
                p.problems.extend(blockers);
            }
        }
        out
    }

    /// The same list for text the editor holds, saved or not. Problems sit on the phase they are
    /// about (`PhaseSummary::problems`); the rest are `file_problems`.
    pub fn blueprint_outline_of(&self, text: &str) -> BlueprintOutline {
        let (file, problems) = match blueprint::read(text) {
            Err(problems) => {
                return BlueprintOutline { on_disk: true, blueprints: vec![], file_problems: problems.clone(), problems }
            }
            Ok(read) => read,
        };
        let mut rest = problems.clone();
        let blueprints = file
            .blueprints
            .iter()
            .map(|(name, w)| (name, w, blueprint::stuck_phases(w)))
            .map(|(name, w, stuck)| BlueprintSummary {
                name: name.clone(),
                is_default: *name == file.default,
                labels: w.labels.clone(),
                base: w.base.clone(),
                diagram: crate::diagram::of(w),
                phases: w
                    .phases
                    .iter()
                    .enumerate()
                    .map(|(at, p)| {
                        let prefix = format!("blueprint \"{name}\", phase \"{}\": ", p.name);
                        let mut mine: Vec<String> =
                            problems.iter().filter_map(|x| x.strip_prefix(&prefix)).map(str::to_string).collect();
                        rest.retain(|x| !x.starts_with(&prefix));
                        // Said once for the whole Blueprint too; beside the phase it names the paths.
                        if stuck.contains(&at) {
                            let to: Vec<String> = w.paths_from(at).iter().filter_map(|path| match path.to {
                                blueprint::PathTo::Phase(i) => Some(format!("\"{}\"", w.phases[i].name)),
                                blueprint::PathTo::Done | blueprint::PathTo::Finished => None,
                            }).collect();
                            mine.push(format!("there is no way to Done: the paths from here to {} only lead round. Fix: give one of them a path that leads on.", to.join(" and ")));
                        }
                        PhaseSummary {
                            name: p.name.clone(),
                            step: p.step,
                            waits: p.waits(),
                            on_fail: p.on_fail.as_ref().map(|f| FailRoute { back_to: f.back_to.clone(), retries: f.retries }),
                            skills: p.skills.clone(),
                            tools: p.tools.clone(),
                            prompt: p.prompt.clone(),
                            goal: if p.step == crate::blueprint::StepType::Agent { p.goal.clone().or_else(|| p.prompt.clone()) } else { None },
                            done_when: p.done_when.clone(),
                            file: p.file.clone(),
                            paths: p.paths.clone(),
                            approved: p.approved.clone(),
                            changes: p.changes.clone(),
                            question: p.question.clone(),
                            review: p.review,
                            commands: p.commands.clone(),
                            checklist: p.checklist.clone(),
                            project_checks: p.project_checks,
                            judge_criteria: p.judge_criteria,
                            pull_request: p.pull_request,
                            save_to_folder: p.save_to_folder,
                            changed: w
                                .base
                                .as_ref()
                                .and_then(|b| file.blueprints.get(b))
                                .and_then(|b| b.phase(&p.name))
                                .map(|b| p.differences(b))
                                .unwrap_or_default(),
                            problems: mine,
                        }
                    })
                    .collect(),
            })
            .collect();
        BlueprintOutline { on_disk: true, blueprints, problems, file_problems: rest }
    }

    /// The built-in Templates with their phases, to show before anything is written.
    pub fn blueprint_templates(&self) -> Vec<crate::TemplateSummary> {
        crate::templates::ALL
            .iter()
            .map(|t| (t, self.blueprint_outline_of(t.text).blueprints.into_iter().next()))
            .map(|(t, flow)| crate::TemplateSummary {
                id: t.id.into(),
                name: t.name.into(),
                summary: t.summary.into(),
                skills: t.skills.iter().map(|s| s.name.to_string()).collect(),
                diagram: flow.as_ref().map(|w| w.diagram.clone()).unwrap_or_default(),
                phases: flow.map(|w| w.phases).unwrap_or_default(),
            })
            .collect()
    }

    /// The blueprint file as it is on disk (`on_disk`), or the built-in one for a repo with none.
    pub fn blueprint_source(&self, repo: &str) -> Result<ConfigFile, EngineError> {
        let path: String = self.blueprint_path(repo).into();
        Ok(match self.read_blueprint_text(repo)? {
            Some(text) => ConfigFile { text, on_disk: true, path, ignored: None },
            None => ConfigFile { text: blueprint::DEFAULT_BLUEPRINT.into(), on_disk: false, path, ignored: None },
        })
    }

    /// The blueprint file as it would be with one step added or changed, to read before it is
    /// saved with `SaveBlueprint`. Refused, with the reason, when the board could not run it.
    pub fn step_change(&self, repo: &str, edit: &crate::StepEdit) -> Result<crate::StepChange, EngineError> {
        let before = self.read_blueprint_text(repo)?;
        let after = crate::step_edit::apply(before.as_deref().unwrap_or(blueprint::DEFAULT_BLUEPRINT), edit).map_err(EngineError::Invalid)?;
        let problems = self.blueprint_text_problems(&after);
        if !problems.is_empty() {
            return Err(EngineError::Invalid(problems.join("\n")));
        }
        Ok(crate::StepChange { before, after })
    }

    /// The blueprint file as it would be with a step moved or taken out, to read before it is saved.
    pub fn step_reshape(&self, repo: &str, blueprint: &str, step: &str, how: crate::StepMove) -> Result<crate::StepChange, EngineError> {
        let before = self.read_blueprint_text(repo)?;
        let after = crate::step_edit::reshape(before.as_deref().unwrap_or(blueprint::DEFAULT_BLUEPRINT), blueprint, step, how).map_err(EngineError::Invalid)?;
        let problems = self.blueprint_text_problems(&after);
        if !problems.is_empty() {
            return Err(EngineError::Invalid(problems.join("\n")));
        }
        Ok(crate::StepChange { before, after })
    }

    /// Everything that would stop this text running as a blueprint file; empty when it can be saved.
    pub fn blueprint_text_problems(&self, text: &str) -> Vec<String> {
        match blueprint::parse(text) {
            Ok(file) => blueprint::not_runnable(&file),
            Err(problems) => problems,
        }
    }

    /// The project file as it is on disk (`on_disk`), or a draft for a repo that has none.
    pub fn config_file(&self, repo: &str) -> Result<ConfigFile, EngineError> {
        Ok(match config::find(self.ports.repo.as_ref(), repo)? {
            Some(f) => ConfigFile { text: f.text, on_disk: true, path: f.path.into(), ignored: f.ignored.map(|old| ignored_note(old, f.path)) },
            None => ConfigFile {
                text: connect::draft(self.ports.repo.as_ref(), repo, &self.main_branch(repo))?.text,
                on_disk: false,
                path: config::CONFIG_FILE.into(),
                ignored: None,
            },
        })
    }

    /// Every problem in a project file's text, in plain words; empty when it can be saved.
    pub fn config_problems(&self, text: &str) -> Vec<String> {
        config::parse(text).err().unwrap_or_default().iter().map(ToString::to_string).collect()
    }

    /// A project file's text as form fields, saved or not.
    pub fn config_outline_of(&self, text: &str) -> crate::ConfigOutline {
        crate::config_edit::outline(text)
    }

    /// The text with one setting changed; the reason when it cannot be.
    pub fn edit_config_text(&self, text: &str, change: &crate::ConfigChange) -> Result<String, String> {
        crate::config_edit::edit(text, change)
    }

    /// The Morning review queue, derived from the board. Status wins over phase.
    pub fn morning_review(&self) -> MorningReview {
        let mut review = MorningReview::default();
        for card in self.state.cards.iter().filter(|c| c.kind != CardKind::Spec) {
            let group = match (card.status, self.state.stage_of(card)) {
                (Status::NeedsYou, _) | (Status::Idle, Stage::Task) => &mut review.needs_you,
                (Status::Failed, _) => &mut review.failed,
                (Status::Running, _) => &mut review.running,
                (Status::Idle, Stage::Inbox) => &mut review.inbox_ideas,
                (Status::Idle, Stage::Queued) => &mut review.ready,
                (Status::Idle, Stage::Review) => &mut review.in_review,
                _ => continue,
            };
            group.push(card.clone());
        }
        let order = &self.state.waiting_order;
        let listed = [&review.needs_you, &review.failed, &review.inbox_ideas, &review.ready, &review.running, &review.in_review];
        review.since = listed.iter().flat_map(|g| g.iter()).map(|c| (c.id, self.since_of(c))).collect();
        review.questions = self.founder_questions();
        review.ready.sort_by_key(|c| order.iter().position(|id| *id == c.id).unwrap_or(usize::MAX));
        review
    }

    /// The Kanban view: Inbox, the Blueprint's phases, then Done. A card waiting to start is in
    /// its phase's column, after the running ones, in the order it will start. Specs are not
    /// cards in a column.
    pub fn kanban(&self) -> Kanban {
        self.kanban_of("")
    }

    /// The Kanban of the Blueprint called `blueprint`, with only its own cards; the default
    /// Blueprint's when there is none of that name. A card the board cannot place (its labels match
    /// two Blueprints) shows in every Blueprint's Inbox.
    pub fn kanban_of(&self, blueprint: &str) -> Kanban {
        let default = self.default_flow_name();
        let mut blueprints: Vec<String> = self.state.blueprints.keys().filter(|n| **n != default).cloned().collect();
        blueprints.insert(0, default.clone());
        let name = if blueprints.iter().any(|n| n == blueprint) { blueprint.to_string() } else { default };
        let conflicts = self.label_conflicts();
        let all = || self.state.cards.iter().filter(|c| c.kind != CardKind::Spec);
        let mine = |c: &Card| self.flow_name_of(c.id) == name || conflicts.iter().any(|x| x.card == c.id);
        let cards = || all().filter(|c| mine(c));
        let defs = self.column_defs_for(&name);
        let queue = crate::plans::ordered_waiting(&self.state);
        let columns = defs
            .iter()
            .enumerate()
            .map(|(i, def)| {
                let here = |c: &&Card| self.column_of(&defs, c) == i;
                let queued = |c: &Card| self.state.stage_of(c) == Stage::Queued;
                let mut cards: Vec<Card> = cards().filter(here).filter(|c| !queued(c)).cloned().collect();
                let waiting: Vec<Card> = queue.iter().filter(|c| here(&c) && queued(c) && mine(c)).cloned().collect();
                let waiting_ids = waiting.iter().map(|c| c.id).collect();
                cards.extend(waiting);
                KanbanColumn { name: def.name.clone(), step: def.step, plan: def.plan, waiting_for: def.waiting_for.clone(), phase: Phase::new(def.name.clone()), cards, waiting: waiting_ids }
            })
            .collect();
        let need_you = all().filter(|c| c.status == Status::NeedsYou || self.state.stage_of(c) == Stage::Task).count();
        let since = all().map(|c| (c.id, self.since_of(c))).collect();
        let carries = self.state.carries.clone();
        let codebases = self.state.cards.iter().filter_map(|c| Some((c.id, self.card_codebase(c.id)?.name))).collect();
        Kanban { since, blueprint: name, blueprints, columns, carries, need_you, conflicts, usage: self.usage_view(), codebases }
    }

    /// A card's timeline, oldest first.
    pub fn timeline(&self, card: CardId) -> &[TimelineEntry] {
        self.state.timelines.get(&card).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Everything the card page shows for one card.
    pub fn card_page(&self, card: CardId) -> Result<CardPage, EngineError> {
        let c = self.state.cards.iter().find(|c| c.id == card).ok_or_else(|| Self::no_card(card))?;
        let body = self.state.github.issues.get(&card).map(|m| m.body.as_str()).unwrap_or("");
        let progress = self.state.criteria.get(&card);
        let criteria = parse_criteria(body)
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let number = i as u32 + 1;
                let p = progress.and_then(|p| p.get(&number)).cloned().unwrap_or_default();
                Criterion { number, text, state: p.state, evidence: p.evidence }
            })
            .collect();
        let carries = self
            .state
            .carries
            .get(&card)
            .map(|ids| ids.iter().filter_map(|id| self.state.cards.iter().find(|c| c.id == *id).cloned()).collect())
            .unwrap_or_default();
        Ok(CardPage {
            card: c.clone(),
            codebase: self.card_codebase(card),
            knowledge: self.card_knowledge(card),
            plan_codebase: self.plan_codebase_view(card),
            diagram: self.state.flow_of(c).map(|flow| crate::CardDiagram {
                blueprint: self.flow_name_of(card),
                diagram: crate::diagram::of(flow),
                route: crate::diagram::route(flow, c, self.timeline(card)),
            }),
            moves: self.move_options(c),
            since: self.since_of(c),
            body: body.to_string(),
            // A Review card's address is its pull request's, which the page shows on its own.
            issue_url: match self.state.pull_requests.contains_key(&card) {
                true => None,
                false => c.origin.url.clone(),
            },
            criteria,
            timeline: self.state.timelines.get(&card).cloned().unwrap_or_default(),
            pending_comments: self.pending_comments(card),
            questions: self.card_questions(card),
            questions_for_founder: self.card_questions(card).into_iter().filter(|q| q.to == crate::Addressee::Founder && q.open()).collect(),
            questions_earlier: self
                .card_questions(card)
                .into_iter()
                .filter(|q| !(q.to == crate::Addressee::Founder && q.open()) && !q.withdrawn && !(q.from == crate::Asker::Worker && q.passed && q.answer.is_none()))
                .collect(),
            carries,
            lapse: self.state.github.lapsed.get(&card).cloned(),
            result: self.state.github.results.get(&card).cloned(),
            stops: self.card_stops(card),
            pending_approval: self.state.gates.get(&card).and_then(|g| g.pending.clone()),
            // A Review card shows the badge of everything its Tickets touch.
            gated_paths: match crate::pr::pull_request_of(&self.state, card).filter(|p| p.number == card) {
                Some(pr) => crate::merge::gated_paths_of(&self.state, &pr.tickets),
                None => self.state.runs.get(&card).map(|r| r.gated_paths.clone()).unwrap_or_default(),
            },
            merge_gate_approved: match self.state.pull_requests.get(&card) {
                Some(pr) => crate::merge::gate_approved(&self.state, card, &pr.tickets),
                None => crate::merge::gate_approved(&self.state, card, &[card]),
            },
            plan: self.state.plans.get(&card).cloned(),
            run: self.state.runs.get(&card).map(|r| {
                let has_worktree = r.worktree.is_some();
                RunSummary {
                    state: r.state,
                    resumable: has_worktree && r.session_id.is_some(),
                    has_worktree,
                    discardable: has_worktree
                        && r.state != RunState::Running
                        && self.state.project.as_ref().is_none_or(|p| p.git),
                    reason: r.reason.clone(),
                    skills: r.skills.clone(),
                    brief: r.brief.clone(),
                }
            }),
            proving: self.state.proving.get(&card).cloned().map(|mut record| {
                for run in &mut record.runs {
                    let bar = crate::judge::review_override_bar(&self.state, card, run.number);
                    if let Some(review) = &mut run.review {
                        review.can_override = bar.is_none();
                        review.override_in = match bar {
                            Some(crate::judge::OverrideBar::MoveTo(phase)) => Some(phase),
                            _ => None,
                        };
                    }
                }
                record
            }),
            pull_request: crate::pr::pull_request_of(&self.state, card).cloned(),
            retro: self.state.retros.get(&card).cloned(),
            blueprint_update: self.blueprint_update(c),
            task: self.person_task(c),
            approval_question: self.approval_question(c),
            waiting_for: self.waiting_for(c),
            save_delivery: self.save_delivery_of(c),
            local_merge: self.state.merges_locally(c),
            conflicted: self.conflicted(card),
            auto_merge: self.state.auto_merge_of(card).cloned(),
            merging: self.state.pull_requests.values().any(|p| (p.number == card || p.tickets.contains(&card)) && self.merging.contains(&p.number)),
            proof_files: self.phase_proof_files(c),
            versions: match (&self.state.project, self.state.runs.get(&card).and_then(|r| r.worktree.as_deref())) {
                (Some(p), Some(folder)) if !p.git => self.ports.folders.versions(folder).unwrap_or_default(),
                _ => vec![],
            },
        })
    }

    /// Comments on a card that no agent run has taken yet, oldest first. The agent runner
    /// reads this when it starts and dispatches `MarkCommentsDelivered` once it has them.
    pub fn pending_comments(&self, card: CardId) -> Vec<TimelineEntry> {
        self.state
            .timelines
            .get(&card)
            .map(|t| t.iter().filter(|e| e.kind == TimelineKind::Comment && !e.delivered).cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn no_card(card: CardId) -> EngineError {
        EngineError::Invalid(format!("card #{card} is not on the board. Fix: sync, then open a card from the board."))
    }

    /// Save `next`, then make it the board. A failed save leaves the board as it was.
    pub(crate) fn commit(&mut self, mut next: BoardState) -> Result<(), EngineError> {
        self.drop_stale_questions(&mut next);
        next.settle_origins();
        self.place_cards(&mut next);
        if !next.spec_runs.is_empty() {
            self.follow_specs(&mut next);
            self.place_cards(&mut next);
            // A landed child frees the siblings it blocked.
            Self::refresh_derived(&mut next);
        }
        next.drop_stale_holds();
        self.stamp_since(&mut next);
        self.open_auto_merges(&mut next);
        next.record_stops(self.ports.clock.now_unix());
        self.push_issue_states(&mut next);
        self.write_results(&mut next);
        crate::sync::drop_local_writes(&mut next);
        self.ports.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    /// Note the time for every card whose phase or status is not what it was.
    fn stamp_since(&self, next: &mut BoardState) {
        let now = self.ports.clock.now_unix();
        let old: std::collections::BTreeMap<_, _> = self.state.cards.iter().map(|c| (c.id, (&c.phase, c.waiting, c.status))).collect();
        for c in &next.cards {
            if old.get(&c.id) != Some(&(&c.phase, c.waiting, c.status)) {
                next.since.insert(c.id, now);
            }
        }
        next.since.retain(|id, _| next.cards.iter().any(|c| c.id == *id));
    }

    /// When the card entered its current phase and status; its creation when never noted.
    pub(crate) fn since_of(&self, card: &Card) -> u64 {
        self.state.since.get(&card.id).copied().unwrap_or(card.created_at)
    }

    pub(crate) fn record(&self, next: &mut BoardState, card: CardId, kind: TimelineKind, text: impl Into<String>) {
        let at = self.ports.clock.now_unix();
        let text = next.name_cards(&text.into());
        next.timelines.entry(card).or_default().push(TimelineEntry { at, kind, text, delivered: false });
    }

    /// The id and origin of a card about to be made: an issue of the connected repo, or a card
    /// of the board's own.
    pub(crate) fn new_card_key(&mut self, next: &mut BoardState, title: &str) -> Result<(CardId, crate::CardOrigin), EngineError> {
        match self.new_card(next, title, "", None, true)? {
            NewCard::Made(id, origin) => Ok((id, origin)),
            NewCard::SameName(item) => Err(EngineError::Source(format!("{} already exists.", item.label))),
        }
    }

    /// The same, saying so when the Source already has an open item of that name.
    pub(crate) fn new_card(
        &mut self,
        next: &mut BoardState,
        title: &str,
        text: &str,
        parent: Option<CardId>,
        even_if_same_name: bool,
    ) -> Result<NewCard, EngineError> {
        let local = |next: &mut BoardState| {
            let (id, n) = next.next_local();
            next.github.local_cards.push(id);
            (id, crate::origin::board_origin(n))
        };
        let Some(source) = self.source()?.filter(|s| s.info().capabilities.create) else {
            let (id, origin) = local(next);
            return Ok(NewCard::Made(id, origin));
        };
        let info = source.info();
        if info.kind == crate::GITHUB_SOURCE {
            self.ensure_connected(next)?;
        }
        let new = next.new_item(title, text, parent, even_if_same_name);
        let item = match source.create(&new) {
            Ok(crate::ports::Created::Made(item)) => item,
            Ok(crate::ports::Created::SameName(item)) => return Ok(NewCard::SameName(item)),
            // GitHub numbers the card, so it cannot wait; elsewhere it is kept and sent later.
            Err(e) if info.kind == crate::GITHUB_SOURCE => return Err(e),
            Err(_) => {
                let (id, origin) = local(next);
                next.github.outbox.push(Write::Create { issue: id, even_if_same_name });
                return Ok(NewCard::Made(id, origin));
            }
        };
        let id = next.id_for(info.kind, &item.key)?;
        next.github.issues.insert(id, IssueMirror { database_id: item.reference, ..Default::default() });
        if info.kind != crate::GITHUB_SOURCE {
            next.github.made_here.insert(id);
        }
        Ok(NewCard::Made(id, crate::sync::origin_of(info.kind, &item, next.github.repo.as_deref())))
    }

    /// Capture a thought as a card in the Inbox.
    fn capture(&mut self, next: &mut BoardState, title: &str, even_if_same_name: bool) -> Result<Vec<Event>, EngineError> {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(EngineError::Invalid("an idea needs a title".into()));
        }
        let (id, origin) = match self.new_card(next, &title, "", None, even_if_same_name)? {
            NewCard::Made(id, origin) => (id, origin),
            NewCard::SameName(item) => {
                return Ok(vec![Event::SameNameFound { title, key: item.key, label: item.label }]);
            }
        };
        let card = Card {
            id,
            title,
            phase: Phase::inbox(),
            waiting: false,
            status: Status::Idle,
            kind: CardKind::Idea,
            created_at: self.ports.clock.now_unix(),
            origin,
        };
        next.cards.push(card.clone());
        self.record(next, id, TimelineKind::Captured, "Captured as an idea");
        Ok(vec![Event::CardCaptured { card }])
    }

    /// A person's task or a wait with a choice of paths is left by moving the card.
    fn pick_first(state: &BoardState, c: &Card) -> EngineError {
        EngineError::Invalid(format!(
            "{} can lead to {}. Fix: move card #{} to the one that fits.",
            c.phase,
            state.choice_words(c),
            c.id
        ))
    }

    /// End the wait `c` is in: it moves to the next phase. `file` is the file that appeared, none
    /// when a person marked it done.
    fn end_wait(&mut self, next: &mut BoardState, c: &Card, file: Option<String>) -> Result<Vec<Event>, EngineError> {
        if next.stage_of(c) != Stage::Wait {
            return Err(EngineError::Invalid(format!("card #{} is not in a wait. Fix: only a card waiting on something can be marked done.", c.id)));
        }
        let dest = next.next_dest(c).ok_or_else(|| Self::pick_first(next, c))?;
        // A file appearing is not the founder moving the card: its count of returns stands.
        let counts = next.return_counts.get(&c.id).cloned().filter(|_| file.is_some());
        if file.is_some() {
            // Said once: after that the card is already waiting for the founder.
            if c.status == Status::NeedsYou || self.stop_at_return_limit(next, c, &dest).is_some() {
                return Ok(vec![]);
            }
        }
        let mut events = self.apply(next, Command::MoveCard { card: c.id, to: dest.phase.clone(), by: Mover::Founder })?;
        if file.is_some() {
            if let Some(counts) = counts {
                next.return_counts.insert(c.id, counts);
            }
            next.count_return(c, &dest);
        }
        if events.iter().any(|e| matches!(e, Event::CardMoved { .. })) {
            let text = match &file {
                Some(f) => format!("{f} appeared; the wait in {} ended", c.phase),
                None => format!("Wait in {} marked done", c.phase),
            };
            self.record(next, c.id, TimelineKind::WaitEnded { phase: c.phase.clone(), file: file.clone() }, text);
            events.push(Event::WaitEnded { card: c.id, phase: c.phase.clone(), by_file: file.is_some() });
        }
        Ok(events)
    }

    /// Progress of every Spec: shipped (closed or in Shipped) of total child cards.
    /// Specs are not cards in a column; this is how a client shows them.
    /// Every card `ApproveAsWritten` would accept now, lowest number first.
    pub fn as_written_candidates(&self) -> Vec<AsWrittenCandidate> {
        let mut out: Vec<AsWrittenCandidate> = self
            .state
            .cards
            .iter()
            .filter(|c| matches!(self.state.stage_of(c), Stage::Inbox | Stage::Plan))
            .filter(|c| matches!(c.kind, CardKind::Idea | CardKind::Ticket) && c.status != Status::Running)
            .filter_map(|c| {
                let body = self.state.github.issues.get(&c.id).map(|m| m.body.as_str()).unwrap_or("");
                let criteria = parse_criteria(body).len();
                let has_plan = self.state.plans.get(&c.id).is_some_and(|p| p.state == PlanState::Proposed);
                (criteria > 0).then(|| AsWrittenCandidate { id: c.id, title: c.title.clone(), criteria, has_plan })
            })
            .collect();
        out.sort_by_key(|c| c.id);
        out
    }

    pub fn specs(&self) -> Vec<SpecProgress> {
        let issues = &self.state.github.issues;
        self.state
            .cards
            .iter()
            .filter(|c| c.kind == CardKind::Spec || self.state.spec_runs.contains_key(&c.id))
            .map(|spec| {
                let run = self.state.spec_runs.get(&spec.id);
                let children: Vec<&Card> = self
                    .state
                    .cards
                    .iter()
                    .filter(|c| issues.get(&c.id).is_some_and(|m| m.parent == Some(spec.id)))
                    .collect();
                let shipped = children
                    .iter()
                    .filter(|c| {
                        c.phase.is_done()
                            || issues.get(&c.id).is_some_and(|m| m.state == IssueState::Closed)
                    })
                    .count();
                SpecProgress {
                    id: spec.id,
                    title: spec.title.clone(),
                    shipped,
                    total: children.len(),
                    children: children.into_iter().cloned().collect(),
                    parent: spec.clone(),
                    running: run.is_some(),
                    landed: run.map(|r| r.landed.clone()).unwrap_or_default(),
                    held: self.spec_holds(spec.id),
                    order: self.spec_order(spec.id),
                    paused: run.is_some_and(|r| r.paused),
                }
            })
            .collect()
    }

    /// The single entry point: apply a command, persist, return the events it caused.
    /// On error the state is unchanged.
    pub fn dispatch(&mut self, command: Command) -> Result<Vec<Event>, EngineError> {
        self.dispatch_with(command, &mut |_| {})
    }

    /// Like [`Engine::dispatch`], but also hands each event to `emit` as it happens, so a
    /// long command (an agent run) shows live progress before it returns.
    pub fn dispatch_with(
        &mut self,
        command: Command,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        if let Some(folder) = command.project_folder() {
            self.project_folder = Some(folder.to_string());
            // The file may have changed since the last command: cards are placed by what it says now.
            if let Ok(file) = self.project_blueprints(folder) {
                self.state.blueprints = file.blueprints;
            }
        }
        let command = self.in_cards_codebase(command);
        let mut events = self.dispatch_inner(command, emit).map_err(|e| match e {
            EngineError::Invalid(text) => EngineError::Invalid(self.state.name_cards(&text)),
            other => other,
        })?;
        for e in self.notices() {
            emit(&e);
            events.push(e);
        }
        Ok(events)
    }

    fn dispatch_inner(
        &mut self,
        command: Command,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        match command {
            // Sign-in commands change no board state: they only talk to the auth service.
            Command::StartGithubLogin => {
                return Ok(vec![Event::GithubLoginStarted { login: self.auth.start()? }]);
            }
            Command::PollGithubLogin => {
                return Ok(vec![Event::GithubLoginPolled { poll: self.auth.poll()? }]);
            }
            Command::CancelGithubLogin => {
                self.auth.cancel();
                return Ok(vec![]);
            }
            Command::SignOutGithub => {
                self.auth.sign_out()?;
                return Ok(vec![Event::GithubSignedOut]);
            }
            Command::StartRun { card, repo, prompt } => {
                return self.run_blocking(card, &repo, prompt, false, false, emit);
            }
            Command::ResumeRun { card, repo } => {
                return self.run_blocking(card, &repo, None, true, false, emit);
            }
            Command::RunChain { card, repo, prompt, resume } => {
                return self.run_blocking(card, &repo, prompt, resume, true, emit);
            }
            Command::PlanCard { card, repo } => {
                return self.plan_blocking(card, &repo, emit);
            }
            Command::RunBuilder { repo } => {
                return self.run_builder(&repo, emit);
            }
            Command::RunSpecs { repo } => {
                return self.run_specs(&repo, emit);
            }
            Command::TryProject { repo } => {
                return self.try_project(&repo, emit);
            }
            Command::RunProving { card, repo } => {
                return self.proving_blocking(card, &repo, emit);
            }
            Command::RunRetroNow { repo } => {
                return self.retro_blocking(&repo, false, emit);
            }
            Command::Tick { repo } => {
                return self.retro_blocking(&repo, true, emit);
            }
            Command::DraftSetup { repo, words } => return self.setup_blocking(&repo, &words, emit),
            Command::AskForFix { repo, items } => {
                let words = self.fix_words(&repo, &items)?;
                return self.setup_blocking(&repo, &words, emit);
            }
            Command::ShipApprovedProposals { retro, repo } => {
                return self.ship_blocking(retro, &repo, emit);
            }
            Command::Sync => return self.sync_command(emit),
            Command::Exchange => return self.exchange_command(emit),
            Command::WakeOrchestrator { repo } => {
                return self.turn_blocking(&repo, emit);
            }
            _ => {}
        }
        let mut next = self.state.clone();
        let events = self.apply(&mut next, command)?;
        Self::refresh_derived(&mut next);
        self.commit(next)?;
        for e in &events {
            emit(e);
        }
        Ok(events)
    }

    pub(crate) fn apply(&mut self, next: &mut BoardState, command: Command) -> Result<Vec<Event>, EngineError> {
        match command {
            Command::DecideGate { card, decision } => {
                let waiting = next.gates.get_mut(&card).and_then(|g| g.pending.take().map(|p| (g, p)));
                let Some((gates, pending)) = waiting else {
                    return Err(EngineError::Invalid(format!(
                        "there is nothing waiting for a decision on card #{card}"
                    )));
                };
                let action = pending.action.clone();
                let text = match &decision {
                    GateDecision::ApproveOnce => {
                        if let Some(gate) = pending.gate {
                            gates.grants.push(Grant { gate, action: Some(action.clone()) });
                        }
                        gates.notes.push(format!("The founder approved this once. You may run it now: {action}"));
                        format!("You approved once: {action}")
                    }
                    GateDecision::ApproveForCard => {
                        if let Some(gate) = pending.gate {
                            gates.grants.push(Grant { gate, action: None });
                        }
                        gates.notes.push(format!(
                            "The founder approved this kind of action for the rest of this card. You may run it now: {action}"
                        ));
                        format!(
                            "You approved for this card ({}): {action}",
                            pending.gate.map(Gate::label).unwrap_or("guard")
                        )
                    }
                    GateDecision::Deny { note } => {
                        let note = if note.trim().is_empty() { "No reason given.".to_string() } else { note.trim().to_string() };
                        gates.denied.push(DeniedAction { action: action.clone(), note: note.clone() });
                        gates.notes.push(format!(
                            "The founder denied this and said: {note}. Do not try it again; find another way. The action: {action}"
                        ));
                        format!("You denied: {action}. Note: {note}")
                    }
                };
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.status = Status::Idle;
                }
                if let Some(r) = next.runs.get_mut(&card) {
                    r.state = RunState::Stopped;
                    r.reason = Some("Your decision is recorded. Resume to continue.".into());
                }
                self.record(next, card, TimelineKind::GateDecision, text);
                Ok(vec![Event::GateDecided { card, decision }])
            }
            Command::MoveCard { card, to, by } => {
                if let Some(reason) = self.label_conflict(card).filter(|_| !to.is_inbox()) {
                    return Err(EngineError::Invalid(reason));
                }
                let at = self.ports.clock.now_unix();
                let has_pr = crate::pr::pull_request_of(next, card).is_some();
                let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
                    return Err(EngineError::Invalid(format!("card #{card} is not on the board")));
                };
                let Some(dest) = next.dest_named(&c, &to) else {
                    return Err(EngineError::Invalid(format!(
                        "there is no phase called {to} in this card's blueprint. Fix: choose one of its columns."
                    )));
                };
                let from = c.phase.clone();
                if from == dest.phase && c.waiting == dest.waiting {
                    return Err(EngineError::Invalid(format!("card #{card} is already in {to}")));
                }
                // Moving a waiting card to its own phase starts it.
                let dest = if from == dest.phase { crate::placement::Dest { waiting: false, ..dest } } else { dest };
                let hold = self.hold_between(next, &c, &dest);
                // A person delivering runs the delivery phase's approved commands first, by the board.
                let delivery = if c.status != Status::Running && by == Mover::Founder && hold == Some(Hold::Delivery) && !has_pr {
                    self.run_delivery_commands(next, card)
                } else {
                    None
                };
                let refusal = self.move_refusal(next, &c, &dest, by).or(delivery);
                let to = dest.phase.clone();
                if let Some(reason) = refusal {
                    next.timelines.entry(card).or_default().push(TimelineEntry {
                        at,
                        kind: TimelineKind::MoveRefused { from: from.clone(), to: to.clone(), by, reason: reason.clone() },
                        text: reason.clone(),
                        delivered: false,
                    });
                    return Ok(vec![Event::MoveRefused { card, from, to, reason }]);
                }
                // The founder moving a card starts its count of returns over; a move by anyone
                // else that brings it back is counted, and refused at the limit.
                if by == Mover::Founder {
                    next.return_counts.remove(&card);
                    next.orchestrator.sent_back.remove(&card);
                } else {
                    if let Some(reason) = self.stop_at_return_limit(next, &c, &dest) {
                        return Ok(vec![Event::MoveRefused { card, from, to, reason }]);
                    }
                    next.count_return(&c, &dest);
                }
                let left_checks = next.stage_of(&c) == Stage::Prove;
                let was_at = next.index_of(&c).unwrap_or(usize::MAX);
                self.stand_as_written(next, card, &dest);
                next.put_card(card, &dest);
                // Sent back: the finished run no longer stands for the work.
                let back = next.cards.iter().find(|c| c.id == card).is_some_and(|now| {
                    next.stage_of(now) == Stage::Build && !dest.waiting && from != to
                        && (from.is_done() || next.flow_of(now).is_some_and(|f| f.declares_paths()) || next.index_of(now).is_some_and(|at| at < was_at))
                });
                if back && !from.is_inbox() {
                    if let Some(r) = next.runs.get_mut(&card) {
                        r.rework = true;
                    }
                    if by == Mover::Founder {
                        self.wake_for(next, format!("The founder moved card #{card} back to {to}: it needs rework."), true);
                    }
                }
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.status = Status::Idle;
                }
                if left_checks && by == Mover::Founder {
                    // The founder took over: the retry count and any stop reason start fresh.
                    if let Some(p) = next.proving.get_mut(&card) {
                        p.retries_used = 0;
                        p.stopped = None;
                    }
                }
                let text = if from == to {
                    format!("Started in {to}")
                } else {
                    format!("Moved from {} to {}", self.phase_label(&from), self.phase_label(&to))
                };
                next.timelines.entry(card).or_default().push(TimelineEntry {
                    at,
                    kind: TimelineKind::Moved { from: from.clone(), to: to.clone(), by },
                    text,
                    delivered: false,
                });
                Ok(vec![Event::CardMoved { card, from, to, by }])
            }
            Command::SaveConfig { repo, text, previous } => {
                let path = config::path_of(self.ports.repo.as_ref(), &repo)?;
                if self.ports.repo.read(&repo, path)? != previous {
                    return Err(EngineError::Invalid(format!(
                        "{path} changed on disk since you opened it. Fix: reload it, then make your edit again."
                    )));
                }
                config::parse(&text).map_err(|p| EngineError::Invalid(config::describe(&p)))?;
                self.ports.repo.write(&repo, path, &text)?;
                Ok(vec![Event::ConfigApproved { repo, path: path.into() }])
            }
            Command::SaveSkill { repo, name, text, previous } => self.save_skill(&repo, &name, &text, previous),
            Command::SaveOrchestratorInstructions { repo, blueprint, text, previous } => {
                self.save_orchestrator_instructions(&repo, &blueprint, &text, previous)
            }
            Command::DeleteSkill { repo, name, even_if_used } => self.delete_skill(&repo, &name, even_if_used),
            Command::CopySkill { repo, name, source } => self.copy_skill(&repo, &name, source.as_deref()),
            Command::ImportBlueprint { repo, text, name, without_labels } => self.import_blueprint(next, &repo, &text, name, without_labels),
            Command::SaveBlueprint { repo, text, previous } => {
                let path = self.blueprint_path(&repo);
                if self.read_blueprint_text(&repo)? != previous {
                    return Err(EngineError::Invalid(format!(
                        "{path} changed on disk since you opened it. Fix: reload it, then make your edit again."
                    )));
                }
                let problems = self.blueprint_text_problems(&text);
                if !problems.is_empty() {
                    return Err(EngineError::Invalid(problems.join("\n")));
                }
                self.ports.repo.write(&repo, path, &text)?;
                Ok(vec![Event::ConfigApproved { repo, path: path.into() }])
            }
            Command::SetCriterion { card, number, state, evidence } => {
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                let body = next.github.issues.get(&card).map(|m| m.body.clone()).unwrap_or_default();
                if number == 0 || number as usize > parse_criteria(&body).len() {
                    return Err(EngineError::Invalid(format!(
                        "criterion {number} does not exist on card #{card}. Fix: pick a number from the list on the card page."
                    )));
                }
                let evidence = evidence.map(|e| e.trim().to_string()).filter(|e| !e.is_empty());
                if state == CriterionState::Proved && evidence.is_none() {
                    return Err(EngineError::Invalid(format!(
                        "criterion {number} cannot be proved without evidence. Fix: link the proof (a check log, a screenshot, a metric) or mark it unproved."
                    )));
                }
                let note = match &evidence {
                    Some(link) => format!("Criterion {number} marked {} ({link})", state.label()),
                    None => format!("Criterion {number} marked {}", state.label()),
                };
                next.criteria.entry(card).or_default().insert(number, CriterionProgress { state, evidence });
                self.record(next, card, TimelineKind::CriterionUpdated, note);
                Ok(vec![])
            }
            Command::AddComment { card, text } => {
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Err(EngineError::Invalid("a comment is empty. Fix: write the update or instruction first.".into()));
                }
                self.wake_for(next, format!("The founder commented on card #{card}: {text}"), true);
                self.record(next, card, TimelineKind::Comment, text);
                Ok(vec![Event::CommentAdded { card, at: self.ports.clock.now_unix() }])
            }
            Command::MarkCommentsDelivered { card } => {
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                let mut n = 0;
                for e in next.timelines.entry(card).or_default().iter_mut() {
                    if e.kind == TimelineKind::Comment && !e.delivered {
                        e.delivered = true;
                        n += 1;
                    }
                }
                if n > 0 {
                    self.record(next, card, TimelineKind::CommentsDelivered, format!("{n} comment(s) passed to the agent"));
                }
                Ok(vec![])
            }
            Command::CarryTickets { review, tickets } => {
                if !next.cards.iter().any(|c| c.id == review) {
                    return Err(Self::no_card(review));
                }
                for t in &tickets {
                    if *t == review {
                        return Err(EngineError::Invalid("a review card cannot carry itself. Fix: list only the tickets in the pull request.".into()));
                    }
                    if !next.cards.iter().any(|c| c.id == *t) {
                        return Err(Self::no_card(*t));
                    }
                }
                let list = next.carries.entry(review).or_default();
                for t in tickets {
                    if !list.contains(&t) {
                        list.push(t);
                    }
                }
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == review) {
                    c.kind = CardKind::Review;
                }
                Ok(vec![])
            }
            Command::TeardownRun { card, repo } => self.teardown(next, card, &repo),
            Command::RestoreVersion { card, repo, version } => self.restore_version(next, card, &repo, &version),
            Command::OverrideChecklist { card, run, item, note } => self.override_checklist(next, card, run, item, &note),
            Command::OverrideCriterion { card, run, criterion, note } => self.override_criterion(next, card, run, criterion, &note),
            Command::OverrideReview { card, run, note } => self.override_review(next, card, run, &note),
            Command::ApproveCommands { repo, blueprint, phase, commands } => self.approve_commands(next, &repo, &blueprint, &phase, &commands),
            Command::StandardSetup { repo, template } => self.standard_setup(next, &repo, &template),
            Command::AcceptSetup { repo, number } => self.accept_setup(next, &repo, number),
            Command::DiscardSetup => Ok(next.setup.take().map(|_| Event::SetupDiscarded).into_iter().collect()),
            Command::SetSecret { repo, name, value } => self.set_secret(&repo, &name, &value),
            Command::RemoveSecret { repo, name } => self.remove_secret(&repo, &name),
            Command::StartRun { .. }
            | Command::RunChain { .. }
            | Command::ResumeRun { .. }
            | Command::DraftSetup { .. }
            | Command::AskForFix { .. }
            | Command::PlanCard { .. }
            | Command::RunProving { .. }
            | Command::RunRetroNow { .. }
            | Command::Tick { .. }
            | Command::ShipApprovedProposals { .. }
            | Command::Sync
            | Command::Exchange
            | Command::WakeOrchestrator { .. }
            | Command::RunBuilder { .. }
            | Command::TryProject { .. }
            | Command::RunSpecs { .. } => unreachable!("handled in dispatch_with"),
            Command::SetOrchestrator { repo, enabled } => self.set_orchestrator(next, &repo, enabled),
            Command::SetLater { card, later } => self.set_later(next, card, later),
            Command::StartAnyway { card, note } => self.start_anyway(next, card, &note),
            Command::MakeRepairTicket { repo, item } => self.make_repair_ticket(next, &repo, &item),
            Command::AnswerQuestion { question, text } => self.answer_question(next, question, &text),
            Command::SendInstruction { text } => self.send_instruction(next, &text),
            Command::AskWhatIsStuck => self.ask_what_is_stuck(next),
            Command::SetOrchestratorAgent { agent } => self.set_orchestrator_agent(next, &agent),
            Command::SetOrchestratorLimit { cents } => self.set_orchestrator_limit(next, cents.map(|c| c as f64 / 100.0)),
            Command::SetOrchestratorModel { agent, model } => self.set_orchestrator_model(next, &agent, &model),
            Command::SetOrchestratorEffort { effort } => self.set_orchestrator_effort(next, effort),
            Command::ToolCall { actor, tool, input } => Ok(self.tool_call(next, actor, &tool, &input)),
            Command::AddProposal { retro, proposal } => self.add_proposal(next, retro, proposal),
            Command::ApproveProposal { retro, number } => self.approve_proposal(next, retro, number),
            Command::RejectProposal { retro, number } => self.reject_proposal(next, retro, number),
            Command::ReopenProposal { retro, number } => self.reopen_proposal(next, retro, number),
            Command::SendToReview { card, approve_unproved } => self.send_to_review(next, card, approve_unproved),
            Command::ChooseDestination { phase, folder } => self.choose_destination(next, &phase, &folder),
            Command::SaveToFolder { card, repo, folder, overwrite } => self.save_to_folder(next, card, &repo, folder, overwrite),
            Command::OpenPullRequest { card, repo } => self.open_pull_request(next, card, &repo),
            Command::ApproveMergeGate { card } => self.approve_merge_gate(next, card),
            Command::MergePullRequest { card, repo } => self.merge_pull_request(next, card, &repo),
            Command::MergeLocally { card, repo } => self.merge_locally(next, card, &repo),
            Command::UpdatePullRequest { card, repo } => self.update_pull_request(next, card, &repo),
            Command::RequestChanges { card, note } => self.request_changes(next, card, &note),
            Command::FixConflicts { card, repo } => self.fix_conflicts(next, card, &repo),
            Command::SetCardCaps { card, cost_cents, max_turns } => {
                let cost_usd = cost_cents.map(|c| c as f64 / 100.0);
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                if cost_cents == Some(0) || max_turns == Some(0) {
                    return Err(EngineError::Invalid("a cap must be more than zero".into()));
                }
                let text = match (cost_usd, max_turns) {
                    (None, None) => {
                        next.cap_overrides.remove(&card);
                        "This card uses the project file's caps again".to_string()
                    }
                    _ => {
                        next.cap_overrides.insert(card, crate::CapOverride { cost_usd, max_turns });
                        let cost = cost_usd.map(|c| format!("cost ${c:.2}"));
                        let turns = max_turns.map(|t| format!("{t} turns"));
                        let parts: Vec<String> = cost.into_iter().chain(turns).collect();
                        format!("You set this card's cap: {}", parts.join(", "))
                    }
                };
                self.record(next, card, TimelineKind::CapsChanged, text);
                Ok(vec![Event::CardCapsSet { card }])
            }
            Command::MoveToColumn { card, column, by } => {
                let defs = self.column_defs_for(&self.flow_name_of(card));
                let Some(def) = defs.get(column) else {
                    return Err(EngineError::Invalid(format!("there is no column {column}. Fix: choose one from the board.")));
                };
                self.apply(next, Command::MoveCard { card, to: Phase::new(def.name.clone()), by })
            }
            Command::CompleteTask { card } => {
                let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
                    return Err(Self::no_card(card));
                };
                if next.stage_of(&c) != Stage::Task {
                    return Err(EngineError::Invalid(format!("card #{card} is not in a person's task. Fix: only a card waiting on a task can be marked done.")));
                }
                let to = next.next_dest(&c).ok_or_else(|| Self::pick_first(next, &c))?.phase;
                let mut events = self.apply(next, Command::MoveCard { card, to, by: Mover::Founder })?;
                if events.iter().any(|e| matches!(e, Event::CardMoved { .. })) {
                    self.record(next, card, TimelineKind::TaskDone { phase: c.phase.clone() }, format!("Task done in {}", c.phase));
                }
                events.push(Event::TaskDone { card, phase: c.phase });
                Ok(events)
            }
            Command::CompleteWait { card } => {
                let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
                    return Err(Self::no_card(card));
                };
                self.end_wait(next, &c, None)
            }
            Command::EndUsagePause => Ok(self.end_usage_pause(next)),
            Command::CheckWaits => {
                let mut events = vec![];
                self.check_project_file(next);
                self.tell_unproved(next);
                self.tell_idle(next);
                let Some(project) = next.project.as_ref().map(|p| p.folder.clone()) else { return Ok(events) };
                let cards: Vec<Card> = next.cards.clone();
                for c in cards {
                    if next.stage_of(&c) != Stage::Wait {
                        continue;
                    }
                    let Some(file) = next.flow_of(&c).and_then(|f| f.phase(c.phase.as_str())).and_then(|p| p.file.clone()) else { continue };
                    let folder = crate::ports::card_folder(&project, c.id);
                    if self.ports.folders.has_file(&folder, &file).unwrap_or(false) {
                        if next.has_choice(&c) {
                            // Said once: after that the card is already waiting for the founder.
                            if c.status != Status::NeedsYou {
                                self.wait_for_pick(next, &c);
                            }
                            continue;
                        }
                        events.extend(self.end_wait(next, &c, Some(file))?);
                    }
                }
                Ok(events)
            }
            Command::ApprovePlan { card } => {
                let events = self.approve_plan(next, card)?;
                // An approved plan makes the Card ready to start: the Orchestrator hears of it.
                self.wake_for(next, format!("The founder approved the plan on card #{card}: it can start."), true);
                Ok(events)
            }
            Command::UseCurrentBlueprint { card } => self.use_current_blueprint(next, card),
            Command::DenyPlan { card, note } => self.deny_plan(next, card, &note),
            Command::ApproveAsWritten { card, proof_kinds } => self.approve_as_written(next, card, proof_kinds, Mover::Founder),
            Command::MoveInReady { card, direction } => Self::move_in_waiting(next, card, direction),
            Command::CaptureIdea { title } => self.capture(next, &title, false),
            Command::CaptureAsNew { title } => self.capture(next, &title, true),
            Command::ConnectRepo { repo } => {
                let repo = repo.trim().to_string();
                let mut parts = repo.split('/');
                let valid = matches!((parts.next(), parts.next(), parts.next()),
                    (Some(o), Some(n), None) if !o.is_empty() && !n.is_empty());
                if !valid {
                    return Err(EngineError::Invalid(
                        "a repo is written owner/name, for example me/app".into(),
                    ));
                }
                self.ports.github.connect(&repo)?;
                self.connected = true;
                next.github.repo = Some(repo.clone());
                next.github.etag = None;
                Ok(vec![Event::RepoConnected { repo }])
            }
            Command::SetSource { source } => {
                if let crate::SourceChoice::Dpaperwork { address, .. } = &source {
                    if self.ports.secrets.get(&crate::source::token_name(address))?.is_none() {
                        return Err(EngineError::Invalid("dpaperwork is not connected. Fix: paste its token.".into()));
                    }
                }
                self.choose_source(next, source)?;
                Ok(vec![])
            }
            Command::SetIssueRepos { repos } => {
                let mut kept: Vec<String> = vec![];
                for r in repos {
                    let r = crate::source::check_repo(&r)?;
                    if !kept.contains(&r) {
                        kept.push(r);
                    }
                }
                if kept != next.github.issue_repos {
                    next.github.issue_repos = kept;
                    next.github.etag = None;
                }
                Ok(vec![])
            }
            Command::ConnectTasks { address, token, project_id, project_name, more } => {
                let address = crate::check_address(&address)?;
                let token = crate::source::signed_in_token(self.ports.secrets.as_ref(), &address, &token.0)?;
                let account = self.ports.sources.account(&address, &token)?;
                if !std::iter::once(&project_id).chain(more.iter().map(|m| &m.id)).all(|id| account.projects.iter().any(|p| p.id == *id)) {
                    return Err(EngineError::Invalid("that token cannot open this Project. Fix: pick one from the list.".into()));
                }
                self.ports.secrets.set(&crate::source::token_name(&address), &token)?;
                *self.opened.lock().unwrap() = None;
                let more = more.into_iter().filter(|m| m.id != project_id).collect();
                let source = crate::SourceChoice::Dpaperwork { address, project_id, project_name, more };
                self.choose_source(next, source)?;
                Ok(vec![])
            }
            Command::SetSourceWrites { status, results } => {
                next.github.status_writes_off = !status;
                next.github.results_off = !results;
                if !status {
                    next.github.outbox.retain(|w| !matches!(w, Write::SetStatus { .. }));
                }
                if !results {
                    next.github.outbox.retain(|w| !matches!(w, Write::PostResult { .. }));
                }
                Ok(vec![])
            }
            Command::AnswerLapse { card, choice } => self.answer_lapse(next, card, choice),
            Command::StartSpec { card, repo } => self.start_spec(next, card, &repo),
            Command::SendSpecBack { card, children, note } => self.send_spec_back(next, card, &children, &note),
            Command::LeaveOut { card, out } => self.leave_out(next, card, out),
            Command::PauseSpec { card, paused } => self.pause_spec(next, card, paused),
            Command::SetCodebases { codebases } => self.set_codebases(next, codebases),
            Command::SetCardCodebase { card, folder } => self.set_card_codebase(next, card, &folder),
            Command::ConnectFolder { folder } => {
                let folder = folder.trim().trim_end_matches('/').to_string();
                if folder.is_empty() {
                    return Err(EngineError::Invalid("choose a folder. Fix: pick the folder the work lives in.".into()));
                }
                let git = self.ports.folders.is_git_repo(&folder)?;
                next.project = Some(crate::ProjectFolder { folder: folder.clone(), git });
                Ok(vec![Event::FolderConnected { folder, git }])
            }
            Command::SetGithubClientId { client_id } => {
                let id = Some(client_id.trim().to_string()).filter(|s| !s.is_empty());
                next.github.client_id = id.clone();
                self.auth.set_saved_client_id(id.clone());
                Ok(vec![Event::GithubClientIdSaved { saved: id.is_some() }])
            }
            Command::SetImportFilter { filter } => self.set_import_filter(next, filter),
            Command::SetSourceContext { on } => self.set_source_context(next, on),
            Command::SuggestRule { card, statement } => self.suggest_rule(next, card, &statement),
            Command::SetSourceSkill { id, on } => self.set_source_skill(next, &id, on),
            Command::SetBody { card, body } => {
                let mirror = Self::mirror_mut(next, card)?;
                mirror.body = body.clone();
                next.github.outbox.retain(|w| !matches!(w, Write::SetBody { issue, .. } if *issue == card));
                next.github.outbox.push(Write::SetBody { issue: card, body });
                Ok(vec![])
            }
            Command::AddLabel { card, label } => {
                let mirror = Self::mirror_mut(next, card)?;
                if !mirror.labels.contains(&label) {
                    mirror.labels.push(label.clone());
                }
                next.github.outbox.push(Write::AddLabel { issue: card, label });
                Ok(vec![])
            }
            Command::PromoteToTicket { card, criteria } => {
                let given: Vec<String> =
                    criteria.iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                let is_idea = next.cards.iter().any(|c| c.id == card && c.kind == CardKind::Idea);
                if !is_idea {
                    return Err(EngineError::Invalid("only an idea can be promoted".into()));
                }
                if let Some(reason) = self.label_conflict(card) {
                    return Err(EngineError::Invalid(reason));
                }
                // The issue may already carry an "Acceptance criteria" list: use it when none are given.
                let existing = next.github.issues.get(&card).map(|m| parse_criteria(&m.body)).unwrap_or_default();
                let effective = if given.is_empty() { existing.clone() } else { given };
                if effective.is_empty() {
                    return Err(EngineError::Invalid(
                        "a ticket needs at least one acceptance criterion. Fix: write them in the box, or add an 'Acceptance criteria' list to the issue on GitHub.".into(),
                    ));
                }
                let mirror = Self::mirror_mut(next, card)?;
                if effective != existing {
                    let list: Vec<String> =
                        effective.iter().enumerate().map(|(i, c)| format!("{}. {c}", i + 1)).collect();
                    mirror.body = with_criteria_section(&mirror.body, &list);
                    let body = mirror.body.clone();
                    next.github.outbox.retain(|w| !matches!(w, Write::SetBody { issue, .. } if *issue == card));
                    next.github.outbox.push(Write::SetBody { issue: card, body });
                }
                // A plan drafted while this was an Idea had no criteria to link. Now there are some,
                // and with one Proof kind there is no doubt which settles them.
                if let Some(plan) = next.plans.get_mut(&card).filter(|p| p.criteria.is_empty()) {
                    let named: Vec<_> = plan.proof_kinds.iter().copied().filter(|k| *k != crate::ProofKind::None).collect();
                    if let [only] = named[..] {
                        plan.criteria = (1..=effective.len() as u32)
                            .map(|number| crate::CriterionPlan { number, proof: only, recipe: None, page: None })
                            .collect();
                    }
                }
                self.make_ticket(next, card);
                Ok(vec![])
            }
            Command::TakeOn { card } => {
                if !next.cards.iter().any(|c| c.id == card && c.kind == CardKind::Idea) {
                    return Err(EngineError::Invalid("only an idea can be taken on".into()));
                }
                if let Some(reason) = self.label_conflict(card) {
                    return Err(EngineError::Invalid(reason));
                }
                self.make_ticket(next, card);
                Ok(vec![])
            }
            Command::AddSubIssue { parent, child } => {
                if parent == child {
                    return Err(EngineError::Invalid("a card cannot be its own parent".into()));
                }
                self.links_are_the_boards(next, child)?;
                Self::mirror_mut(next, parent)?;
                let m = Self::mirror_mut(next, child)?;
                if m.parent != Some(parent) {
                    m.parent = Some(parent);
                    next.github.outbox.push(Write::AddSubIssue { parent, child });
                }
                Ok(vec![])
            }
            Command::AddBlockedBy { card, blocker } => {
                if card == blocker {
                    return Err(EngineError::Invalid("a card cannot block itself".into()));
                }
                self.links_are_the_boards(next, card)?;
                Self::mirror_mut(next, blocker)?;
                let m = Self::mirror_mut(next, card)?;
                if !m.blocked_by.contains(&blocker) {
                    m.blocked_by.push(blocker);
                    next.github.outbox.push(Write::AddBlockedBy { issue: card, blocker });
                }
                Ok(vec![])
            }
            Command::ResolveBodyConflict { card, keep } => {
                let mirror = Self::mirror_mut(next, card)?;
                let Some(theirs) = mirror.body_conflict.take() else {
                    return Err(EngineError::Invalid("that card has no body conflict".into()));
                };
                if keep == BodyChoice::GitHub {
                    mirror.body = theirs;
                } else {
                    let body = mirror.body.clone();
                    next.github.outbox.push(Write::SetBody { issue: card, body });
                }
                Ok(vec![])
            }
            // Answered in `dispatch_inner` before any state is cloned.
            Command::StartGithubLogin
            | Command::PollGithubLogin
            | Command::CancelGithubLogin
            | Command::SignOutGithub => Ok(vec![]),
        }
    }

    fn choose_source(&mut self, next: &mut BoardState, source: crate::SourceChoice) -> Result<(), EngineError> {
        if source == next.github.source {
            return Ok(());
        }
        *self.opened.lock().unwrap() = None;
        // Leaving a dpaperwork address takes its token with it.
        if let crate::SourceChoice::Dpaperwork { address, .. } = &next.github.source {
            if !matches!(&source, crate::SourceChoice::Dpaperwork { address: a, .. } if a == address) {
                self.ports.secrets.remove(&crate::source::token_name(address))?;
            }
        }
        // Other Projects of the same address: what is queued and known about each card still holds.
        if matches!((&next.github.source, &source), (crate::SourceChoice::Dpaperwork { address: a, .. }, crate::SourceChoice::Dpaperwork { address: b, .. }) if a == b)
        {
            next.github.etag = None;
            next.github.source = source;
            return Ok(());
        }
        // What was queued and read belongs to the Source being left.
        next.github.outbox.clear();
        next.github.etag = None;
        next.github.pulls_etag = None;
        next.github.issue_states.clear();
        next.github.issue_labels.clear();
        next.github.items.clear();
        next.github.told.clear();
        next.github.lapsed.clear();
        next.github.import_filter = crate::sync::ImportFilter::default_for(&source);
        next.github.sync_status = Default::default();
        next.github.source = source;
        Ok(())
    }

    /// GitHub's database id for an issue; unknown until a pull has seen it.
    pub(crate) fn database_id(next: &BoardState, issue: CardId) -> Result<u64, EngineError> {
        match next.github.issues.get(&issue).map(|m| m.database_id) {
            Some(id) if id != 0 => Ok(id),
            _ => Err(EngineError::GitHub(format!(
                "issue #{issue} has no GitHub id yet; it is read on the next pull"
            ))),
        }
    }

    /// Recompute what follows from the mirror: parents become Specs, and a card with an open
    /// blocker is blocked until the blocker closes.
    pub(crate) fn refresh_derived(next: &mut BoardState) {
        let parents: Vec<CardId> = next.github.issues.values().filter_map(|m| m.parent).collect();
        let blocked: Vec<CardId> = next.cards.iter().filter(|c| crate::plans::has_open_blocker(next, c.id)).map(|c| c.id).collect();
        for card in next.cards.iter_mut() {
            // A finished Spec's parent is a card of its own while it is checked and approved.
            if parents.contains(&card.id) && !next.spec_runs.get(&card.id).is_some_and(|r| r.ending) {
                card.kind = CardKind::Spec;
            } else if card.kind == CardKind::Spec && !parents.contains(&card.id) && !next.spec_runs.contains_key(&card.id) {
                // Its last part was deleted or moved away: it is one piece of work again.
                card.kind = if next.plans.contains_key(&card.id) || !card.phase.is_inbox() { CardKind::Ticket } else { CardKind::Idea };
            }
            if card.kind == CardKind::Spec {
                continue;
            }
            let open = blocked.contains(&card.id);
            match (open, card.status) {
                (true, Status::Idle) => card.status = Status::Blocked,
                (false, Status::Blocked) => card.status = Status::Idle,
                _ => {}
            }
        }
    }

    /// An Idea becomes a Ticket and, from the Inbox, goes on along its Blueprint.
    pub(crate) fn make_ticket(&mut self, next: &mut BoardState, card: CardId) {
        // A card just arrived has no Blueprint yet: its own labels pick it, not the default.
        if !next.placements.contains_key(&card) {
            let labels = next.github.issues.get(&card).map(|m| m.labels.clone()).unwrap_or_default();
            let folder = self.project_folder.clone().unwrap_or_default();
            if let Ok(file) = self.project_blueprints(&folder) {
                if let Ok((name, _)) = file.for_labels(&labels) {
                    next.placements.insert(card, crate::placement::Placement::in_inbox(name));
                }
            }
        }
        let Some(c) = next.cards.iter_mut().find(|c| c.id == card) else { return };
        c.kind = CardKind::Ticket;
        let waiting_in_inbox = c.phase.is_inbox();
        self.record(next, card, TimelineKind::Promoted, "Promoted to a ticket");
        // Only an Idea still in the Inbox is routed on. One already being planned stays where it
        // is, with its plan and any open question.
        let entered = if waiting_in_inbox {
            self.enter_from_inbox(next, card)
        } else {
            !next.plans.contains_key(&card)
        };
        if entered {
            // A Ticket with no plan is the Orchestrator's to draft one for.
            self.wake_for(next, format!("The founder promoted card #{card} to a Ticket: it has no plan yet."), true);
        }
    }

    pub(crate) fn mirror_mut(next: &mut BoardState, card: CardId) -> Result<&mut IssueMirror, EngineError> {
        // A local card has no issue behind it: the board keeps its text and links itself.
        if !next.github.issues.contains_key(&card)
            && next.cards.iter().any(|c| c.id == card && crate::sync::is_local(next, c))
        {
            if !next.github.local_cards.contains(&card) {
                next.github.local_cards.push(card);
            }
            next.github.issues.insert(card, IssueMirror::default());
        }
        next.github
            .issues
            .get_mut(&card)
            .ok_or_else(|| EngineError::Invalid("that card has no GitHub issue to edit".into()))
    }

    /// Point the adapter at the saved repo once per run (also checks the `gh` login).
    pub(crate) fn ensure_connected(&mut self, next: &BoardState) -> Result<(), EngineError> {
        if let (Some(repo), false) = (&next.github.repo, self.connected) {
            self.ports.github.connect(repo)?;
            self.connected = true;
        }
        Ok(())
    }
}

/// The body with its "Acceptance criteria" section set to `list` (replacing the section if the body
/// already has one, appending it otherwise). Everything outside that section is kept as written.
pub(crate) fn with_criteria_section(body: &str, list: &[String]) -> String {
    let section = format!("## Acceptance criteria\n{}", list.join("\n"));
    let mut out: Vec<&str> = vec![];
    let mut replaced = false;
    let mut inside = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            if t.trim_start_matches('#').trim().eq_ignore_ascii_case("acceptance criteria") {
                inside = true;
                if !replaced {
                    out.push("\u{0}CRITERIA");
                    replaced = true;
                }
                continue;
            }
            inside = false;
        }
        if !inside {
            out.push(line);
        }
    }
    if replaced {
        out.join("\n").replace("\u{0}CRITERIA", &section)
    } else if body.trim().is_empty() {
        section
    } else {
        format!("{}\n\n{section}", body.trim_end())
    }
}

/// The criteria under an "Acceptance criteria" heading: numbered items or checkbox bullets,
/// until the next heading. Numbers are positions, starting at 1.
pub(crate) fn parse_criteria(body: &str) -> Vec<String> {
    let mut out = vec![];
    let mut inside = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            inside = t.trim_start_matches('#').trim().eq_ignore_ascii_case("acceptance criteria");
            continue;
        }
        if !inside {
            continue;
        }
        let text = if let Some(r) = t.strip_prefix("- [ ]").or_else(|| t.strip_prefix("- [x]")).or_else(|| t.strip_prefix("- [X]")) {
            Some(r)
        } else {
            let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 { t[digits..].strip_prefix(". ").or_else(|| t[digits..].strip_prefix(") ")) } else { None }
        };
        if let Some(text) = text.map(str::trim).filter(|x| !x.is_empty()) {
            out.push(text.to_string());
        }
    }
    out
}

/// Why a card cannot be moved while something runs on it.
pub(crate) fn running_refusal(card: CardId) -> String {
    format!("card #{card} has a run going. Fix: stop it or wait for it to end, then move it.")
}

/// What the board says when both Codebase files exist.
pub(crate) fn ignored_note(old: &str, used: &str) -> String {
    format!("This Codebase has both {used} and {old}. {used} is used and {old} is ignored. Fix: delete {old}.")
}
