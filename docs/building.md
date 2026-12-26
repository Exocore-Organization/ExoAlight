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
  `sudo apt install ./target/dist/exoalight_0.5.0-1_amd64.deb`. The app menu entry
  is ExoAlight. The CLI is `exoalight`, including `exoalight mcp-stdio`.
- Windows x64. Run `./scripts/package-exe.ps1` in Visual Studio Developer
  PowerShell with MSVC, Windows SDK and the Rust x86_64-pc-windows-msvc target.
  The unsigned portable executable needs FFmpeg on PATH for video and GIF.
- Android Debug and Release use separate package IDs and signing identities. All architectures of the same variant share its ID and key.
  Both require Android 9 or newer with OpenGL ES 3.0 or compatible Vulkan 1.1 graphics. The system document picker
  imports files into the app. The two project libraries are independent.
  Export a ZIP before clearing data or uninstalling either app.

Android and Debian packages include [cloudflared](cloudflared.md) by default.
The first build needs a network connection for verified downloads. For local
testing without the helper, prefix each packaging command with
`EXOALIGHT_LOCAL_ONLY=1`. Those outputs stay in `target/dist/local-only/`
and the publisher excludes them.

## Publish to GitHub Releases

To push only committed source, run `bash scripts/release.sh --push-main`.
It checks the branch, working tree and SSH remote, then pushes main without
tags or uploads. Use `--dry-run` with it to preview the push offline.

For a release, put current APKs and DEBs directly in `target/dist/`. Move
older APKs to `target/dist/archive/` before building because APK filenames
are reused. The script checks the Android package ID, version code, version
name, architecture and signature. It includes only DEBs matching the
workspace version and verifies the metadata against each filename. It also
uploads `SHA256SUMS` and `APK-SHA256SUMS`. Preview builds stay local.

On Linux, sign in with `gh auth login` or supply a GitHub token with
**Contents** read and write access to this repository. The script tries
`GH_TOKEN`, `GITHUB_TOKEN` and the GitHub CLI login, then prompts for
a token with input hidden. Use the Android build host with the JDK, SDK
build tools, Bash, curl, jq, unzip, dpkg-deb and sha256sum. Keep credentials out of Git and shell history.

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
`git tag -a v0.5.0 -m "ExoAlight v0.5.0"` if the tag does not yet exist.
On a configured signing machine with the Android release key and Debian
cross-toolchains, `bash scripts/release.sh --build --publish` builds four
Android ABIs in Debug and Release plus the i386 and amd64 Debian packages,
verifies them and publishes.

