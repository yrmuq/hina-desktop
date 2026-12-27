#!/usr/bin/env bash
set -euo pipefail
binary=$(realpath "$1")
tool=$(realpath "$2")
runtime=$(realpath "$3")
dest=$(realpath -m "$4")
fonts_dir="${5:-}"
root=$(realpath "$(dirname "$0")/..")
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
appdir="$work/Hina.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/hina/languages" "$appdir/usr/share/hina/fonts" "$appdir/usr/share/hina/icons" "$appdir/usr/share/doc/hina"
install -m755 "$binary" "$appdir/usr/bin/hina-desktop"
install -m644 "$root/languages/English.ini" "$appdir/usr/share/hina/languages/English.ini"
install -m644 "$root/languages/Russian.ini" "$appdir/usr/share/hina/languages/Russian.ini"
install -m644 "$root/LICENSE" "$appdir/usr/share/doc/hina/LICENSE"
install -m644 "$root/assets/NOTICE" "$appdir/usr/share/doc/hina/NOTICE"
if [[ -n "$fonts_dir" && -d "$fonts_dir" ]]; then
    for f in Roboto-Regular.ttf Roboto-Medium.ttf Roboto-Bold.ttf NotoColorEmoji.ttf; do
        if [[ -f "$fonts_dir/$f" ]]; then
            install -m644 "$fonts_dir/$f" "$appdir/usr/share/hina/fonts/$f"
        fi
    done
fi
if [[ "${HINA_CHANNEL:-dev}" = stable ]]; then
    cp hina.desktop "$appdir"
    install -m644 hina-square.png "$appdir/hina.png"
else
    sed -e 's/^Name=Hina$/Name=Hina dev/' -e 's/^Icon=hina$/Icon=hina-dev/' -e 's/^Exec=hina-desktop$/Exec=hina-desktop-dev/' hina.desktop > "$appdir/io.github.yrmuq.hina.dev.desktop"
    install -m644 hina-square.png "$appdir/hina-dev.png"
    ln -s hina-desktop "$appdir/usr/bin/hina-desktop-dev"
fi
install -m644 hina-square.png "$appdir/usr/share/hina/icons/hina-square.png"
install -m644 hina-round.png "$appdir/usr/share/hina/icons/hina-round.png"
chmod -R a+rX "$appdir"
ln -s usr/bin/hina-desktop "$appdir/AppRun"

# Verify no host-coupled libraries were accidentally bundled per AppImage excludelist.
if find "$appdir/usr/lib" -maxdepth 2 -type f 2>/dev/null | grep -E '/(libc|libm|libpthread|libdl|libGL|libEGL|libvulkan|libdrm|libgbm|libwayland-|libX11|libxcb\.so|libfontconfig)\.so'; then
    echo "Refusing to bundle host-coupled libraries inside AppDir" >&2
    exit 1
fi

cd "$work"
ARCH=x86_64 "$tool" --appimage-extract-and-run --runtime-file "$runtime" Hina.AppDir "$dest"
