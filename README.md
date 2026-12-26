<div align="center">
  <img src="app/assets/brand/exoalight.png" width="112" height="112" alt="ExoAlight ribbon icon">
  <h1>ExoAlight</h1>
  <p>A native motion editor for animating layers, cutting to a beat, and building titles frame by frame.</p>
  <p>
    <a href="https://github.com/Exocore-Organization/ExoAlight/releases"><img alt="GitHub releases" src="https://img.shields.io/github/v/release/Exocore-Organization/ExoAlight?label=Releases&amp;logo=github&amp;color=4966cf"></a>
    <a href="Cargo.toml"><img alt="Rust 1.95 or newer" src="https://img.shields.io/badge/Rust-1.95%2B-242d49?logo=rust&amp;logoColor=white"></a>
    <a href="docs/building.md#android-builds"><img alt="Android ARM64" src="https://img.shields.io/badge/Android-ARM64-007c69?logo=android&amp;logoColor=white"></a>
    <a href="docs/building.md#packages"><img alt="Debian amd64" src="https://img.shields.io/badge/Debian-amd64-b52e57?logo=debian&amp;logoColor=white"></a>
    <a href="app/README.md"><img alt="MCP over HTTP and stdio" src="https://img.shields.io/badge/MCP-HTTP%20%2B%20stdio-6754c5"></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/License-MIT-007965"></a>
  </p>
  <p>
    <a href="docs/editing.md">Editing guide</a> ·
    <a href="docs/building.md">Build from source</a> ·
    <a href="mcp/docs/guide.md">MCP tools</a> ·
    <a href="https://github.com/Exocore-Organization/ExoAlight/issues">Report a bug</a>
  </p>
</div>

Start with a photo, a clip, or a blank canvas. ExoAlight keeps your layers,
source files, keyframes, and fonts together so you can come back to a shot
and change the timing without starting over.

## Make your first animation

1. Pick **New Project → Auto from photo or video**. Leave **Add as the first layer** on to match the canvas to your file and put it on the timeline.
2. Add a title. In **Move & Transform**, choose **X** and tap the diamond to set your first keyframe.
3. Scrub forward, move the title, and add another keyframe. Open the curve editor to ease it into place.
4. Play it back. To land the title on a beat, tap the timestamp to drop a marker, then drag the clip until it snaps.

Prefer a guided start? Open the eight-step lesson on **Home** and try the sample project.

## Working on the timeline

| What you want to do | How to do it |
| --- | --- |
| Find a frame | Swipe the ruler or empty space under the layers. On desktop, step with the left and right arrow keys. |
| Trim a clip | Drag either end. Drag the middle to move the whole clip with its keyframes. |
| Change stacking order | On a phone, drag the three-line grip at the right of a row. You can also hold a row and drag it up or down. |
| Select several layers | Hold a thumbnail, then sweep across the rows. |
| Animate several layers together | Add a Null and choose it as the parent of each layer. |
| Separate sound from video | Select an MP4 with AAC audio and choose **⋯ → Extract Audio**. |

The [editing guide](docs/editing.md) covers shortcuts, custom fonts, project
recovery, and copying keyframes. Some effects save their settings without a
live preview. The inspector marks those effects.

## Run it locally

With Rust 1.95 or newer, run the following from the repository root.

```sh
cargo run --locked
```

For desktop video playback and MP4 or GIF export, install FFmpeg with libx264
and put it on your PATH. See the [build guide](docs/building.md) for Linux
dependencies, Windows builds, and Android setup.

| Platform | Build command | Output in `target/dist/` |
| --- | --- | --- |
| Android, four debug APKs | `bash scripts/package-apk.sh --setup --preview --arch=all` | `preview/ExoAlight-*-debug.apk` |
| Android ARM64, development | `bash scripts/package-apk.sh --debug` | `ExoAlight-arm64-debug.apk` |
| Android ARM64, signed release | `bash scripts/package-apk.sh --release` | `ExoAlight-arm64-release.apk` |
| Debian amd64 | `bash scripts/package-deb.sh` | `exoalight_0.5.0-1_amd64.deb` |
| Windows x64 | `./scripts/package-exe.ps1` in Developer PowerShell | `ExoAlight.exe` |

On the signing machine, `bash scripts/package-apk.sh` builds **both APKs**
and writes `APK-SHA256SUMS`. On a fresh checkout, start with
`bash scripts/package-apk.sh --setup --debug`.

