#!/usr/bin/env bash
# Sign CI-built APKs locally with the established ExoAlight identities.
set +x
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
release_input=${1:-target/dist/ci-release}
debug_input=${2:-target/dist/ci-debug}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
code=$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' packaging/android/AndroidManifest.xml)
release_key="$HOME/.local/share/ExoAlight/signing/release.p12"
release_pass="$HOME/.config/ExoAlight/release.pass"
debug_key="$root/target/exoalight-debug.jks"
if [[ ! -r "$release_key" || ! -r "$release_pass" ]]; then
    echo "Missing ExoAlight release signing files." >&2
    exit 1
fi
[[ -r "$debug_key" ]] || { echo "Missing the established local debug keystore at $debug_key." >&2; exit 1; }
release_hash=$(cat packaging/android/release-cert.sha256)
[[ "$release_hash" =~ ^[0-9a-f]{64}$ ]] || { echo "Invalid release certificate fingerprint." >&2; exit 1; }
setup=false
source scripts/android-tools.sh
tools="$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
for tool in "$tools/apksigner" "$tools/aapt2" "$tools/zipalign"; do
    [[ -x "$tool" ]] || { echo "Missing Android build tool: $tool" >&2; exit 1; }
done
keytool -exportcert -keystore "$release_key" -storepass:file "$release_pass" -alias exoalight |
    sha256sum | cut -d' ' -f1 | cmp - "$root/packaging/android/release-cert.sha256"
debug_hash=$(keytool -exportcert -keystore "$debug_key" -storepass android -alias androiddebugkey | sha256sum | cut -d' ' -f1)
out="$root/target/dist"
mkdir -p "$out"
tmp=$(mktemp -d "$root/target/sign-apks.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
for arch in armv7 arm64 x86 x86_64; do
    case "$arch" in
        armv7) abi=armeabi-v7a ;;
        arm64) abi=arm64-v8a ;;
        x86) abi=x86 ;;
        x86_64) abi=x86_64 ;;
    esac
    release_dest="$out/ExoAlight-$arch-release.apk"
    unsigned="$release_input/ExoAlight-$arch-release-unsigned.apk"
    if [[ -f "$unsigned" && ! -L "$unsigned" && -s "$unsigned" ]]; then
        "$tools/zipalign" -c -P 16 4 "$unsigned"
        info=$("$tools/aapt2" dump badging "$unsigned")
        [[ "$info" == *"package: name='org.exocore.exoalight.release'"* &&
            "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$version'"* &&
            "$info" == *"native-code: '$abi'"* && "$info" == *"application-label:'ExoAlight'"* ]] || {
            echo "Unexpected package, version, label or ABI in $unsigned" >&2
            exit 1
        }
        signed="$tmp/ExoAlight-$arch-release.apk"
        "$tools/apksigner" -J-enable-native-access=ALL-UNNAMED sign \
            --ks "$release_key" --ks-key-alias exoalight --ks-pass "file:$release_pass" --out "$signed" "$unsigned"
        mv "$signed" "$release_dest"
    elif [[ -f "$release_dest" && ! -L "$release_dest" && -s "$release_dest" ]]; then
        echo "Keeping existing signed $arch release APK."
    else
        echo "Missing both unsigned input and signed destination for $arch release." >&2
        exit 1
    fi
    info=$("$tools/aapt2" dump badging "$release_dest")
    cert=$("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED verify --verbose --print-certs "$release_dest")
    [[ "$info" == *"package: name='org.exocore.exoalight.release'"* &&
        "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$version'"* &&
        "$info" == *"native-code: '$abi'"* && "$info" == *"application-label:'ExoAlight'"* ]] || {
        echo "Unexpected signed release metadata for $arch." >&2; exit 1;
    }
    grep -Fq 'Verified using v3 scheme (APK Signature Scheme v3): true' <<<"$cert"
    grep -Fxq "Signer #1 certificate SHA-256 digest: $release_hash" <<<"$cert"
    "$tools/zipalign" -c -P 16 4 "$release_dest"
    unzip -tq "$release_dest"

    debug_dest="$out/ExoAlight-$arch-debug.apk"
    unsigned_debug="$debug_input/ExoAlight-$arch-debug.apk"
    if [[ -f "$unsigned_debug" && ! -L "$unsigned_debug" && -s "$unsigned_debug" ]]; then
        "$tools/zipalign" -c -P 16 4 "$unsigned_debug"
        info=$("$tools/aapt2" dump badging "$unsigned_debug")
        [[ "$info" == *"package: name='org.exocore.exoalight'"* &&
            "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$version-debug'"* &&
            "$info" == *"native-code: '$abi'"* && "$info" == *"application-label:'ExoAlight Debug'"* &&
            "$info" == *"application-debuggable"* ]] || {
            echo "Unexpected package, version, label or ABI in $unsigned_debug" >&2
            exit 1
        }
        signed="$tmp/ExoAlight-$arch-debug.apk"
        "$tools/apksigner" -J-enable-native-access=ALL-UNNAMED sign \
            --ks "$debug_key" --ks-key-alias androiddebugkey --ks-pass pass:android --out "$signed" "$unsigned_debug"
        mv "$signed" "$debug_dest"
    elif [[ -f "$debug_dest" && ! -L "$debug_dest" && -s "$debug_dest" ]]; then
        echo "Keeping existing signed $arch debug APK."
    else
        echo "Missing both CI input and signed destination for $arch debug." >&2
        exit 1
    fi
    info=$("$tools/aapt2" dump badging "$debug_dest")
    cert=$("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED verify --verbose --print-certs "$debug_dest")
    [[ "$info" == *"package: name='org.exocore.exoalight'"* &&
        "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$version-debug'"* &&
        "$info" == *"native-code: '$abi'"* && "$info" == *"application-label:'ExoAlight Debug'"* &&
        "$info" == *"application-debuggable"* ]] || {
        echo "Unexpected signed debug metadata for $arch." >&2; exit 1;
    }
    grep -Fq 'Verified using v3 scheme (APK Signature Scheme v3): true' <<<"$cert"
    grep -Fxq "Signer #1 certificate SHA-256 digest: $debug_hash" <<<"$cert"
    "$tools/zipalign" -c -P 16 4 "$debug_dest"
    unzip -tq "$debug_dest"
done
(
    cd "$out"
    shopt -s nullglob
    apks=(ExoAlight-*.apk)
    (( ${#apks[@]} > 0 ))
    sha256sum -- "${apks[@]}"
) > "$tmp/APK-SHA256SUMS"
mv "$tmp/APK-SHA256SUMS" "$out/APK-SHA256SUMS"
echo "Signed and verified debug and release APKs for all four ABIs in $out."
