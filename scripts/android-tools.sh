#!/bin/bash
# Shared environment detection. Only --setup installs missing tools.
if [[ "$(uname -sm)" != "Linux x86_64" ]]; then
    echo "Automatic Android setup requires Linux x86_64." >&2
    exit 1
fi
for cmd in cargo unzip zip sha256sum; do
    command -v "$cmd" >/dev/null || { echo "Install $cmd first." >&2; exit 1; }
done
if [[ -z "${JAVA_HOME:-}" ]] && ! command -v javac >/dev/null; then
    for candidate in /usr/lib/jvm/java-{17,21}-openjdk-amd64 "$HOME"/.minecraft/runtime/*/linux/*; do
        if [[ -x "$candidate/bin/javac" && -x "$candidate/bin/keytool" ]]; then
            export JAVA_HOME="$candidate"
            break
        fi
    done
fi
if [[ -n "${JAVA_HOME:-}" ]]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
for cmd in java javac keytool; do
    command -v "$cmd" >/dev/null || { echo "Set JAVA_HOME to a JDK (17 recommended)." >&2; exit 1; }
done
export ANDROID_HOME="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/28.2.13676358}}"
if [[ "$setup" != true ]]; then return 0; fi
for cmd in rustup curl; do
    command -v "$cmd" >/dev/null || { echo "Install $cmd first." >&2; exit 1; }
done
manager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
if [[ ! -x "$manager" ]]; then
    mkdir -p "$ANDROID_HOME/cmdline-tools"
    if [[ -e "$ANDROID_HOME/cmdline-tools/latest" ]]; then
        echo "Existing cmdline-tools/latest is incomplete. Choose another ANDROID_HOME." >&2
        exit 1
    fi
    (
        temp=$(mktemp -d "$ANDROID_HOME/cmdline-tools/.setup.XXXXXXXX")
        trap 'rm -rf "$temp"' EXIT
        cd "$temp"
        curl --proto '=https' --proto-redir '=https' -fSL --retry 2 \
            https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip -o cli.zip
        # Cross-checked with https://github.com/JetBrains/kotlin/blob/master/gradle/verification-metadata.xml
        echo '7ec965280a073311c339e571cd5de778b9975026cfcbe79f2b1cdcb1e15317ee  cli.zip' | sha256sum -c -
        unzip -q cli.zip
        mv -T cmdline-tools ../latest
    )
fi
packages=()
[[ -f "$ANDROID_HOME/platforms/android-35/android.jar" ]] || packages+=("platforms;android-35")
[[ -x "$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}/apksigner" ]] || packages+=("build-tools;${ANDROID_BUILD_TOOLS:-35.0.0}")
[[ -d "$ANDROID_NDK_HOME" ]] || packages+=("ndk;28.2.13676358")
if (( ${#packages[@]} )); then
    # Leave SDK license decisions to the builder at the terminal.
    "$manager" --sdk_root="$ANDROID_HOME" "${packages[@]}"
fi
rustup target add aarch64-linux-android armv7-linux-androideabi
