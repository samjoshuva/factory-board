// Gathers what the three release builds made into one folder and writes the latest.json that
// installed apps read. Fails when any system's download or signature is missing.
//   node scripts/release-files.mjs <folder with the builds> <folder to fill> <notes file>
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

const [from, to, notesFile] = process.argv.slice(2);
if (!from || !to || !notesFile) {
  console.error("Usage: node scripts/release-files.mjs <builds> <out> <notes file>");
  process.exit(1);
}

const { version } = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
const downloads = `https://github.com/samjoshuva/factory-board/releases/download/v${version}`;
const files = readdirSync(from, { recursive: true, withFileTypes: true })
  .filter((f) => f.isFile())
  .map((f) => join(f.parentPath, f.name));

const problems = [];
const one = (what, ending) => {
  const found = files.filter((f) => f.endsWith(ending));
  if (found.length !== 1) problems.push(`${what}: expected one file ending in ${ending}, found ${found.length}.`);
  return found[0];
};

mkdirSync(to, { recursive: true });
const keep = (file, name = basename(file)) => {
  copyFileSync(file, join(to, name));
  return name;
};

// An app looks for its own kind of installer first, then for its system alone. Apps already
// installed on Macs ask for darwin-aarch64, so that name must never go away.
const systems = [
  { what: "Mac update", ending: ".app.tar.gz", keys: ["darwin-aarch64", "darwin-aarch64-app"], name: "Factory_aarch64.app.tar.gz" },
  { what: "Ubuntu package", ending: "_amd64.deb", keys: ["linux-x86_64", "linux-x86_64-deb"] },
  { what: "Windows installer", ending: "_x64-setup.exe", keys: ["windows-x86_64", "windows-x86_64-nsis"] },
];

const dmg = one("Mac download", "_aarch64.dmg");
const found = systems.map((s) => ({ ...s, file: one(s.what, s.ending), sig: one(`${s.what} signature`, `${s.ending}.sig`) }));
for (const f of [dmg, found[1].file, found[2].file]) {
  if (f && !basename(f).includes(`_${version}_`)) problems.push(`${basename(f)} is not version ${version}.`);
}
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}

keep(dmg);
const platforms = {};
for (const { file, sig, keys, name } of found) {
  const kept = keep(file, name);
  keep(sig, `${kept}.sig`);
  const signature = readFileSync(sig, "utf8").trim();
  for (const key of keys) platforms[key] = { signature, url: `${downloads}/${kept}` };
}
const latest = { version, notes: readFileSync(notesFile, "utf8").trim(), pub_date: new Date().toISOString(), platforms };
writeFileSync(join(to, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
console.log(readdirSync(to).join("\n"));
