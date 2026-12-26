# Timed shots and visible effects

**Check media and audio first.** Call media_list and skill_read with topic "media" before building shots. Check has_audio on the original. For a requested soundtrack, send the actual bytes with media_upload and use audio_track_add on the saved asset_id, or audio_extract for an existing video layer. Verify the track in media_list and listen to the temporary MP4. A silent example or a chat preview says nothing about the user's original.

Plan the beats first. Inspect editor_get, media_list and timeline_review. Use template_list and template_download with magnetic-illit to study the editable ZIP without changing the active project. Build in chronological order so the next shot lands above the previous one. Keep continuous audio and backgrounds on independent tracks. A visual can cross a cut for a deliberate transition. Use groups only where shared movement, masking or a common name helps.

For each shot decide what should change, what must stay sharp and how long viewers have to read. Give components their own start_frame and exclusive end_frame. If the user already made a stack, first check layer_locate and retain the layers they meant to keep. Use scene_cut to trim a subset of siblings that cover the interval. It preserves project-time animation and advances source offsets on trimmed footage. To move the content with its keys first use layer_cut. Split a shared video with layer_split before trimming independent sections.

Use focus_in or focus_out to keyframe a short boxblur on a chosen subject. Never overwrite an existing blur just to satisfy a checklist. For a different look, select clean and choose from effect_list with preview_supported true. Read effect_get and apply layer_effect_add with values suited to that shot. Use clean without adding an effect for a deliberate hard cut or a request for no effects. A marker, opacity change, decorative texture or effect name in a layer label does not establish a native effect.

Choose the effect for the job. For example, use flip for a card turning into view, exposure for a brief light accent on an illustration, or hueshift to connect two palette colors. Favor a small number of legible changes. Avoid repeating the same blur on every shot. If the effect is subtle, compare the same frame with the layer effects bypassed before increasing its strength.

## Exercise · Signal

Only create this practice project when requested. Each line is a tools/call params object. Run in order, substituting the returned project id for $PROJECT and each layer.id for its $NAME. The first title resolves from blur. The second shot pairs a disc and a label inside one group. Its disc defocuses into the last title, which stays sharp as it scales up and settles into mint. Transform keys use composition seconds. Effect keys use frames relative to the layer start. The wall spans all three shots.

~~~json
{"name":"project_create","arguments":{"title":"Signal","width":1080,"height":1080,"fps":30}}
{"name":"project_settings","arguments":{"duration_frames":90}}
{"name":"editor_get","arguments":{}}
{"name":"layer_add","arguments":{"kind":"shape","name":"WALL","shape":"Rectangle","color":[22,28,54,255]}}
{"name":"layer_update","arguments":{"layer_id":"$WALL","properties":{"scale":[1,1]}}}
{"name":"layer_add","arguments":{"kind":"text","name":"FIRST","text":"WAIT","color":[245,232,192,255]}}
{"name":"layer_update","arguments":{"layer_id":"$FIRST","properties":{"scale":[0.78,0.26]}}}
{"name":"scene_cut","arguments":{"project_id":"$PROJECT","layer_ids":["$FIRST"],"start_frame":0,"end_frame":30,"transition":"focus_in","marker":true}}
{"name":"layer_add","arguments":{"kind":"shape","name":"DISC","shape":"Circle","color":[248,116,90,255],"start_frame":30,"end_frame":60}}
{"name":"layer_update","arguments":{"layer_id":"$DISC","properties":{"scale":[0.68,0.68]}}}
{"name":"layer_add","arguments":{"kind":"text","name":"PULSE","text":"PULSE","color":[22,28,54,255],"start_frame":30,"end_frame":60}}
{"name":"layer_update","arguments":{"layer_id":"$PULSE","properties":{"scale":[0.56,0.18]}}}
{"name":"scene_cut","arguments":{"project_id":"$PROJECT","layer_ids":["$DISC","$PULSE"],"group_name":"02 Pulse","start_frame":30,"end_frame":60,"transition":"focus_out","effect_layer_id":"$DISC","marker":true}}
{"name":"layer_add","arguments":{"kind":"text","name":"LAST","text":"GO","color":[138,255,210,255],"start_frame":60,"end_frame":90}}
{"name":"layer_update","arguments":{"layer_id":"$LAST","properties":{"transform_keyframes":[{"time_sec":2,"shape":"Rectangle","position":[0.5,0.5],"z":0,"scale":[0.54,0.27],"rotation":-8,"skew_x":0,"skew_y":0,"aspect_lock":true,"curve":{"Cubic":[0.2,0.75,0.3,1]}},{"time_sec":2.233333,"shape":"Rectangle","position":[0.5,0.5],"z":0,"scale":[1.16,0.58],"rotation":2,"skew_x":0,"skew_y":0,"aspect_lock":true},{"time_sec":2.4,"shape":"Rectangle","position":[0.5,0.5],"z":0,"scale":[1,0.5],"rotation":0,"skew_x":0,"skew_y":0,"aspect_lock":true}]}}}
{"name":"effect_list","arguments":{"query":"Hue Shift","preview_supported":true}}
{"name":"effect_get","arguments":{"effect_type":"hueshift","layer_id":"$LAST"}}
{"name":"layer_effect_add","arguments":{"layer_id":"$LAST","effect_type":"hueshift","keyframes":{"hue":[{"frame":0,"value":-90,"interpolation":"linear"},{"frame":12,"value":0}]}}}
{"name":"marker_add","arguments":{"frame":60}}
{"name":"timeline_review","arguments":{"project_id":"$PROJECT"}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":0,"compare_layer_id":"$FIRST","max_size":360}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":29,"compare_layer_id":"$FIRST","max_size":360}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":30,"max_size":360}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":59,"compare_layer_id":"$DISC","max_size":360}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":60,"compare_layer_id":"$LAST","max_size":360}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":89,"max_size":360}}
~~~

Expect positive effect_check.changed_pixels at frames 0, 59 and 60 and zero at the sharp hold on 29. Inspect both sides of each boundary. If the change is invisible, check group visibility, timing, effect parameters, occlusion and preview support. Adjust and repeat. Report what you actually saw. Use a temporary MP4 to check motion and audio in playback.
