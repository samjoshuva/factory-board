import { useCallback, useMemo } from "react";
import { toast } from "sonner";
import { setActionFailure } from "@/lib/actionErrors";
import { useBoard } from "@/lib/board";
import { engine, type CriterionState, type GateDecision, type ProofKind } from "@/lib/engine";
import { repoForRun } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";

const message = (e: unknown) => {
  const text = e instanceof Error ? e.message : String(e);
  // GitHub's own words for a dead sign-in say nothing about what to do.
  return /\b401\b|bad credentials/i.test(text) ? "GitHub refused your sign-in. Sign in again from Connect a repo." : text;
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
  const { setConnectOpen } = useUi();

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
    toast.error("Connect a repo first", {
      description: "The agent needs the local folder of the repo to run in.",
      action: { label: "Connect a repo", onClick: () => setConnectOpen(true) },
    });
    return null;
  }, [setConnectOpen]);

  return useMemo(
    () => ({
      needRepo,
      approvePlan: (card: number) =>
        attempt(card, () => engine.approvePlan(card), { title: `Plan approved for #${card}`, description: "The card is Ready to build." }, `Could not approve the plan for #${card}`, "Nothing changed; try again."),
      completeTask: (card: number) =>
        attempt(card, () => engine.completeTask(card), { title: `Task done for #${card}`, description: "The card moved on." }, `Could not mark the task done for #${card}`, "Nothing changed; try again."),
      startTestCard: (repo: string, workflow: string) =>
        attempt(null, () => engine.startTestCard(repo, workflow), { title: `Test Card started for ${workflow}`, description: "It is in the Inbox. Nothing it does is delivered." }, "Could not start a test Card", "Nothing changed; try again."),
      setSchedulePaused: (repo: string, workflow: string, paused: boolean) =>
        attempt(
          null,
          () => engine.setSchedulePaused(repo, workflow, paused),
          paused
            ? { title: `Paused the ${workflow} schedule`, description: "It creates no Cards until you resume it." }
            : { title: `Resumed the ${workflow} schedule`, description: "Dates skipped while paused are not made up." },
          `Could not change the ${workflow} schedule`,
          "Nothing changed; try again.",
        ),
      removeTestCard: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.removeTestCard(card, repo), { title: `Removed test Card #${card}`, description: "Its worktree and records are gone." }, `Could not remove test Card #${card}`, "Nothing changed; try again.");
      },
      completeWait: (card: number) =>
        attempt(card, () => engine.completeWait(card), { title: `Wait ended for #${card}`, description: "The card moved on." }, `Could not end the wait for #${card}`, "Nothing changed; try again."),
      useCurrentWorkflow: (card: number) =>
        attempt(card, () => engine.useCurrentWorkflow(card), { title: `Moved #${card} to the newer version`, description: "It follows the current workflow from here." }, `Could not move #${card} to the newer version`, "Nothing changed; try again."),
      denyPlan: (card: number, note: string) =>
        attempt(card, () => engine.denyPlan(card, note), { title: `Plan denied for #${card}`, description: "It stays in Planning; the next plan uses your note." }, `Could not deny the plan for #${card}`, "Your note is still in the box; try again."),
      decideGate: async (card: number, decision: GateDecision) => {
        const repo = needRepo();
        if (!repo) return false;
        const title =
          decision.type === "deny" ? `Denied for #${card}` : decision.type === "approve_once" ? `Approved once for #${card}` : `Approved for #${card}`;
        const description = decision.type === "deny" ? "The agent gets your note on its next run." : "The run resumes where it stopped.";
        return attempt(card, () => engine.decideGate(card, repo, decision), { title, description }, `Could not record your decision on #${card}`, "The action is still waiting for you; try again.");
      },
      restoreVersion: async (card: number, version: string) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.restoreVersion(card, repo, version), { title: `Restored ${version} on #${card}`, description: "The folder as it was is kept as a version too." }, `Could not restore ${version}`, "The folder was not changed; try again.");
      },
      sendToReview: (card: number, approveUnproved: boolean) =>
        attempt(card, () => engine.sendToReview(card, approveUnproved), { title: `#${card} sent to Review` }, `Could not send #${card} to Review`, "The card stays in Proving."),
      approveMergeGate: (card: number) =>
        attempt(card, () => engine.approveMergeGate(card), { title: "Gated paths approved", description: "You can merge now." }, "Could not approve the gated paths", "Nothing changed; try again."),
      merge: async (card: number, pr: number) => {
        const repo = needRepo();
        if (!repo) return false;
        try {
          const events = await engine.mergePullRequest(card, repo);
          const refused = events.find((e) => e.type === "merge_refused");
          if (refused) {
            fail(card, `GitHub refused the merge of #${pr}`, `${refused.reason ?? "No reason given."} Nothing changed; fix that on GitHub, then merge again.`);
            await refresh(true);
            return false;
          }
          cleared(card);
          toast.success(`Merged pull request #${pr}`, { description: "Its tickets are Done." });
          await refresh(true);
          return true;
        } catch (e) {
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
          toast.success(`Saved #${card} to its folder`, { description: "What was saved, and where, is on the card." });
          await refresh(true);
          return { saved: true };
        } catch (e) {
          fail(card, `Could not save #${card}`, `${message(e)} Nothing was saved; try again.`);
          return null;
        }
      },
      openPullRequest: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.openPullRequest(card, repo), { title: "Draft pull request opened" }, `Could not open the pull request for #${card}`, "Check the repo folder and try again.");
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
            toast.success(`Builder started ${started.map((id) => `#${id}`).join(", ")}`, { description: "Progress shows in Run activity." });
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
          { title: resume ? `Resumed #${card}` : `Started #${card}`, description: "Progress shows in Run activity." },
          `Could not ${resume ? "resume" : "start"} #${card}`,
          "Nothing changed; try again.",
        );
      },
      stopRun: async (card: number) => {
        try {
          cleared(card);
          if (await engine.stopRun(card)) toast.success(`Stopping #${card}`, { description: "It keeps its work. Resume it from the card." });
          else toast.info(`No agent is running for #${card}`, { description: "It may have just finished." });
          await refresh(true);
          return true;
        } catch (e) {
          fail(card, `Could not stop #${card}`, `${message(e)} The run is still going; try again.`);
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
          fail(card, `Could not restart #${card}`, `${message(e)} Nothing was deleted.`);
          await refresh(true);
          return false;
        }
        return attempt(card, () => engine.startRun(card, repo, null, false), { title: `Restarted #${card}`, description: "Progress shows in Run activity." }, `Could not start #${card} again`, "The worktree is gone; press Start the build on the card.");
      },
      runRetro: async () => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(null, () => engine.runRetro(repo, false), { title: "Retro started", description: "Its card appears under Needs you when the report is ready." }, "Could not start the Retro", "Check the repo folder and try again.");
      },
      planCard: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.planCard(card, repo), { title: `Planning started for #${card}` }, `Could not start planning for #${card}`, "Try again.");
      },
      approveAsWritten: (card: number, proofKinds: ProofKind[]) =>
        attempt(card, () => engine.approveAsWritten(card, proofKinds), { title: `#${card} is Ready`, description: "It is built from the ticket as written." }, `Could not approve #${card}`, "Try again, or plan it."),
      /** One after the other, so Ready keeps the order given. A refusal does not stop the rest. */
      approveManyAsWritten: async (cards: number[]) => {
        const failed: string[] = [];
        for (const card of cards) {
          try {
            await engine.approveAsWritten(card, []);
          } catch (e) {
            failed.push(`#${card}: ${message(e)}`);
          }
        }
        const done = cards.length - failed.length;
        if (done > 0) toast.success(`${done} ${done === 1 ? "ticket is" : "tickets are"} Ready`, { description: "Each is built from the ticket as written." });
        if (failed.length > 0) toast.error(`Could not approve ${failed.length}`, { description: failed.join(" ") });
        await refresh(true);
        return failed.length === 0;
      },
      requestChanges: (card: number, note: string) =>
        attempt(card, () => engine.requestChanges(card, note), { title: "Changes requested", description: "Resume the build, or let the Orchestrator do it." }, "Could not request changes", "Try again."),
      setCardCaps: (card: number, costCents: number | null, maxTurns: number | null) =>
        attempt(card, () => engine.setCardCaps(card, costCents, maxTurns), { title: `Cap saved for #${card}` }, `Could not set the cap for #${card}`, "Use numbers above zero."),
      runProving: async (card: number) => {
        const repo = needRepo();
        if (!repo) return false;
        return attempt(card, () => engine.runProving(card, repo), { title: `Proving started for #${card}` }, `Could not start Proving for #${card}`, "Try again.");
      },
      promote: async (card: number, criteria: string[]) => {
        const ok = await attempt(
          card,
          () => engine.promoteToTicket(card, criteria),
          { title: `#${card} promoted to a ticket`, description: "It is in Planning." },
          `Could not promote #${card}`,
          "Your criteria are still in the box; try again.",
        );
        if (!ok) return false;
        // Drafting a plan is not a founder gate (approving it is), so start it straight away.
        // Without a local repo folder the agent has nowhere to run: say so and leave the card in Planning.
        const repo = repoForRun();
        if (!repo) {
          toast.message(`#${card} is waiting for a plan`, {
            description: "Connect the repo's local folder, then press Draft a plan on the card.",
            action: { label: "Connect a repo", onClick: () => setConnectOpen(true) },
          });
          return true;
        }
        await attempt(card, () => engine.planCard(card, repo), { title: `Drafting a plan for #${card}`, description: "It appears under Needs you when ready." }, `Could not start the plan for #${card}`, "Open the card and press Draft a plan.");
        return true;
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
    [attempt, needRepo, refresh, setConnectOpen],
  );
}
