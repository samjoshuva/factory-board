// The app's version has one source: package.json. tauri.conf.json reads it from there.
// Run with a tag (`node scripts/check-version.mjs v0.1.0-beta.3`) to check the tag matches it.
import { readFileSync } from "node:fs";

const root = new URL("../", import.meta.url);
const read = (path) => JSON.parse(readFileSync(new URL(path, root), "utf8"));

const version = read("package.json").version;
const problems = [];

if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) problems.push(`package.json version "${version}" is not a semantic version.`);

const tauriVersion = read("src-tauri/tauri.conf.json").version;
if (tauriVersion !== "../package.json") {
  problems.push(`src-tauri/tauri.conf.json version must be "../package.json" (it reads the one source), not ${JSON.stringify(tauriVersion)}.`);
}

const tag = process.argv[2];
if (tag && tag.replace(/^refs\/tags\//, "") !== `v${version}`) {
  problems.push(`The tag ${tag} does not match package.json version ${version}. Fix: tag v${version}, or change the version first.`);
}

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`Version ${version}${tag ? ` matches ${tag}` : ""}.`);
