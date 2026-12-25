#!/usr/bin/env bash
# Builds Soranix on Linux and packs it with GTK, GStreamer and what these need into one AppImage.
# It runs on systems that are as new as the one it is built on, or newer.
# Needs the packages and the Rust toolchain from the README, and patchelf, curl and file.
# The two packing tools are fetched once, and only used when their SHA-256 is right.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
[ "$(uname -m)" = x86_64 ] || { echo "Error: only for x86_64 (this is $(uname -m))." >&2; exit 1; }

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
TOOLS="$TARGET/appimage-tools"
APP="$TARGET/appimage/Soranix.AppDir"
OUT="$TARGET/release/bundle/appimage"
NAME="Soranix-Rust-${VERSION}-linux-x86_64.AppImage"

fetch() { # name, address, SHA-256
    if ! echo "$3  $TOOLS/$1" | sha256sum -c --quiet - 2>/dev/null; then
        curl -fL --retry 3 --proto '=https' -o "$TOOLS/$1" "$2"
        echo "$3  $TOOLS/$1" | sha256sum -c -
    fi
    chmod +x "$TOOLS/$1"
}
mkdir -p "$TOOLS" "$OUT"
GH=https://github.com
fetch linuxdeploy "$GH/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage" \
    c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
fetch appimagetool "$GH/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime "$GH/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64" \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

echo "==> Building Soranix $VERSION..."
# The paths of this computer don't belong in the program.
CARGO_ENCODED_RUSTFLAGS="$(printf -- '--remap-path-prefix=%s=cargo\x1f--remap-path-prefix=%s=soranix' \
    "${CARGO_HOME:-$HOME/.cargo}" "$ROOT")" cargo build --release --locked -p soranix-native

echo "==> Collecting its files..."
var() { pkg-config --variable="$1" "$2"; }
rm -rf "${APP:?}"
mkdir -p "$APP"/usr/{bin,lib/gstreamer-1.0,lib/gio/modules,lib/gdk-pixbuf-2.0/loaders} \
    "$APP"/usr/{libexec/gstreamer-1.0,share/glib-2.0/schemas,share/icons,share/licenses,share/soranix}
touch "$APP/usr/share/soranix/package" # (src/desktop/package.rs looks for it)
install -m755 "$TARGET/release/soranix-native" "$APP/usr/bin/"

# shellcheck source=scripts/gst-plugins.sh
. "$ROOT/scripts/gst-plugins.sh"
from="$(var pluginsdir gstreamer-1.0)"
for p in $plugins; do
    if [ -f "$from/libgst$p.so" ]; then cp "$from/libgst$p.so" "$APP/usr/lib/gstreamer-1.0/"; fi
done
cp "$(var pluginscannerdir gstreamer-1.0)/gst-plugin-scanner" "$APP/usr/libexec/gstreamer-1.0/"
cp "$(var giomoduledir gio-2.0)"/libgio{gnutls,openssl}.so "$APP/usr/lib/gio/modules/" 2>/dev/null || true
loaders="$(var gdk_pixbuf_moduledir gdk-pixbuf-2.0)"
cp "$loaders"/*.so "$APP/usr/lib/gdk-pixbuf-2.0/loaders/"
sed "s#\"$loaders/#\"@PACKAGE@/lib/gdk-pixbuf-2.0/loaders/#" \
    "$(var gdk_pixbuf_cache_file gdk-pixbuf-2.0)" >"$APP/usr/lib/gdk-pixbuf-2.0/loaders.cache"
grep -q svg "$APP/usr/lib/gdk-pixbuf-2.0/loaders.cache" || { echo "Error: no SVG pictures (librsvg2-common)." >&2; exit 1; }
share="$(var prefix gtk+-3.0)/share"
# GTK tells the kinds of pictures apart by this list. Desktops have it, bare systems may not.
mkdir -p "$APP/usr/share/mime"
cp "$share/mime/mime.cache" "$APP/usr/share/mime/"
cp "$share"/glib-2.0/schemas/org.gtk.Settings.*.xml "$APP/usr/share/glib-2.0/schemas/"
glib-compile-schemas "$APP/usr/share/glib-2.0/schemas"
cp -r "$share/icons/Adwaita" "$share/icons/hicolor" "$APP/usr/share/icons/"

cp LICENSE "$APP/usr/share/licenses/Soranix.txt"
mkdir -p "$APP/usr/share/licenses/fonts"
cp crates/soranix-native/assets/fonts/*.LICENSE.txt "$APP/usr/share/licenses/fonts/"
cp crates/soranix-native/assets/milkdrop/LICENSE.txt "$APP/usr/share/licenses/MilkDrop.txt"

cat >"$TOOLS/soranix.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Soranix
Comment=Classic-style music player
Exec=soranix-native %F
Icon=soranix
Categories=AudioVideo;Audio;Player;
MimeType=audio/mpeg;audio/flac;audio/ogg;audio/x-wav;audio/mp4;
StartupWMClass=soranix-native
Terminal=false
DESKTOP

echo "==> Adding the libraries..."
# Two that no file names: they are opened by name while Soranix runs.
extra=()
for l in libsoup-3.0.so.0 libayatana-appindicator3.so.1 libappindicator3.so.1; do
    path="$(ldconfig -p | sed -n "s#^\s*$l (.*x86-64.*) => ##p" | head -1)"
    if [ -n "$path" ]; then extra+=(--library "$path"); fi
done
# (without FUSE, as on a build machine; the libraries of the system are stripped already)
export APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1 ARCH=x86_64
"$TOOLS/linuxdeploy" --appdir "$APP" --executable "$APP/usr/bin/soranix-native" \
    --desktop-file "$TOOLS/soranix.desktop" \
    --icon-file crates/soranix-native/assets/icons/icon-512.png --icon-filename soranix \
    --deploy-deps-only "$APP/usr/lib/gstreamer-1.0" \
    --deploy-deps-only "$APP/usr/lib/gio/modules" \
    --deploy-deps-only "$APP/usr/lib/gdk-pixbuf-2.0/loaders" \
    --deploy-deps-only "$APP/usr/libexec/gstreamer-1.0" \
    --exclude-library 'libwayland-client.so*' \
    --exclude-library 'libwayland-cursor.so*' \
    --exclude-library 'libwayland-egl.so*' "${extra[@]}"
# Every one of them finds the libraries of the package first.
rpath() { # folder below usr, way to usr/lib
    find "$APP/usr/$1" -maxdepth 1 -type f \( -name '*.so*' -o -perm -u+x \) \
        -exec patchelf --set-rpath "\$ORIGIN/$2" {} \;
}
rpath bin ../lib
rpath lib/gstreamer-1.0 ..
rpath lib/gio/modules ../..
rpath lib/gdk-pixbuf-2.0/loaders ../..
rpath libexec/gstreamer-1.0 ../../lib

echo "==> Packing $NAME..."
# (appimagetool writes over an older package of the same name)
"$TOOLS/appimagetool" --no-appstream --runtime-file "$TOOLS/runtime" "$APP" "$OUT/$NAME"
chmod +x "$OUT/$NAME"
cd "$OUT"
sha256sum "$NAME" | tee "$NAME.sha256"
ls -lh "$NAME"
