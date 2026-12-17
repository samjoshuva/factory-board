// Put the update key's public half into tauri.conf.json, or stop if it holds another one.
import { readFileSync, writeFileSync } from "node:fs";

const [conf, pub] = process.argv.slice(2);
const text = readFileSync(conf, "utf8");
const config = JSON.parse(text);
const want = readFileSync(pub, "utf8").trim();
const have = config.plugins.updater.pubkey;
if (have && have !== want) {
  console.error(`${conf} holds a different public key than ${pub}`);
  process.exit(1);
}
if (!have) {
  // A text edit, so the file keeps its own layout.
  writeFileSync(conf, text.replace('"pubkey": ""', `"pubkey": ${JSON.stringify(want)}`));
}
