import { cardRef } from "@/lib/engine";
import { Markdown } from "@/components/Markdown";
import { useState } from "react";
import { MessageCircleQuestion } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useActions } from "@/lib/actions";
import { agoOf } from "@/lib/age";
import { openCard } from "@/lib/route";
import type { Question } from "@/lib/engine";

/** Who asked, in the words the card shows. */
const askedBy = (q: Question) => (q.from === "phase" ? `${q.phase} asks you` : q.from === "check" ? "Needed to finish this" : "The Orchestrator asks you");

/** The answer box for one question waiting for you. */
function AnswerForm({ question }: { question: Question }) {
  const actions = useActions();
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const id = `answer-${question.id}`;
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={async (e) => {
        e.preventDefault();
        if (!text.trim()) return;
        setBusy(true);
        const ok = await actions.answerQuestion(question.card, question.id, text);
        setBusy(false);
        if (ok) setText("");
      }}
    >
      <label htmlFor={id} className="sr-only">
        Your answer
      </label>
      <Textarea id={id} rows={2} placeholder={question.from === "check" ? "Your answer. The agent carries on with it at once." : question.from === "phase" ? "Your answer. The next run gets it, and it decides where the card goes." : "Your answer. The Orchestrator wakes and carries on from it."} value={text} onChange={(e) => setText(e.target.value)} />
      <div>
        <Button type="submit" size="sm" disabled={busy || !text.trim()}>
          Send answer
        </Button>
      </div>
    </form>
  );
}

const newestFirst = (list: Question[]) => [...list].sort((a, b) => b.asked_at - a.asked_at || b.id - a.id);

/** What is asked on a card: the question waiting for you with its answer box, and the earlier ones. */
export function QuestionsPanel({ mine: mineIn, others: othersIn }: { mine: Question[]; others: Question[] }) {
  const mine = newestFirst(mineIn);
  const others = newestFirst(othersIn);
  if (mine.length === 0 && others.length === 0) return null;
  return (
    <section aria-label="Questions" className="flex flex-col gap-3">
      {mine.map((q) => (
        <div key={q.id} className="flex flex-col gap-3 rounded-lg border-2 border-status-warning-border bg-status-warning-muted p-4">
          <div className="flex items-center gap-2 text-status-warning-fg">
            <MessageCircleQuestion className="size-4" aria-hidden />
            <h3 className="font-mono text-xs uppercase tracking-widest">{askedBy(q)}</h3>
          </div>
          <Markdown text={q.text} className="text-foreground" />
          {q.when && <p className="text-sm text-muted-foreground">Asked when: {q.when}</p>}
          <AnswerForm question={q} />
        </div>
      ))}
      {others.length > 0 && (
        <ul aria-label="Earlier questions" className="flex flex-col gap-2 text-sm">
          {others.map((q) => (
            <li key={q.id} className="rounded-md border bg-card p-3">
              <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
                {q.from === "worker" ? "Worker to Orchestrator" : q.from === "check" ? "The check to you" : q.from === "phase" ? `${q.phase} to you` : "Orchestrator to you"}
                {q.answered_at ? `, answered ${agoOf(q.answered_at)}` : q.withdrawn ? ", replaced by a newer question" : ", waiting"}
              </p>
              <Markdown text={q.text} className="mt-1" />
              {q.answer && <Markdown text={`**Answer:** ${q.answer}`} className="mt-1 text-muted-foreground" />}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** The Morning review's list of questions waiting for you, each with its card and its answer box. */
export function QuestionsBand({ questions: questionsIn, title }: { questions: Question[]; title: (card: number) => string }) {
  const questions = newestFirst(questionsIn);
  if (questions.length === 0) return null;
  return (
    <section id="band-questions" aria-label="Questions for you" className="scroll-mt-4 rounded-xl border bg-muted p-1">
      <div className="flex items-center justify-between px-3 py-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <h2>Questions for you</h2>
        <span>{questions.length}</span>
      </div>
      <ul className="divide-y rounded-lg border bg-card">
        {questions.map((q) => (
          <li key={q.id} className="flex flex-col gap-2 px-3 py-3">
            <div className="flex flex-wrap items-baseline gap-2 text-sm">
              <Button type="button" variant="link" size="sm" className="h-auto p-0 font-mono text-xs text-muted-foreground" onClick={() => openCard(q.card)}>
                {cardRef(q.card)}
              </Button>
              <span className="font-medium">{title(q.card)}</span>
              <span className="text-xs text-muted-foreground">
                {q.from === "phase" ? `${q.phase} asked` : "asked"} {agoOf(q.asked_at)}
              </span>
            </div>
            <Markdown text={q.text} />
            {q.when && <p className="text-sm text-muted-foreground">Asked when: {q.when}</p>}
            <AnswerForm question={q} />
          </li>
        ))}
      </ul>
    </section>
  );
}
