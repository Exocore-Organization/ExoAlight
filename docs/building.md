# Build ExoAlight

Run the commands from the workspace root. Install Rust 1.95 or newer.
Desktop video playback and export need FFmpeg on PATH with libx264.
On Debian, install the build and runtime packages with

```sh
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon0 libvulkan1 mesa-vulkan-drivers ffmpeg
```

Run `cargo run --locked` for development or `cargo run --locked --release`
for an optimized desktop build.

## Packages

Build outputs go under `target/dist/`. Building a package leaves it on your
machine. [Publishing to GitHub](#publish-to-github-releases) is a separate step.

- Debian 13 on amd64. Run `scripts/package-deb.sh` with the Rust build dependencies,
  dpkg-dev and xz-utils. Install the result with
  `sudo apt install ./target/dist/exoalight_0.1.0-1_amd64.deb`. The app menu entry
  is ExoAlight. The CLI is `exoalight`, including `exoalight mcp-stdio`.
- Windows x64. Run `./scripts/package-exe.ps1` in Visual Studio Developer
  PowerShell with MSVC, Windows SDK and the Rust x86_64-pc-windows-msvc target.
  The unsigned portable executable needs FFmpeg on PATH for video and GIF.
- Android ARM64 uses a separate package and signing identity for each variant.
  Both require Android 9 or newer and Vulkan 1.1. The system document picker
  imports files into the app. The two project libraries are independent.
  Export a ZIP before clearing data or uninstalling either app. Mobile video
  operations that depend on desktop FFmpeg still need Android codec support.

## Publish to GitHub Releases

Run `bash scripts/release.sh --dry-run` on Linux to check the files and
generate `target/dist/SHA256SUMS` offline. Review the list carefully. It
includes **every APK and DEB** in that folder, including debug builds and
older Debian revisions. The publisher also includes `APK-SHA256SUMS` when
present. Git backups and unrelated files stay local.

To attach the listed files to the existing ExoAlight release, run

```sh
bash scripts/release.sh
```

The script uses Bash, curl, jq, unzip, dpkg-deb and sha256sum. It reads
`GH_TOKEN`, `GITHUB_TOKEN` or the active GitHub CLI login. Otherwise it
prompts for a token without displaying it. Give the token **Contents**
read and write access to this repository. SSH for Git pushes is separate.

The version in `app/Cargo.toml` selects the release, for example `v0.1.0`.
The upload leaves the tag, source archives and release notes unchanged.
For a new version, publish its tag and release on GitHub first.

Rerunning skips files that already have the same SHA-256 digest on GitHub. If a filename already exists with
different contents, review it before running `bash scripts/release.sh --replace`.
The script uploads and verifies each replacement before swapping the names.
If interrupted, inspect any `.pending-` or `.previous-` files on the release
before retrying.

## Android builds

| Variant | APK in `target/dist/` | Android package | Local MCP port |
| --- | --- | --- | --- |
| ExoAlight Debug | `ExoAlight-arm64-debug.apk` | `org.exocore.exoalight` | 20344 |
| ExoAlight | `ExoAlight-arm64-release.apk` | `org.exocore.exoalight.release` | 20343 |

On a configured signing machine, one command builds both APKs.

```sh
bash scripts/package-apk.sh
(cd target/dist && sha256sum -c APK-SHA256SUMS)
```

The script finds an existing SDK in `~/Android/Sdk` and NDK 28.2.13676358
under that SDK. Use `--debug` on a checkout without the release signing
key. The [manual build workflow](../.github/workflows/native-packages.yml)
uses that option and runs the Windows build in a separate job.

Run `bash scripts/package-apk.sh --setup --debug` for a test build on
Linux x64 with rustup, curl, zip, unzip and JDK 17 or newer. Setup installs
the Rust ARM64 target and missing SDK tools under ANDROID_HOME (default
`~/Android/Sdk`) and prompts for applicable licenses. With an existing SDK,
set ANDROID_HOME and ANDROID_NDK_HOME, put the JDK on PATH and omit
`--setup`. Use platform 35, build-tools 35.0.0 and NDK r28 or newer.

The debug build enables debugging, uses the Rust dev profile and
retains full symbols in `target/aarch64-linux-android/debug/` for LLDB.
Preserve `target/exoalight-debug.jks` before cleaning the build directory
if you need to update the original local test app. CI test keys can differ.

On the signing machine, use `--release` for the optimized direct-install
APK or `--both` for both builds. Release signing checks the public
certificate digest in `packaging/android/release-cert.sha256` before
building and after signing. Keep separate private backups of the original
keystore and password file outside the repository. Future releases need
the same key and a higher versionCode in AndroidManifest.xml. Restore the
original identity on a new build machine. The initialization script is for
a new identity only. Building an APK does not publish it to a store.

## Launcher icons

The master icon is `app/assets/brand/exoalight.svg`. Regenerate PNG, ICO and
Android resources with `python3 scripts/icons.py` (PyGObject, GdkPixbuf,
librsvg and Pillow), then run `python3 scripts/check-icons.py`.
The generated assets are included so normal builds don't need Python.
Use `python3 scripts/check-deb.py target/dist/exoalight_0.1.0-1_amd64.deb`
with GTK 3 and PyGObject to test desktop launch metadata and PNG lookup
with SVG disabled. The check unpacks the package in a temporary directory.

## Development checks

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
```
