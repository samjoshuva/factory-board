/**
 * The demo's reading of a Bundle's Factory section (`factory.toml` inside the bundle), the same
 * small file the engine reads: name, description, a Source, and `[[codebase]]` entries with
 * what each owns. Folders are not shared. Only the few keys the section holds are understood.
 */
import type { BundleFactory } from "@/lib/engine";

const quoted = (s: string) => {
  try {
    return JSON.parse(s) as string;
  } catch {
    return s.replace(/^"|"$/g, "");
  }
};

export function parseFactorySection(text: string): BundleFactory | { problems: string[] } {
  const out: BundleFactory = { name: "", description: "", source: null, codebase: [] };
  let at: "top" | "source" | "codebase" = "top";
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    if (line === "[[codebase]]") {
      out.codebase.push({ name: "", owns: "", repo: null });
      at = "codebase";
      continue;
    }
    if (line === "[source]") {
      at = "source";
      continue;
    }
    const m = /^(\w+)\s*=\s*(.*)$/.exec(line);
    if (!m) return { problems: ["the bundle's factory.toml cannot be read. Fix: ask whoever shared it for a fresh export."] };
    const [, key, value] = m;
    if (at === "top" && key === "name") out.name = quoted(value);
    else if (at === "top" && key === "description") out.description = quoted(value);
    else if (at === "source" && key === "kind") out.source = { kind: quoted(value) } as BundleFactory["source"];
    else if (at === "codebase") {
      const c = out.codebase[out.codebase.length - 1];
      if (key === "name") c.name = quoted(value);
      else if (key === "owns") c.owns = quoted(value);
      else if (key === "repo") c.repo = quoted(value);
    }
  }
  return out;
}

export function renderFactorySection(f: BundleFactory): string {
  const q = JSON.stringify;
  return [
    `name = ${q(f.name)}`,
    `description = ${q(f.description)}`,
    "",
    "[source]",
    `kind = ${q(f.source?.kind ?? "none")}`,
    "",
    ...f.codebase.flatMap((c) => ["[[codebase]]", `name = ${q(c.name)}`, ...(c.repo ? [`repo = ${q(c.repo)}`] : []), `owns = ${q(c.owns)}`, ""]),
  ].join("\n");
}
