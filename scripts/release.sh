#!/bin/zsh
# Builds a shareable DMG: scripts/release.sh  →  src-tauri/target/release/Easy2File Converter.dmg
set -euo pipefail
cd "$(dirname "$0")/.."

NAME="Easy2File Converter"
VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
APP="src-tauri/target/release/bundle/macos/$NAME.app"
OUT="src-tauri/target/release/${NAME}_${VERSION}_aarch64.dmg"

npm run tauri build -- --bundles app

# dmgbuild lays out the installer window precisely (including hidden files).
VENV=".tools/venv"
if [ ! -x "$VENV/bin/dmgbuild" ]; then
  python3 -m venv "$VENV"
  "$VENV/bin/pip" install --quiet "dmgbuild==2.0.0"
fi
rm -f "$OUT"
"$VENV/bin/dmgbuild" -s scripts/dmg-settings.py -D app="$APP" "$NAME" "$OUT"
hdiutil verify "$OUT" >/dev/null
echo "Built $OUT"
