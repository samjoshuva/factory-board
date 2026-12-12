import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { ArrowRight, Hand, MapPin } from "lucide-react";
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { STEP_LABEL } from "@/components/WorkflowPhases";
import { engine, type Diagram, type DiagramPath, type WorkflowOutline } from "@/lib/engine";
import { message } from "@/lib/message";
import { cn } from "@/lib/utils";

/** Width of one side lane, where a path that does not go to the next node down is drawn. */
const LANE = 14;
const CORNER = 6;

interface Edge {
  from: number;
  to: number;
  /** What to write on it; null for a plain step onwards. */
  label: string | null;
  back: boolean;
  /** The card went this way. */
  travelled: boolean;
  /** The card went this way though the Workflow has no such path. */
  offPath: boolean;
}

interface Box {
  width: number;
  height: number;
  nodes: { right: number; top: number; bottom: number; middle: number }[];
  /** Where each side path leaves its node: under its label. */
  ports: number[];
}

function labelOf(diagram: Diagram, path: DiagramPath): string | null {
  const step = diagram.nodes.find((n) => n.name === path.from)?.step;
  const several = diagram.paths.filter((p) => p.from === path.from && p.kind === "next").length > 1;
  if (step === "approval") return path.kind === "fail" ? "Changes requested" : "Approved";
  if (step === "checks") {
    if (path.kind === "fail") return "Checks fail";
    return path.when ? `Checks pass and ${path.when}` : several ? "Checks pass, otherwise" : "Checks pass";
  }
  return path.when ?? (several ? "Otherwise" : null);
}

/** The paths as lines to draw, with the card's route laid over them. */
function edgesOf(diagram: Diagram, route: string[]): Edge[] {
  const at = new Map(diagram.nodes.map((n, i) => [n.name, i]));
  const came = new Set(route.slice(1).map((to, i) => JSON.stringify([route[i], to])));
  const edges: Edge[] = [];
  for (const p of diagram.paths) {
    const from = at.get(p.from);
    const to = at.get(p.to);
    if (from === undefined || to === undefined || from === to) continue;
    edges.push({ from, to, label: labelOf(diagram, p), back: p.back, travelled: came.has(JSON.stringify([p.from, p.to])), offPath: false });
  }
  for (const key of came) {
    const [a, b] = JSON.parse(key) as [string, string];
    const from = at.get(a);
    const to = at.get(b);
    if (from === undefined || to === undefined || from === to) continue;
    // Back when the card had already been where this move took it.
    const moved = route.findIndex((name, i) => name === a && route[i + 1] === b);
    if (!edges.some((e) => e.from === from && e.to === to)) edges.push({ from, to, label: "Moved, not along a path", back: route.slice(0, moved).includes(b), travelled: true, offPath: true });
  }
  return edges;
}

/** Give each side path the innermost lane free over the rows it spans, short ones first. */
function lanesOf(jumps: Edge[]): number[] {
  const span = (e: Edge) => [Math.min(e.from, e.to), Math.max(e.from, e.to)];
  const taken: number[][][] = [];
  const lanes: number[] = [];
  const order = jumps.map((_, i) => i).sort((a, b) => span(jumps[a])[1] - span(jumps[a])[0] - (span(jumps[b])[1] - span(jumps[b])[0]));
  for (const i of order) {
    const [low, high] = span(jumps[i]);
    let lane = 0;
    while (taken[lane]?.some(([a, b]) => low <= b && a <= high)) lane++;
    (taken[lane] ??= []).push([low, high]);
    lanes[i] = lane;
  }
  return lanes;
}

/**
 * A Workflow as a state diagram, read only: the phases top to bottom in file order, a step to the
 * next one drawn straight down and every other path down a lane at the side, with its condition
 * where it leaves. With `route`, the way a card has come is picked out. It draws what the engine
 * says the paths are and decides nothing.
 */
