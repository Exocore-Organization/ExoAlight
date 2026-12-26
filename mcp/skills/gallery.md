# Last Light · A gallery title in native layers

**Check media and audio first.** Call media_list and skill_read with topic "media" before building shots. Check has_audio on the original. For a requested soundtrack, send the actual bytes with media_upload and use audio_track_add on the saved asset_id, or audio_extract for an existing video layer. Verify the track in media_list and listen to the temporary MP4. A silent example or a chat preview says nothing about the user's original.

This example draws the painting too. It needs no source images. Use it to study the process. Run the project_create step only when a new example project is wanted. It changes the active project.

Each line is one tools/call params object. Run in order. Replace $PROJECT with the id returned by project_create. Replace each other $NAME with the layer.id returned by layer_add for that name. Stop on an error. The frame is a gold surround, a cream mat and a separate sunset. The moving sun resolves into focus while the title fades on.

~~~json
{"name":"project_create","arguments":{"title":"Last Light","width":1080,"height":1080,"fps":30}}
{"name":"project_settings","arguments":{"duration_frames":90}}
{"name":"editor_get","arguments":{}}
{"name":"marker_add","arguments":{"frame":24}}
{"name":"layer_add","arguments":{"kind":"shape","name":"WALL","shape":"Rectangle"}}
{"name":"layer_update","arguments":{"layer_id":"$WALL","properties":{"scale":[1,1],"fill_mode":"gradient","gradient_angle":90,"gradient_stops":[{"position":0,"color":[36,65,66,255]},{"position":100,"color":[12,28,34,255]}]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"FRAME","shape":"Rectangle","color":[186,142,84,255]}}
{"name":"layer_update","arguments":{"layer_id":"$FRAME","properties":{"position":[0.5,0.367],"scale":[0.73,0.46],"shadow_enabled":true,"shadow_size":12,"shadow_alpha":0.6,"shadow_color":[0,0,0,255]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"MAT","shape":"Rectangle","color":[245,232,198,255]}}
{"name":"layer_update","arguments":{"layer_id":"$MAT","properties":{"position":[0.5,0.367],"scale":[0.71,0.44]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"SKY","shape":"Rectangle"}}
{"name":"layer_update","arguments":{"layer_id":"$SKY","properties":{"position":[0.5,0.367],"scale":[0.66,0.39],"fill_mode":"gradient","gradient_angle":90,"gradient_stops":[{"position":0,"color":[112,135,140,255]},{"position":100,"color":[246,167,105,255]}]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"SUN","shape":"Circle","color":[255,235,169,255]}}
{"name":"layer_update","arguments":{"layer_id":"$SUN","properties":{"transform_keyframes":[{"time_sec":0,"shape":"Circle","position":[0.61,0.388],"z":0,"scale":[0.11,0.11],"rotation":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"curve":{"Cubic":[0.22,0.6,0.32,1]}},{"time_sec":0.8,"shape":"Circle","position":[0.61,0.291],"z":0,"scale":[0.11,0.11],"rotation":0,"skew_x":0,"skew_y":0,"aspect_lock":true}]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"RIDGE","vector":{"contours":[{"points":[[0,0.45],[0.27,0.03],[0.64,0.48],[0.83,0.3],[1,0.54],[1,1],[0,1]]}]},"color":[71,102,99,255]}}
{"name":"layer_update","arguments":{"layer_id":"$RIDGE","properties":{"position":[0.5,0.462],"scale":[0.66,0.20]}}}
{"name":"layer_add","arguments":{"kind":"shape","name":"HILL","vector":{"contours":[{"points":[[0,0.36],[0.34,0.59],[0.74,0.06],[1,0.3],[1,1],[0,1]]}]},"color":[34,65,69,255]}}
{"name":"layer_update","arguments":{"layer_id":"$HILL","properties":{"position":[0.5,0.507],"scale":[0.66,0.11]}}}
{"name":"layer_add","arguments":{"kind":"text","name":"TITLE","text":"Last Light","color":[255,239,208,255]}}
{"name":"layer_update","arguments":{"layer_id":"$TITLE","properties":{"position":[0.5,0.727],"scale":[0.76,0.185],"text_style":{"face":"bold","italic":false,"alignment":"center"},"opacity_keyframes":[{"time_sec":0.2,"opacity":0},{"time_sec":0.8,"opacity":1}]}}}
{"name":"layer_add","arguments":{"kind":"text","name":"CAPTION","text":"01    /    THE EVENING COLLECTION","color":[227,186,132,255]}}
{"name":"layer_update","arguments":{"layer_id":"$CAPTION","properties":{"position":[0.5,0.844],"scale":[0.72,0.054],"opacity_keyframes":[{"time_sec":0.6,"opacity":0},{"time_sec":1,"opacity":1}]}}}
{"name":"layer_group","arguments":{"layer_ids":["$SUN","$SKY","$RIDGE","$HILL","$MAT","$FRAME"],"mode":"normal"}}
{"name":"layer_locate","arguments":{"layer_id":"$SUN"}}
{"name":"effect_list","arguments":{"query":"blur","preview_supported":true}}
{"name":"effect_get","arguments":{"effect_type":"boxblur","layer_id":"$SUN"}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":6,"max_size":640}}
{"name":"layer_effect_add","arguments":{"layer_id":"$SUN","effect_type":"boxblur","keyframes":{"strength":[{"frame":0,"value":0.38,"interpolation":"linear"},{"frame":24,"value":0,"interpolation":"linear"}]}}}
{"name":"layer_get","arguments":{"layer_id":"$SUN"}}
{"name":"layer_list","arguments":{}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":6,"max_size":640}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":30,"max_size":640}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":89,"max_size":640}}
~~~

Compare the two frame 6 images. The sun's edge should soften while the mat stays crisp. At frames 30 and 89 check the title and caption against the frame center. Expand the group in layer_list to verify all six artwork components are still editable. For another painting, duplicate the group, record the new child IDs and replace only the inner artwork. Animate the groups independently.
