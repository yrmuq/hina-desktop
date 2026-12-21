#!/usr/bin/env bash
set -euo pipefail
binary=$(realpath "$1")
tool=$(realpath "$2")
runtime=$(realpath "$3")
dest=$(realpath -m "$4")
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/Hina.AppDir/usr/bin"
install -m755 "$binary" "$work/Hina.AppDir/usr/bin/hina-desktop"
cp hina.desktop hina.svg "$work/Hina.AppDir"
convert -background none hina.svg -resize 256x256 "$work/Hina.AppDir/hina.png"
chmod -R a+rX "$work/Hina.AppDir"
ln -s usr/bin/hina-desktop "$work/Hina.AppDir/AppRun"
cd "$work"
ARCH=x86_64 "$tool" --appimage-extract-and-run --runtime-file "$runtime" Hina.AppDir "$dest"
