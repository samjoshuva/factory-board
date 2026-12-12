export interface DiffLine {
  kind: "same" | "add" | "del" | "gap";
  text: string;
}

/** Line by line difference between two texts, keeping `context` unchanged lines around each change. */
export function lineDiff(before: string, after: string, context = 2): { lines: DiffLine[]; added: number; removed: number } {
  const a = before === "" ? [] : before.replace(/\n$/, "").split("\n");
  const b = after === "" ? [] : after.replace(/\n$/, "").split("\n");
  const m = a.length;
  const n = b.length;
  // Longest common subsequence; project files are small.
  const table = Array.from({ length: m + 1 }, () => new Array<number>(n + 1).fill(0));
  for (let i = m - 1; i >= 0; i--) for (let j = n - 1; j >= 0; j--) table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
  const all: DiffLine[] = [];
  let i = 0;
  let j = 0;
  while (i < m || j < n) {
    if (i < m && j < n && a[i] === b[j]) all.push({ kind: "same", text: a[i++] }), j++;
    else if (j < n && (i === m || table[i][j + 1] > table[i + 1][j])) all.push({ kind: "add", text: b[j++] });
    else all.push({ kind: "del", text: a[i++] });
  }
  const near = all.map((l, k) => l.kind !== "same" || all.slice(Math.max(0, k - context), k + context + 1).some((x) => x.kind !== "same"));
  const lines: DiffLine[] = [];
  all.forEach((l, k) => {
    if (near[k]) lines.push(l);
    else if (lines.length && lines[lines.length - 1].kind !== "gap") lines.push({ kind: "gap", text: "" });
  });
  return { lines, added: all.filter((l) => l.kind === "add").length, removed: all.filter((l) => l.kind === "del").length };
}
