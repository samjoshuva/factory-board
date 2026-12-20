#!/bin/sh
# Builds the app's browser demo (sample data, no shell) into site/demo, for the website.
# Usage: scripts/build-site-demo.sh [source folder, default: this repo]. The source is copied, never changed.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
from=$(cd "${1:-$root}" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for f in src public design-tokens index.html package.json vite.config.ts tsconfig.json tailwind.config.ts postcss.config.js; do
  cp -R "$from/$f" "$work/"
done
# The sample data reads the engine's built-in blueprint and skill files.
mkdir -p "$work/crates/engine" && cp -R "$from/crates/engine/src" "$work/crates/engine/src"
ln -s "$root/node_modules" "$work/node_modules"
cd "$work"

# The sample repos carry a made-up owner on the public site.
LC_ALL=C grep -rl samjoshuva src | while read -r f; do sed -i.bak 's/samjoshuva/harbor/g' "$f" && rm "$f.bak"; done

# The site allows no inline scripts, so the theme script moves to a file.
python3 - <<'PY'
import re
s = open("index.html").read()
m = re.search(r"<script>(.*?)</script>", s, re.S)
# The site is light only, so the demo starts light until someone picks a theme in it.
light = 'try { localStorage.getItem("theme") || localStorage.setItem("theme", "light"); } catch (e) {}\n'
open("public/theme.js", "w").write(light + m.group(1))
s = s.replace(m.group(0), '<script src="/demo/theme.js"></script>')
s = s.replace("<title>Factory</title>", '<title>Factory, with sample data</title>\n    <meta name="robots" content="noindex" />')
open("index.html", "w").write(s)
PY
npx vite build --base=/demo/ --outDir "$root/site/demo" --emptyOutDir --logLevel warn
if grep -rl samjoshuva "$root/site/demo"; then echo "a real account name is in the build" >&2; exit 1; fi
echo "built site/demo"
