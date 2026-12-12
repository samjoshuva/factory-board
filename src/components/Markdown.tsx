import ReactMarkdown, { type Components } from "react-markdown";
import remarkBreaks from "remark-breaks";
import remarkGfm from "remark-gfm";
import { ImageViewer } from "@/components/ImageViewer";
import { cn } from "@/lib/utils";

/** Only these leave the app. A relative or `#` link would move the app itself, so it stays text. */
const OUTSIDE = /^(https?:|mailto:)/i;

type Node = { type: string; value?: string; children?: Node[] };

/** Issue templates carry HTML comments that GitHub hides. Comments inside code are kept. */
function hideComments() {
  const walk = (node: Node) => {
    if (!node.children) return;
    node.children = node.children.filter((child) => !(child.type === "html" && /^<!--[\s\S]*-->$/.test(child.value?.trim() ?? "")));
    node.children.forEach(walk);
  };
  return walk;
}

const link = "text-link underline underline-offset-2";

function Out({ href, children }: { href?: string; children: React.ReactNode }) {
  if (!href || !OUTSIDE.test(href)) return <span>{children}</span>;
  return (
    <a href={href} target="_blank" rel="noreferrer" className={link}>
      {children}
    </a>
  );
}

function heading(level: 1 | 2 | 3) {
  const cls = level === 1 ? "text-[1.285em]" : level === 2 ? "text-[1.145em]" : "text-[1em]";
  return function Heading({ children }: { children?: React.ReactNode }) {
    return (
      <p role="heading" aria-level={level + 2} className={cn(cls, "font-semibold [&:not(:first-child)]:mt-2")}>
        {children}
      </p>
    );
  };
}

// Sizes are relative and colour is inherited, so the text takes on wherever it is placed.
const components: Components = {
  h1: heading(1),
  h2: heading(2),
  h3: heading(3),
  h4: heading(3),
  h5: heading(3),
  h6: heading(3),
  a: ({ href, children }) => <Out href={href}>{children}</Out>,
  // Pictures are not fetched until asked for: opening one is the reader's choice.
  img: ({ src, alt }) =>
    typeof src === "string" && /^https?:/i.test(src) ? (
      <ImageViewer src={src} label={alt || "Image"} className="rounded-sm text-link underline underline-offset-2">
        {alt || "Image"}
      </ImageViewer>
    ) : (
      <span>{alt || "Image"}</span>
    ),
  ul: ({ children, className }) => (
    <ul className={cn("flex flex-col gap-1 pl-5", className?.includes("contains-task-list") ? "list-none" : "list-disc")}>{children}</ul>
  ),
  ol: ({ children, start }) => (
    <ol start={start} className="flex list-decimal flex-col gap-1 pl-5">
      {children}
    </ol>
  ),
  li: ({ children }) => <li className="[&>ol]:mt-1 [&>p+p]:mt-2 [&>ul]:mt-1">{children}</li>,
  input: ({ checked }) => <input type="checkbox" checked={checked} disabled aria-label={checked ? "Done" : "Not done"} className="mr-2 align-middle accent-primary" />,
  blockquote: ({ children }) => <blockquote className="flex flex-col gap-2 border-l-2 pl-3 text-muted-foreground">{children}</blockquote>,
  code: ({ children }) => <code className="rounded bg-muted px-1 py-0.5 font-mono text-[0.85em]">{children}</code>,
  pre: ({ children }) => (
    <pre tabIndex={0} className="overflow-x-auto whitespace-pre rounded-lg border bg-muted p-3 font-mono text-[0.85em] text-foreground [&>code]:bg-transparent [&>code]:p-0 [&>code]:text-[1em]">
      {children}
    </pre>
  ),
  hr: () => <hr />,
  table: ({ children }) => (
    <div className="overflow-x-auto">
      <table className="border-collapse text-left">{children}</table>
    </div>
  ),
  th: ({ children, style }) => (
    <th style={style} className="border px-2 py-1 font-semibold">
      {children}
    </th>
  ),
  td: ({ children, style }) => (
    <td style={style} className="border px-2 py-1 align-top">
      {children}
    </td>
  ),
};

/**
 * Every piece of Markdown the app shows: issue bodies, what agents write, what you type, skills.
 * It builds elements and never HTML, so text from outside cannot inject markup.
 * `inline` is for one line inside a row. `breaks` keeps single line breaks, as GitHub does for
 * issues and comments; turn it off for hard-wrapped files.
 */
export function Markdown({ text, inline, breaks = true, className }: { text: string; inline?: boolean; breaks?: boolean; className?: string }) {
  const body = (
    <ReactMarkdown
      remarkPlugins={breaks ? [remarkGfm, remarkBreaks, hideComments] : [remarkGfm, hideComments]}
      components={components}
      {...(inline && { allowedElements: ["a", "code", "del", "em", "strong"], unwrapDisallowed: true })}
    >
      {text}
    </ReactMarkdown>
  );
  if (inline) return <span className={cn("break-words", className)}>{body}</span>;
  return <div className={cn("flex min-w-0 max-w-[75ch] flex-col gap-3 break-words text-sm leading-relaxed", className)}>{body}</div>;
}