Use [preview builds](docs/building.md#additional-cpu-architectures) to test
ARM and x86 devices in 32-bit and 64-bit variants. The preview scripts check
that the editor contains **Magnetic • ILLIT** and its cover. Open **Templates**
to start an editable copy with its audio, markers and font, even offline.

The APKs require Android 9 or newer with OpenGL ES 3.0 or compatible Vulkan 1.1 graphics.
[Startup checks](docs/building.md#graphics-startup) choose the renderer before loading the workspace.
Debug and Release
can run side by side and keep separate project libraries and settings.
Android uses the device’s video codecs and a built-in GIF encoder, so you
can preview clips and export without installing FFmpeg.

## Keep a copy you can edit

Choose **Project ZIP** to take a project to another device, then **Upload ZIP**
to open a separate copy. The archive includes the layer tree, timing, effects,
media, and imported fonts. For playback, choose **Video** or **GIF**, review
the render and press **Save**. Reopening an unchanged render reuses the
completed preview while it remains in the cache.

On Android, find saved MP4, GIF and ZIP files in `DCIM/ExoAlight`. When the
folder picker opens for your first ZIP or on Android 9, grant access to
`DCIM/ExoAlight` or `DCIM`.

## Edit with an AI client

Press **MCP** on Home or in the editor. Under **This device**, copy the
local URL and test the connection. Point a trusted local MCP client at
`http://127.0.0.1:20343/mcp`. Android Debug uses port `20344`.
Read the [live tool guide](http://127.0.0.1:20343/mcp/docs) while the editor
is open, or see the [stdio setup](app/README.md#standard-inputoutput).

Ask the client to read [the editing skill](mcp/skills/SKILL.md) with
`skill_read` before editing. The [gallery walkthrough](mcp/skills/gallery.md)
builds a framed sunset with editable shapes, vector hills, animated text
and a focus effect. The same guides are available at `/mcp/skills/` and
`/mcp/skills/gallery` in the running editor.

Use `media_list` to find photos, videos, audio clips and fonts already in the
active project. The [transfer guide](mcp/docs/transfer.md) covers uploads
and downloading the editable project. With the local editor running,
`bash scripts/projects.sh media` prints the inventory and project ID.
For an original file on your computer, run
`bash scripts/projects.sh upload "clip.mp4"` to keep it in
`~/exocore/ExoAlight/Media`. Give the returned `asset_id` to the editor
client. To add just the soundtrack to the active project at frame zero,
use `bash scripts/projects.sh soundtrack "clip.mp4" 0`. This also accepts
MP3 and AAC M4A files. For video already on the timeline, use
`audio_extract` to avoid doubling its audio. See `/mcp/skills/media` for
the complete workflow. Saved originals survive project deletion.

Run `bash scripts/projects.sh download ACTIVE_ID > copy.zip` with the project ID
and a fresh destination. The editor releases its temporary ZIP on the last
chunk. The copy you redirect to disk stays until you remove it.

The [three-shot example](mcp/skills/cuts.md) shows how to time separate layers,
group related layers, and animate Box Blur and Hue Shift. Get it from
`/mcp/skills/cuts` or call `skill_read` with topic `cuts`. Use `timeline_review`
to flag gaps and layers with identical timing. Pass `compare_layer_id` to
`project_preview` to measure the pixels changed by a layer’s effects.

Try asking your client to duplicate the active project, add a title on the
first marker, and animate it over 12 frames. You can watch the edits appear
in the editor and keep the original project intact.

Ask a client that supports images to call `project_preview` at two frames.
The [Gravity Pop exercise](mcp/docs/guide.md#worked-example--gravity-pop)
shows how to check a title as it comes into focus and refine the blur.
You can keep working at your current playhead position during the review.

To connect from another device, open a project and choose **Start temporary
tunnel** under **Cloudflare**. Test the remote connection in that section.
On Linux, you can [install cloudflared](docs/cloudflared.md) from the panel
if the helper is missing. Read the [connection guide](app/README.md#mcp-access)
before sharing access. On Android, allow notifications to keep MCP active
when switching apps or removing the editor from Recents. Tap the notification
to resume editing. **Force close** ends the editor, MCP and the temporary tunnel.
Android can still stop the service. Use **Copy URL** to connect without a separate token. **Copy docs** opens access
to the guide. Both links include the private path and grant project access.

Home checks GitHub for a newer stable release at startup. Choose **Later**
to keep working or **Update Now** to open the release page. To check again,
open the Home menu and choose **Check for updates**.

## Contributing

The editor lives in [app](app/), project formats and effect definitions in
[shared](shared/), the CPU renderer in [raster](raster/), and command-line
utilities in [tools](tools/). Please read the [project policy](POLICY.md)
and run the [development checks](docs/building.md#development-checks)
before opening a pull request.

ExoAlight is built with Rust, egui, and wgpu. The code is available under
the [MIT License](LICENSE). Bundled fonts and other third-party assets
retain their own licenses. See the [font credits](app/assets/fonts/LICENSE.txt).
