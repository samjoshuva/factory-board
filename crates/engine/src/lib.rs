//! Factory Board engine.
//!
//! One interface: [`Engine::dispatch`] takes a [`Command`] and returns the
//! [`Event`]s it caused; [`Engine::state`] returns the current [`BoardState`].
//! Everything with a side effect (agent, GitHub, store, clock, proof folder)
//! is an injected adapter from [`ports`]. See README.md in this crate.

pub mod config;
mod connect;
mod engine;
pub mod fakes;
pub mod ports;
mod types;

pub use engine::{Engine, Ports};
pub use types::{
    BoardState, BodyChoice, Card, CardId, CardKind, CardPage, Command, ConfigDraft, Criterion,
    CriterionProgress, CriterionState, EngineError, Event, GithubSync, IssueMirror, IssueState,
    Kanban, KanbanColumn, MorningReview, Mover, Phase, SpecProgress, Status, TimelineEntry,
    TimelineKind, Write,
};
