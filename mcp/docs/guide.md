# ExoAlight MCP

## Before the first edit

Read **/mcp/skills/** for the editable design workflow and **/mcp/skills/gallery** for a worked gallery scene. Append /skills/ or /skills/gallery to the copied private MCP URL when connecting through a tunnel. Read **/mcp/skills/cuts** for an executable three-shot sequence. These guides are available through resources/read and through these tool calls.

~~~json
{"name":"skill_read","arguments":{"topic":"editing"}}
{"name":"skill_read","arguments":{"topic":"gallery"}}
{"name":"skill_read","arguments":{"topic":"cuts"}}
~~~

Build from scratch using native layers. Never use a generated full-scene image or a sequence of flattened slides as an editable design. Keep artwork separate from frames, layout and real text layers. Apply purposeful effects and inspect project_preview images at key frames. Use the guide below to look up tools, inputs and time units.

Launch the native ExoAlight app to use HTTP. Read this guide at http://localhost:{port}/mcp/docs. It is generated from the running tool catalog. Use GET /mcp/tools for machine-readable JSON schemas. MCP clients can also discover this guide with resources/list and fetch its URI with resources/read. The server listens on IPv4 loopback. If localhost resolves only to IPv6 use 127.0.0.1. Use the MCP button on Home or in the editor to copy the local link or send a test ping.

## Connect a remote AI

Choose **MCP → Start temporary tunnel → Copy URL**. Paste the entire private URL into the MCP client's server field. No separate token, custom authorization header, OAuth or SSE is needed. Use **Copy docs** for the guide. Treat both links as passwords. Avoid logging requests or sharing screenshots of the full links. **Stop tunnel** revokes access. Starting another tunnel creates a new link.

POST to the copied URL. Append /docs or /templates to that exact URL for GET requests. Read tools/list for the exact remote set. The full link grants access to list, open, edit and download projects including embedded assets. Clients can add media, delete layers and create temporary renders. Use project_manage for Trash and Restore. Permanent deletion over a tunnel requires the owner to enable it in MCP settings. Refresh tools/list after permissions change. Raw project imports, save_element, Home navigation, file APIs and permanent exports stay local. Use project_list, then project_open only for the project the user requested. Confirm editor_get.project.id before editing. Use project_duplicate for a rollback copy.

### Editable templates

For Magnetic • ILLIT, inspect the ZIP with template_download, decode the returned base64 as binary, or fetch GET /mcp/templates/magnetic-illit.zip. Both methods leave the user's project open. To study the timeline in the editor, template_open creates a new editable copy and switches projects. Read editor_get, then inspect the nested layer IDs, markers and effect tracks using layer_get. Check motion with a short temporary render.

```json
{"name":"template_list","arguments":{}}
{"name":"template_download","arguments":{"id":"magnetic-illit"}}
{"name":"template_open","arguments":{"id":"magnetic-illit"}}
```

## Connect

