#!/bin/bash
# Stage an app-private cloudflared executable, never a global service.
# Called by the package scripts with a temporary staging directory.
set -euo pipefail
export LC_ALL=C
case "${1:-}" in
    android|deb) platform=$1 ;;
    *) echo "Usage: scripts/cloudflared.sh android|deb STAGING_DIR" >&2; exit 2 ;;
esac
stage=$(realpath -e "${2:?Missing staging directory}")
[[ -d "$stage" ]] || exit 2
case "${EXOALIGHT_LOCAL_ONLY:-0}" in
    1) echo "Local-only package requested. Omitting cloudflared." >&2; exit 0 ;;
    0) ;;
    *) echo "EXOALIGHT_LOCAL_ONLY must be 0 or 1" >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.."
version=$(cat packaging/cloudflared.version)
repo=https://github.com/cloudflare/cloudflared
cache="$PWD/target/cloudflared/$version"
mkdir -p "$cache"
tmp=$(mktemp -d "$cache/work.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT

# Never use a partial download or trust an unverified cache entry.
fetch() {
    local url=$1 name=$2 digest=$3
    if [[ ! -f "$cache/$name" ]]; then
        echo "Fetching $name" >&2
        curl -q --proto '=https' --proto-redir '=https' -fSsL --retry 2 \
            --connect-timeout 15 --max-time 600 -o "$tmp/$name" "$url"
        printf '%s  %s\n' "$digest" "$tmp/$name" | sha256sum --check --status ||
            { echo "SHA256 mismatch for $name" >&2; exit 1; }
        mv "$tmp/$name" "$cache/$name"
    fi
    printf '%s  %s\n' "$digest" "$cache/$name" | sha256sum --check --strict
}

# Source digest from the matching Termux recipe. Both platforms ship the
# upstream license and attribution notices from this exact source release.
fetch "$repo/archive/refs/tags/$version.tar.gz" source.tar.gz \
    e3d378cd68010c3f911b9ca33b3b3ea434de21ad5b0863ed5ceecaa311247a4a
tar xzf "$cache/source.tar.gz" --no-same-owner -C "$tmp"
src="$tmp/cloudflared-$version"
[[ -s "$src/LICENSE" ]] || { echo "Missing upstream LICENSE" >&2; exit 1; }
if [[ "$platform" == deb ]]; then
    arch=${3:-$(dpkg --print-architecture)}
    if [[ "$arch" == i386 || "$arch" == armhf ]]; then
        # Both 32-bit builds use the verified source archive and pinned Go toolchain.
        go_archive=go1.27.5.linux-amd64.tar.gz
        fetch "https://go.dev/dl/$go_archive" "$go_archive" \
            174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91
        tar xzf "$cache/$go_archive" --no-same-owner -C "$tmp"
        export GOROOT="$tmp/go" GOCACHE="$cache/go-build" GOPATH="$cache/go-path"
        export GOTOOLCHAIN=local GOWORK=off GOENV=off GOOS=linux GOARCH=386 CGO_ENABLED=0
        if [[ "$arch" == armhf ]]; then export GOARCH=arm GOARM=7; fi
        (
            cd "$src"
            mode=readonly
            if [[ -f vendor/modules.txt ]]; then mode=vendor; fi
            "$GOROOT/bin/go" build -p 2 -trimpath -buildvcs=false -mod="$mode" -ldflags "-s -w -X main.Version=$version" -o "$tmp/helper" ./cmd/cloudflared
        )
        install -Dm755 "$tmp/helper" "$stage/usr/lib/exoalight/cloudflared"
    else
    asset=cloudflared-linux-$arch
    sha=$(awk -v name="$asset" '$2==name {print $1}' packaging/linux/cloudflared.sha256)
    [[ "$sha" =~ ^[0-9a-f]{64}$ ]] || { echo "No pinned cloudflared package for $arch." >&2; exit 1; }
    fetch "$repo/releases/download/$version/$asset" "$asset" "$sha"
    install -Dm755 "$cache/$asset" "$stage/usr/lib/exoalight/cloudflared"
    fi
    "$stage/usr/lib/exoalight/cloudflared" --version | grep -F "$version"
    docs="$stage/usr/share/doc/exoalight/cloudflared"
else
    # Linux/arm64 cloudflared does not target Android's Bionic or DNS stack.
    # Cross-compile an Android PIE with the same NDK clang as the editor.
    [[ $(uname -sm) == "Linux x86_64" ]] || { echo 'Requires Linux x86_64' >&2; exit 1; }
    export CC="${EXO_CLANG:?Use scripts/package-apk.sh}"
    export CXX="$CC++"
    go_archive=go1.27.5.linux-amd64.tar.gz
    fetch "https://go.dev/dl/$go_archive" "$go_archive" \
        174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91
    tar xzf "$cache/$go_archive" --no-same-owner -C "$tmp"
    export GOROOT="$tmp/go" GOCACHE="$cache/go-build" GOPATH="$cache/go-path"
    export GOTOOLCHAIN=local GOWORK=off GOENV=off GOOS=android GOARCH="$EXO_GOARCH" CGO_ENABLED=1
    if [[ "$GOARCH" == arm ]]; then export GOARM=7; fi
    mode=readonly
    if [[ -f "$src/vendor/modules.txt" ]]; then mode=vendor; fi
    (
        cd "$src"
        "$GOROOT/bin/go" build -p 2 -trimpath -buildvcs=false -mod="$mode" -buildmode=pie \
            -ldflags "-s -w -X main.Version=$version -linkmode=external -extldflags=-Wl,-z,max-page-size=16384" \
            -o "$tmp/helper" ./cmd/cloudflared
    )
    "$(dirname "$CC")/llvm-readelf" -h -l -W "$tmp/helper" > "$tmp/elf"
    grep -Eiq "Machine: +($EXO_MACHINE)" "$tmp/elf"
    grep -Eq 'Type: +DYN' "$tmp/elf"
    linker=linker64
    if [[ $GOARCH == arm || $GOARCH == 386 ]]; then linker=linker; fi
    grep -Fq "/system/bin/$linker]" "$tmp/elf"
    mapfile -t loads < <(awk '$1=="LOAD"{print $NF}' "$tmp/elf")
    (( ${#loads[@]} > 0 ))
    for alignment in "${loads[@]}"; do
        (( alignment >= 16384 )) || { echo 'Invalid ELF alignment' >&2; exit 1; }
    done
    install -Dm755 "$tmp/helper" "$stage/lib/$EXO_ABI/libcloudflared.so"
    docs="$stage/assets/cloudflared"
fi
install -Dm644 "$src/LICENSE" "$docs/LICENSE"
{
    echo "cloudflared $version • Cloudflare, Inc."
    echo "$repo/tree/$version"
    echo "Apache License 2.0"
    if [[ -f "$src/NOTICE" ]]; then cat "$src/NOTICE"; fi
} > "$docs/NOTICE"
