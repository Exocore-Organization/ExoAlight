# Packaging the optional Cloudflare tunnel

Use the normal [build instructions](building.md) on a connected Linux x64
build machine. Run either command from the project root.

```sh
bash scripts/package-apk.sh
bash scripts/package-deb.sh
```

Both scripts include a private copy of cloudflared by default. Installation
does not register a system service. The editor starts the helper only for
a tunnel session. A plain `cargo build --release` compiles the editor alone.
For an unpackaged desktop build, put cloudflared beside the executable or
on PATH. On Linux x86_64 and ARM64, **MCP → Install cloudflared** downloads
the pinned release from GitHub and verifies its SHA-256 before installing
a private executable under `~/.local/share/ExoAlight/bin`. This requires
curl and a working HTTPS connection. It does not start a tunnel. If you
already installed the helper in `~/.local/bin`, choose **Check again**.
The editor checks both locations even when the launcher omits them from PATH.

Select **Start temporary tunnel** to share the active project, then use
**Test remote** to verify the connection. A local MCP test checks only the
loopback listener. To end remote access, press **Stop tunnel**.

## How the helper gets into the package

The packaging scripts require curl, CA certificates, tar, gzip and
sha256sum. Downloads are cached under `target/cloudflared/2026.12.2/`.
The builder checks the pinned SHA-256 digest even for cached files. If
a file fails this check, remove just the affected cache entry and retry
on a trusted network.

- **Debian amd64 or arm64** uses the matching Linux executable from
  [Cloudflare's release](https://github.com/cloudflare/cloudflared/releases/tag/2026.12.2).
  It installs alongside the app at `/usr/lib/exoalight/cloudflared`.
- **Android ARM64** uses the same [source release](https://github.com/cloudflare/cloudflared/tree/2026.12.2)
  as the [Termux build](https://github.com/termux/termux-packages/blob/master/packages/cloudflared/build.sh).
  The script downloads [Go 1.27.5 for Linux x64](https://go.dev/dl/),
  then builds an Android executable with the NDK compiler. Go can download
  dependencies listed by the upstream module. Before signing, the script
  checks the ELF architecture, Android interpreter and 16 KiB segment
  alignment. Android installs the executable from
  `lib/arm64-v8a/libcloudflared.so` in the native library directory.

Both packages carry the [upstream license](https://github.com/cloudflare/cloudflared/blob/2026.12.2/LICENSE)
and notices. To inspect the generated artifacts, run

```sh
unzip -Z1 target/dist/ExoAlight-arm64-release.apk | grep cloudflared
dpkg-deb -c target/dist/exoalight_0.4.0-1_amd64.deb | grep cloudflared
```

## Offline builds

If a required download is unavailable, packaging stops. When building
specifically for local MCP, intentionally omit the helper with

```sh
EXOALIGHT_LOCAL_ONLY=1 bash scripts/package-apk.sh
EXOALIGHT_LOCAL_ONLY=1 bash scripts/package-deb.sh
```

These commands write to `target/dist/local-only/`. ARMv7 APK builds
(`--armv7`) always use local-only output because cloudflared ships only for
ARM64. Rebuild without the variable before distributing a tunnel-enabled
package.
