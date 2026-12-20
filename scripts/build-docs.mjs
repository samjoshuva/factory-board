// Builds the docs pages of the website: docs/guide/*.md into site/docs/*.html, and site/sitemap.xml.
// Run `node scripts/build-docs.mjs` after changing a page, or the header or footer of site/index.html,
// which the docs share. It stops on a link to a page or heading that does not exist.
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";

const root = new URL("..", import.meta.url).pathname;
const SITE = "https://factory.dpaperwork.in";
const ORDER = [
  "index", "install", "set-up", "first-task", "dpaperwork",
  "add-work", "plan", "build", "prove", "review", "orchestrator",
  "how-you-work", "blueprint-file", "project-settings", "skills", "rubrics",
  "costs-and-privacy", "shortcuts", "troubleshooting",
];

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
const plain = (html) => html.replace(/<[^>]+>/g, "");
const slug = (html) => plain(html).toLowerCase().replace(/&[a-z0-9#]+;/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const href = (id) => (id === "index" ? "/docs" : `/docs/${id}`);

const home = readFileSync(`${root}site/index.html`, "utf8");
const between = (from, to) => home.slice(home.indexOf(from), home.indexOf(to) + to.length);
const toHome = (html) => html.replace(/href="#(?!main)/g, 'href="/#');
const header = toHome(between('<a class="skip"', "</header>")).replace(/<a href="\/docs">(Docs|All docs)<\/a>/g, '<a href="/docs" aria-current="true">$1</a>');
const footer = toHome(between("<footer>", "</footer>"));

const found = readdirSync(`${root}docs/guide`).filter((f) => f.endsWith(".md")).map((f) => f.slice(0, -3));
const stray = found.filter((id) => !ORDER.includes(id));
if (stray.length) throw new Error(`Add to ORDER in build-docs.mjs: ${stray.join(", ")}`);

const pages = ORDER.map((id) => {
  const [, front, text] = readFileSync(`${root}docs/guide/${id}.md`, "utf8").match(/^---\n(.*?)\n---\n(.*)$/s);
  const meta = Object.fromEntries(front.split("\n").map((l) => [l.slice(0, l.indexOf(":")), l.slice(l.indexOf(":") + 1).trim()]));
  const headings = [];
  const body = renderToStaticMarkup(createElement(Markdown, { remarkPlugins: [remarkGfm] }, text))
    .replace(/<h2>(.*?)<\/h2>/g, (_, inner) => {
      const at = slug(inner);
      headings.push({ at, name: plain(inner) });
      return `<h2 id="${at}">${inner}</h2>`;
    })
    .replace(/<blockquote>\s*<p>\[!(?:NOTE|IMPORTANT)\]\s*/g, '<div class="callout"><p>')
    .replace(/(<div class="callout">(?:(?!<\/?blockquote>).)*)<\/blockquote>/gs, "$1</div>")
    .replace(/<p>(<img [^>]+>)<\/p>/g, (_, img) => picture(img));
  return { id, ...meta, nav: meta.nav ?? meta.title, headings, body };
});

/** `width="" height=""` of a WebP file, read from its header. */
function size(src) {
  const b = readFileSync(`${root}site${src}`);
  const kind = b.toString("latin1", 12, 16);
  const bits = b.readUInt32LE(21);
  const [w, h] =
    kind === "VP8X" ? [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1]
    : kind === "VP8L" ? [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1]
    : [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff];
  return `width="${w}" height="${h}"`;
}

/** A picture with its size, and its phone version where there is one. */
function picture(img) {
  const src = img.match(/src="([^"]+)"/)[1];
  const alt = img.match(/alt="([^"]*)"/)[1];
  const phone = src.replace("-light", "-phone-light");
  const source = existsSync(`${root}site${phone}`) ? `<source srcset="${phone}" media="(max-width: 640px)" ${size(phone)}>` : "";
  return `<picture>${source}<img src="${src}" ${size(src)} loading="lazy" alt="${alt}"></picture>`;
}

const groups = [...new Set(pages.map((p) => p.group))];
const list = (current) =>
  groups.map((g) => `<section><p class="cat">${g}</p>${pages.filter((p) => p.group === g)
    .map((p) => `<a href="${href(p.id)}"${p.id === current ? ' aria-current="page"' : ""}>${esc(p.nav)}</a>`).join("")}</section>`).join("\n");

const known = new Set(["/docs", ...pages.flatMap((p) => [href(p.id), ...p.headings.map((h) => `${href(p.id)}#${h.at}`)])]);
const bad = pages.flatMap((p) => [...p.body.matchAll(/href="([^"]+)"/g)].map((m) => m[1])
  .filter((to) => (to.startsWith("/docs") && !known.has(to)) || (to.startsWith("/#") && !home.includes(`id="${to.slice(2)}"`)))
  .map((to) => `${p.id}.md: ${to}`));
if (bad.length) throw new Error(`Links that go nowhere:\n${bad.join("\n")}`);

const chevron = home.match(/<summary>Menu(<svg.*?<\/svg>)/)[1];
rmSync(`${root}site/docs`, { recursive: true, force: true });
mkdirSync(`${root}site/docs`);
pages.forEach((p, i) => {
  const [before, after] = [pages[i - 1], pages[i + 1]];
  const url = SITE + href(p.id);
  const title = `${esc(p.title)} | dpaperwork Factory docs`;
  writeFileSync(`${root}site/docs/${p.id}.html`, `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${esc(p.description)}">
<link rel="canonical" href="${url}">
<meta property="og:type" content="article">
<meta property="og:site_name" content="dpaperwork Factory">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${esc(p.description)}">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${SITE}/img/og.png">
<meta name="twitter:card" content="summary_large_image">
<meta name="color-scheme" content="light">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="preload" href="/fonts/geist-latin-wght-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/tokens.css">
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="/docs.css">
</head>
<body>
${header}
<div class="wrap docs">
<nav class="side" aria-label="Docs">
${list(p.id)}
</nav>
<main id="main" class="doc">
<details class="all"><summary>All docs${chevron}</summary><nav aria-label="All docs">
${list(p.id)}
</nav></details>
<h1>${esc(p.title)}</h1>
<p class="intro">${esc(p.description)}</p>
<div class="body">
${p.body}
</div>
<nav class="turn" aria-label="Next and previous page">
${before ? `<a class="back" href="${href(before.id)}"><span>Back</span>${esc(before.nav)}</a>` : ""}
${after ? `<a class="next" href="${href(after.id)}"><span>Next</span>${esc(after.nav)}</a>` : ""}
</nav>
</main>
${p.headings.length > 1 ? `<nav class="toc" aria-label="On this page"><p class="cat">On this page</p>${p.headings.map((h) => `<a href="#${h.at}">${h.name}</a>`).join("")}</nav>` : ""}
</div>
${footer}
<script src="/menu.js" defer></script>
<script src="/docs.js" defer></script>
</body>
</html>
`);
});

writeFileSync(`${root}site/sitemap.xml`, `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${["/", ...pages.map((p) => href(p.id))].map((path) => `<url><loc>${SITE}${path}</loc></url>`).join("\n")}
</urlset>
`);
console.log(`${pages.length} pages in site/docs`);
