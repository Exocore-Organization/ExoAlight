#!/bin/sh
# Build a native package for the current Debian architecture, without root.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
export CARGO_TARGET_DIR="$root/target"
arch=$(dpkg --print-architecture)
host=$(rustc -vV | awk '/^host:/ {print $2}')
case "$arch:$host" in
    amd64:x86_64-unknown-linux-gnu|arm64:aarch64-unknown-linux-gnu|i386:i686-unknown-linux-gnu|armhf:armv7-unknown-linux-gnueabihf) ;;
    *) echo "Build on a matching Debian and Rust host (got $arch, $host)." >&2; exit 1 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
out="$root/target/dist"
case "$*" in
    --preview) out="$out/preview" ;;
    "") ;;
    *) echo "Usage: scripts/package-deb.sh [--preview]" >&2; exit 2 ;;
esac
if [ "${EXOALIGHT_LOCAL_ONLY:-0}" = 1 ]; then out="$out/local-only"; fi
mkdir -p "$out"
tmp=$(mktemp -d "$root/target/deb.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
app="$tmp/pkg"
mkdir -p "$app"
bash scripts/cloudflared.sh deb "$app"
cargo build --locked --release -p exoalight-app --bin exoalight
install -Dm755 target/release/exoalight "$app/usr/bin/exoalight"
if [ "${1:-}" = --preview ]; then
    python3 scripts/check-template.py "$arch" "$app/usr/bin/exoalight"
fi
install -Dm644 packaging/linux/ExoAlight.desktop "$app/usr/share/applications/ExoAlight.desktop"
for pair in "scalable exoalight.svg" "128x128 window.png" "1024x1024 exoalight.png"; do
    set -- $pair
    install -Dm644 "app/assets/brand/$2" "$app/usr/share/icons/hicolor/$1/apps/ExoAlight.${2##*.}"
done
for icon in packaging/linux/icons/*.png; do
    size=$(basename "$icon" .png)
    install -Dm644 "$icon" "$app/usr/share/icons/hicolor/${size}x${size}/apps/ExoAlight.png"
done
# Older launchers search pixmaps when no icon theme is available.
mkdir -p "$app/usr/share/pixmaps"
ln -s ../icons/hicolor/128x128/apps/ExoAlight.png "$app/usr/share/pixmaps/ExoAlight.png"
doc="$app/usr/share/doc/exoalight"
install -Dm644 LICENSE "$doc/copyright"
install -m644 app/assets/fonts/LICENSE*.txt README.md "$doc/"
mkdir "$tmp/debian" "$app/DEBIAN"
printf 'Source: exoalight\nSection: video\nPriority: optional\n' > "$tmp/debian/control"
libs=$(cd "$tmp" && dpkg-shlibdeps -O -e"$app/usr/bin/exoalight")
size=$(du -sk "$app/usr" | cut -f1)
cat > "$app/DEBIAN/control" <<CONTROL
Package: exoalight
Version: $version-1
Section: video
Priority: optional
Architecture: $arch
Maintainer: ExoCore Organization <root@localhost>
Installed-Size: $size
Depends: ${libs#shlibs:Depends=}, curl, ca-certificates, ffmpeg, libegl1, libgles2, libxkbcommon0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, xdg-desktop-portal
Recommends: libvulkan1, mesa-vulkan-drivers, libgl1-mesa-dri, xdg-desktop-portal-gtk | xdg-desktop-portal-kde
Description: ExoAlight native motion graphics editor
 Animate layers, edit video and audio, and render compositions.
 Includes an embedded local MCP API and a standard input/output transport.
CONTROL
deb="$out/exoalight_${version}-1_$arch.deb"
dpkg-deb --root-owner-group -Zxz -z5 --build "$app" "$deb"
dpkg-deb --info "$deb"
