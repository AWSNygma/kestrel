#!/bin/sh
# Build Kestrel.app (the desktop GUI) and optionally install it.
#   scripts/make-app.sh            -> target/Kestrel.app
#   scripts/make-app.sh --install  -> also copies to ~/Applications
set -eu
cd "$(dirname "$0")/.."

cargo build --release --bin kestrel-gui

APP=target/Kestrel.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/kestrel-gui "$APP/Contents/MacOS/Kestrel"

# Icon: render every size macOS wants from the 1024px master.
ICONSET=target/Kestrel.iconset
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
[ -f assets/icon_1024.png ] || python3 scripts/make_icon.py assets/icon_1024.png
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon_1024.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d assets/icon_1024.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Kestrel.icns"
rm -rf "$ICONSET"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Kestrel</string>
  <key>CFBundleDisplayName</key><string>Kestrel</string>
  <key>CFBundleIdentifier</key><string>io.github.awsnygma.kestrel</string>
  <key>CFBundleExecutable</key><string>Kestrel</string>
  <key>CFBundleIconFile</key><string>Kestrel</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST

# Ad-hoc sign so macOS treats the bundle as one consistent app.
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
echo "built $APP"

if [ "${1:-}" = "--install" ]; then
  mkdir -p "$HOME/Applications"
  rm -rf "$HOME/Applications/Kestrel.app"
  cp -R "$APP" "$HOME/Applications/"
  echo "installed $HOME/Applications/Kestrel.app"
fi
