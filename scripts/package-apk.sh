#!/bin/bash
# Per-ABI Android packages. Builds the same egui renderer, without a WebView.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
variant=
preview=()
arch=arm64
setup=false
unsigned_release=false
for option in "$@"; do
    case "$option" in
        --setup) setup=true ;;
        --preview) preview=(--preview) ;;
        --unsigned-release) unsigned_release=true ;;
        --arch=arm64|--arch=armv7|--arch=x86|--arch=x86_64|--arch=all) arch=${option#*=} ;;
        --debug|--release|--both) variant=${option#--} ;;
        *) echo "Usage: scripts/package-apk.sh [--setup] [--preview] [--arch=arm64|armv7|x86|x86_64|all] [--debug|--release|--both] [--unsigned-release]" >&2; exit 2 ;;
    esac
done
if [[ -z "$variant" ]]; then
    variant=both
    if (( ${#preview[@]} )); then variant=debug; fi
fi
if $unsigned_release && [[ "$variant" != release ]]; then
    echo "--unsigned-release requires --release." >&2
    exit 2
fi
if [[ "$arch" == all ]]; then
    failed=()
    for cpu in arm64 armv7 x86 x86_64; do
        opts=("--arch=$cpu" "--$variant" "${preview[@]}")
        if $unsigned_release; then opts+=(--unsigned-release); fi
        if $setup; then opts+=(--setup); fi
        if ! bash scripts/package-apk.sh "${opts[@]}"; then failed+=("$cpu"); fi
    done
    if (( ${#failed[@]} )); then
        echo "Could not build: ${failed[*]}. Successful builds are still available." >&2
        exit 1
    fi
    exit 0
fi
case "$arch" in
    arm64) abi=arm64-v8a; triple=aarch64-linux-android; goarch=arm64; machine=AArch64 ;;
    armv7) abi=armeabi-v7a; triple=armv7-linux-androideabi; goarch=arm; machine=ARM ;;
    x86) abi=x86; triple=i686-linux-android; goarch=386; machine='Intel 80386' ;;
    x86_64) abi=x86_64; triple=x86_64-linux-android; goarch=amd64; machine='Advanced Micro Devices X86-64|x86-64' ;;
esac
source scripts/android-tools.sh
if ! compgen -G "$(rustc --target "$triple" --print target-libdir)/libstd-*.rlib" >/dev/null; then
    echo "$arch requires the Rust target $triple. Retry with --setup." >&2
    exit 1
fi
if [[ "$variant" == both ]]; then
    bash scripts/package-apk.sh --release "--arch=$arch" "${preview[@]}"
    bash scripts/package-apk.sh --debug "--arch=$arch" "${preview[@]}"
    exit 0
fi
sdk="$ANDROID_HOME"
ndk="$ANDROID_NDK_HOME"
tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
platform="$sdk/platforms/android-35/android.jar"
llvm="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
clang="$llvm/${triple/armv7-/armv7a-}28-clang"
target_key=${triple//-/_}
export "CC_$target_key=$clang" "CXX_$target_key=$clang++" "AR_$target_key=$llvm/llvm-ar"
export "CARGO_TARGET_${target_key^^}_LINKER=$clang"
export EXO_ABI="$abi" EXO_CLANG="$clang" EXO_GOARCH="$goarch" EXO_MACHINE="$machine"
export CARGO_TARGET_DIR="$root/target"
export CARGO_BUILD_JOBS="${EXOALIGHT_BUILD_JOBS:-2}"
for tool in "$platform" "$tools"/{aapt2,d8,zipalign,apksigner} "$clang"; do
    [[ -f "$tool" ]] || { echo "Missing $tool" >&2; exit 1; }
done
out="$root/target/dist"
if (( ${#preview[@]} )); then out="$out/preview"; fi
if [ "${EXOALIGHT_LOCAL_ONLY:-0}" = 1 ]; then out="$out/local-only"; fi
src="$root/packaging/android"
mkdir -p "$out"
tmp=$(mktemp -d "$root/target/apk.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{classes,lib/$abi}
bash scripts/cloudflared.sh android "$tmp"
# Keep the original test ID updatable, including its app-specific storage.
id=org.exocore.exoalight
activity="$id.EditorActivity"
manifest="$tmp/AndroidManifest.xml"
build=(cargo rustc --locked -p exoalight-app --target "$triple" --lib --crate-type cdylib)
link=()
if [[ "$variant" == release ]]; then
    id+=.release
    if ! $unsigned_release; then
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
    fi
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
cp "target/$triple/$variant/$so" "$tmp/lib/$abi/"
cd "$tmp"
if [[ "$variant" == debug ]]; then
    # Keep full Rust symbols in target/ for LLDB without bloating the APK.
    "$llvm/llvm-strip" --strip-debug "lib/$abi/$so"
fi
"$llvm/llvm-nm" -D "lib/$abi/$so" > symbols
grep -w ANativeActivity_onCreate symbols
for method in bind checkpoint startListener stopListener tunnelCommand serviceState; do
    grep -w "Java_org_exocore_exoalight_EditorActivity_${method}" symbols
done
"$tools/aapt2" compile --dir "$src/res" -o resources.zip
"$tools/aapt2" link -I "$platform" --manifest "$manifest" "${link[@]}" -o base.apk resources.zip
javac --release 11 -classpath "$platform" -d classes "$src"/*.java
"$tools/d8" "--$variant" --lib "$platform" --min-api 28 --output . classes/org/exocore/exoalight/*.class
payload=(classes.dex "lib/$abi/$so")
if [[ ${EXOALIGHT_LOCAL_ONLY:-0} != 1 ]]; then
    payload+=(lib/$abi/libcloudflared.so assets/cloudflared/{LICENSE,NOTICE})
fi
zip -q base.apk "${payload[@]}"
"$tools/zipalign" -P 16 -f 4 base.apk aligned.apk
apk="$tmp/ExoAlight-$arch-$variant.apk"
if $unsigned_release; then apk="$tmp/ExoAlight-$arch-release-unsigned.apk"; fi
# The SDK wrapper prepends one dash to -J arguments. Scope native access to apksigner.
signer=("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED)
if $unsigned_release; then
    cp aligned.apk "$apk"
else
    "${signer[@]}" sign "${signing[@]}" --out "$apk" aligned.apk
    "${signer[@]}" verify --verbose --print-certs "$apk" > verified
    grep -F 'Verified using v3 scheme (APK Signature Scheme v3): true' verified
    if [[ "$variant" == release ]]; then
        grep -Fx "Signer #1 certificate SHA-256 digest: $(cat "$src/release-cert.sha256")" verified
    fi
fi
"$tools/zipalign" -c -P 16 4 "$apk"
"$tools/aapt2" dump badging "$apk" > badging
grep -F "package: name='$id'" badging
grep -F "launchable-activity: name='$activity'" badging
grep -F "native-code: '$abi'" badging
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
if (( ${#preview[@]} )); then
    python3 "$root/scripts/check-template.py" "$abi" "lib/$abi/$so"
fi
mv "$apk" "$out/"
# Keep the manifest current even when rebuilding just one variant.
(
    cd "$out"
    for file in ExoAlight-*.apk; do
        if [[ -f "$file" ]]; then sha256sum "$file"; fi
    done
) > "$tmp/APK-SHA256SUMS"
mv "$tmp/APK-SHA256SUMS" "$out/"
echo "Verified APK: $out/${apk##*/}"
