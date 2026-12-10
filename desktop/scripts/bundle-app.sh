#!/usr/bin/env bash
# Builds Papercast.app from a release build; with --install also copies it to /Applications
# (or ~/Applications when that is not writable). Never touches any data folder.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=target/bundle/Papercast.app

cargo build --release -p papercast-desktop

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/papercast-desktop "$APP/Contents/MacOS/Papercast"

ICON_KEY=""
if [ -f app/assets/AppIcon.icns ]; then
  cp app/assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
  ICON_KEY='<key>CFBundleIconFile</key><string>AppIcon</string>'
fi

# No LSUIElement: like `cargo run`, the app has a Dock icon and also lives in the menu bar.
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Papercast</string>
  <key>CFBundleDisplayName</key><string>Papercast</string>
  <key>CFBundleIdentifier</key><string>com.papercast.desktop</string>
  <key>CFBundleExecutable</key><string>Papercast</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  $ICON_KEY
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Ad-hoc signature: enough to run on the Mac that built it (no notarization).
codesign --force --sign - "$APP"
echo "Built $APP"

[ "${1:-}" = "--install" ] || exit 0

if pgrep -x Papercast >/dev/null; then
  echo "Papercast is running. Quit it from the menu bar first, then run this again." >&2
  exit 1
fi
if [ -w /Applications ]; then DEST=/Applications; else DEST="$HOME/Applications"; mkdir -p "$DEST"; fi
rm -rf "$DEST/Papercast.app"
ditto "$APP" "$DEST/Papercast.app"
echo "Installed $DEST/Papercast.app (not started)"
