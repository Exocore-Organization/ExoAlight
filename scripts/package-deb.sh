#!/bin/sh
# Build architecture-specific Debian packages, using native or configured cross toolchains.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
export CARGO_TARGET_DIR="$root/target"
export CARGO_BUILD_JOBS="${EXOALIGHT_BUILD_JOBS:-2}"
requested=auto
preview=false
for option in "$@"; do
    case "$option" in
        --preview) preview=true ;;
        --arch=amd64|--arch=i386|--arch=arm64|--arch=armhf|--arch=x86|--arch=all) requested=${option#*=} ;;
        *) echo "Usage: scripts/package-deb.sh [--preview] [--arch=auto|amd64|i386|arm64|armhf|x86|all]" >&2; exit 2 ;;
    esac
done
if [ "$requested" = all ]; then
    failed=
    for cpu in amd64 i386 arm64 armhf; do
        args="--arch=$cpu"
        if [ "$preview" = true ]; then args="$args --preview"; fi
        if ! sh scripts/package-deb.sh $args; then failed="$failed $cpu"; fi
    done
    if [ -n "$failed" ]; then
        echo "Could not build Debian architecture(s):$failed. Successful packages remain in target/dist." >&2
        exit 1
    fi
    exit 0
fi
if [ "$requested" = x86 ]; then
    failed=
    for cpu in amd64 i386; do
        args="--arch=$cpu"
        if [ "$preview" = true ]; then args="$args --preview"; fi
        if ! sh scripts/package-deb.sh $args; then failed="$failed $cpu"; fi
    done
    if [ -n "$failed" ]; then
        echo "Could not build Debian architecture(s):$failed. Successful packages remain in target/dist." >&2
        exit 1
    fi
    exit 0
fi
host=$(rustc -vV | awk '/^host:/ {print $2}')
if [ "$requested" = auto ]; then arch=$(dpkg --print-architecture); else arch=$requested; fi
case "$arch" in
    amd64) triple=x86_64-unknown-linux-gnu; linker=; multiarch=x86_64-linux-gnu ;;
    i386) triple=i686-unknown-linux-gnu; linker=i686-linux-gnu-gcc; multiarch=i386-linux-gnu ;;
    arm64) triple=aarch64-unknown-linux-gnu; linker=aarch64-linux-gnu-gcc; multiarch=aarch64-linux-gnu ;;
    armhf) triple=armv7-unknown-linux-gnueabihf; linker=arm-linux-gnueabihf-gcc; multiarch=arm-linux-gnueabihf ;;
esac
case "$host:$arch" in
    x86_64-unknown-linux-gnu:amd64|i686-unknown-linux-gnu:i386|aarch64-unknown-linux-gnu:arm64|armv7-unknown-linux-gnueabihf:armhf) cross=false ;;
    x86_64-unknown-linux-gnu:i386|x86_64-unknown-linux-gnu:arm64|x86_64-unknown-linux-gnu:armhf) cross=true ;;
    *) echo "Unsupported build host/architecture pair: $host -> $arch." >&2; exit 1 ;;
esac
if [ "$cross" = true ]; then
    if ! command -v "$linker" >/dev/null 2>&1 && [ "$arch" = i386 ] && command -v gcc >/dev/null 2>&1; then
        mkdir -p "$root/target/cross-bin"
        linker="$root/target/cross-bin/i686-linux-gnu-gcc"
        cat > "$linker" <<'WRAPPER'
#!/bin/sh
exec gcc -m32 "$@"
WRAPPER
        chmod +x "$linker"
    fi
    command -v "$linker" >/dev/null 2>&1 || [ -x "$linker" ] || { echo "Install the $linker cross compiler and target development libraries for $arch." >&2; exit 1; }
    target_libdir=$(rustc --print target-libdir --target "$triple")
    set -- "$target_libdir"/libstd-*.rlib
    [ -f "$1" ] || { echo "Install Rust target $triple with rustup." >&2; exit 1; }
    key=$(printf '%s' "$triple" | tr '[:lower:]-' '[:upper:]_')
    eval "export CARGO_TARGET_${key}_LINKER=\"$linker\""
    eval "export CC_${key}=\"$linker\""
    export PKG_CONFIG_ALLOW_CROSS=1
    export PKG_CONFIG_LIBDIR="/usr/lib/$multiarch/pkgconfig:/usr/share/pkgconfig"
    export PKG_CONFIG_PATH="/usr/lib/$multiarch/pkgconfig:/usr/share/pkgconfig"
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
out="$root/target/dist"
if [ "$preview" = true ]; then out="$out/preview"; fi
if [ "${EXOALIGHT_LOCAL_ONLY:-0}" = 1 ]; then out="$out/local-only"; fi
mkdir -p "$out"
tmp=$(mktemp -d "$root/target/deb.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
app="$tmp/pkg"
mkdir -p "$app"
bash scripts/cloudflared.sh deb "$app" "$arch"
if [ "$cross" = true ]; then
    cargo build --locked --release -p exoalight-app --bin exoalight --target "$triple"
    bin="$root/target/$triple/release/exoalight"
else
    cargo build --locked --release -p exoalight-app --bin exoalight
    bin="$root/target/release/exoalight"
fi
install -Dm755 "$bin" "$app/usr/bin/exoalight"
if [ "$preview" = true ]; then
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
mkdir -p "$app/usr/share/pixmaps"
ln -s ../icons/hicolor/128x128/apps/ExoAlight.png "$app/usr/share/pixmaps/ExoAlight.png"
doc="$app/usr/share/doc/exoalight"
install -Dm644 LICENSE "$doc/copyright"
install -m644 app/assets/fonts/LICENSE*.txt README.md "$doc/"
mkdir "$tmp/debian" "$app/DEBIAN"
printf 'Source: exoalight\nSection: video\nPriority: optional\n' > "$tmp/debian/control"
libs=$(cd "$tmp" && dpkg-shlibdeps -O -l"/usr/lib/$multiarch" -e"$app/usr/bin/exoalight")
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