export function WorkflowDiagram({ diagram, route = [], label }: { diagram: Diagram; route?: string[]; label: string }) {
  const marker = useId().replace(/:/g, "");
  const frame = useRef<HTMLDivElement>(null);
  const nodeRefs = useRef<(HTMLDivElement | null)[]>([]);
  const portRefs = useRef<(HTMLDivElement | null)[]>([]);
  const [box, setBox] = useState<Box | null>(null);

  const edges = edgesOf(diagram, route);
  const straight = diagram.nodes.map((_, i) => edges.find((e) => e.from === i && e.to === i + 1 && !e.back && !e.offPath));
  const jumps = edges.filter((e) => !straight.includes(e));
  const lanes = lanesOf(jumps);
  const laneCount = lanes.length ? Math.max(...lanes) + 1 : 0;
  const here = route[route.length - 1];
  const signature = JSON.stringify([diagram, route]);

  useLayoutEffect(() => {
    const el = frame.current;
    if (!el) return;
    // Offsets, not client rects: a dialog that is still zooming in must not skew the lines.
    const measure = () => {
      if (!el.offsetWidth) return;
      setBox({
        width: el.offsetWidth,
        height: el.offsetHeight,
        nodes: nodeRefs.current.slice(0, diagram.nodes.length).map((n) => ({
          right: n!.offsetLeft + n!.offsetWidth,
          middle: n!.offsetLeft + n!.offsetWidth / 2,
          top: n!.offsetTop,
          bottom: n!.offsetTop + n!.offsetHeight,
        })),
        ports: portRefs.current.slice(0, jumps.length).map((p) => p!.offsetTop + p!.offsetHeight + 2),
      });
    };
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [signature]);

  const drawn = box && box.nodes.length === diagram.nodes.length && box.ports.length === jumps.length ? box : null;

  const line = (edge: Edge, d: string, key: string) => (
    <path
      key={key}
      d={d}
      fill="none"
      strokeWidth={edge.travelled ? 2.5 : 1.25}
      strokeDasharray={edge.offPath ? "2 4" : edge.back ? "6 4" : undefined}
      markerEnd={`url(#${marker}${edge.travelled ? "-came" : ""})`}
      className={edge.travelled ? "stroke-status-info" : "stroke-muted-foreground/70"}
    />
  );

  const lines: { edge: Edge; node: React.ReactNode }[] = [];
  if (drawn) {
    straight.forEach((edge, i) => {
      if (!edge) return;
      const from = drawn.nodes[i];
      lines.push({ edge, node: line(edge, `M ${from.middle} ${from.bottom} V ${drawn.nodes[i + 1].top}`, `s${i}`) });
    });
    jumps.forEach((edge, i) => {
      const from = drawn.nodes[edge.from];
      const to = drawn.nodes[edge.to];
      const lane = drawn.width - laneCount * LANE + lanes[i] * LANE + LANE / 2;
      const start = drawn.ports[i];
      const end = to.top + 12;
      const turn = end > start ? CORNER : -CORNER;
      const d = `M ${from.right} ${start} H ${lane - CORNER} Q ${lane} ${start} ${lane} ${start + turn} V ${end - turn} Q ${lane} ${end} ${lane - CORNER} ${end} H ${to.right + 1}`;
      lines.push({ edge, node: line(edge, d, `j${i}`) });
    });
  }

  return (
    <figure aria-label={label} className="flex min-w-0 flex-col gap-3">
      <div
        ref={frame}
        className="relative grid w-full min-w-0 items-stretch"
        style={{ gridTemplateColumns: `minmax(7rem, 11rem) minmax(7rem, 1fr) ${laneCount * LANE}px` }}
      >
        {diagram.nodes.map((node, i) => {
          const end = node.step === null;
          const current = node.name === here;
          const visited = route.includes(node.name);
          return (
            <Fragment key={node.name}>
              <div
                ref={(el) => {
                  nodeRefs.current[i] = el;
                }}
                className={cn(
                  "col-start-1 flex min-h-12 min-w-0 flex-col justify-center gap-0.5 border px-3 py-2",
                  end ? "rounded-full bg-muted text-center" : "rounded-md bg-card",
                  visited && "border-status-info",
                  current && "border-2 bg-status-info-muted",
                )}
              >
                <p className="break-words text-sm font-medium">{node.name}</p>
                {node.step && <p className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{STEP_LABEL[node.step]}</p>}
                {node.waits && (node.step === "agent" || node.step === "checks") && (
                  <p className="flex items-center gap-1 text-xs text-muted-foreground">
                    <Hand className="size-3 shrink-0" aria-hidden /> Waits for a person
                  </p>
                )}
                {current && (
                  <p className={cn("flex items-center gap-1 text-xs text-status-info-fg", end && "justify-center")}>
                    <MapPin className="size-3 shrink-0" aria-hidden /> Card is here
                  </p>
                )}
              </div>
              <div className="col-start-2 flex min-w-0 flex-col justify-start gap-3 pb-1 pt-4 empty:p-0">
                {jumps.map((edge, j) =>
                  edge.from !== i ? null : (
                    <div
                      key={j}
                      ref={(el) => {
                        portRefs.current[j] = el;
                      }}
                      className="min-w-0 pl-3 pr-1 text-xs"
                    >
                      <p className="break-words">
                        <span className={cn("font-medium", edge.travelled && "text-status-info-fg")}>To {diagram.nodes[edge.to].name}</span>
                        {edge.label && <span className="text-muted-foreground">: {edge.label}</span>}
                      </p>
                    </div>
                  ),
                )}
              </div>
              {i < diagram.nodes.length - 1 && (
                <div className="col-span-2 col-start-1 flex min-h-7 min-w-0 items-center">
                  {straight[i]?.label && (
                    // Beside the arrow, which runs down the middle of the node column.
                    <p className="min-w-0 break-words py-1.5 pl-[calc(min(5.5rem,25%)+0.75rem)] pr-1 text-xs text-muted-foreground">{straight[i]!.label}</p>
                  )}
                </div>
              )}
            </Fragment>
          );
        })}
        {drawn && (
          <svg aria-hidden className="pointer-events-none absolute left-0 top-0" width={drawn.width} height={drawn.height}>
            <defs>
              {["", "-came"].map((kind) => (
                <marker key={kind} id={`${marker}${kind}`} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto">
                  <path d="M 0 0 L 8 4 L 0 8 z" className={kind ? "fill-status-info" : "fill-muted-foreground"} />
                </marker>
              ))}
            </defs>
            {/* The route last, so nothing lies over it. */}
            {lines.sort((a, b) => Number(a.edge.travelled) - Number(b.edge.travelled)).map((l) => l.node)}
          </svg>
        )}
      </div>
      {/* The same paths in words, for a screen reader. */}
      <ul className="sr-only">
        {edges.map((e, i) => (
          <li key={i}>
            From {diagram.nodes[e.from].name} to {diagram.nodes[e.to].name}
            {e.label ? `: ${e.label}` : ""}
          </li>
        ))}
      </ul>
      <figcaption className="flex flex-col gap-2 text-xs text-muted-foreground">
        <span>Dashed lines go back.{route.length > 0 && " The thick highlighted line is the way this card came."}</span>
        {route.length > 0 && (
          <div className="flex flex-col gap-1">
            <p className="font-mono uppercase tracking-widest">Route so far</p>
            <ol aria-label="Route so far" className="flex flex-wrap items-center gap-1 text-sm text-foreground">
              {route.map((name, i) => (
                <li key={i} className="flex items-center gap-1">
                  {i > 0 && <ArrowRight className="size-3 text-muted-foreground" aria-hidden />}
                  {name}
                </li>
              ))}
            </ol>
          </div>
        )}
      </figcaption>
    </figure>
  );
}

/** The diagrams of a workflow file's Workflows, for the text the Workflows page holds. */
export function WorkflowDiagramView({ text }: { text: string }) {
  const [outline, setOutline] = useState<WorkflowOutline | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    engine.workflowOutlineOf(text).then(
      (o) => !stale && setOutline(o),
      (e) => !stale && setError(message(e)),
    );
    return () => {
      stale = true;
    };
  }, [text]);

  if (error) return <p role="alert" className="text-sm text-status-danger-fg">{error}</p>;
  if (!outline) return <Skeleton role="status" aria-label="Loading the diagram" className="h-72 w-full" />;
  const shown = outline.workflows.find((w) => w.name === picked) ?? outline.workflows.find((w) => w.is_default) ?? outline.workflows[0];
  return (
    <div className="flex flex-col gap-4">
      {outline.problems.map((p) => (
        <p key={p} className="whitespace-pre-line text-sm text-status-danger-fg">{p}</p>
      ))}
      {outline.workflows.length > 1 && (
        <SegmentedControl
          className="w-fit"
          label="Workflow"
          value={shown?.name ?? ""}
          onChange={setPicked}
          options={outline.workflows.map((w) => ({ value: w.name, label: w.is_default ? `${w.name} (default)` : w.name }))}
        />
      )}
      {shown && <WorkflowDiagram diagram={shown.diagram} label={`State diagram of the ${shown.name} workflow`} />}
    </div>
  );
}
