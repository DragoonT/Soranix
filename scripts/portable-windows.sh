#!/usr/bin/env bash
# Builds Soranix on Windows and puts it in a folder together with everything it needs
# (GTK, GStreamer, fonts settings, certificates): it then runs on a PC without MSYS2.
# Needs the MSYS2 packages and the Rust toolchain from the README. Run it from the UCRT64 shell or Git Bash.
# usage: scripts/portable-windows.sh [an already built Soranix.exe]
# OUT=folder puts it somewhere else: Windows tools fail when the whole path gets too long.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UCRT="${MSYS2_UCRT64:-/c/msys64/ucrt64}"
[ -d "$UCRT/bin" ] || UCRT=/ucrt64
export PATH="$UCRT/bin:$PATH"
OUT="${OUT:-$ROOT/target/portable/Soranix-Rust}"
cd "$ROOT"

exe="${1:-}"
if [ -z "$exe" ]; then
    # The paths of this computer don't belong in the program.
    home="$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")"
    CARGO_ENCODED_RUSTFLAGS="$(printf -- '--remap-path-prefix=%s=cargo\x1f--remap-path-prefix=%s=soranix' \
        "$home" "$(cygpath -w "$ROOT")")" \
        RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable-x86_64-pc-windows-gnu}" \
        cargo build --release --locked -p soranix-native --target x86_64-pc-windows-gnu
    exe="${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnu/release/soranix-native.exe"
fi

rm -rf "$OUT"
mkdir -p "$OUT"/{bin,licenses,lib/gstreamer-1.0,lib/gio/modules,libexec/gstreamer-1.0,etc/ssl/certs,share/icons}
cp "$exe" "$OUT/bin/Soranix.exe"

# What playing, the equalizer, the visualizer and the video view use.
plugins="coreelements coretracers playback typefindfunctions autodetect app gio soup
 audioconvert audioresample audiorate volume equalizer spectrum audiofx level replaygain
 wasapi wasapi2 directsound audioparsers mpg123 flac ogg vorbis opus opusparse speex theora
 isomp4 matroska wavparse wavpack aiff auparse alaw mulaw adpcmdec faad fdkaac libav asf
 id3demux apetag icydemux taglib musepack modplug sndfile rawparse mpegtsdemux mpegpsdemux
 hls dash adaptivedemux2 smoothstreaming flv avi subparse pbtypes tcp
 vpx dav1d aom openh264 mediafoundation videoconvertscale videofilter videorate videoparsersbad
 videocrop deinterlace overlaycomposition gdkpixbuf jpeg png"
for p in $plugins; do
    file="$UCRT/lib/gstreamer-1.0/libgst$p.dll"
    if [ -f "$file" ]; then cp "$file" "$OUT/lib/gstreamer-1.0/"; fi
done
cp "$UCRT/libexec/gstreamer-1.0/gst-plugin-scanner.exe" "$OUT/libexec/gstreamer-1.0/"
cp "$UCRT"/lib/gio/modules/libgio{gnutls,openssl}.dll "$OUT/lib/gio/modules/" 2>/dev/null || true
loaders=lib/gdk-pixbuf-2.0/2.10.0
mkdir -p "$OUT/$loaders/loaders"
for l in png jpeg gif bmp ico tiff; do
    cp "$UCRT/$loaders/loaders/libpixbufloader-$l.dll" "$OUT/$loaders/loaders/" 2>/dev/null || true
done
cp "$UCRT/$loaders/loaders/pixbufloader_svg.dll" "$OUT/$loaders/loaders/" 2>/dev/null || true
cp -r "$UCRT/etc/fonts" "$UCRT/etc/gtk-3.0" "$OUT/etc/"
cp "$UCRT/etc/ssl/certs/ca-bundle.crt" "$OUT/etc/ssl/certs/"
mkdir -p "$OUT/share/glib-2.0/schemas"
cp "$UCRT"/share/glib-2.0/schemas/org.gtk.Settings.*.xml "$OUT/share/glib-2.0/schemas/"
glib-compile-schemas "$OUT/share/glib-2.0/schemas"
cp -r "$UCRT/share/fontconfig" "$OUT/share/"
cp -r "$UCRT/share/icons/Adwaita" "$UCRT/share/icons/hicolor" "$OUT/share/icons/"

# Every library those files need, and the ones these need in turn.
declare -A have
todo=("$OUT"/bin/Soranix.exe "$OUT"/lib/gstreamer-1.0/*.dll "$OUT"/lib/gio/modules/*.dll
    "$OUT/$loaders"/loaders/*.dll "$OUT"/libexec/gstreamer-1.0/*.exe)
while [ "${#todo[@]}" -gt 0 ]; do
    names="$(objdump -p "${todo[@]}" | sed -n 's/^\s*DLL Name: //p' | tr -d '\r' | sort -u)"
    todo=()
    for n in $names; do
        if [ -z "${have[$n]:-}" ] && [ -f "$UCRT/bin/$n" ]; then
            cp "$UCRT/bin/$n" "$OUT/bin/"
            todo+=("$OUT/bin/$n")
        fi
        have[$n]=1
    done
done
# GLib starts other programs through these.
cp "$UCRT"/bin/gspawn-win64-helper*.exe "$OUT/bin/"
gdk-pixbuf-query-loaders "$OUT/$loaders"/loaders/*.dll |
    sed -E 's#^"[^"]*/(loaders/[^"/]+\.dll)"#"lib/gdk-pixbuf-2.0/2.10.0/\1"#' >"$OUT/$loaders/loaders.cache"

cp "$ROOT/LICENSE" "$OUT/licenses/Soranix.txt"
cp -r "$UCRT/share/licenses" "$OUT/licenses/libraries"
printf '%s\r\n' '@echo off' \
    'rem Starts Soranix. Its settings stay in this folder, in "Soranix Data".' \
    'set "SORANIX_PORTABLE_DIR=%~dp0."' \
    'start "" "%~dp0bin\Soranix.exe" %*' >"$OUT/Start Soranix.cmd"
echo "Ready: $OUT"
du -sh "$OUT" | cut -f1
