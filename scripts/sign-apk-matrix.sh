#!/usr/bin/env bash
# Sign CI-built release APKs locally with the established ExoAlight identity.
set +x
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
release_input=${1:-target/dist/ci-release}
debug_input=${2:-target/dist/ci-debug}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
code=$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' packaging/android/AndroidManifest.xml)
key="$HOME/.local/share/ExoAlight/signing/release.p12"
pass="$HOME/.config/ExoAlight/release.pass"
debug_key="$root/target/exoalight-debug.jks"
if [[ ! -r "$key" || ! -r "$pass" ]]; then
    echo "Missing ExoAlight release signing files." >&2
    exit 1
fi
source_hash=$(cat packaging/android/release-cert.sha256)
[[ "$source_hash" =~ ^[0-9a-f]{64}$ ]] || { echo "Invalid release certificate fingerprint." >&2; exit 1; }
[[ -r "$debug_key" ]] || { echo "Missing the established local debug keystore at $debug_key." >&2; exit 1; }
setup=false
source scripts/android-tools.sh
tools="$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
for tool in "$tools/apksigner" "$tools/aapt2" "$tools/zipalign"; do
    [[ -x "$tool" ]] || { echo "Missing Android build tool: $tool" >&2; exit 1; }
done
keytool -exportcert -keystore "$key" -storepass:file "$pass" -alias exoalight |
    sha256sum | cut -d' ' -f1 | cmp - "$root/packaging/android/release-cert.sha256"
out="$root/target/dist"
mkdir -p "$out"
tmp=$(mktemp -d "$root/target/sign-apks.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
debug_hash=$(keytool -exportcert -keystore "$debug_key" -storepass android -alias androiddebugkey | sha256sum | cut -d' ' -f1)
count=0
for arch in armv7 arm64 x86 x86_64; do
    case "$arch" in
        armv7) abi=armeabi-v7a ;;
        arm64) abi=arm64-v8a ;;
        x86) abi=x86 ;;
        x86_64) abi=x86_64 ;;
    esac
    input_apk="$release_input/ExoAlight-$arch-release-unsigned.apk"
    [[ -f "$input_apk" && ! -L "$input_apk" && -s "$input_apk" ]] || { echo "Missing unsigned $arch release APK: $input_apk" >&2; exit 1; }
    "$tools/zipalign" -c -P 16 4 "$input_apk"
    info=$("$tools/aapt2" dump badging "$input_apk")
    [[ "$info" == *"package: name='org.exocore.exoalight.release'"* &&
        "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$version'"* &&
        "$info" == *"native-code: '$abi'"* && "$info" == *"application-label:'ExoAlight'"* ]] || {
        echo "Unexpected package, version, label or ABI in $input_apk" >&2
        exit 1
    }
    signed="$tmp/ExoAlight-$arch-release.apk"
    "$tools/apksigner" -J-enable-native-access=ALL-UNNAMED sign \
        --ks "$key" --ks-key-alias exoalight --ks-pass "file:$pass" --out "$signed" "$input_apk"
    cert=$("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED verify --verbose --print-certs "$signed")
    grep -Fq 'Verified using v3 scheme (APK Signature Scheme v3): true' <<<"$cert"
    grep -Fxq "Signer #1 certificate SHA-256 digest: $source_hash" <<<"$cert"
    unzip -tq "$signed"
    mv "$signed" "$out/"

    input_apk="$debug_input/ExoAlight-$arch-debug.apk"
    [[ -f "$input_apk" && ! -L "$input_apk" && -s "$input_apk" ]] || { echo "Missing CI $arch debug APK: $input_apk" >&2; exit 1; }
    "$tools/zipalign" -c -P 16 4 "$input_apk"
    info=$("$tools/aapt2" dump badging "$input_apk")
    [[ "$info" == *"package: name='org.exocore.exoalight'"* &&
        "$info" == *"versionCode='$code'"* && "$info" == *"versionName='$version-debug'"* &&
        "$info" == *"native-code: '$abi'"* && "$info" == *"application-label:'ExoAlight Debug'"* &&
        "$info" == *"application-debuggable"* ]] || {
        echo "Unexpected package, version, label or ABI in $input_apk" >&2
        exit 1
    }
    signed="$tmp/ExoAlight-$arch-debug.apk"
    "$tools/apksigner" -J-enable-native-access=ALL-UNNAMED sign \
        --ks "$debug_key" --ks-key-alias androiddebugkey --ks-pass pass:android --out "$signed" "$input_apk"
    cert=$("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED verify --verbose --print-certs "$signed")
    grep -Fq 'Verified using v3 scheme (APK Signature Scheme v3): true' <<<"$cert"
    grep -Fxq "Signer #1 certificate SHA-256 digest: $debug_hash" <<<"$cert"
    unzip -tq "$signed"
    mv "$signed" "$out/"
    count=$((count + 1))
done
(( count == 4 ))
(
    cd "$out"
    shopt -s nullglob
    apks=(ExoAlight-*.apk)
    (( ${#apks[@]} > 0 ))
    sha256sum -- "${apks[@]}"
) > "$tmp/APK-SHA256SUMS"
mv "$tmp/APK-SHA256SUMS" "$out/APK-SHA256SUMS"
echo "Signed and verified debug and release APKs for all four ABIs in $out."
