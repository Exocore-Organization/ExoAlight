#!/bin/bash
# ARM64 Android packages. Builds the same egui renderer, without a WebView.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
variant=both
setup=false
for option in "$@"; do
    case "$option" in
        --setup) setup=true ;;
        --debug|--release|--both) variant=${option#--} ;;
        *) echo "Usage: scripts/package-apk.sh [--setup] [--debug|--release|--both]" >&2; exit 2 ;;
    esac
done
source scripts/android-tools.sh
if [[ "$variant" == both ]]; then
    bash scripts/package-apk.sh --release
    bash scripts/package-apk.sh --debug
    exit 0
fi
sdk="$ANDROID_HOME"
ndk="$ANDROID_NDK_HOME"
tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
platform="$sdk/platforms/android-35/android.jar"
llvm="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android="$llvm/aarch64-linux-android28-clang"
export CXX_aarch64_linux_android="$CC_aarch64_linux_android++"
export AR_aarch64_linux_android="$llvm/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_TARGET_DIR="$root/target"
for tool in "$platform" "$tools"/{aapt2,d8,zipalign,apksigner} "$CC_aarch64_linux_android"; do
    [[ -f "$tool" ]] || { echo "Missing $tool" >&2; exit 1; }
done
out="$root/target/dist"
if [ "${EXOALIGHT_LOCAL_ONLY:-0}" = 1 ]; then out="$out/local-only"; fi
src="$root/packaging/android"
mkdir -p "$out"
tmp=$(mktemp -d "$root/target/apk.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{classes,lib/arm64-v8a}
bash scripts/cloudflared.sh android "$tmp"
# Keep the original test ID updatable, including its app-specific storage.
id=org.exocore.exoalight
activity="$id.EditorActivity"
manifest="$tmp/AndroidManifest.xml"
build=(cargo rustc --locked -p exoalight-app --target aarch64-linux-android --lib --crate-type cdylib)
link=()
if [[ "$variant" == release ]]; then
    id+=.release
    key="$HOME/.local/share/ExoAlight/signing/release.p12"
    pass="$HOME/.config/ExoAlight/release.pass"
    if [[ ! -r "$key" || ! -r "$pass" ]]; then
        echo "Missing release signing files. Use --debug for a development build or restore the original signing identity." >&2
        exit 1
    fi
    signing=(--ks "$key" --ks-key-alias exoalight --ks-pass "file:$pass")
    # Refuse other signing identities before building or modifying the APK.
    keytool -exportcert -keystore "$key" -storepass:file "$pass" -alias exoalight |
        sha256sum | cut -d' ' -f1 | cmp - "$src/release-cert.sha256"
    cp "$src/AndroidManifest.xml" "$manifest"
    link+=(--rename-manifest-package "$id" --rename-resources-package "$id")
    "${build[@]}" --release
else
    key="$root/target/exoalight-debug.jks"
    if [[ ! -f "$key" ]]; then
        (umask 077; keytool -genkeypair -keystore "$key" -alias androiddebugkey -keyalg RSA \
            -keysize 2048 -validity 10000 -storepass android -keypass android -dname "CN=ExoAlight Debug")
    fi
    signing=(--ks "$key" --ks-key-alias androiddebugkey --ks-pass pass:android)
    sed -e 's/android:label="ExoAlight"/android:label="ExoAlight Debug"/' \
        -e 's/android:versionName="\([^"]*\)"/android:versionName="\1-debug"/' \
        "$src/AndroidManifest.xml" > "$manifest"
    link+=(--debug-mode)
    CARGO_PROFILE_DEV_DEBUG=1 "${build[@]}" -- -C debuginfo=2
fi

so=libexoalight_app.so
cp "target/aarch64-linux-android/$variant/$so" "$tmp/lib/arm64-v8a/"
cd "$tmp"
if [[ "$variant" == debug ]]; then
    # Keep full Rust symbols in target/ for LLDB without bloating the APK.
    "$llvm/llvm-strip" --strip-debug "lib/arm64-v8a/$so"
fi
"$llvm/llvm-nm" -D "lib/arm64-v8a/$so" > symbols
grep -w ANativeActivity_onCreate symbols
grep -w Java_org_exocore_exoalight_EditorActivity_bind symbols
"$tools/aapt2" compile --dir "$src/res" -o resources.zip
"$tools/aapt2" link -I "$platform" --manifest "$manifest" "${link[@]}" -o base.apk resources.zip
javac --release 11 -classpath "$platform" -d classes "$src/EditorActivity.java"
"$tools/d8" "--$variant" --lib "$platform" --min-api 28 --output . classes/org/exocore/exoalight/*.class
payload=(classes.dex "lib/arm64-v8a/$so")
if [[ ${EXOALIGHT_LOCAL_ONLY:-0} != 1 ]]; then
    payload+=(lib/arm64-v8a/libcloudflared.so assets/cloudflared/{LICENSE,NOTICE})
fi
zip -q base.apk "${payload[@]}"
"$tools/zipalign" -P 16 -f 4 base.apk aligned.apk
apk="$tmp/ExoAlight-arm64-$variant.apk"
# The SDK wrapper prepends one dash to -J arguments. Scope native access to apksigner.
signer=("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED)
"${signer[@]}" sign "${signing[@]}" --out "$apk" aligned.apk
"${signer[@]}" verify --verbose --print-certs "$apk" > verified
grep -F 'Verified using v3 scheme (APK Signature Scheme v3): true' verified
if [[ "$variant" == release ]]; then
    grep -Fx "Signer #1 certificate SHA-256 digest: $(cat "$src/release-cert.sha256")" verified
fi
"$tools/zipalign" -c -P 16 4 "$apk"
"$tools/aapt2" dump badging "$apk" > badging
grep -F "package: name='$id'" badging
grep -F "launchable-activity: name='$activity'" badging
grep -F "native-code: 'arm64-v8a'" badging
grep -E "^application-icon-[0-9]+:" badging
if [[ "$variant" == debug ]]; then
    grep -q '^application-debuggable' badging
    grep -Fx "application-label:'ExoAlight Debug'" badging
else
    if grep -q '^application-debuggable' badging; then
        echo "Refusing to deliver a debuggable release" >&2
        exit 1
    fi
    grep -Fx "application-label:'ExoAlight'" badging
fi
unzip -tq "$apk"
mv "$apk" "$out/"
# Keep the manifest current even when rebuilding just one variant.
(
    cd "$out"
    for file in ExoAlight-arm64-{debug,release}.apk; do
        if [[ -f "$file" ]]; then sha256sum "$file"; fi
    done
) > "$tmp/APK-SHA256SUMS"
mv "$tmp/APK-SHA256SUMS" "$out/"
echo "Verified APK: $out/${apk##*/}"
