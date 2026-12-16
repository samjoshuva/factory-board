#!/usr/bin/env bash
# Build the version in src-tauri/tauri.conf.json, sign it for the in-app updater and put it in
# site/download with latest.json. Publishing the site is a separate step, printed at the end.
# The first run makes the signing key. Keep it and its password: without them no installed app
# will accept another update.
set -euo pipefail
cd "$(dirname "$0")/.."

key="${FACTORY_UPDATE_KEY:-$HOME/.tauri/factory-update.key}"
[ -f "$key" ] || pnpm tauri signer generate -w "$key"

conf=src-tauri/tauri.conf.json
node -e '
  const fs = require("fs");
  const [conf, pub] = process.argv.slice(1);
  const text = fs.readFileSync(conf, "utf8");
  const want = fs.readFileSync(pub, "utf8").trim();
  const have = JSON.parse(text).plugins.updater.pubkey;
  if (have && have !== want) { console.error("tauri.conf.json holds a different public key than " + pub); process.exit(1); }
  if (!have) fs.writeFileSync(conf, text.replace('"pubkey": ""', `"pubkey": "${want}"`));
' "$conf" "$key.pub"

version=$(node -p "require('./$conf').version")
if grep -q "\"version\": \"$version\"" site/download/latest.json 2>/dev/null; then
  echo "Version $version is already in site/download. Raise \"version\" in $conf first." >&2
  exit 1
fi

if [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD+x}" ]; then
  read -r -s -p "Password of the update key: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  echo
fi
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")" pnpm tauri build --bundles app,dmg --config '{"bundle":{"createUpdaterArtifacts":true}}'

arch=$(uname -m | sed 's/arm64/aarch64/')
bundle="${CARGO_TARGET_DIR:-target}/release/bundle"
mkdir -p site/download
rm -f site/download/*.dmg site/download/*.app.tar.gz
cp "$bundle"/dmg/Factory_"$version"_*.dmg "site/download/Factory-$version.dmg"
cp "$bundle/macos/Factory.app.tar.gz" "site/download/Factory-$version.app.tar.gz"

VERSION="$version" ARCH="$arch" SIG="$(cat "$bundle/macos/Factory.app.tar.gz.sig")" NOTES="${NOTES:-}" node -e '
  const { VERSION, ARCH, SIG, NOTES } = process.env;
  require("fs").writeFileSync("site/download/latest.json", JSON.stringify({
    version: VERSION,
    notes: NOTES,
    pub_date: new Date().toISOString(),
    platforms: { [`darwin-${ARCH}`]: { signature: SIG, url: `https://factory.dpaperwork.in/download/Factory-${VERSION}.app.tar.gz` } },
  }, null, 2) + "\n");
'
sed -i '' -E "s#/download/Factory-[^\"]+\.dmg#/download/Factory-$version.dmg#g" site/index.html

echo "Built $version for $arch. To publish:  cd site && vercel deploy --prod"
