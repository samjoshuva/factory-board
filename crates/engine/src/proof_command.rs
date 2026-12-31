//! Command proof: a command the approved plan names for a criterion, run in the card's worktree.
//! What it printed is that criterion's evidence, and it has to end well. It is for what neither a
//! test nor a page shows: a figure, a generated file, work that is not code.

use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::{EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

pub struct CommandProof;

/// Why the board does not run a command a plan names, in plain words with the fix.
pub(crate) fn refused(command: &str) -> Option<&'static str> {
    let lower = command.to_lowercase();
    let address = ["postgres://", "postgresql://", "mysql://", "mongodb://", "mongodb+srv://", "redis://", "database_url", "db_url", "pghost"];
    let private = command.contains("{db}") || command.contains("FACTORY_DB_NAME");
    let shared = lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| matches!(w, "prod" | "production" | "shared" | "staging"));
    (shared || (address.iter().any(|a| lower.contains(a)) && !private))
        .then_some("points at a shared or production database. Fix: plan it with the card's own database, written as {db}.")
}

impl ProofRunner for CommandProof {
    fn kind(&self) -> ProofKind {
        ProofKind::Command
    }

    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let mut out = ProofOutcome::default();
        for c in ctx.criteria.iter().filter(|c| c.proof == ProofKind::Command) {
            let Some(planned) = &c.command else { continue };
            let command = crate::runs::expand(planned, ctx.card, ctx.database);
            let mut item = |status, summary: String, files: Vec<String>, failure| {
                out.items.push(ProofItem { kind: ProofKind::Command, name: format!("command, criterion {}", c.number), status, summary, files, failure })
            };
            if let Some(why) = refused(planned) {
                item(ResultStatus::Failed, format!("`{planned}` was not run: it {why}"), vec![], Some(FailureClass::Environment));
                continue;
            }
            let ran = match ctx.worktrees.run_check(ctx.worktree, &command, ctx.env) {
                Ok(ran) => ran,
                Err(e @ (EngineError::Environment(_) | EngineError::TimedOut(_))) => {
                    item(ResultStatus::Failed, format!("`{command}` gave no result: {e} Fix: install what it runs, or plan another proof for this criterion."), vec![], Some(FailureClass::Environment));
                    continue;
                }
                Err(e) => return Err(e),
            };
            let expect = c.expect.as_deref().map(|e| format!("What it must show: {e}\n")).unwrap_or_default();
            let ended = if ran.success { "ended well" } else { "ended with an error" };
            let log = ctx.folder.write(&format!("command/criterion-{}.txt", c.number), format!("{expect}$ {command}\n{}\n[{ended}]\n", ran.output).as_bytes())?;
            if ran.success {
                out.evidence.push((c.number, log.clone()));
                item(ResultStatus::Passed, format!("`{command}` ran. The reviewer reads what it printed."), vec![log], None);
            } else if crate::services::says_unreachable(&ran.output) {
                item(ResultStatus::Failed, format!("`{command}` could not reach a service it needs. {}", crate::services::unreachable_fix(ctx.config)), vec![log], Some(FailureClass::Environment));
            } else {
                item(ResultStatus::Failed, format!("Criterion {}: `{command}` ended with an error. Last output: {}", c.number, crate::proof_behaviour::last_line(&ran.output)), vec![log], Some(FailureClass::Wrong));
            }
        }
        Ok(out)
    }
}
