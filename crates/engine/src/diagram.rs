//! A Workflow as a state diagram: the Inbox, its phases and Done, with the paths between them as
//! the board follows them (`Workflow::paths_from`). Read only; a client draws it and decides
//! nothing. A Card's diagram adds the route it has taken, read from its timeline.

use serde::{Deserialize, Serialize};

use crate::workflow::{PathKind, PathTo, StepType, Workflow};
use crate::{Card, Phase, TimelineEntry, TimelineKind};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagram {
    /// "Inbox", the phases in file order, then "Done".
    pub nodes: Vec<DiagramNode>,
    /// Each phase's paths in the order they are tried, the way back last.
    pub paths: Vec<DiagramPath>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramNode {
    pub name: String,
    /// What the phase does; none for Inbox and Done.
    pub step: Option<StepType>,
    /// Whether a person must say so before a card leaves.
    pub waits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramPath {
    pub from: String,
    pub to: String,
    /// `Fail` is the way back: failed checks, or changes asked for at an approval.
    pub kind: PathKind,
    /// The condition written on the path, in plain words.
    pub when: Option<String>,
}

/// A Card's Workflow (the version it started with) and the way it has come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDiagram {
    /// The Workflow's name.
    pub workflow: String,
    pub diagram: Diagram,
    /// The phases the card has been in, in order, ending where it is. A phase shows each time
    /// the card was there.
    pub route: Vec<String>,
}

/// The way `card` has come, from its timeline: each move's two ends, and where it is now. A
/// captured or imported card starts in the Inbox (promoting it records no move). A card that
/// left an approval for Done went through the delivery, when `flow` has one.
pub(crate) fn route(flow: &Workflow, card: &Card, timeline: &[TimelineEntry]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let step_of = |name: &str| flow.phase(name).map(|p| p.step);
    let delivery = flow.phases.iter().find(|p| p.step == StepType::Deliver).map(|p| p.name.as_str());
    let mut go = |to: &str| {
        let Some(last) = out.last() else { return out.push(to.to_string()) };
        if last == to {
            return;
        }
        if to == Phase::DONE && step_of(last) == Some(StepType::Approval) {
            out.extend(delivery.map(str::to_string));
        }
        out.push(to.to_string());
    };
    if timeline.iter().any(|e| matches!(e.kind, TimelineKind::Captured | TimelineKind::Imported)) {
        go(Phase::INBOX);
    }
    for entry in timeline {
        if let TimelineKind::Moved { from, to, .. } = &entry.kind {
            go(from.as_str());
            go(to.as_str());
        }
    }
    go(card.phase.as_str());
    out
}

pub(crate) fn of(flow: &Workflow) -> Diagram {
    let end = |name: &str| DiagramNode { name: name.into(), step: None, waits: false };
    let path = |from: &str, to: &str, kind, when| DiagramPath { from: from.into(), to: to.into(), kind, when };
    let nodes = std::iter::once(end(Phase::INBOX))
        .chain(flow.phases.iter().map(|p| DiagramNode { name: p.name.clone(), step: Some(p.step), waits: p.waits() }))
        .chain(std::iter::once(end(Phase::DONE)))
        .collect();
    // A path into the delivery is a path to Done to the board, which delivers on the way. The
    // diagram shows the delivery it goes through.
    let delivery = flow.phases.iter().find(|p| p.step == StepType::Deliver).map(|p| p.name.as_str());
    let first = flow.phases.first().map_or(Phase::DONE, |p| p.name.as_str());
    let mut paths = vec![path(Phase::INBOX, first, PathKind::Next, None)];
    for (at, phase) in flow.phases.iter().enumerate() {
        if phase.step == StepType::Deliver {
            paths.push(path(&phase.name, Phase::DONE, PathKind::Next, None));
            continue;
        }
        // Only checks that fail and an approval that asks for changes send a card back by itself.
        let sends_back = matches!(phase.step, StepType::Checks | StepType::Approval);
        for p in flow.paths_from(at) {
            if p.kind == PathKind::Fail && !sends_back {
                continue;
            }
            let to = match p.to {
                PathTo::Phase(to) => flow.phases[to].name.as_str(),
                PathTo::Done => delivery.unwrap_or(Phase::DONE),
            };
            paths.push(path(&phase.name, to, p.kind, p.when));
        }
    }
    Diagram { nodes, paths }
}
