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
  `sudo apt install ./target/dist/exoalight_0.4.0-1_amd64.deb`. The app menu entry
  is ExoAlight. The CLI is `exoalight`, including `exoalight mcp-stdio`.
- Windows x64. Run `./scripts/package-exe.ps1` in Visual Studio Developer
  PowerShell with MSVC, Windows SDK and the Rust x86_64-pc-windows-msvc target.
  The unsigned portable executable needs FFmpeg on PATH for video and GIF.
- Android ARM64 uses a separate package and signing identity for each variant.
  Both require Android 9 or newer and Vulkan 1.1. A 32-bit ARMv7 build is
  available for local testing only: `bash scripts/package-apk.sh --debug --armv7`
  omits cloudflared and writes under `target/dist/local-only/`. The system document picker
  imports files into the app. The two project libraries are independent.
  Export a ZIP before clearing data or uninstalling either app.

Android and Debian packages include [cloudflared](cloudflared.md) by default.
The first build needs a network connection for verified downloads. For local
testing without the helper, prefix each packaging command with
`EXOALIGHT_LOCAL_ONLY=1`. Those outputs stay in `target/dist/local-only/`
and the publisher excludes them.

## Publish to GitHub Releases

Build the packages first. Keep only this version’s APKs and DEBs directly in
`target/dist/`. Older versions can stay under `target/dist/archive/`. The
publisher picks up both ARM64 Android variants and all Debian revisions in
the top-level folder, plus `SHA256SUMS` and the optional `APK-SHA256SUMS`.
ARMv7 APKs are local-only and are rejected if placed there.
Git bundles and other files stay local.

On Linux, sign in with `gh auth login` or supply a GitHub token with
**Contents** read and write access to this repository. The script tries
`GH_TOKEN`, `GITHUB_TOKEN` and the GitHub CLI login, then prompts for
a token with input hidden. It uses Bash, curl, jq, unzip, dpkg-deb and
sha256sum. Keep credentials out of Git and shell history.

If the API rejects a token with HTTP 401, use browser sign-in. On Debian
install the GitHub CLI with `sudo apt install gh`, then add `--web` to your
release command. This ignores stale token environment variables for this
run. Keep your existing SSH key for Git pushes. If an older GitHub CLI
asks to upload a key that's already registered, choose Skip.

### Publish a new version

Match the version in `app/Cargo.toml` across the workspace, update the Android
version code, and commit the release notes under `docs/releases/vX.Y.Z.md`.
Tag the clean main commit locally. The script allows later changes only
to this guide and the release script itself. For example, use
`git tag -a v0.4.0 -m "ExoAlight v0.4.0"` if the tag does not yet exist.
On a configured signing machine, `bash scripts/release.sh --build --publish`
builds all three packages with the tunnel helper, verifies them and publishes.
Add `--dry-run` to build and check the packages without publishing. When you
already have the packages, run the offline preview before publishing.

```sh
bash scripts/release.sh --publish --dry-run
bash scripts/release.sh --publish
```

Publishing checks the package versions with the local Android build tools
and dpkg. It pushes main and the tag together via the repository’s SSH
origin, creates or resumes a GitHub draft, verifies each upload and makes
the release public. If a branch history change was explicitly agreed on,
`--lease=OLD_SHA` permits replacing main only at the reviewed remote commit.
It never forces a tag update.

For Git pushes without API credentials, use `bash scripts/release.sh --ssh-only`.
This pushes main and the tag and prints a link to the GitHub release form.
Choose the pushed tag, paste the release notes and attach the APKs, DEBs
and checksum files manually. You can also run `--publish --web` later
to finish a release that has not yet been published.

### Add files to an existing release

Run `bash scripts/release.sh --dry-run` for a local preview, then
`bash scripts/release.sh` to upload. This mode leaves the tag and notes
unchanged. Reruns skip identical assets. For a filename with different
contents, review it before using `--replace`. The script verifies the new
file before swapping names. After an interruption, inspect any
`.pending-` or `.previous-` files on GitHub before retrying.

## Android builds

| Variant | APK in `target/dist/` | Android package | Local MCP port |
| --- | --- | --- | --- |
| ExoAlight Debug | `ExoAlight-arm64-debug.apk` | `org.exocore.exoalight` | 20344 |
| ExoAlight | `ExoAlight-arm64-release.apk` | `org.exocore.exoalight.release` | 20343 |

Android builds need no FFmpeg binary. The app reads video frames with
`MediaMetadataRetriever` and writes MP4 with `MediaCodec` and `MediaMuxer`
(H.264/AVC video and AAC audio when present). Supported resolutions and
frame rates depend on the device’s codecs. The GIF encoder runs in Rust.
See the [editing guide](editing.md#export-a-video-gif-or-project-zip) for
save locations and Android folder access.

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
the Rust ARM64 and ARMv7 targets and missing SDK tools under ANDROID_HOME (default
`~/Android/Sdk`) and prompts for applicable licenses. With an existing SDK,
set ANDROID_HOME and ANDROID_NDK_HOME, put the JDK on PATH and omit
`--setup`. Use platform 35, build-tools 35.0.0 and NDK r28 or newer.

The debug build enables debugging, uses the Rust dev profile and
retains full symbols in `target/aarch64-linux-android/debug/` for LLDB.
Preserve `target/exoalight-debug.jks` before cleaning the build directory
if you need to update the original local test app. CI test keys can differ.

On the signing machine, use `--release` for the optimized direct-install
APK or `--both` for both ARM64 builds. ARMv7 builds always go to
`target/dist/local-only/` because they do not include cloudflared. Release signing checks the public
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
Use `python3 scripts/check-deb.py target/dist/exoalight_0.4.0-1_amd64.deb`
with GTK 3 and PyGObject to test desktop launch metadata and PNG lookup
with SVG disabled. The check unpacks the package in a temporary directory.

## Development checks

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
```
