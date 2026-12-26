#!/usr/bin/env bash
# Build test installers without signing a public release, tagging or pushing.
set -euo pipefail
cd "$(dirname "$0")/.."
arch=arm64
setup=()
tests=true
apk=true
deb=true
for option in "$@"; do
    case "$option" in
        --arch=arm64|--arch=armv7|--arch=x86|--arch=x86_64|--arch=all) arch=${option#*=} ;;
        --setup) setup=(--setup) ;;
        --no-test) tests=false ;;
        --apk-only) deb=false ;;
        --deb-only) apk=false ;;
        --test-only) apk=false; deb=false ;;
        --help|-h)
            echo 'bash scripts/preview.sh [--setup] [--arch=arm64|armv7|x86|x86_64|all] [--apk-only|--deb-only|--test-only] [--no-test]'
            echo 'Defaults to workspace tests, an ARM64 debug APK and a native Linux DEB in target/dist/preview.'
            exit 0 ;;
        *) echo "Unknown option $option. Use --help." >&2; exit 2 ;;
    esac
done
if ! "$apk" && ! "$deb" && ! "$tests"; then echo "No task selected." >&2; exit 2; fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
if "$tests"; then cargo test --locked --workspace; fi
if ! "$apk" && ! "$deb"; then exit 0; fi
out=target/dist/preview
if [[ ${EXOALIGHT_LOCAL_ONLY:-0} == 1 ]]; then out+=/local-only; fi
mkdir -p "$out"
failed=()
if "$apk"; then
    bash scripts/package-apk.sh --preview --debug "--arch=$arch" "${setup[@]}" || failed+=(APK)
fi
if "$deb"; then bash scripts/package-deb.sh --preview || failed+=(DEB); fi
cd "$out"
shopt -s nullglob
files=(*.apk *.deb)
if (( ${#files[@]} )); then
    sha256sum -- "${files[@]}" > SHA256SUMS
    sha256sum -c SHA256SUMS
    echo "Preview folder $PWD"
fi
if (( ${#failed[@]} )); then
    echo "Build failed for ${failed[*]}. Earlier installers may still be in this folder." >&2
    exit 1
fi
