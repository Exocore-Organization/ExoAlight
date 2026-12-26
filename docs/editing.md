# Editing in ExoAlight

## Home and project library

On the **Projects** page, swipe the Templates row above **Your projects** or choose **View all** to browse the presets. The row hides during search and selection.

To manage projects, choose **Select**, hold a project on touchscreens, or Ctrl/Cmd-click a card on desktop. Pick individual projects or use **Select all** to select the current results. Changing the search removes hidden projects from the selection. Choose **Delete** (or **Delete all** for the full list), review the count and project names, then choose **Move to Trash**. Use **Projects → Trash → Select → Restore** to recover projects. To permanently delete a project, select one item in **Projects → Trash**, choose **Delete forever**, review the name and confirm. This also erases its bundled assets. A project menu also offers **Rename** and **Duplicate**.

Home has a guided eight-step lesson and an editable sample. Opening a preset in **Templates** creates a project copy. Use **Upload ZIP** to import an ExoAlight project archive. Open saved projects directly from the library. The library cards use simplified vector sketches, so open the editor to check media, typography and effects.

The phone layout uses the bottom tabs and a central create button. Wider screens use a sidebar and the N shortcut for creation. Use **Settings → Reduce Home motion** to stop the animated artwork.

ExoAlight remembers your theme, Home motion, preview quality, default layer
duration and audio resampling choices across restarts. These preferences
live in `settings.json` in the project library. They apply across projects
and stay on the device when you share a project ZIP.

## Start a project from a file

1. Choose **New Project → Auto from photo or video** and pick a file.
   ExoAlight reads the pixel dimensions. Keep **Add as the first layer**
   checked to include the file in the timeline. Clear it to use the size alone.
2. Tap the title in the editor to rename it. Use the gear to change the
   resolution, aspect ratio, frame rate and background.
3. Use **Add → Media → Files** or **Add → Audio → Files** for the system
   picker. **View All** browses the media available to this editor session.
   The app does not scan your device. Choose H.264 MP4 for video and AAC in
   M4A or MP3 for music. Keep imports under 20 MiB per selection.
4. Select a video with an AAC track and choose **⋯ → Extract Audio**.
   This places the audio on a separate row at the same time and mutes the
   video's sound. Use the speaker button on the new row to adjust volume.
5. Select a text layer and open the font list. **Import font** accepts
   TTF or OTF up to 12 MiB. Check redistribution rights before sharing.

## Edit layer timing

Swipe horizontally on the ruler, an empty part of a row or the space below
the layers to scrub under the fixed playhead. The timeline follows your
finger between frames while the preview and timestamp use the nearest
frame. Clip names and effect badges move with the start of each clip.
Ruler ticks run from frame zero to the end of the last clip in the current
group. You can still scrub through any remaining project time.

A quick vertical swipe scrolls the layer list. Tap the timestamp to mark
the displayed frame.
Right-click or long-press the ruler outside the timestamp
for frame steps, snap distance and playhead actions. Left and Right arrow keys
also step one frame. Snapping is optional. Hold Alt to bypass it during a drag.

Hold the eye or thumbnail for 0.4 seconds, then swipe across rows to select
several layers. Start on a checked row to deselect layers. While multi-select
is active, tapping an eye changes selection and keeps visibility unchanged.

On a phone, drag the three-line grip at the right edge of a row up or down
to change the stacking order. If the grip is hidden, hold the clip or the
empty space beside it before dragging. This also works on desktop. Release
over the target row to commit the new order. Press Escape to cancel.

Select a layer, then drag either outer chevron to trim or extend it. Drag the
body horizontally without holding to move the layer with its keyframes.
The transport shows the start, exclusive end, duration, source in and out, and signed change during a drag.
A video or audio clip can reveal only available source material. Release to
commit one undo step, or press Escape to cancel. Scrubbing past the end keeps
the layer selected. The action row then offers extension or movement to the
playhead.

## Edit several keyframes

Open **Move & Transform**, choose a channel and tap **More** on the left
of the transform pad. Tap frame numbers or timeline diamonds to select keys.
Drag across the active clip or **Drag to shift** to move the selection. Use
**−1f** and **+1f** for single frames. To copy the selection, scrub the ruler
to the new start and tap **Duplicate here**. The keys keep their spacing
in frames and their outgoing curves. A collision or a destination outside
the clip cancels the whole edit. **Done** restores normal clip dragging.

For animated numeric effects, the arrow buttons beside a parameter jump
to its previous or next key. Their frame numbers start at the clip's beginning.

## Try a linked animation

Select **Add → Object → Null**. Select an artwork layer and open the linked
circles in the header to choose the Null as its parent. Select the Null
again and open **Move & Transform**. Choose X, add a diamond, move the
playhead, change X and add another diamond. Scrub between them or open the
curve button to adjust the timing. Use the three-dot menu on the graph to
copy a curve to a different segment. The Null controls its children and
stays invisible in the exported composition.

## Save and transfer a project

On Android, each app stores projects in its own files directory under
`exocore/ExoAlight`. Transfer work between Debug and Release using a project ZIP.

The desktop app stores projects in `~/exocore/ExoAlight` on Linux or
`%USERPROFILE%\exocore\ExoAlight` on Windows. A new empty project
stays out of the library until it contains work. The first layer saves
the project as XML with embedded assets. If saving fails when you leave,
keep the editor open and retry after resolving the error.

Importing a ZIP creates a separate project with a new ID in a folder
based on the title. Keep its `project.xml` and asset folders together.

## Export a video, GIF or project ZIP

Open **Export & Share** and choose **Video** for MP4, **GIF** for silent
animation or **Project ZIP** for editable layers, keyframes, effects,
source media and fonts. The progress screen shows elapsed time and
estimates time left. **Cancel** stops an in-progress render.

For MP4 and GIF, review the result with **Play** or drag the scrubber.
Choose **Save** to keep a copy or **Close** to return to editing.
Project ZIP and MCP exports save directly.

- **Android** saves MP4, GIF and ZIP files in the public `DCIM/ExoAlight`
  folder. Android 10 and later ask for folder access on the first ZIP
  export. Android 9 asks on the first save of any format. Select
  `DCIM/ExoAlight` or its parent `DCIM` on primary storage, then choose
  **Use this folder** and allow access.
- **Desktop** saves files under `exocore/ExoAlight/Exports`.

After saving an MP4 or GIF, choose **Share → Show in file manager** to
find the export or **Share → Copy file path** to copy its location.

Reopening an unchanged export reuses its completed preview, including
after restarting the app. Layer edits, media, fonts, output dimensions,
frame rate and format affect reuse. Scrubbing and elapsed edit time do not.
The hidden `.export-preview` directory keeps up to three recent renders
within 512 MiB, retaining the latest alone if it exceeds this limit.
You can clear this folder with the editor closed to reclaim space.

## Live editing

Keep the native app open while an AI edits the active project. Home and the editor
refresh when the project changes. The header briefly shows the latest MCP action.
Rapid writes may appear together. Finishing a drag or text edit allows pending
updates to appear.

If another editor saves first, **Open my edits as a copy** keeps the local work in a separate project. **Discard and reload** drops that draft and loads the shared version. A full shared snapshot clears the previous local undo history. Projects in Trash stay recoverable until permanently deleted.
