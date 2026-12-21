//! Factory engine.
//!
//! One interface: [`Engine::dispatch`] takes a [`Command`] and returns the
//! [`Event`]s it caused; [`Engine::state`] returns the current [`BoardState`].
//! Everything with a side effect (agent, GitHub, store, clock, proof folder)
//! is an injected adapter from [`ports`]. See README.md in this crate.

mod activity;
pub mod job;
mod approval;
pub mod auth;
pub mod config;
mod config_edit;
mod connect;
mod engine;
pub mod exchange;
mod factories;
pub mod feedback;
mod factory_file;
mod merge;
mod old_names;
pub mod orchestrator;
mod phase_commands;
mod codebases;
mod plan_codebase;
pub use plan_codebase::PlanCodebaseView;
mod readiness;
mod readiness_hold;
mod save_delivery;
mod blueprint_share;
mod blueprint_bundle;
mod phase_proof;
mod phase_questions;
mod secrets;
pub mod setup;
pub mod sign_in;
mod skills;
mod step_edit;
mod skills_installed;
mod origin;
mod placement;
mod plans;
pub mod pr;
mod proof_behaviour;
mod proof_performance;
mod proof_ui;
mod proving;
pub mod checklist;
pub mod judge;
pub mod review;
mod recovery;
mod repos;
pub mod retro;
mod auto_merge;
mod weakened;
pub use auto_merge::{AutoMerge, SETTLE_SECS};
mod runs;
mod services;
pub mod sync;
pub mod blueprint;
pub mod rubrics;
pub mod schema;
pub mod fakes;
pub mod gates;
pub mod ports;
mod diagram;
pub mod done_check;
mod templates;
mod types;
mod usage;

pub use engine::{Engine, Ports};
pub use factories::BundleImportView;
pub use blueprint_bundle::{BundleCodebase, BundleFactory};
pub use factory_file::{parse as parse_factory_file, FactoryCodebase, FactoryFile, FACTORY_FILE};
pub use factories::{FIRST_FACTORY_ID, Codebase, DraftCodebase, DraftFile, DraftHome, DraftStart, DraftStep, DraftView, Factories, FactoryDraft, FactoryCommand, FactoryEvent, FactoryIndex, FactorySummary, HomeRepo};
pub use factories::{DraftSetupView, FactorySetupJob};
pub use job::{Finished, Job, JobReport, Ready};
pub(crate) use {
    orchestrator::{PreparedTurn, TurnReport},
    orchestrator::workers::{PreparedWork, WorkReport},
    plans::{PlanReport, PreparedPlan},
    proving::{PreparedProving, ProvingReport},
    retro::{PreparedRetro, RetroReport},
    runs::{PreparedRun, RunReport},
    usage::ResumedJob,
};
/// The `source` of a card made on the board, and of one that is a GitHub issue.
pub const BOARD_SOURCE: &str = "board";
pub const GITHUB_SOURCE: &str = "github";
/// `Card.origin.source` of a card read from dpaperwork.
pub const TASKS_SOURCE: &str = "dpaperwork";
mod source;
mod spec_run;
mod stops;
pub use stops::{CardStop, DeliveryFigures, Stop, StopKind, StopKindCount};
pub use source::{
    check_address, Capabilities, ItemMeta, Lapse, LapseChoice, SentResult, SourceChoice, SourceInfo, WorkStatus, KEYED_ID_BASE,
};
mod writeback;
pub use usage::{says_usage_limit, HeldKind, HeldWork, UsagePause, UsageState, UsageView};
pub use diagram::{CardDiagram, Diagram, DiagramNode, DiagramPath};
pub use orchestrator::tools::{Actor, ReplySlot, Tool, ToolReply, BOARD_SERVER};
pub use orchestrator::settings::{agent_choices, AgentChoice, OrchestratorSettings};
pub use orchestrator::{Lesson, MessageFrom, MessageKind, OrchestratorMessage, StuckCard, Addressee, Asker, OrchestratorStatus, OrchestratorView, Question, StatusKind, Wake, Work, WorkerStart, OrchestratorState, Refusal, ORCHESTRATOR_RUN};
pub use gates::{Gate, GatePolicy};
pub use config::Effort;
pub use config_edit::{ConfigChange, ConfigOutline, ConfigValue, OutlineProblem};
pub use templates::{ShippedSkill, TemplateSummary};
pub use plans::{parse_plan};
pub use activity::{
    Activity, CardActivity, DayActivity, LedgerEntry, LedgerKind, PhaseTime, RunningCard, Spend,
};
pub use placement::{Placement, BOARD_VERSION};
pub use phase_questions::{AskState, PhaseAsk};
pub use pr::{PrReport, PreparedPr, PullRequest};
pub use repos::{repo_choices, RepoChoice};
pub use proof_behaviour::BehaviourProof;
pub use proof_performance::PerformanceProof;
pub use proving::{BASE_SETUP_OK, ProofContext, ProofOutcome, ProofRunner};
pub use retro::{parse_retro, RetroDraft, RetroRecord};
pub use sync::{ImportFilter, ImportMode, PreparedSync, RepoLabel, SyncFetch, SyncResult, SyncStatus, LOCAL_ID_BASE};
pub use setup::{parse_setup, SetupAnswer, SetupDraft, SetupFile, SetupReport, SetupState, SetupView, WayOfWorking, SETUP_RUN};
pub use secrets::{Secret, SecretStatus};
pub use orchestrator::instructions::BlueprintInstructions;
pub use skills::{PinnedSkill, Skill, SkillTexts};
pub use step_edit::{StepChange, StepEdit, StepMove};
pub use skills_installed::{InstalledSkill};
pub use blueprint_share::{ImportFile, ImportInstructions, ImportLabelConflict, ImportPhase, ImportSkill, BlueprintImportPreview};
pub use phase_commands::{CommandApproval, CommandToApprove, PhaseCommands};
pub use readiness_hold::{ProjectReadiness, WaitingCard};
pub use readiness::{PreparedReadiness, READINESS_RUN, Readiness, ReadinessItem, ReadinessReport, ReadinessView, ReadyState, TryingView};
pub use types::{
    CardOrigin, FolderVersion,
    BoardState, BodyChoice, Card, CardGates, CardId, CardKind, CardPage, Command, ConfigFile, Criterion,
    CriterionProgress, GateDecision, GatedPath, PendingApproval, CriterionState, EngineError, Event, GithubSync, IssueMirror, IssueState,
    AsWrittenCandidate, Kanban, KanbanColumn, LabelConflict, MorningReview, MoveOption, Mover, Phase, PersonTask, WaitingFor, ProjectFolder, RunRecord, RunState, RunSummary, SpecChild, ChildStage, SpecProgress, Status,
    TimelineEntry, TimelineKind, Write, Direction, Plan, PlanDraft, PlanState, CapOverride, ChildDraft, CriterionPlan, ProofKind, CheckResult,
    ProofItem, ProvingRecord, ProvingRun, Review, ReviewAnswer, ReviewFinding, ReviewResult, ReviewStatus, FailureClass, ResultStatus, FailRoute, PhaseSummary, BlueprintOutline, BlueprintSummary,
    ChecklistOverride, ChecklistResult, ItemScore, PhaseProofFile, CriterionJudgement, Verdict,
};

pub use spec_run::{SpecRun, SpecWork};