Send JSON with Content-Type application/json to http://localhost:{port}/mcp. Each line below is a separate POST body.

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"local-editor","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"home_get","arguments":{}}}
```

Notifications return HTTP 202. Inspect error and result.isError even on HTTP 200. Successful calls return result.structuredContent and result.content[0].text. For a simple HTTP client, POST the inner params object to /api/tool to get the result directly. Local requests allow 64 MiB. Tunnel requests allow 1 MiB including JSON and base64. Use chunked uploads for larger inputs. The /api routes in this guide are local only.

## Work on the right project

Call home_get to find the active ID and library entries. Use editor_get for a compact summary and project_get for a full snapshot. Changes persist immediately to the shared project. Check the active project again after another editor switches projects. Use project_duplicate before experimenting. project_create, project_import, project_open and project_duplicate switch the shared session. Import takes the full project JSON as its project argument and assigns a fresh ID.

The following examples use the short /api/tool format. For MCP, send each object as the params of a tools/call request. Replace PROJECT, LAYER, SECOND, GROUP, EFFECT and PARENT with returned IDs. Run only the steps relevant to the task.

### Home and library

Read the lessons array from home_get. Open a lesson by number from 1 through 8 with home_navigate. Omit lesson on the next navigation to close it. The observed UI includes reduce_motion and up to 200 selected_projects IDs. The cover field gives simple vector shapes for library previews. Use project_preview for visual inspection.

Only move projects the user selected. Use project_list to check IDs first. The trash action moves files into the local Trash folder. Restore uses IDs from the trash array. Removing the active project starts an empty session. The library keeps the original files until restored or permanently deleted. For permanent deletion, obtain explicit user approval, recheck the ID in project_list.trash, and pass exactly one matching ID in ids and confirm_id. This permanently removes the project and its bundled files. There is no undo.

```json
{"name":"home_get","arguments":{"query":"Demo","sort":"name"}}
{"name":"home_navigate","arguments":{"page":"projects","search":"Demo","section":"projects","sort":"date","theme":"dark"}}
{"name":"home_navigate","arguments":{"page":"templates","search":"Ripple"}}
{"name":"home_navigate","arguments":{"page":"tutorials","search":"","lesson":1,"reduce_motion":true}}
{"name":"home_navigate","arguments":{"page":"home","search":"","settings_open":true}}
{"name":"project_list","arguments":{}}
{"name":"project_manage","arguments":{"action":"rename","ids":["PROJECT"],"title":"Demo 2"}}
{"name":"project_manage","arguments":{"action":"duplicate","ids":["PROJECT"]}}
{"name":"project_manage","arguments":{"action":"trash","ids":["PROJECT","SECOND_PROJECT"]}}
{"name":"project_manage","arguments":{"action":"restore","ids":["PROJECT","SECOND_PROJECT"]}}
{"name":"project_manage","arguments":{"action":"delete_permanently","ids":["TRASHED_ID"],"confirm_id":"TRASHED_ID"}}
{"name":"project_open","arguments":{"id":"PROJECT"}}
{"name":"project_duplicate","arguments":{"title":"Working copy"}}
{"name":"project_create","arguments":{"title":"Demo","width":1080,"height":1920,"fps":30}}
{"name":"project_settings","arguments":{"duration_frames":150}}
{"name":"project_set_title","arguments":{"title":"Demo portrait"}}
{"name":"project_get","arguments":{}}
```

### Editor and timeline

### Build and check each shot

Choose frame ranges from the action, reading time and sound. For a sequence, construct the earliest shot first. Each later shot starts farther right on a higher row. Keep audio, shared backgrounds and intentional overlays independent. Frame ranges include start_frame and exclude end_frame. In a 30 fps project these two adjacent titles share the boundary at frame 30. Replace the project and layer IDs with returned IDs.

~~~json
{"name":"layer_add","arguments":{"kind":"text","text":"First","start_frame":0,"end_frame":30}}
{"name":"scene_cut","arguments":{"project_id":"PROJECT","layer_ids":["FIRST"],"start_frame":0,"end_frame":30,"transition":"focus_in","marker":true}}
{"name":"layer_add","arguments":{"kind":"text","text":"Next","start_frame":30,"end_frame":60}}
{"name":"scene_cut","arguments":{"project_id":"PROJECT","layer_ids":["NEXT"],"start_frame":30,"end_frame":60,"transition":"focus_out","marker":true}}
{"name":"timeline_review","arguments":{"project_id":"PROJECT"}}
{"name":"project_preview","arguments":{"project_id":"PROJECT","frame":59,"compare_layer_id":"NEXT"}}
~~~

scene_cut trims existing sibling visuals within their current ranges and saves once. Specify group_name only for two or more adjacent layers that belong together. The default focus_in or explicit focus_out writes real boxblur keyframes on the first ID or effect_layer_id. Use clean to preserve existing effects or to apply a different catalog effect yourself. Check the shot timing before animating. Use layer_cut to move, layer_trim to extend and layer_split for separate source sections.

editor_get.editing_review and timeline_review flag missing supported effects, stacks with identical timing and uncovered ranges. This is a structural check. Overlays and long holds may be intentional. To measure visible changes, project_preview with compare_layer_id renders once normally and once with that layer's effects bypassed in memory. It returns the original PNG and effect_check.changed_pixels for that preview resolution. Check the strongest effect frame and the settled frame, plus both sides of each cut. A zero count can be correct during a hold. For motion and sound, review a temporary MP4.

New layers appear at index 0, above older layers. Build the background first. layer_add returns layer.id. layer_get and layer_duplicate return the layer directly. layer_list includes group children in timeline order. layer_move uses a final index within that list. Multi-layer operations require siblings. Grouping returns the new group's id. Mask and exclude are group modes. Use a null layer as a parent controller. Set parent_id to null to detach.

```json
{"name":"editor_get","arguments":{}}
{"name":"timeline_set_playhead","arguments":{"frame":0}}
{"name":"layer_add","arguments":{"kind":"shape","name":"Box","shape":"Rectangle","color":[23,188,154,255]}}
{"name":"layer_list","arguments":{}}
{"name":"layer_get","arguments":{"layer_id":"LAYER"}}
{"name":"editor_view","arguments":{"layer_id":"LAYER","tab":"transform","zoom_pct":125,"show_grid":true}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"position":[0.5,0.4],"scale":[0.3,0.3],"rotation":15,"opacity_keyframes":[{"time_sec":0,"opacity":0},{"time_sec":1,"opacity":1}],"opacity_easing":"ease-out"}}}
{"name":"timeline_markers","arguments":{"frames":[0,30,60]}}
{"name":"layer_duplicate","arguments":{"layer_id":"LAYER"}}
{"name":"layer_move","arguments":{"layer_id":"SECOND","index":0}}
{"name":"layer_align","arguments":{"layer_ids":["LAYER","SECOND"],"alignment":"center_h"}}
{"name":"layer_timing","arguments":{"layer_ids":["LAYER","SECOND"],"action":"align_start"}}
{"name":"layer_group","arguments":{"layer_ids":["LAYER","SECOND"],"mode":"normal"}}
{"name":"layer_ungroup","arguments":{"layer_id":"GROUP"}}
{"name":"layer_add","arguments":{"kind":"null","name":"Controller"}}
{"name":"layer_parent","arguments":{"layer_id":"LAYER","parent_id":"PARENT","locked":false}}
{"name":"layer_preset_save","arguments":{"layer_ids":["LAYER"]}}
{"name":"layer_preset_apply","arguments":{"layer_ids":["SECOND"],"index":0}}
{"name":"layer_split","arguments":{"layer_id":"SECOND","frame":60}}
{"name":"layer_delete","arguments":{"layer_id":"SECOND"}}
```

### Selection, cuts and markers

Use layer_locate for a layer's containing group path, sibling index, position and interval. The end frame is exclusive. in_range measures time only. Hidden parents, masks, opacity and effects can still change what is visible. Send layer_select to show a single or multiple selection, or editor_view with layer_ids and a tab. Each edit names its own targets independently of the current UI selection. Copy and cut paste immediately, keeping the original spacing. Copy returns fresh IDs. Cut moves existing IDs so no separate clipboard is needed. Use layer_split to divide a clip into two parts. layer_trim actions trim_start and trim_end use the editor's source limits. move_start and move_end align one edge while retaining duration.

```json
{"name":"layer_locate","arguments":{"layer_id":"LAYER"}}
{"name":"layer_select","arguments":{"layer_ids":["LAYER","SECOND"]}}
{"name":"layer_copy","arguments":{"layer_ids":["LAYER","SECOND"],"frame":24}}
{"name":"layer_cut","arguments":{"layer_ids":["COPY_1","COPY_2"],"frame":36}}
{"name":"layer_trim","arguments":{"layer_id":"COPY_1","action":"trim_end","frame":68}}
{"name":"layer_delete_many","arguments":{"layer_ids":["COPY_1","COPY_2"]}}
{"name":"marker_add","arguments":{"frame":24}}
{"name":"marker_add","arguments":{}}
{"name":"marker_remove","arguments":{"frame":24}}
```

Red markers are timing cues for beats, cuts and snapping. Single marker operations default to the saved playhead and preserve other cues. timeline_markers replaces the full list. Both return frame numbers. editor_get.markers_sec reports seconds.

### Drawing and layer properties

```json
{"name":"layer_add","arguments":{"kind":"camera","name":"Focus"}}
{"name":"layer_add","arguments":{"kind":"group","name":"Empty group"}}
{"name":"layer_add","arguments":{"kind":"shape","name":"Triangle path","vector":{"contours":[{"points":[[0,1],[0.5,0],[1,1]],"smooth":false}]}}}
{"name":"layer_add","arguments":{"kind":"drawing","name":"Ink","strokes":[{"points":[[0.1,0.3],[0.5,0.1],[0.9,0.7]],"size":0.015,"color":[12,65,200,255]}]}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"shape":"Star","position":[0.5,0.4],"scale":[0.24,0.24],"rotation":12,"z":0,"skew_x":0,"skew_y":0,"aspect_lock":true}}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"fill_mode":"solid","color":[246,164,30,255],"stroke_enabled":true,"stroke_color":[255,255,255,255],"stroke_width":2,"border_added":true,"border_enabled":true,"border_position":"outside","border_width":3,"border_color":[38,16,80,255],"shadow_enabled":true,"shadow_color":[0,0,0,255],"shadow_alpha":0.5,"shadow_size":6}}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"blend_mode":"multiply","opacity":0.8}}}
{"name":"layer_update","arguments":{"layer_id":"VIDEO_LAYER","properties":{"speed":1.25,"volume":70,"muted_audio":false}}}
{"name":"layer_update","arguments":{"layer_id":"AUDIO_LAYER","properties":{"volume_keyframes":[{"time_sec":0,"value":0},{"time_sec":0.35,"value":100}],"speed_keyframes":[{"time_sec":0,"value":1},{"time_sec":2,"value":1.2}]}}}
```

Use shape for built-in contours such as Rounded Rect, Heart and Star. A vector replaces the built-in outline and uses local coordinates from 0 to 1. Freehand points use composition coordinates, with size relative to the shorter canvas edge. Set vector to null through layer_update to return to a built-in shape. Use two gradient stops in the 0–100 range, with linear, radial or sweep interpolation. Media fills take a data:image URL or builtin:Cyber Grid, builtin:Sunset Wave or builtin:Forest Mist and a fit of contain, cover or stretch. Stroke width and shadow size accept 0–40. Border width accepts 0–30. Opacity and shadow_alpha accept 0–1. Speed and volume keys use value. Transform channels are all, x, y, z, rotation, scale and skew.

Position and scale are composition fractions. Rotation is in degrees. Use RGBA bytes for layer colors. Trim with start_sec and end_sec. Speed is 0.25 to 4 and volume is 0 to 200. Key arrays replace the whole track. Layer times are in project seconds. Easing accepts linear, ease-in, ease-out and ease-in-out. Use layer_get before replacing nested properties.

```json
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"transform_keyframes":[{"time_sec":0,"channel":"all","shape":"Rectangle","position":[0.2,0.5],"z":0,"scale":[0.3,0.3],"rotation":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"curve":{"Cubic":[0.42,0,0.58,1]}}]}}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"fill_mode":"gradient","gradient_type":"linear","gradient_angle":90,"gradient_stops":[{"position":0,"color":[0,0,0,255]},{"position":100,"color":[255,255,255,255]}],"stroke_enabled":true,"stroke_width":3,"blend_mode":"screen"}}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"text":"Hello","text_style":{"face":"bold","italic":false,"alignment":"center"}}}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"vector":{"contours":[{"points":[[0,1],[0.5,0],[1,1]]}]}}}}
{"name":"layer_update","arguments":{"layer_id":"LAYER","properties":{"strokes":[{"points":[[0.1,0.1],[0.8,0.8]],"size":0.02,"color":[255,0,0,255]}]}}}
{"name":"camera_settings","arguments":{"fov":60,"focus_blur":true,"focus_distance":935,"fog":true,"fog_settings":{"color":[255,255,255],"near":0,"far":5300}}}
{"name":"editor_view","arguments":{"camera_view":true,"playing":true,"looping":true,"inspector_open":false}}
{"name":"editor_view","arguments":{"playing":false,"tab":"add","add_tab":"media"}}
```

### Embedded imports

For image_add supply name and data_url such as the full data_url from frame_preview. No filesystem path is needed. For project_import set arguments.project to the complete object returned by project_get. The examples below embed a single pixel and import an empty project.

```json
{"name":"image_add","arguments":{"name":"Pixel","data_url":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="}}
{"name":"project_import","arguments":{"project":{"format_version":1,"id":"example","title":"Imported","width":640,"height":360,"frame_rate":{"numerator":30,"denominator":1},"duration_frames":90}}}
```

### Effects, presets and preview

Each effect_list result explains its purpose in description. For broad searches use limit and offset, advancing offset by returned until count is reached. Start with preview_supported=true for effects that can affect rendered pixels. Verify layer_get.effects after applying, then compare project_preview at the same frame. An unsupported definition can be edited and stored but may leave pixels unchanged. assets_list lists bundled effect and font paths. effect_inspect reads a definition by its listed path. Setting EXOALIGN_ROOT points those two tools at an external asset folder. Use effect_get to learn parameter IDs, types, limits and preset codes. Empty preset code means standard settings. Applying a named preset may replace keys on affected parameters. Save the returned effect id. Use layer_effect_update for incremental changes. Use empty key arrays to clear a track. Each effect keyframe uses a zero-based frame relative to the start of the layer, in increasing order. Interpolation accepts linear, hold and bezier.

```json
{"name":"assets_list","arguments":{"category":"fonts"}}
{"name":"effect_inspect","arguments":{"path":"effects/brightnesscontrast.json"}}
{"name":"effect_list","arguments":{"query":"flip"}}
{"name":"effect_list","arguments":{"preview_supported":true,"limit":10,"offset":0}}
{"name":"effect_get","arguments":{"effect_type":"flip","layer_id":"LAYER"}}
{"name":"editor_view","arguments":{"tab":"browser","layer_id":"LAYER","effect_type":"flip"}}
{"name":"effect_favorite","arguments":{"effect_type":"flip","preset":"FH","favorite":true}}
{"name":"layer_effect_add","arguments":{"layer_id":"LAYER","effect_type":"flip","preset":"TI"}}
{"name":"layer_effect_update","arguments":{"layer_id":"LAYER","effect_id":"EFFECT","enabled":true,"strength":1,"index":0,"parameters":{"rotX":10},"keyframes":{"rotY":[{"frame":0,"value":0},{"frame":15,"value":45,"interpolation":"linear"}]}}}
{"name":"editor_view","arguments":{"tab":"effects","layer_id":"LAYER","effect_id":"EFFECT"}}
{"name":"frame_preview","arguments":{"frame":10,"max_size":512}}
{"name":"layer_effect_remove","arguments":{"layer_id":"LAYER","effect_id":"EFFECT"}}
```

Use numeric float and angle values, boolean switches, zero-based choice indexes, two-number points, three-number wheels and hexadecimal effect colors. Pyramid also accepts orientX, orientY, orientZ, precision (10 to 120) and squeeze (-0.95 to 0.95). Parent Helper also accepts followPosition.

The current bundled library has 242 effects. preview_supported means the renderer implements at least part of that effect. Other effects can store settings and keys. A default-frame test changed pixels for 11 of 242 effects on one rectangle. Results depend on layer type, time and parameters. Compare frame_preview before and after, at a frame inside the layer. The PNG shows the composition without editor controls. The final frame is duration_frames minus one.

### Inspect an edit visually

Use project_preview in tools/call for a screenshot of the rendered composition, without the editor UI. The first content item describes project_id, frame, width and height. The second is a native image/png block for vision models. If editing_hint reports image-only artwork, check layer_list against the brief. A source photo is legitimate, but generated titles and layout must be rebuilt with editable layers. The hint checks saved layer types across the project and cannot detect words within pixels. Avoid copying its base64 into chat. In /api/tool responses, read image.data. Use frame_preview when a client specifically needs a data_url.

```json
{"name":"project_preview","arguments":{"project_id":"PROJECT","frame":12,"max_size":640}}
```

Passing the ID from editor_get prevents accidentally inspecting another project after a switch. Omit frame to see the saved playhead, clamped to the last viewable frame at the end. The longest edge defaults to 720 pixels, accepts 64 through 960 and never enlarges the source. Only embedded media can be previewed. Preview calls leave the user's playhead, selection and saved composition alone.

For a cut, compare one frame before, on and after the boundary. For motion, also check the midpoint and settled pose. Check cropped letters, contrast, overlapping faces, missing layers and hard blur edges. If you see a problem, read layer_get, change only the relevant property, then inspect the same frame again. Respect user changes between calls. Do not claim to have inspected pixels if the client cannot show images.

### Worked example · Gravity Pop

Try this two-second title sting in a new project when requested. A cream title stays readable while a coral heart comes into focus on the first accent. The marks are example timing for a silent composition. When working with a supplied track, use its actual accents and preserve the user's markers. Keep the audio unchanged.

Send each line in order. Replace TITLE, HEART and BACK with the corresponding layer.id returned by layer_add. Layers are added from back to front. Use project_preview after each pass instead of repeatedly fetching the entire project.

```json
{"name":"project_create","arguments":{"title":"Gravity Pop","width":1440,"height":1080,"fps":30}}
{"name":"project_settings","arguments":{"duration_frames":60}}
{"name":"timeline_markers","arguments":{"frames":[0,12,24,48]}}
{"name":"layer_add","arguments":{"kind":"shape","name":"BACK","shape":"Rectangle","color":[68,26,83,255]}}
{"name":"layer_update","arguments":{"layer_id":"BACK","properties":{"scale":[1,1],"fill_mode":"gradient","gradient_angle":95,"gradient_stops":[{"position":0,"color":[95,32,100,255]},{"position":100,"color":[183,35,102,255]}]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"HEART","shape":"Heart","color":[255,66,110,255]}}
{"name":"layer_update","arguments":{"layer_id":"HEART","properties":{"transform_keyframes":[{"time_sec":0,"shape":"Heart","position":[0.5,0.46],"z":0,"scale":[0.11,0.14],"rotation":-16,"skew_x":0,"skew_y":0,"aspect_lock":true,"curve":{"Cubic":[0.2,0.7,0.35,1]}},{"time_sec":0.4,"shape":"Heart","position":[0.5,0.36],"z":0,"scale":[0.4,0.53],"rotation":6,"skew_x":0,"skew_y":0,"aspect_lock":true},{"time_sec":0.6,"shape":"Heart","position":[0.5,0.38],"z":0,"scale":[0.34,0.45],"rotation":0,"skew_x":0,"skew_y":0,"aspect_lock":true}]}}}
{"name":"layer_add","arguments":{"kind":"text","name":"TITLE","text":"GRAVITY","color":[255,250,205,255]}}
{"name":"layer_update","arguments":{"layer_id":"TITLE","properties":{"position":[0.5,0.73],"scale":[0.87,0.32],"rotation":-4,"text_style":{"face":"extra_bold","italic":false,"alignment":"center"},"shadow_enabled":true,"shadow_alpha":0.6,"shadow_color":[128,17,76,255],"shadow_size":6,"opacity_keyframes":[{"time_sec":0.2,"opacity":0},{"time_sec":0.4,"opacity":1}]}}}
{"name":"project_preview","arguments":{"frame":3,"max_size":480}}
{"name":"effect_list","arguments":{"query":"blur"}}
{"name":"effect_get","arguments":{"effect_type":"boxblur","layer_id":"HEART"}}
{"name":"layer_effect_add","arguments":{"layer_id":"HEART","effect_type":"boxblur","keyframes":{"strength":[{"frame":0,"value":0.32,"interpolation":"linear"},{"frame":12,"value":0,"interpolation":"linear"}]}}}
{"name":"project_preview","arguments":{"frame":3,"max_size":480}}
{"name":"project_preview","arguments":{"frame":12,"max_size":480}}
{"name":"project_preview","arguments":{"frame":24,"max_size":480}}
```

Prefer Box Blur for this focus pull because the renderer supports its strength track. Let the title stay sharp. For other scenes, search effect_list for the visual job first, check preview_supported, and inspect effect_get for valid ranges. Try brightnesscontrast for a busy background, saturationvibrance for restrained color, or particles on a separate accent layer. Compare one effect at a time at the same frame and keep it only if it improves the result.

### Show edits live

Keep the editor open on the shared project while calling tools. A successful save wakes connected views. The editor updates its layers and preview, and Home updates the project title and thumbnail. Library changes refresh the list and Trash. A brief MCP status in the header identifies the latest action. The status never appears in exports.

Send one edit per call, check its result, and keep using the IDs returned by the server. Use editor_view to show a particular inspector or timeline_set_playhead to move to a specific frame. Ordinary edits leave the current page, zoom and any surviving selection in place. Clients can combine a burst into one refresh. To show distinct steps, check ui.observed between them. Avoid repeated project_get or frame_preview calls to make the UI refresh.

A user who is dragging, typing or saving may see changes after finishing. If two saves start from the same project version, the app offers to open local work as a separate copy or discard it and reload. Ask the user before discarding local edits. Loading a new shared snapshot resets the local undo history. Use project_duplicate first if you need a rollback point.

### Check the UI

Use the embedded HTTP API to send home_navigate and editor_view to a running native window. A separate stdio process shares the saved library but has its own UI request queue. The newest request supersedes previous requests and expires after 30 seconds. Read ui.requested and ui.observed in home_get or editor_get. With several clients connected, ui.observed describes the most recent report from any one of them. Wait for matching revisions and check the reported page and editor fields. age_ms gives the report age. A null observation means no client has reported. To keep reports small, the UI includes up to 128 selected layer IDs, 32 group levels and 512 characters of each search. Use layer_list to inspect the full hierarchy. A busy client defers navigation. Give the UI time to sync after a write. Send editor_view last to focus a layer or inspector. In headless mode project and preview tools work without a visible app.

UI requests control the named pages and panels. File pickers, OS dialogs and pointer gestures require the app. Movie export also works through MCP. To save a project snapshot use project_get. Keep the local server on loopback and share access only with trusted clients.


### Optional integration for custom UIs

MCP tools already trigger live updates. A custom UI can read GET /api/projects for the library and its opaque sync token, or GET /api/project for the active document and its quoted ETag. Preserve the ETag verbatim in If-Match on PUT /api/project. A successful PUT returns the new document tag without quotes. HTTP 412 means the shared document changed. Retain the local draft and reload the current version before continuing.

A UI may POST its state to /api/view. Use a single request at a time with wait set to true, the last sync token, the unquoted document tag, the last applied navigation revision and separate_project set to true. Include editor.project_id when showing a project. Set busy while a local edit cannot safely be interrupted. An idle request normally waits up to 750 ms. Retry after a null reply and retry promptly on a wake signal. Back off on transport errors. Keep reports under 64 KiB and leave media in the project.

A changed sync token indicates a new snapshot. A summary can replace the matching library card. Refresh /api/projects if the card or summary is missing. When load is true or document has changed, fetch the project and verify its ID before applying the requested view. Use a patch only when its project ID and base document match. It can update the title, frame or one complete top-level layer. A layer patch replaces only the matching layer and is limited to 4 KiB. Fetch a fresh snapshot if the layer is missing or unsupported. Acknowledge sync and revision only after applying the change.

### Audio, video, fonts and portable projects

Launch ExoAlight and read GET /mcp/docs. A local client can also run `exoalight mcp-stdio` using one JSON-RPC message per line. Keep that process running while polling an export. The persistent project library is shared between transports. View navigation and export progress belong to the process receiving the request.

Read editor_get first to verify the project, audio_tracks, layer IDs and font names. Replace the placeholders in these examples with complete base64 data from files the user selected. Use image_add or video_add at the playhead. Audio accepts M4A with AAC or MP3, up to 20 MiB per input and 16,777,216 decoded samples. A separate clip can start at frame zero. Each request and saved JSON document is limited to 64 MiB.

```json
{"name":"video_add","arguments":{"name":"Camera","data_url":"data:video/mp4;base64,MP4_BYTES"}}
{"name":"media_action","arguments":{"layer_id":"VIDEO_LAYER","action":"fit"}}
{"name":"audio_extract","arguments":{"layer_id":"VIDEO_LAYER"}}
{"name":"audio_add","arguments":{"name":"Recording","frame":0,"data_url":"data:audio/mp4;base64,M4A_BYTES"}}
{"name":"font_add","arguments":{"name":"Title","layer_id":"TEXT_LAYER","data_url":"data:font/ttf;base64,FONT_BYTES"}}
```

Extraction copies the original AAC into a separate layer with the same timing and mutes its video. Use layer_update to change volume from 0 to 200 or set muted_audio. The media_action commands are fit, fill, stretch, flip_x, flip_y, clip, outline and save_element. Clip uses the next layer as a stencil. Outline keeps the source inside an editable outline group. Font files can be TTF or OTF up to 12 MiB. Only share typefaces you can redistribute.

### Restore a local project archive

```json
{"name":"project_archive_import","arguments":{"data_url":"data:application/zip;base64,ZIP_BYTES"}}
```

The import also accepts data:application/xml;base64, with a complete ExoAlight XML document. Import creates a new ID. A ZIP import creates a title-based directory with project.xml and media subdirectories. Confirm the new project with editor_get before editing.
