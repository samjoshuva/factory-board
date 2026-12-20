import { useCallback, useMemo } from "react";
import { toast } from "sonner";
import { setActionFailure } from "@/lib/actionErrors";
import { stageIn, useBoard } from "@/lib/board";
import { cardRef, engine, type CriterionState, type GateDecision, type ProofKind } from "@/lib/engine";
import { repoForRun } from "@/lib/repoFolder";
import { openSettings } from "@/lib/route";

const message = (e: unknown) => {
  const text = e instanceof Error ? e.message : String(e);
  // GitHub's own words for a dead sign-in say nothing about what to do.
  return /\b401\b|bad credentials/i.test(text) ? "GitHub refused your sign-in. Sign in again in Settings, under Project and GitHub." : text;
};

/** A failure on a card: said now, and kept on the card until dismissed or something works. */
function fail(card: number | null, title: string, description: string) {
  toast.error(title, { description });
  if (card !== null) setActionFailure(card, { title, description });
}

const cleared = (card: number | null) => card !== null && setActionFailure(card, null);

/**
 * Every decision the founder can make, in one place. Each one runs the engine command, then
 * says what happened in a toast (success, or what failed and what to do next) and refreshes the
 * board. They resolve true on success so a caller keeps typed text when it is false.
 */
export function useActions() {
  const { refresh } = useBoard();

  const attempt = useCallback(
    async (card: number | null, run: () => Promise<unknown>, ok: { title: string; description?: string }, failTitle: string, hint: string) => {
      try {
        await run();
        cleared(card);
        toast.success(ok.title, ok.description ? { description: ok.description } : undefined);
        await refresh(true);
        return true;
      } catch (e) {
        fail(card, failTitle, `${message(e)} ${hint}`);
        await refresh(true);
        return false;
      }
    },
    [refresh],
  );

  /** The repo folder an agent runs in; asks the founder to connect one when there is none. */
  const needRepo = useCallback((): string | null => {
    const repo = repoForRun();
    if (repo) return repo;
    toast.error("Connect a project first", {
      description: "The agent needs a folder to work in.",
      action: { label: "Connect a project", onClick: () => openSettings("project") },
    });
    return null;
  }, []);

  /**
   * Set going whatever can start on a card that has just become a Ticket: a plan is drafted, a
   * build starts. Neither is the founder's approval of anything. The Orchestrator, when it is on,
   * starts its own work.
   */
  const goOn = useCallback(
    async (card: number) => {
      const page = await engine.cardPage(card);
      const columns = (await engine.kanban(page.diagram?.blueprint)).columns;
      const landed = stageIn(columns, page.card);
      // With more than one way on, the card waits in the Inbox for one to be picked.
      if (landed === "inbox") {
        toast.message(`${cardRef(card)} needs a path`, { description: "Open the card and move it where it should go." });
        return;
      }
      const plan = landed === "planning" && !page.plan;
      const build = (landed === "waiting" || landed === "building") && !page.run;
      if ((!plan && !build) || page.card.status === "running" || (await engine.orchestratorEnabled())) return;
      // Without a project folder the agent has nowhere to run.
      const repo = repoForRun();
      if (!repo) {
        toast.message(`${cardRef(card)} is waiting`, {
          description: "Connect the project's folder, then start it from the card.",
          action: { label: "Connect a project", onClick: () => openSettings("project") },
        });
        return;
      }
      await attempt(
        card,
        () => (plan ? engine.planCard(card, repo) : engine.startRun(card, repo, null, false)),
        plan
          ? { title: `Drafting a plan for ${cardRef(card)}`, description: "It appears under Needs you when ready." }
          : { title: `Working on ${cardRef(card)}`, description: "You will see it under Needs you when it is ready." },
        `Could not start ${cardRef(card)}`,
        "Open the card and press Start.",
      );
    },
    [attempt],
  );

  return useMemo(
    () => ({
      needRepo,
      approvePlan: (card: number) =>
        attempt(card, () => engine.approvePlan(card), { title: `Plan approved for ${cardRef(card)}`, description: "The card is Ready to build." }, `Could not approve the plan for ${cardRef(card)}`, "Nothing changed; try again."),
      completeTask: (card: number) =>
        attempt(card, () => engine.completeTask(card), { title: `Task done for ${cardRef(card)}`, description: "The card moved on." }, `Could not mark the task done for ${cardRef(card)}`, "Nothing changed; try again."),
      completeWait: (card: number) =>
        attempt(card, () => engine.completeWait(card), { title: `Wait ended for ${cardRef(card)}`, description: "The card moved on." }, `Could not end the wait for ${cardRef(card)}`, "Nothing changed; try again."),
      useCurrentBlueprint: (card: number) =>
        attempt(card, () => engine.useCurrentBlueprint(card), { title: `Moved ${cardRef(card)} to the newer version`, description: "It follows the current blueprint from here." }, `Could not move ${cardRef(card)} to the newer version`, "Nothing changed; try again."),
      denyPlan: (card: number, note: string) =>
        attempt(card, () => engine.denyPlan(card, note), { title: `Plan denied for ${cardRef(card)}`, description: "It stays in Planning; the next plan uses your note." }, `Could not deny the plan for ${cardRef(card)}`, "Your note is still in the box; try again."),
      decideGate: async (card: number, decision: GateDecision) => {
        const repo = needRepo();
        if (!repo) return false;
        const title =
          decision.type === "deny" ? `Denied for ${cardRef(card)}` : decision.type === "approve_once" ? `Approved once for ${cardRef(card)}` : `Approved for ${cardRef(card)}`;
        const description = decision.type === "deny" ? "The agent gets your note on its next run." : "The run resumes where it stopped.";
        return attempt(card, () => engine.decideGate(card, repo, decision), { title, description }, `Could not record your decision on ${cardRef(card)}`, "The action is still waiting for you; try again.");
      },
      restoreVersion: async (card: number, version: string) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.restoreVersion(card, repo, version), { title: `Restored ${version} on ${cardRef(card)}`, description: "The folder as it was is kept as a version too." }, `Could not restore ${version}`, "The folder was not changed; try again.");
      },
      sendToReview: (card: number, approveUnproved: boolean) =>
        attempt(card, () => engine.sendToReview(card, approveUnproved), { title: `${cardRef(card)} sent to Review` }, `Could not send ${cardRef(card)} to Review`, "The card stays in Proving."),
      approveMergeGate: (card: number) =>
        attempt(card, () => engine.approveMergeGate(card), { title: "Gated paths approved", description: "You can merge now." }, "Could not approve the gated paths", "Nothing changed; try again."),
      mergeLocally: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        try {
          const events = await engine.mergeLocally(card, repo);
          const refused = events.find((e) => e.type === "merge_refused");
          if (refused) {
            fail(card, `Could not merge ${cardRef(card)}`, `${refused.reason ?? "No reason given."} Nothing changed.`);
            await refresh(true);
            return false;
          }
          cleared(card);
          toast.success(`Merged ${cardRef(card)}`, { description: "It is Done." });
          await refresh(true);
          return true;
        } catch (e) {
          fail(card, `Could not merge ${cardRef(card)}`, `${message(e)} Nothing changed; try again.`);
          return false;
        }
      },
      merge: async (card: number, pr: number) => {
        const repo = needRepo();
        if (!repo) return false;
        const notice = `merge-${card}`;
        try {
          const events = await engine.mergePullRequest(card, repo, () => {
            toast.loading(`Merging pull request #${pr}`, { id: notice, description: "Keep working; this says when GitHub answers." });
            void refresh(true);
          });
          const refused = events.find((e) => e.type === "merge_refused");
          if (refused) {
            toast.dismiss(notice);
            const conflicts = /conflict/i.test(refused.reason ?? "");
            // With the Orchestrator on, the engine has already sent the work back.
            if (conflicts && !(await engine.cardPage(card)).conflicted) {
              toast.info(`Pull request #${pr} conflicts with the base branch`, { description: "The agent is settling the conflicts. It comes back to Review for you to merge." });
              await refresh(true);
              return false;
            }
            fail(card, `GitHub refused the merge of #${pr}`, conflicts ? "It conflicts with the base branch. Press Fix merge conflicts on the card." : `${refused.reason ?? "No reason given."} Nothing changed; fix that on GitHub, then merge again.`);
            await refresh(true);
            return false;
          }
          cleared(card);
          toast.success(`Merged pull request #${pr}`, { id: notice, description: "Its tickets are Done." });
          await refresh(true);
          return true;
        } catch (e) {
          toast.dismiss(notice);
          fail(card, `Could not merge #${pr}`, `${message(e)} Nothing changed; try again.`);
          return false;
        }
      },
      /** Resolves with what happened: saved, files that need a yes first, or a failure. */
      saveToFolder: async (card: number, folder: string | null, overwrite: boolean): Promise<{ saved: true } | { existing: string[] } | null> => {
        const repo = needRepo();
        if (!repo) return null;
        try {
          const events = await engine.saveToFolder(card, repo, folder, overwrite);
          const held = events.find((e) => e.type === "save_needs_yes");
          if (held) return { existing: held.existing ?? [] };
          cleared(card);
          toast.success(`Saved ${cardRef(card)} to its folder`, { description: "What was saved, and where, is on the card." });
          await refresh(true);
          return { saved: true };
        } catch (e) {
          fail(card, `Could not save ${cardRef(card)}`, `${message(e)} Nothing was saved; try again.`);
          return null;
        }
      },
      openPullRequest: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.openPullRequest(card, repo), { title: "Draft pull request opened" }, `Could not open the pull request for ${cardRef(card)}`, "Check the repo folder and try again.");
      },
      updatePullRequest: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.updatePullRequest(card, repo), { title: "Pull request updated" }, "Could not update the pull request", "Try again.");
      },
      runBuilder: async () => {
        const repo = needRepo();
        if (!repo) return false;
        try {
          const started = await engine.runBuilder(repo);
          if (started.length === 0) {
            toast.info("The builder started nothing", { description: "No Ready card is free: each is blocked, or the concurrency limit is reached." });
          } else {
            toast.success(`Builder started ${started.map(cardRef).join(", ")}`, { description: "Progress shows in Run activity." });
          }
          await refresh(true);
          return true;
        } catch (e) {
          toast.error("Could not start the builder", { description: `${message(e)} Check the repo folder and try again.` });
          return false;
        }
      },
      /** After a crash: continue the stored session (`resume`), or start the build run again. */
      startRun: async (card: number, resume: boolean) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(
          card,
          () => engine.startRun(card, repo, null, resume),
          { title: resume ? `Resumed ${cardRef(card)}` : `Started ${cardRef(card)}`, description: "Progress shows in Run activity." },
          `Could not ${resume ? "resume" : "start"} ${cardRef(card)}`,
          "Nothing changed; try again.",
        );
      },
      stopRun: async (card: number) => {
        try {
          cleared(card);
          if (await engine.stopRun(card)) toast.success(`Stopping ${cardRef(card)}`, { description: "It keeps its work. Resume it from the card." });
          else toast.info(`No agent is running for ${cardRef(card)}`, { description: "It may have just finished." });
          await refresh(true);
          return true;
        } catch (e) {
          fail(card, `Could not stop ${cardRef(card)}`, `${message(e)} The run is still going; try again.`);
          return false;
        }
      },
      /** Throw away the card's worktree, then build again from the plan. */
      restartRun: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        try {
          await engine.teardownRun(card, repo);
        } catch (e) {
          fail(card, `Could not restart ${cardRef(card)}`, `${message(e)} Nothing was deleted.`);
          await refresh(true);
          return false;
        }
        return attempt(card, () => engine.startRun(card, repo, null, false), { title: `Restarted ${cardRef(card)}`, description: "Progress shows in Run activity." }, `Could not start ${cardRef(card)} again`, "The worktree is gone; press Start the build on the card.");
      },
      runRetro: async () => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(null, () => engine.runRetro(repo, false), { title: "Retro started", description: "Its card appears under Needs you when the report is ready." }, "Could not start the Retro", "Check the repo folder and try again.");
      },
      planCard: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.planCard(card, repo), { title: `Planning started for ${cardRef(card)}` }, `Could not start planning for ${cardRef(card)}`, "Try again.");
      },
      approveAsWritten: (card: number, proofKinds: ProofKind[]) =>
        attempt(card, () => engine.approveAsWritten(card, proofKinds), { title: `${cardRef(card)} is Ready`, description: "It is built from the ticket as written." }, `Could not approve ${cardRef(card)}`, "Try again, or plan it."),
      /** One after the other, so Ready keeps the order given. A refusal does not stop the rest. */
      approveManyAsWritten: async (cards: number[]) => {
        const failed: string[] = [];
        for (const card of cards) {
          try {
            await engine.approveAsWritten(card, []);
          } catch (e) {
            failed.push(`${cardRef(card)}: ${message(e)}`);
          }
        }
        const done = cards.length - failed.length;
        if (done > 0) toast.success(`${done} ${done === 1 ? "ticket is" : "tickets are"} Ready`, { description: "Each is built from the ticket as written." });
        if (failed.length > 0) toast.error(`Could not approve ${failed.length}`, { description: failed.join(" ") });
        await refresh(true);
        return failed.length === 0;
      },
      /** Send finished work back with a note and set the agent on it again. */
      requestChanges: async (card: number, note: string) => {
        const ok = await attempt(card, () => engine.requestChanges(card, note), { title: "Changes requested" }, "Could not request changes", "Try again.");
        // The Orchestrator, when it is on, picks the card up itself.
        if (!ok || (await engine.orchestratorEnabled())) return ok;
        const repo = repoForRun();
        if (repo) {
          await attempt(card, () => engine.startRun(card, repo, null, true), { title: `Working on ${cardRef(card)}`, description: "You will see it again when it is ready." }, `Could not start ${cardRef(card)}`, "Open the card and press Run again.");
        }
        return ok;
      },
      fixConflicts: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        const ok = await attempt(card, () => engine.fixConflicts(card, repo), { title: "Sent back to fix the conflicts" }, "Could not send it back", "Try again.");
        // The Orchestrator, when it is on, picks the card up itself.
        if (!ok || (await engine.orchestratorEnabled())) return ok;
        const lead = await engine.cardPage(card).then((p) => p.pull_request?.lead);
        if (lead !== undefined) {
          await attempt(lead, () => engine.startRun(lead, repo, null, true), { title: `Working on ${cardRef(lead)}` }, `Could not start ${cardRef(lead)}`, "Open the card and press Run again.");
        }
        return ok;
      },
      setCardCodebase: (card: number, folder: string) =>
        attempt(card, () => engine.setCardCodebase(card, folder), { title: `${cardRef(card)} will be built in the other Codebase` }, `Could not change the Codebase of ${cardRef(card)}`, "Its first run may have started."),
      setCardCaps: (card: number, costCents: number | null, maxTurns: number | null) =>
        attempt(card, () => engine.setCardCaps(card, costCents, maxTurns), { title: `Cap saved for ${cardRef(card)}` }, `Could not set the cap for ${cardRef(card)}`, "Use numbers above zero."),
      runProving: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.runProving(card, repo), { title: `Proving started for ${cardRef(card)}` }, `Could not start Proving for ${cardRef(card)}`, "Try again.");
      },
      setBody: (card: number, body: string) =>
        attempt(card, () => engine.setBody(card, body), { title: `Text saved for ${cardRef(card)}` }, `Could not save the text of ${cardRef(card)}`, "What you typed is still there."),
      promote: async (card: number, criteria: string[]) => {
        const ok = await attempt(
          card,
          () => engine.promoteToTicket(card, criteria),
          { title: `${cardRef(card)} promoted to a ticket` },
          `Could not promote ${cardRef(card)}`,
          "Your criteria are still in the box; try again.",
        );
        if (!ok) return false;
        await goOn(card);
        return true;
      },
      /** "Do this": no criteria to write, and the agent starts without another click. */
      start: async (card: number) => {
        const ok = await attempt(card, () => engine.takeOn(card), { title: `Starting ${cardRef(card)}` }, `Could not start ${cardRef(card)}`, "It is still in the Inbox.");
        if (ok) await goOn(card);
        return ok;
      },
      comment: (card: number, text: string) =>
        attempt(card, () => engine.addComment(card, text), { title: "Comment sent", description: "The agent gets it on its next run." }, "Could not send the comment", "Your text is still in the box; try again."),
      answerQuestion: (card: number, question: number, text: string) =>
        attempt(card, () => engine.answerQuestion(question, text), { title: "Answer sent", description: "The card carries on from it." }, "Could not send the answer", "Your text is still in the box; try again."),
      overrideChecklist: (card: number, run: number, item: number, note: string) =>
        attempt(card, () => engine.overrideChecklist(card, run, item, note), { title: `Checklist item ${item} overridden` }, `Could not override item ${item}`, "Your note is still in the box; try again."),
      overrideCriterion: (card: number, run: number, criterion: number, note: string) =>
        attempt(card, () => engine.overrideCriterion(card, run, criterion, note), { title: `Criterion ${criterion} overridden` }, `Could not override criterion ${criterion}`, "Your note is still in the box; try again."),
      overrideReview: (card: number, run: number, note: string) =>
        attempt(card, () => engine.overrideReview(card, run, note), { title: "Review overridden" }, "Could not override the review", "Your note is still in the box; try again."),
      setCriterion: (card: number, number: number, state: CriterionState, evidence: string | null) =>
        attempt(card, () => engine.setCriterion(card, number, state, evidence), { title: `Criterion ${number} saved` }, `Could not update criterion ${number}`, "Try again."),
      approveProposal: (retro: number, number: number) =>
        attempt(retro, () => engine.approveProposal(retro, number), { title: `Proposal ${number} approved` }, `Could not approve proposal ${number}`, "Try again."),
      rejectProposal: (retro: number, number: number) =>
        attempt(retro, () => engine.rejectProposal(retro, number), { title: `Proposal ${number} rejected` }, `Could not reject proposal ${number}`, "Try again."),
      reopenProposal: (retro: number, number: number) =>
        attempt(retro, () => engine.reopenProposal(retro, number), { title: `Proposal ${number} is open again` }, `Could not undo the decision on proposal ${number}`, "Nothing changed; try again."),
      shipRetro: (retro: number, project: string) =>
        attempt(retro, () => engine.shipRetroChanges(retro, project), { title: "Making the approved changes", description: "One card, one pull request." }, "Could not make the changes", "Try again."),
    }),
    [attempt, goOn, needRepo, refresh],
  );
}