The manual Native test packages workflow also produces optimized unsigned
Release APKs and test Debug APKs for all four ABIs. Download the release
artifacts into `target/dist/ci-release/` and debug artifacts into
`target/dist/ci-debug/`, then run `bash scripts/sign-apk-matrix.sh`. It checks
the manifest, ABI, alignment and signing fingerprints before writing signed
installers to `target/dist/`. Both private keystores stay local.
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
the selected Rust target and missing SDK tools under ANDROID_HOME (default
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

## Additional CPU architectures

For testing, install Python 3 and run the preview commands from the workspace root.
These write to `target/dist/preview/` and keep release files separate.
The APK command defaults to debug signing with `--preview`.

```sh
bash scripts/package-apk.sh --setup --preview --arch=all
bash scripts/package-deb.sh --preview
```

| Device | APK flag | Android ABI | Debian host |
| --- | --- | --- | --- |
| ARM 32-bit | `--arch=armv7` | `armeabi-v7a` | `armhf` |
| ARM 64-bit | `--arch=arm64` | `arm64-v8a` | `arm64` |
| Intel/AMD 32-bit | `--arch=x86` | `x86` | `i386` |
| Intel/AMD 64-bit | `--arch=x86_64` | `x86_64` | `amd64` |

Run `adb shell getprop ro.product.cpu.abilist` on a connected Android device
to identify its preferred ABI. Setup needs network access for missing Rust targets
and SDK components. If a build fails, the script tries the other architectures
and reports all failures at the end. Retry a single ABI with its flag above.

Each preview checks the native binary's architecture, embedded cover and
Magnetic ZIP against `app/assets`. To test on device, open **Templates → Magnetic • ILLIT**
offline, play the timeline, then edit and reopen the copy. The original stays in Templates.

The default APK is ARM64. Select one architecture with `--arch=armv7`,
`--arch=arm64`, `--arch=x86` or `--arch=x86_64`. The editor and its private
Cloudflare executable use the same ABI. Build and sign each variant on a
Linux x86_64 build machine with the Android NDK.

```sh
bash scripts/package-apk.sh --setup --arch=all --both
```

Each APK is written separately under `target/dist`. Install the one matching
the phone or emulator. Run the manual Native test packages workflow to build
debug packages for all four targets without the release key.

Release builds publish eight distinct APKs: `ExoAlight-armv7-{debug,release}.apk`
for 32-bit ARM, `ExoAlight-arm64-{debug,release}.apk` for 64-bit ARM,
`ExoAlight-x86-{debug,release}.apk` for 32-bit Intel/AMD, and
`ExoAlight-x86_64-{debug,release}.apk` for 64-bit Intel/AMD. Each APK carries
only its named ABI, so Android can install the matching build directly.

For Debian x86 packages, `bash scripts/package-deb.sh --arch=x86` builds
`amd64` and `i386` separately. The 64-bit `amd64` Debian package is the
Linux `x86_64` build; Debian does not use `x86_64` as a second architecture
name. The 32-bit package is compiled for `i686` and is named `i386`.
Cross-building i386 from amd64 needs the Rust target, GCC multilib (`gcc -m32`),
and i386 development libraries for ALSA, X11, Wayland, EGL and GLES. The
manual Native test packages workflow installs these and builds both DEBs.
On Debian amd64, enable the i386 package architecture first, then install
`gcc-multilib`, `libc6-dev-i386` and the matching `:i386` development packages
listed in that workflow; install `i686-unknown-linux-gnu` with rustup.
`--arch=amd64`, `--arch=i386`, `--arch=arm64` and `--arch=armhf` also select
individual package targets. ARM Debian packages require their matching
native host or configured cross compiler and target libraries. The 32-bit
Cloudflare helper uses the pinned Go toolchain and verified upstream source.
A 64-bit Linux package cannot be converted to a 32-bit build by renaming it.

## Launcher icons

The master icon is `app/assets/brand/exoalight.svg`. Regenerate PNG, ICO and
Android resources with `python3 scripts/icons.py` (PyGObject, GdkPixbuf,
librsvg and Pillow), then run `python3 scripts/check-icons.py`.
The generated assets are included so normal builds don't need Python.
Use `python3 scripts/check-deb.py target/dist/exoalight_0.5.0-1_amd64.deb`
with GTK 3 and PyGObject to test desktop launch metadata and PNG lookup
with SVG disabled. The check unpacks the package in a temporary directory.

## Development checks

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
```

## Graphics startup

Android checks the device's graphics features and memory pressure before starting the renderer. It uses OpenGL ES on devices without Vulkan 1.1 and prefers it on low-memory devices. The editor checks the available adapters against the display and texture limits. The loading screen identifies the selected backend while settings and the workspace load.

If startup fails before the first graphics frame, the next launch tries OpenGL where available. A successful recovery keeps that choice. On desktop you can test a specific backend for a single launch with `WGPU_BACKEND=gl cargo run` or `WGPU_BACKEND=vulkan cargo run`. An explicit selection disables automatic retry for that launch. To restore automatic detection, close the app and remove the empty `.graphics-startup` directory from the project library if present.

For a headless device initialization check, run `WGPU_BACKEND=gl cargo test -p exoalight-app --lib renderer_initializes_on_selected_driver -- --ignored --nocapture`. Use `WGPU_BACKEND=vulkan` for the Vulkan check. A headless check cannot verify presentation to a physical screen.
