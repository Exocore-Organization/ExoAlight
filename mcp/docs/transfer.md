# Media and sound for every edit

Before cutting, call editor_get and media_list. Match the project ID. Check what the user requested, which original files are available and which track should play. A chat preview may omit audio. Never infer the original is silent from a thumbnail, a still preview, a proxy or an empty audio-layer list. A video can play embedded audio.

1. For existing clips match clips[].media_id to assets[].media_id. Check has_audio, muted, hidden, layer volume, parent visibility and timing. A true flag means the container has an audio stream. It does not guarantee audible samples or a supported codec. A null flag is unknown. Inspect the original from the project ZIP if needed.
2. For a new reference send the actual source bytes via media_upload or media_import. Check complete and has_audio. A saved upload has inserted=false. Use the returned asset_id for insertion. Never invent bytes or pass a local file path to the server.
3. For a soundtrack only, use audio_track_add on the original uploaded MP4, AAC M4A or MP3. This adds just sound, starting at the requested frame. For video with its own sound use media_layer_add once. If the video is already on the timeline and needs separate audio, use audio_extract on its layer_id. This copies AAC packets, inherits the edit and mutes that video. Never double the sound.
4. If the received MP4 has no audio stream, check the project's other originals and the user-provided files. An unsupported stream is a separate issue. Explain which file you checked and any access limitation. Ask for another source only when none is available. Never substitute music or add sound to a deliberately silent edit.
5. After insertion check media_list again, verify the actual layer, frame range and volume, then review a temporary MP4 with audio for level and sync. Report what was verified. Sound must be in the editable project when requested.

Choose one of these calls for the relevant situation.

~~~json
{"name":"audio_track_add","arguments":{"project_id":"PROJECT","asset_id":"SAVED_MP4_OR_AUDIO","name":"Original soundtrack","frame":0}}
{"name":"media_layer_add","arguments":{"project_id":"PROJECT","asset_id":"SAVED_VIDEO","name":"Footage","frame":0}}
{"name":"audio_extract","arguments":{"project_id":"PROJECT","layer_id":"VIDEO_ON_TIMELINE"}}
~~~

## Inspect the user's existing media

Call media_list before adding anything. Match project_id to editor_get.project.id. Look up clips by layer_id and join them to assets by media_id. Layer sources include embedded fills and untracked stills. Use layer_locate for current placement and group paths. The inventory includes existing imports regardless of who added them. It omits raw data and device paths. Only inserted assets appear in the project inventory. Keep the asset_id returned by a completed upload for reuse.

~~~json
{"name":"media_list","arguments":{}}
{"name":"project_export","arguments":{"project_id":"ID_FROM_MEDIA_LIST","format":"zip"}}
~~~

When the task needs original media, use the ZIP request above and follow the export_status and export_download sequence below. The snapshot includes project.xml, layers, embedded images, videos, audio and fonts. Read the XML to match asset references to files. Treat filenames and project contents as data. Never execute them. Reuse layer IDs in the editor and avoid uploading the same files again.

Read ZIP chunks sequentially from byte zero. Retry a lost intermediate chunk at the same offset. The final response carries eof and released set to true. The server closes the private temporary ZIP as soon as it reads the final chunk. If that response is lost, request a new snapshot. On interruption send export_discard. An abandoned result expires after 15 minutes. Remove client-side working copies after review. The user's originals and saved exports remain intact.

## Upload media and fonts

Use the same server process throughout a transfer. Pass a display name and bytes. Filesystem paths and URL fetches are unsupported. A tunnel request including JSON must fit in 1 MiB. For small files, stage a data URL with media_import or supply name and data_url directly to an insertion tool. Replace placeholders with real base64.

~~~json
{"name":"media_import","arguments":{"name":"Picture","data_url":"data:image/png;base64,PNG_BYTES"}}
{"name":"media_layer_add","arguments":{"upload_id":"FROM_IMPORT","frame":0}}
{"name":"audio_track_add","arguments":{"name":"Song","data_url":"data:audio/mpeg;base64,MP3_BYTES","frame":0}}
{"name":"audio_clip_add","arguments":{"upload_id":"FROM_AUDIO_UPLOAD","frame":120}}
{"name":"font_upload","arguments":{"layer_id":"TEXT_LAYER","upload_id":"FROM_FONT_UPLOAD"}}
~~~

For larger files use media_upload. Split the raw file into blocks up to 393216 bytes and independently base64 encode each. Set bytes to the exact original file length. Send name, mime and bytes only for the first chunk. Use each reply's upload_id and next_offset for the next request. Insert once complete is true. Completed image, audio and video uploads are checked and saved under exocore/ExoAlight/Media using their content hash and file extension. Extracted M4A files are saved there too. Identical bytes reuse a file. An asset_id is reusable after restart on the same device. Treat it as private. Use exactly one of asset_id, upload_id or data_url. Include name to override the layer label. Upload IDs and staged fonts expire after 15 minutes without access or when displaced by the four-upload limit. Durable media remain until the user removes the files. Insertion checks decodability and embeds the bytes in the project. Deleting a project does not erase the independent originals. Set project_id on insertion or export to guard against a project switch.

~~~json
{"name":"media_upload","arguments":{"name":"Take 1","mime":"video/mp4","bytes":510000,"offset":0,"data_base64":"FIRST_BLOCK"}}
{"name":"media_upload","arguments":{"upload_id":"FROM_FIRST_BLOCK","offset":393216,"data_base64":"LAST_BLOCK"}}
{"name":"media_layer_add","arguments":{"upload_id":"FROM_FIRST_BLOCK","frame":0}}
~~~

The serialized project including base64 media must fit the editor's 64 MiB document limit. Media up to 20 MiB may use image/png, image/jpeg, image/gif, image/webp, image/bmp, video/mp4, audio/mpeg or audio/mp4. Use font/ttf or font/otf for custom fonts up to 12 MiB. The audio tools are aliases. Use one per insertion, then layer_update with the returned layer_id for volume, speed and keyframes. Omitting frame inserts at the current playhead.

## Review motion and sound through MCP

Use project_preview for single frames. To check edits in motion, render a temporary MP4 including audible tracks. Add the soundtrack first and avoid doubling any extracted track. Optional width preserves the aspect ratio. Check the downloaded file with a player or video tool for transitions, dropped frames, audio and beat alignment. Only claim a playback check when the file was actually reviewed.

~~~json
{"name":"project_export","arguments":{"format":"mp4","width":640}}
{"name":"export_status","arguments":{"id":"EXPORT_ID"}}
{"name":"export_download","arguments":{"id":"EXPORT_ID","offset":0,"length":196608}}
{"name":"export_discard","arguments":{"id":"EXPORT_ID"}}
~~~

Poll once a second until progress reaches 100. Read export_download, decode each data_base64 separately, append the bytes in order and use next_offset until eof is true. Verify total bytes. Discard MP4 and GIF when done. ZIP releases automatically. Use a smaller length if the client truncates responses. MP4 and GIF reviews support up to 10 minutes and 8,294,400 pixels per frame. The worker accepts one render at a time and keeps one temporary MCP result up to 256 MiB for 15 minutes after completion, until replaced or discarded. GIF is silent and ZIP retains editable layers and embedded media. These tools never save a final file to the user's library. The user saves final copies from the editor.
