import { cardRef } from "@/lib/engine";
import { useState } from "react";
import { Clock, Lightbulb } from "lucide-react";
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@/components/ui/command";
import { CardNumber, KIND_META } from "@/components/card-bits";
import { useActions } from "@/lib/actions";
import { phaseLabel, useBoard } from "@/lib/board";
import { openCard } from "@/lib/route";
import { useUi } from "@/lib/ui";

const TITLE_LENGTH = 80;

/** Cmd+K: add work, or find a card by number or title. */
export function AddOrFind() {
  const { addOpen, setAddOpen } = useUi();
  const { cards, capture } = useBoard();
  const actions = useActions();
  const [query, setQuery] = useState("");

  const done = (fn: () => void) => () => {
    setAddOpen(false);
    setQuery("");
    // Let the dialog release focus before the action moves it.
    setTimeout(fn, 0);
  };
  const q = query.trim();

  // Say what needs doing: the card is made, and unless it is saved for later, work on it starts.
  // A line longer than a title becomes the card's text, with its start as the title.
  const addWork = async (start: boolean) => {
    const title = q.length > TITLE_LENGTH ? `${q.slice(0, TITLE_LENGTH).trimEnd()}...` : q;
    const card = await capture(title);
    if (card === null) return;
    if (title !== q && !(await actions.setBody(card, q))) return;
    if (start) await actions.start(card);
  };
  // A sentence is work to do; one word or a number is a search, so cards stay first for those.
  const sentence = /\s/.test(q) && q.length > 5;
  const addGroup = q.length > 2 && (
    <CommandGroup heading="Add work">
      <CommandItem value={`start capture add ${q}`} onSelect={done(() => void addWork(true))}>
        <Lightbulb aria-hidden />
        <span className="truncate">Start on: {q}</span>
        <CommandShortcut>Enter</CommandShortcut>
      </CommandItem>
      <CommandItem value={`save for later inbox ${q}`} onSelect={done(() => void addWork(false))}>
        <Clock aria-hidden />
        <span className="truncate">Save for later: {q}</span>
      </CommandItem>
    </CommandGroup>
  );
  // With nothing typed, show the newest cards only; typing searches all of them.
  const list = q ? cards : [...cards].sort((a, b) => b.id - a.id).slice(0, 6);

  return (
    <CommandDialog
      open={addOpen}
      onOpenChange={(open) => {
        setAddOpen(open);
        if (!open) setQuery("");
      }}
      title="Add work or find a card"
      description="Say what needs doing, or search cards by number or title."
    >
      <CommandInput placeholder="Say what needs doing, or find a card" value={query} onValueChange={setQuery} />
      <CommandList>
        <CommandEmpty>No card matches. Try a card number such as 12, or write a sentence to add work.</CommandEmpty>
        {sentence && addGroup}
        <CommandGroup heading="Cards">
          {list.map((c) => {
            const Icon = KIND_META[c.kind].icon;
            return (
              <CommandItem key={c.id} value={`${cardRef(c.id)} ${c.title} ${c.kind} ${c.status}`} onSelect={done(() => openCard(c.id))}>
                <Icon aria-hidden />
                <CardNumber id={c.id} />
                <span className="min-w-0 flex-1 truncate">{c.title}</span>
                <span className="font-mono text-xs text-muted-foreground">{phaseLabel(c)}</span>
              </CommandItem>
            );
          })}
        </CommandGroup>
        {!sentence && addGroup}
      </CommandList>
    </CommandDialog>
  );
}
