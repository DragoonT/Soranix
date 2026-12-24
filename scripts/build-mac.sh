#!/usr/bin/env bash
# Builds Soranix on a Mac and packs it with GTK, GStreamer and what these need: Soranix.app in a DMG.
# It runs on Macs with the same kind of processor and the same macOS or a newer one, because that
# is what Homebrew's libraries are made for. The app is not signed by an Apple developer account.
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
    echo "Error: build-mac.sh must be run on macOS (detected $(uname -s))." >&2
    exit 1
fi
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
if ! command -v brew >/dev/null 2>&1; then
    echo "Error: Homebrew is needed for GTK 3 and GStreamer (see the README)." >&2
    exit 1
fi

BREW="$(brew --prefix)"
export PKG_CONFIG_PATH="$BREW/lib/pkgconfig:$BREW/share/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(uname -m)"
MACOS="$(sw_vers -productVersion | cut -d. -f1).0"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="$TARGET/release/bundle/macos"
APP="$OUT/Soranix.app"
RES="$APP/Contents/Resources"
DMG="$OUT/Soranix-Rust-${VERSION}-macOS-${ARCH}.dmg"

echo "==> Building Soranix $VERSION for macOS $MACOS ($ARCH)..."
# The paths of this computer don't belong in the program. (The room in the header is for the
# new addresses of the libraries.)
MACOSX_DEPLOYMENT_TARGET="$MACOS" \
    CARGO_ENCODED_RUSTFLAGS="$(printf -- '--remap-path-prefix=%s=cargo\x1f--remap-path-prefix=%s=soranix\x1f-Clink-arg=-Wl,-headerpad_max_install_names' \
        "${CARGO_HOME:-$HOME/.cargo}" "$ROOT")" \
    cargo build --release --locked -p soranix-native

echo "==> Collecting its files..."
var() { pkg-config --variable="$1" "$2"; }
rm -rf "${APP:?}"
mkdir -p "$APP/Contents/MacOS" "$RES"/lib/{gstreamer-1.0,gio/modules,gdk-pixbuf-2.0/loaders} \
    "$RES"/{libexec/gstreamer-1.0,etc/fonts,etc/ssl/certs} \
    "$RES"/share/{glib-2.0/schemas,icons,licenses/fonts,licenses/libraries,soranix}
touch "$RES/share/soranix/package" # (src/desktop/package.rs looks for it)
install -m755 "$TARGET/release/soranix-native" "$APP/Contents/MacOS/soranix-native"

# shellcheck source=scripts/gst-plugins.sh
. "$ROOT/scripts/gst-plugins.sh"
for p in $plugins; do
    # (macOS plays AAC and H.264 itself: FFmpeg would double the size)
    if [ "$p" = libav ]; then continue; fi
    file="$BREW/lib/gstreamer-1.0/libgst$p.dylib"
    if [ -f "$file" ]; then cp "$file" "$RES/lib/gstreamer-1.0/"; fi
done
cp "$(var pluginscannerdir gstreamer-1.0)/gst-plugin-scanner" "$RES/libexec/gstreamer-1.0/"
# (GLib calls its modules .so on a Mac, too)
cp "$BREW"/lib/gio/modules/libgiognutls.* "$RES/lib/gio/modules/"
loaders="$(var gdk_pixbuf_moduledir gdk-pixbuf-2.0)"
if [ ! -d "$loaders" ]; then loaders="$BREW/lib/gdk-pixbuf-2.0/2.10.0/loaders"; fi
for f in "$loaders"/*; do cp -L "$f" "$RES/lib/gdk-pixbuf-2.0/loaders/"; done
gdk-pixbuf-query-loaders "$loaders"/* |
    sed -E 's#^"[^"]*/([^"/]+)"#"@PACKAGE@/lib/gdk-pixbuf-2.0/loaders/\1"#' >"$RES/lib/gdk-pixbuf-2.0/loaders.cache"
cp "$BREW"/share/glib-2.0/schemas/org.gtk.Settings.*.xml "$RES/share/glib-2.0/schemas/"
glib-compile-schemas "$RES/share/glib-2.0/schemas"
cp -RL "$BREW/share/icons/Adwaita" "$BREW/share/icons/hicolor" "$RES/share/icons/"
cp -RL "$BREW/etc/fonts/" "$RES/etc/fonts/"
cp -L "$BREW/etc/ca-certificates/cert.pem" "$RES/etc/ssl/certs/ca-bundle.crt"

echo "==> Adding the libraries..."
# (GStreamer opens libsoup by its name: no file says that it needs it)
/usr/bin/python3 scripts/mac-libraries.py "$APP/Contents" "$BREW/lib" "$BREW/lib/libsoup-3.0.0.dylib"

cp LICENSE "$RES/share/licenses/Soranix.txt"
cp crates/soranix-native/assets/fonts/*.LICENSE.txt "$RES/share/licenses/fonts/"
cp crates/soranix-native/assets/milkdrop/LICENSE.txt "$RES/share/licenses/MilkDrop.txt"
brew deps --union gtk+3 gstreamer librsvg adwaita-icon-theme glib-networking | while read -r f; do
    find "$BREW/opt/$f/" -maxdepth 1 \( -name 'COPYING*' -o -name 'LICENSE*' -o -name 'LICENCE*' \) -type f |
        while read -r l; do cp "$l" "$RES/share/licenses/libraries/${f//\//-}-$(basename "$l")"; done
done

ICONS="$(mktemp -d)/soranix.iconset"
mkdir "$ICONS"
for n in 16 32 128 256; do
    sips -z $n $n crates/soranix-native/assets/icons/icon-512.png --out "$ICONS/icon_${n}x${n}.png" >/dev/null
    sips -z $((n * 2)) $((n * 2)) crates/soranix-native/assets/icons/icon-512.png --out "$ICONS/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns -o "$RES/soranix.icns" "$ICONS"

cat >"$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Soranix</string>
    <key>CFBundleDisplayName</key>
    <string>Soranix</string>
    <key>CFBundleIdentifier</key>
    <string>com.soranix.native</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleExecutable</key>
    <string>soranix-native</string>
    <key>CFBundleIconFile</key>
    <string>soranix</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key>
    <string>${MACOS}</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"

echo "==> Packing $(basename "$DMG")..."
STAGE="$(mktemp -d)"
trap 'rm -rf "${STAGE:?}"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
for try in 1 2 3; do
    # (macOS sometimes still reads the new files: "Resource busy")
    if hdiutil create -volname "Soranix" -srcfolder "$STAGE" -ov -format UDZO "$DMG"; then break; fi
    if [ "$try" = 3 ]; then exit 1; fi
    sleep 10
done
cd "$OUT"
shasum -a 256 "$(basename "$DMG")" | tee "$(basename "$DMG").sha256"
ls -lh "$(basename "$DMG")"
