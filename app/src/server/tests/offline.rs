use super::*;
use std::collections::BTreeSet;
use std::io::Cursor;

// Exercise the same HTTP parser, origin checks, routing and response writer without a socket.
struct Connection {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}
impl Read for Connection {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buf)
    }
}
impl Write for Connection {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
pub(super) fn request(method: &str, path: &str, body: &str, headers: &str) -> String {
    let raw=format!("{method} {path} HTTP/1.1\r\nHost: localhost:20444\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len());
    let mut stream = Connection {
        input: Cursor::new(raw.into_bytes()),
        output: vec![],
    };
    serve_http(&mut stream, 20444).unwrap();
    String::from_utf8(stream.output).unwrap()
}

fn post(path: &str, body: Value) -> Value {
    let response = request("POST", path, &body.to_string(), "");
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    response_json(&response)
}
pub(crate) fn invoke(name: &str, args: Value) -> Value {
    post("/mcp",json!({"jsonrpc":"2.0","id":123,"method":"tools/call","params":{"name":name,"arguments":args}}))["result"].take()
}

#[test]
fn mcp_docs_routes_match_tools_and_port() {
    let info = response_json(&request("GET", "/mcp/", "", ""));
    assert_eq!(info["docs"], "/mcp/docs");
    let resources = post(
        "/mcp",
        json!({"jsonrpc":"2.0","id":2,"method":"resources/list"}),
    );
    let uri = &resources["result"]["resources"][0]["uri"];
    assert_eq!(uri, "http://localhost:20444/mcp/docs");
    let guide = post(
        "/mcp",
        json!({"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":uri}}),
    );
    let response = request("GET", "/mcp/docs", "", "");
    assert!(response.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8"));
    assert!(response.contains("http://localhost:20444/mcp/docs"));
    assert_eq!(
        guide["result"]["contents"][0]["text"],
        response.split_once("\r\n\r\n").unwrap().1
    );
    assert_eq!(response, request("GET", "/mcp/docs/?from=ai", "", ""));
    assert!(
        request("GET", "/mcp/docs", "", "Origin: https://example.com\r\n")
            .starts_with("HTTP/1.1 403")
    );
    let tools = response_json(&request("GET", "/mcp/tools", "", ""));
    let listed = post(
        "/mcp/",
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    );
    assert_eq!(listed["result"]["tools"], tools);
    for t in tools.as_array().unwrap() {
        let key = t["name"].as_str().unwrap();
        assert_eq!(response.matches(&format!("### {key}\n")).count(), 1);
        assert!(response.contains(&t["inputSchema"].to_string()));
    }
    let mut examples = BTreeSet::new();
    for line in response.lines().filter(|line| line.starts_with('{')) {
        let example: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line} {e}"));
        if let Some(name) = example["name"].as_str() {
            examples.insert(name.to_owned());
            let t = tools
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == name)
                .unwrap();
            catalog::validate(&t["inputSchema"], &example["arguments"], name).unwrap();
        }
    }
    assert_eq!(examples.len(), tools.as_array().unwrap().len());
}

#[test]
fn mcp_all_tools_over_http() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = env::temp_dir().join(crate::state::unique_id("mcp-workflow"));
    let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
    let mut used = BTreeSet::new();
    let mut tool = |name: &'static str, args: Value| {
        let result = invoke(name, args);
        assert_eq!(
            result["isError"], false,
            "{name} {}",
            result["content"][0]["text"]
        );
        used.insert(name);
        result["structuredContent"].clone()
    };
    assert_eq!(tool("skill_read", json!({}))["markdown"], EDITING_SKILL);
    let app = &mut crate::app::MotionApp::default();
    let ctx = eframe::egui::Context::default();
    let nav = tool(
        "home_navigate",
        json!({"page":"projects","sort":"name","search":"Sample","theme":"dark"}),
    );
    assert!(post("/api/view", json!({"busy":true})).is_null());
    app.apply_view(&ctx, post("/api/view", json!({})));
    app.poll_view(&ctx);
    let home = tool("home_get", json!({}));
    assert_eq!(home["ui"]["observed"]["page"], "projects");
    assert_eq!(home["ui"]["observed"]["search"], "Sample");
    assert_eq!(home["ui"]["observed"]["revision"], nav["revision"]);
    let project = tool(
        "project_create",
        json!({"title":"Sample","width":96,"height":96,"fps":24}),
    );
    assert_eq!(
        tool("project_list", json!({}))["active_project_id"],
        project["id"]
    );
    tool("project_set_title", json!({"title":"Sample 2"}));
    tool("project_settings", json!({"duration_frames":120}));
    let layer =
        tool("layer_add", json!({"kind":"shape","shape":"Rectangle"}))["layer"]["id"].clone();
    let parent = tool("layer_add", json!({"kind":"null"}))["layer"]["id"].clone();
    assert_eq!(tool("layer_locate", json!({"layer_id":parent}))["index"], 0);
    let selected = tool("layer_select", json!({"layer_ids":[layer,parent]}));
    assert_eq!(selected["view"]["layer_ids"], json!([layer, parent]));
    let copied = tool("layer_copy", json!({"layer_ids":[layer,parent],"frame":2}));
    let ids = &copied["layer_ids"];
    assert_eq!(ids.as_array().unwrap().len(), 2);
    assert_eq!(
        tool("layer_locate", json!({"layer_id":ids[0]}))["start_frame"],
        2
    );
    tool("layer_cut", json!({"layer_ids":ids,"frame":0}));
    assert_eq!(
        tool(
            "layer_trim",
            json!({"layer_id":ids[0],"frame":10,"action":"trim_end"})
        )["end_frame"],
        10
    );
    tool("layer_delete_many", json!({"layer_ids":ids}));
    tool("layer_parent", json!({"layer_id":layer,"parent_id":parent}));
    tool("layer_parent", json!({"layer_id":layer,"parent_id":null}));
    let other = tool("layer_duplicate", json!({"layer_id":layer}))["id"].clone();
    tool("layer_move", json!({"layer_id":other,"index":0}));
    assert_eq!(tool("layer_list", json!({}))["layers"][0]["id"], other);
    let both = json!([layer, other]);
    tool(
        "layer_align",
        json!({"layer_ids":both,"alignment":"center_h"}),
    );
    tool(
        "layer_timing",
        json!({"layer_ids":both,"action":"align_start"}),
    );
    let group = tool("layer_group", json!({"layer_ids":both,"mode":"mask"}))["id"].clone();
    tool(
        "layer_update",
        json!({"layer_id":layer,"properties":{"position":[0.4,0.4],"skew_x":5,"color_keyframes":[{"time_sec":1,"color":[255,0,0,255]}]}}),
    );
    assert_eq!(tool("layer_get", json!({"layer_id":layer}))["skew_x"], 5.0);
    assert!(
        tool("assets_list", json!({"category":"effects"}))["count"]
            .as_u64()
            .unwrap()
            > 200
    );
    tool("effect_inspect", json!({"path":"effects/flip.json"}));
    let catalog = tool("effect_list", json!({}));
    assert_eq!(catalog["count"], 242);
    assert_eq!(
        tool("effect_get", json!({"effect_type":"flip","layer_id":layer}))["presets"][1]["code"],
        "FH"
    );
    tool(
        "effect_favorite",
        json!({"effect_type":"flip","preset":"FH","favorite":true}),
    );
    let effect = tool(
        "layer_effect_add",
        json!({"layer_id":layer,"effect_type":"flip","preset":"TI"}),
    );
    assert_eq!(effect["keyframes"]["rotY"][1]["frame"], 12);
    let eid = &effect["id"];
    let patch = json!({"layer_id":layer,"effect_id":eid,"parameters":{"rotX":13},"keyframes":{"rotY":[{"frame":0,"value":5},{"frame":10,"value":45,"interpolation":"hold"}]}});
    tool("layer_effect_update", patch);
    let prev = tool("project_get", json!({}));
    for (name, args) in [
        (
            "layer_effect_update",
            json!({"layer_id":layer,"effect_id":eid,"parameters":{"rotX":"bad"}}),
        ),
        (
            "layer_effect_add",
            json!({"layer_id":layer,"effect_type":"missing"}),
        ),
        ("layer_move", json!({"layer_id":layer,"index":55})),
        (
            "layer_update",
            json!({"layer_id":layer,"properties":{"transform_keyframes":[{}]}}),
        ),
        ("project_open", json!({"id":"../active"})),
        (
            "image_add",
            json!({"name":"invalid","data_url":"/etc/passwd"}),
        ),
        ("editor_view", json!({"tab":"missing"})),
        ("timeline_markers", json!({"frames":[1,1]})),
        ("layer_group", json!({"layer_ids":[layer,parent]})),
        ("project_settings", json!({"width":1})),
    ] {
        assert_eq!(invoke(name, args)["isError"], true, "{name}")
    }
    assert_eq!(prev, tool("project_get", json!({})));
    let cmd = tool(
        "editor_view",
        json!({"layer_id":layer,"tab":"effects","effect_id":eid,"zoom_pct":150,"show_grid":true}),
    );
    app.apply_view(&ctx, post("/api/view", json!({})));
    let s = app.editor.as_ref().unwrap();
    assert_eq!(s.group_path, [group.as_str().unwrap()]);
    assert!(s.inspector_open && s.show_grid);
    assert_eq!(s.zoom_pct, 150);
    assert_eq!(s.tab, crate::state::InspectorTab::Effects);
    assert_eq!(s.selected().unwrap().effects[0].parameters["rotX"], 13);
    assert!(post("/api/view", json!({"revision":cmd["revision"]})).is_null());
    tool(
        "layer_effect_remove",
        json!({"layer_id":layer,"effect_id":eid}),
    );
    tool("layer_ungroup", json!({"layer_id":group}));
    tool("layer_preset_save", json!({"layer_ids":[layer]}));
    tool("layer_preset_apply", json!({"layer_ids":[other],"index":0}));
    tool("timeline_markers", json!({"frames":[24,0]}));
    tool("timeline_set_playhead", json!({"frame":12}));
    assert_eq!(tool("marker_add", json!({}))["frames"], json!([0, 12, 24]));
    assert_eq!(
        tool("marker_remove", json!({"frame":12}))["frames"],
        json!([0, 24])
    );
    tool(
        "camera_settings",
        json!({"fov":52,"fog":true,"fog_settings":{"near":0,"far":900,"color":[1,2,3]}}),
    );
    let scene = tool("editor_get", json!({}));
    assert_eq!(scene["markers_sec"], json!([0., 1.]));
    assert_eq!(scene["camera"]["fov"], 52.0);
    let preview = tool("project_preview", json!({"max_size":64}));
    assert_eq!(preview["frame"], 12);
    assert_eq!(preview["project_id"], project["id"]);
    let png = tool("frame_preview", json!({"frame":0,"max_size":64}));
    assert!(png["data_url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(tool("editor_get", json!({}))["project"]["frame"], 12);
    tool(
        "image_add",
        json!({"name":"Frame","data_url":png["data_url"]}),
    );
    tool("layer_split", json!({"layer_id":layer}));
    tool("layer_delete", json!({"layer_id":other}));
    let saved = tool("project_get", json!({}));
    let copy = tool("project_duplicate", json!({}));
    let imported = tool("project_import", json!({"project":saved}));
    assert_ne!(copy["id"], imported["id"]);
    tool("project_open", json!({"id":project["id"]}));
    assert_eq!(tool("project_get", json!({})), saved);
    let catalog = tool_catalog();
    let renamed = tool(
        "project_manage",
        json!({"action":"rename","ids":[project["id"]],"title":"Renamed"}),
    );
    assert!(renamed["projects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["title"] == "Renamed"));
    let duplicated = tool(
        "project_manage",
        json!({"action":"duplicate","ids":[project["id"]]}),
    );
    assert!(duplicated["projects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["title"] == "Renamed Copy"));
    assert_eq!(
        invoke(
            "project_manage",
            json!({"action":"trash","ids":[project["id"],"../invalid"]})
        )["isError"],
        true
    );
    assert_eq!(tool("project_list", json!({})), duplicated);
    let ids = json!([project["id"], copy["id"]]);
    let removed = tool("project_manage", json!({"action":"trash","ids":ids}));
    assert_eq!(removed["trash"].as_array().unwrap().len(), 2);
    assert_ne!(removed["active_project_id"], project["id"]);
    assert!(store_project(&serde_json::from_value::<Project>(saved.clone()).unwrap()).is_err());
    let restored = tool("project_manage", json!({"action":"restore","ids":ids}));
    assert_eq!(restored["trash"], json!([]));
    assert_eq!(
        restored["projects"].as_array().unwrap().len(),
        duplicated["projects"].as_array().unwrap().len()
    );
    assert_eq!(
        tool("project_open", json!({"id":project["id"]}))["title"],
        "Renamed"
    );
    use base64::{engine::general_purpose::STANDARD, Engine};
    let media = include_bytes!("silent.mp4");
    let v=tool("video_add",json!({"name":"Blue","data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(media))}))["layer_id"].clone();
    tool("media_action", json!({"layer_id":v,"action":"flip_x"}));
    let v_before = tool("project_get", json!({}))["id"].clone();
    let element = tool(
        "media_action",
        json!({"layer_id":v,"action":"save_element"}),
    );
    assert_ne!(v_before, element["id"]);
    assert_eq!(v_before, tool("project_get", json!({}))["id"]);
    let a = tool("audio_extract", json!({"layer_id":v}))["layer_id"].clone();
    assert_eq!(
        tool("layer_get", json!({"layer_id":v}))["muted_audio"],
        true
    );
    assert_eq!(
        tool("layer_get", json!({"layer_id":a}))["muted_audio"],
        false
    );
    let data = tool("project_get", json!({}));
    let uri = data["media"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["kind"] == "audio")
        .unwrap()["uri"]
        .clone();
    tool(
        "audio_add",
        json!({"name":"Independent clip","data_url":uri,"frame":0}),
    );
    let txt = tool("layer_add", json!({"kind":"text","text":"Test"}))["layer"]["id"].clone();
    let font = include_bytes!("../../../assets/fonts/Lora-Variable.ttf");
    tool(
        "font_add",
        json!({"name":"Sample","layer_id":txt,"data_url":format!("data:font/ttf;base64,{}",STANDARD.encode(font))}),
    );
    assert_eq!(
        tool("layer_get", json!({"layer_id":txt}))["custom_font"],
        "Sample"
    );
    let upload = tool(
        "media_upload",
        json!({"name":"Shot","mime":"video/mp4","bytes":media.len(),"offset":0,"data_base64":STANDARD.encode(&media[..20])}),
    );
    assert_eq!(upload["complete"], false);
    let key = &upload["upload_id"];
    assert_eq!(
        invoke("media_layer_add", json!({"upload_id":key}))["isError"],
        true
    );
    assert_eq!(
        invoke(
            "media_upload",
            json!({"upload_id":key,"offset":0,"data_base64":"YWJj"})
        )["isError"],
        true
    );
    let done = tool(
        "media_upload",
        json!({"upload_id":key,"offset":20,"data_base64":STANDARD.encode(&media[20..])}),
    );
    assert_eq!(done["complete"], true);
    let placed = tool("media_layer_add", json!({"upload_id":key,"frame":2}));
    assert_eq!(placed["frame"], 2);
    let audio = tool("media_import", json!({"name":"Intro","data_url":uri}));
    tool(
        "audio_clip_add",
        json!({"upload_id":audio["upload_id"],"frame":0}),
    );
    tool(
        "audio_track_add",
        json!({"upload_id":audio["upload_id"],"frame":2}),
    );
    tool(
        "font_upload",
        json!({"name":"Sample","layer_id":txt,"data_url":format!("data:font/ttf;base64,{}",STANDARD.encode(font))}),
    );
    let review = tool("timeline_review", json!({}));
    let audio_before = tool("editor_get", json!({}))["audio_tracks"].clone();
    assert!(!audio_before.as_array().unwrap().is_empty());
    let accent = tool(
        "layer_add",
        json!({"kind":"shape","start_frame":0,"end_frame":12}),
    )["layer"]["id"]
        .clone();
    let shot = tool(
        "scene_cut",
        json!({"project_id":review["project_id"],"layer_ids":[accent],"start_frame":2,"end_frame":10}),
    );
    assert_eq!(shot["effect"]["effect_type"], "boxblur");
    assert_eq!(shot["effect"]["enabled"], true);
    assert_eq!(tool("editor_get", json!({}))["audio_tracks"], audio_before);
    let inventory = tool("media_list", json!({}));
    assert!(!inventory.to_string().contains("base64,"));
    assert_eq!(inventory["custom_fonts"], json!(["Sample"]));
    assert!(inventory["clips"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["layer_id"] == placed["layer_id"] && c["start_frame"] == 2));
    assert!(inventory["assets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["kind"] == "audio" && m["embedded"] == true));
    assert_eq!(
        invoke("media_list", json!({"project_id":"other"}))["isError"],
        true
    );
    let job = tool(
        "project_export",
        json!({"format":"zip","project_id":inventory["project_id"]}),
    );
    let started = std::time::Instant::now();
    let size = loop {
        let status = tool("export_status", json!({"id":job["id"]}));
        if status["progress"] == 100 {
            assert!(status.get("path").is_none());
            break status["bytes"].as_u64().unwrap();
        }
        assert!(started.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(
        invoke("export_download", json!({"id":job["id"],"offset":size-1}))["isError"],
        true
    );
    let first = tool("export_download", json!({"id":job["id"],"length":64}));
    assert_eq!(first["released"], false);
    assert_eq!(
        tool("export_status", json!({"id":job["id"]}))["next_offset"],
        64
    );
    // Simulate a client retrying from the beginning.
    let mut zip = Vec::new();
    loop {
        let part = tool(
            "export_download",
            json!({"id":job["id"],"offset":zip.len(),"length":8192}),
        );
        zip.extend(
            STANDARD
                .decode(part["data_base64"].as_str().unwrap())
                .unwrap(),
        );
        assert_eq!(part["next_offset"], zip.len());
        assert_eq!(part["released"], part["eof"]);
        if part["eof"] == true {
            break;
        }
    }
    assert_eq!(zip.len() as u64, size);
    assert_eq!(
        invoke("export_status", json!({"id":job["id"]}))["isError"],
        true
    );
    assert_eq!(tool("media_list", json!({})), inventory);
    assert_eq!(
        tool("export_discard", json!({"id":job["id"]}))["discarded"],
        false
    );
    assert_eq!(
        invoke("export_download", json!({"id":job["id"]}))["isError"],
        true
    );
    assert!(!projects_dir().join("Exports").exists());
    let restored = tool(
        "project_archive_import",
        json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(zip))}),
    );
    assert_ne!(restored["id"], v_before);
    let after = tool("editor_get", json!({}));
    assert_eq!(after["fonts"], json!(["Sample"]));
    assert_eq!(after["audio_tracks"].as_array().unwrap().len(), 4);
    let template = tool("template_list", json!({}))["templates"][0]["id"].clone();
    let file = tool("template_download", json!({"id":template}));
    assert_eq!(
        STANDARD.decode(file["base64"].as_str().unwrap()).unwrap(),
        crate::templates::MAGNETIC
    );
    tool("template_open", json!({"id":template}));
    assert!(!tool("layer_list", json!({}))["layers"]
        .as_array()
        .unwrap()
        .is_empty());
    let expected: BTreeSet<_> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(used, expected);
    eprintln!("{} tools exercised", used.len());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn mcp_catalog_persists_every_effect_on_a_layer() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = env::temp_dir().join(crate::state::unique_id("mcp-catalog"));
    let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
    let layer = invoke("layer_add", json!({"kind":"shape","shape":"Rectangle"}));
    let id = &layer["structuredContent"]["layer"]["id"];
    let catalog = invoke("effect_list", json!({}));
    let entries = catalog["structuredContent"]["effects"].as_array().unwrap();
    assert_eq!(entries.len(), 242);
    let mut ids = BTreeSet::new();
    for entry in entries {
        let key = &entry["key"];
        let added = invoke("layer_effect_add", json!({"layer_id":id,"effect_type":key}));
        assert_eq!(
            added["isError"], false,
            "{key} {}",
            added["content"][0]["text"]
        );
        assert!(ids.insert(
            added["structuredContent"]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        ));
    }
    let reopened = crate::state::EditorState::new(load_project(&project_path()).unwrap(), None);
    let effects = &reopened.layers[0].effects;
    assert_eq!(effects.len(), entries.len());
    for (effect, entry) in effects.iter().zip(entries) {
        assert_eq!(crate::motion_effects::key(effect), entry["key"]);
        assert!(effect.enabled && ids.contains(&effect.id));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn archive_unreadable_bridge_never_hides_valid_xml() {
    with_temporary_library(|| {
        let saved =
            create_project(&json!({"title":"Recover me","width":1280,"height":720,"fps":30}))
                .unwrap();
        call_tool(
            "layer_add",
            &json!({"kind":"text","text":"Do not lose this"}),
        )
        .unwrap();
        let before = load_project(&project_file_path(&saved.id).unwrap()).unwrap();
        let damaged = b"{incomplete session";
        fs::write(project_path(), damaged).unwrap();
        let list = list_projects().unwrap();
        assert_eq!(list["projects"][0]["id"], saved.id);
        assert!(list["warning"].is_string());
        assert_eq!(fs::read(project_path()).unwrap(), damaged);
        assert_eq!(open_project_from_library(&saved.id).unwrap(), before);
        assert_eq!(active_project().unwrap(), before);
        let backup = fs::read_dir(projects_dir().join("Recovery"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(backup.path()).unwrap(), damaged);
    });
}

#[test]
fn api_library_can_empty_and_restore_the_initial_shared_session() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = env::temp_dir().join(crate::state::unique_id("home-trash"));
    let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
    assert_eq!(list_projects().unwrap()["projects"], json!([]));
    call_tool("layer_add", &json!({"kind":"text","text":"First layer"})).unwrap();
    let first = list_projects().unwrap();
    assert_eq!(first["projects"][0]["shared_session"], true);
    let id = first["projects"][0]["id"].clone();
    let change = |op: &str| {
        post(
            "/api/tool",
            json!({"name":"project_manage","arguments":{"action":op,"ids":[id]}}),
        )
    };
    let emptied = change("trash");
    assert_eq!(emptied["projects"], json!([]));
    assert_eq!(emptied["trash"][0]["id"], id);
    assert_eq!(list_projects().unwrap(), emptied);
    let restored = change("restore");
    assert_eq!(restored["projects"].as_array().unwrap().len(), 1);
    assert_eq!(restored["trash"], json!([]));
    let reopened = open_project_from_library(id.as_str().unwrap()).unwrap();
    assert_eq!(reopened.id, id);
    assert_eq!(
        list_projects().unwrap()["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn api_delete_all_and_restore_all() {
    with_temporary_library(|| {
        for _ in 0..17 {
            create_project(
                &json!({"title":"Untitled Project","width":1920,"height":1080,"fps":30}),
            )
            .unwrap();
        }
        let list = || response_json(&request("GET", "/api/projects", "", ""));
        let ids = |value: &Value| {
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["id"].as_str().unwrap().to_owned())
                .collect::<BTreeSet<_>>()
        };
        let projects = ids(&list()["projects"]);
        assert_eq!(projects.len(), 17);
        let change = |action: &str| {
            post(
                "/api/tool",
                json!({"name":"project_manage","arguments":{"action":action,"ids":projects}}),
            )
        };
        let removed = change("trash");
        assert_eq!(removed["projects"], json!([]));
        assert_eq!(ids(&list()["trash"]), projects);
        assert_eq!(list()["projects"], json!([]));
        let restored = change("restore");
        assert_eq!(restored["trash"], json!([]));
        assert_eq!(ids(&list()["projects"]), projects);
    });
}

#[test]
fn live_reports_only_send_changes_and_small_cards() {
    with_temporary_library(|| {
        let created = invoke(
            "project_create",
            json!({"title":"Live","width":1920,"height":1080,"fps":30}),
        );
        let id = &created["structuredContent"]["id"];
        let first = post("/api/view", json!({"sync":""}));
        assert_eq!(first["project"]["id"], *id);
        let mut report = json!({"revision":first["revision"],"sync":first["sync"],"document":first["document"],"editor":{"project_id":id}});
        assert!(post("/api/view", report.clone()).is_null());
        let focus = invoke("editor_view", json!({"zoom_pct":140}));
        let view = post("/api/view", report.clone());
        assert_eq!(view["revision"], focus["structuredContent"]["revision"]);
        assert_eq!(view["view"]["zoom_pct"], 140);
        assert!(view.get("project").is_none());
        assert!(post("/api/view", json!({}))["project"].is_object());
        report["revision"] = view["revision"].clone();
        let mut p = active_project().unwrap();
        p.metadata
            .insert("example.large".into(), Value::String("x".repeat(300_000)));
        store_project(&p).unwrap();
        for n in 0..12 {
            let change = invoke(
                "layer_add",
                json!({"kind":"shape","shape":"Rectangle","name":format!("Item {n}")}),
            );
            assert_eq!(change["isError"], false);
        }
        let mut busy = report.clone();
        busy["busy"] = true.into();
        assert!(post("/api/view", busy).is_null());
        let change = post("/api/view", report.clone());
        assert_eq!(change["activity"], "Layer added");
        assert_ne!(change["document"], report["document"]);
        assert_eq!(change["summary"]["cover"].as_array().unwrap().len(), 10);
        assert!(change.to_string().len() < 4096);
        assert!(change.get("project").is_none());
        report["sync"] = change["sync"].clone();
        assert!(post("/api/view", report.clone()).is_null());
        let failure = invoke("layer_delete", json!({"layer_id":"absent"}));
        assert_eq!(failure["isError"], true);
        assert!(post("/api/view", report.clone()).is_null());
        let copy = invoke("project_manage", json!({"action":"duplicate","ids":[id]}));
        assert_eq!(copy["isError"], false);
        invoke("project_set_title", json!({"title":"Live updated"}));
        let after = post("/api/view", report);
        // A missed library mutation invalidates the whole list.
        assert!(after["sync"].is_string() && after.get("summary").is_none());
        assert!(request("POST", "/api/view", &" ".repeat(65537), "").starts_with("HTTP/1.1 413"));
    });
}

#[test]
fn live_waiters_wake_on_change_expire_and_have_a_hard_limit() {
    with_temporary_library(|| {
        let nav = invoke("home_navigate", json!({"page":"home"}));
        let revision = &nav["structuredContent"]["revision"];
        let initial = post("/api/view", json!({"sync":"","revision":revision}));
        let body = json!({"wait":true,"sync":initial["sync"],"revision":revision}).to_string();
        let stream = || {
            Connection {
            input:Cursor::new(format!("POST /api/view HTTP/1.1\r\nHost: localhost:20444\r\nContent-Length: {}\r\n\r\n{body}",body.len()).into_bytes()),
            output: vec![],
        }
        };
        let mut tabs: Vec<_> = (0..17).map(|_| stream()).collect();
        let mut waiters = live::Waiters::default();
        for tab in &mut tabs {
            serve_request(tab, 20444, None, |s, g| waiters.hold(s, g)).unwrap();
        }
        waiters.flush();
        invoke("project_set_title", json!({"title":"Wake"}));
        waiters.flush();
        drop(waiters);
        for (i, tab) in tabs.iter().enumerate() {
            let text = std::str::from_utf8(&tab.output).unwrap();
            let reply = response_json(text);
            assert_eq!(
                reply,
                if i < 16 {
                    json!({"wake":true})
                } else {
                    Value::Null
                }
            );
            assert_eq!(text.matches("HTTP/1.1").count(), 1);
        }
        let mut idle = stream();
        let mut waiting = live::Waiters::default();
        waiting.hold(&mut idle, live::generation()).unwrap();
        waiting.flush_at(std::time::Instant::now() + std::time::Duration::from_secs(1));
        drop(waiting);
        assert!(response_json(std::str::from_utf8(&idle.output).unwrap()).is_null());
    });
}

#[test]
fn live_conditional_put_keeps_concurrent_changes() {
    with_temporary_library(|| {
        let initial = request("GET", "/api/project", "", "");
        let tag = initial
            .lines()
            .find_map(|l| l.strip_prefix("ETag: "))
            .unwrap();
        let mut p = response_json(&initial);
        p["title"] = json!("My local draft");
        let ai = invoke("project_set_title", json!({"title":"From AI"}));
        assert_eq!(ai["isError"], false);
        let stale = request(
            "PUT",
            "/api/project",
            &p.to_string(),
            &format!("If-Match: {tag}\r\n"),
        );
        assert!(stale.starts_with("HTTP/1.1 412"));
        assert_eq!(active_project().unwrap().title, "From AI");
        let current = live::document();
        let handles: Vec<_> = (0..2)
            .map(|n| {
                let mut body = p.clone();
                body["title"] = json!(format!("Editor {n}"));
                let header = format!("if-match: \"{current}\"\r\n");
                std::thread::spawn(move || {
                    request("PUT", "/api/project", &body.to_string(), &header)
                })
            })
            .collect();
        let replies: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(
            replies
                .iter()
                .filter(|v| v.starts_with("HTTP/1.1 412"))
                .count(),
            1
        );
        let saved = replies
            .iter()
            .find(|v| v.starts_with("HTTP/1.1 200"))
            .unwrap();
        assert_eq!(response_json(saved)["document"], live::document());
        assert_ne!(live::document(), current);
        assert!(active_project().unwrap().title.starts_with("Editor "));
    });
}

#[test]
fn live_layer_patches_require_an_unbroken_chain_and_stay_bounded() {
    with_temporary_library(|| {
        let project = invoke(
            "project_create",
            json!({"title":"Layers","width":960,"height":540,"fps":30}),
        );
        let id = &project["structuredContent"]["id"];
        let add = || {
            invoke("layer_add", json!({"kind":"shape","shape":"Rectangle"}))["structuredContent"]
                ["layer"]["id"]
                .take()
        };
        let a = add();
        let b = add();
        let first = post("/api/view", json!({"sync":"","separate_project":true}));
        assert_eq!(first["load"], true);
        assert!(first.get("project").is_none());
        let mut report = json!({"revision":first["revision"],"sync":first["sync"],"document":first["document"],"editor":{"project_id":id},"separate_project":true});
        let edit = |layer: &Value, x: f32| {
            let result = invoke(
                "layer_update",
                json!({"layer_id":layer,"properties":{"position":[x,0.5]}}),
            );
            assert_eq!(result["isError"], false);
        };
        edit(&a, 0.3);
        edit(&a, 0.4);
        edit(&a, 0.5);
        let patch = post("/api/view", report.clone());
        assert_eq!(patch["patch"]["base"], report["document"]);
        assert_eq!(patch["patch"]["layer"]["id"], a);
        assert_eq!(patch["patch"]["layer"]["position"][0], 0.5);
        let home = post(
            "/api/view",
            json!({"sync":report["sync"],"revision":report["revision"]}),
        );
        assert!(home.get("patch").is_none() && home["summary"].is_object());
        report["document"] = patch["document"].clone();
        report["sync"] = patch["sync"].clone();
        edit(&a, 0.6);
        edit(&b, 0.7);
        let mixed = post("/api/view", report.clone());
        assert_ne!(mixed["document"], report["document"]);
        assert!(mixed.get("patch").is_none());
        report["document"] = mixed["document"].clone();
        report["sync"] = mixed["sync"].clone();
        let large = invoke(
            "layer_update",
            json!({"layer_id":a,"properties":{"name":"large".repeat(1000)}}),
        );
        assert_eq!(large["isError"], false);
        let oversized = post("/api/view", report.clone());
        assert!(oversized.get("patch").is_none() && oversized.to_string().len() < 4096);
        report["document"] = oversized["document"].clone();
        report["sync"] = oversized["sync"].clone();
        let mut external = active_project().unwrap();
        external.title = "Outside edit".into();
        save_project(&project_path(), &external).unwrap();
        edit(&b, 0.8);
        edit(&b, 0.9);
        assert!(post("/api/view", report).get("patch").is_none());
    });
}

#[test]
fn mcp_project_preview_walkthrough_returns_real_images_without_scrubbing() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let guide = guide(20444);
        let example = guide
            .split_once("### Worked example")
            .unwrap()
            .1
            .split_once("```json")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0;
        let mut ids = BTreeMap::new();
        let mut snapshots = Vec::new();
        for line in example.lines().filter(|line| line.starts_with('{')) {
            let request: Value = serde_json::from_str(line).unwrap();
            let name = request["name"].as_str().unwrap();
            let mut args = request["arguments"].clone();
            if let Some(id) = args["layer_id"].as_str() {
                let id: &Value = ids.get(id).unwrap();
                args["layer_id"] = id.clone();
            }
            let result = invoke(name, args);
            assert_eq!(
                result["isError"], false,
                "{line} {}",
                result["content"][0]["text"]
            );
            let meta = &result["structuredContent"];
            if name == "layer_add" {
                let layer = &meta["layer"];
                ids.insert(
                    layer["name"].as_str().unwrap().to_owned(),
                    layer["id"].clone(),
                );
            } else if name == "project_preview" {
                assert!(meta.get("image").is_none());
                assert!(result["content"][0]["text"].as_str().unwrap().len() < 512);
                let block = &result["content"][1];
                assert_eq!(block["type"], "image");
                assert_eq!(block["mimeType"], "image/png");
                let bytes = STANDARD.decode(block["data"].as_str().unwrap()).unwrap();
                let pixels = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                    .unwrap()
                    .into_rgba8();
                assert_eq!(pixels.dimensions(), (480, 360));
                snapshots.push(pixels);
            }
        }
        assert_eq!(snapshots.len(), 4);
        // Same frame before and after Box Blur, then the overshoot and settled pose.
        assert!(snapshots.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(
            invoke("editor_get", json!({}))["structuredContent"]["project"]["frame"],
            0
        );
        for args in [
            json!({"frame":60}),
            json!({"max_size":961}),
            json!({"project_id":"wrong-project"}),
            json!({"path":"external"}),
        ] {
            assert_eq!(invoke("project_preview", args)["isError"], true);
        }
    });
}

#[test]
fn remote_gateway_requires_key_and_never_routes_storage() {
    let run = |path: &str, headers: &str, stop: bool| {
        let data = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let raw=format!("POST {path} HTTP/1.1\r\nHost: test.trycloudflare.com\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}", data.len());
        let mut stream = Connection {
            input: Cursor::new(raw.into_bytes()),
            output: vec![],
        };
        serve_request(
            &mut stream,
            20343,
            Some(("session", &AtomicBool::new(stop))),
            |_, _| unreachable!(),
        )
        .unwrap();
        String::from_utf8(stream.output).unwrap()
    };
    for path in [
        "/mcp",
        "/s/sess/mcp",
        "/s/sessionx/mcp",
        "/mcp?key=session",
        "/s/wrong/mcp",
    ] {
        assert!(run(path, "", false).starts_with("HTTP/1.1 401"), "{path}");
    }
    for path in ["/s/session/api/storage", "/s/session/api/exports/files"] {
        assert!(run(path, "", false).starts_with("HTTP/1.1 405"));
    }
    assert!(run("/s/session/mcp", "", true).is_empty());
    assert!(run("/s/session/mcp", "", false).contains(r#""result":{}"#));
}

#[test]
#[cfg(not(target_os = "android"))]
fn remote_review_download_has_looping_pictures_and_audio() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::process::Command;
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    with_temporary_library(|| {
        let call = |name: &str, args: Value| {
            let mut reply = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
                20444).unwrap();
            assert_eq!(
                reply["result"]["isError"], false,
                "{name} {}",
                reply["result"]["content"][0]["text"]
            );
            reply["result"]["structuredContent"].take()
        };
        call(
            "project_create",
            json!({"title":"Check motion","width":96,"height":96,"fps":10}),
        );
        let source = call(
            "media_import",
            json!({"name":"Source","data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(include_bytes!("silent.mp4")))}),
        );
        let video = call(
            "media_layer_add",
            json!({"upload_id":source["upload_id"],"frame":0}),
        );
        call("audio_extract", json!({"layer_id":video["layer_id"]}));
        call("layer_delete", json!({"layer_id":video["layer_id"]}));
        call("project_settings", json!({"duration_frames":6}));
        let mut bytes = Vec::new();
        {
            let mut encoder =
                gif::Encoder::new(&mut bytes, 96, 96, &[255, 0, 0, 0, 255, 0]).unwrap();
            for i in [0, 1] {
                encoder
                    .write_frame(&gif::Frame {
                        width: 96,
                        height: 96,
                        delay: 20,
                        buffer: std::borrow::Cow::Owned(vec![i; 96 * 96]),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        let layer = call(
            "media_layer_add",
            json!({"name":"Loop","frame":0,"data_url":format!("data:image/gif;base64,{}",STANDARD.encode(bytes))}),
        );
        let trimmed = call(
            "layer_trim",
            json!({"action":"trim_end","layer_id":layer["layer_id"],"frame":8}),
        );
        assert_eq!(trimmed["end_frame"], 8);
        let job = call("project_export", json!({"format":"mp4","width":64}));
        let start = std::time::Instant::now();
        while call("export_status", json!({"id":job["id"]}))["progress"] != 100 {
            assert!(start.elapsed().as_secs() < 45);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let mut offset = json!(0);
        loop {
            let part = call(
                "export_download",
                json!({"id":job["id"],"offset":offset,"length":1024}),
            );
            file.write_all(
                &STANDARD
                    .decode(part["data_base64"].as_str().unwrap())
                    .unwrap(),
            )
            .unwrap();
            if part["eof"] == true {
                break;
            }
            offset = part["next_offset"].clone();
        }
        call("export_discard", json!({"id":job["id"]}));
        assert!(!projects_dir().join("Exports").exists());
        // Decode every frame and require the audio stream as a second output.
        let decoded = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(file.path())
            .args([
                "-map",
                "0:v:0",
                "-vf",
                "scale=1:1",
                "-pix_fmt",
                "rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
                "-map",
                "0:a:0",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        assert!(
            decoded.status.success(),
            "{}",
            String::from_utf8_lossy(&decoded.stderr)
        );
        assert_eq!(decoded.stdout.len(), 8 * 3);
        for (i, color) in decoded.stdout.chunks_exact(3).enumerate() {
            assert!(color[i / 2 % 2] > 200, "frame {i} {color:?}");
        }
    });
}

#[test]
fn remote_project_trash_restore_and_guarded_permanent_delete() {
    with_temporary_library(|| {
        let remote = |name: &str, args: Value| {
            tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
                20343,
            ).unwrap()
        };
        call_tool(
            "layer_add",
            &json!({"kind":"text","text":"Keep until confirmed"}),
        )
        .unwrap();
        let id = active_project().unwrap().id;
        let purge = json!({"action":"delete_permanently","ids":[id],"confirm_id":id});
        assert!(call_tool("project_manage", &purge).is_err());
        let trash = json!({"action":"trash","ids":[id]});
        let moved = remote("project_manage", trash.clone());
        assert_eq!(moved["result"]["structuredContent"]["trash"][0]["id"], id);
        assert_eq!(
            remote("project_list", json!({}))["result"]["structuredContent"]["trash"][0]["id"],
            id
        );
        assert!(remote("project_manage", purge.clone())
            .get("error")
            .is_some());
        let restore = json!({"action":"restore","ids":[id]});
        let restored = remote("project_manage", restore.clone());
        assert_eq!(
            restored["result"]["structuredContent"]["projects"][0]["id"],
            id
        );
        assert_eq!(remote("project_manage", trash)["result"]["isError"], false);
        fs::write(tunnel::permanent_permission(), []).unwrap();
        for wrong in [
            json!({"action":"delete_permanently","ids":[id]}),
            json!({"action":"delete_permanently","ids":[id],"confirm_id":"wrong"}),
            json!({"action":"delete_permanently","ids":[id,"other"],"confirm_id":id}),
            json!({"action":"delete_permanently","ids":["../bad"],"confirm_id":"../bad"}),
        ] {
            assert_eq!(remote("project_manage", wrong)["result"]["isError"], true);
            assert!(library::trash_path(&id).unwrap().is_file());
        }
        let removed = remote("project_manage", purge);
        assert_eq!(removed["result"]["structuredContent"]["trash"], json!([]));
        assert!(!library::trash_path(&id).unwrap().exists());
        assert_eq!(remote("project_manage", restore)["result"]["isError"], true);
    });
}

#[test]
fn editing_skills_discoverable_from_local_and_private_mcp() {
    let resources = post(
        "/mcp",
        json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}),
    );
    for (index, route, text) in [
        (1, "/mcp/skills/", EDITING_SKILL),
        (2, "/mcp/skills/gallery", GALLERY_SKILL),
        (3, "/mcp/skills/cuts", CUTS_SKILL),
        (4, "/mcp/skills/media", MEDIA_SKILL),
    ] {
        let uri = &resources["result"]["resources"][index]["uri"];
        assert_eq!(uri, &format!("http://localhost:20444{route}"));
        let read = post(
            "/mcp",
            json!({"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":uri}}),
        );
        assert_eq!(read["result"]["contents"][0]["text"], text);
        assert!(request("GET", route, "", "").ends_with(text));
        for (key, status) in [("session", "200 OK"), ("wrong", "401 Unauthorized")] {
            let raw =
                format!("GET /s/{key}{route} HTTP/1.1\r\nHost: test.trycloudflare.com\r\n\r\n");
            let mut stream = Connection {
                input: Cursor::new(raw.into_bytes()),
                output: vec![],
            };
            serve_request(
                &mut stream,
                20444,
                Some(("session", &AtomicBool::new(false))),
                |_, _| unreachable!(),
            )
            .unwrap();
            let body = String::from_utf8(stream.output).unwrap();
            assert!(body.starts_with(&format!("HTTP/1.1 {status}")));
            assert_eq!(body.ends_with(text), key == "session");
        }
    }
}

#[test]
fn gallery_skill_builds_editable_layers_and_renders_visible_effect() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let call = |params: Value| {
            let reply = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}),
                20444,
            )
            .unwrap();
            assert_eq!(
                reply["result"]["isError"], false,
                "{params} {}",
                reply["result"]["content"][0]["text"]
            );
            reply["result"].clone()
        };
        let guide = call(json!({"name":"skill_read","arguments":{"topic":"gallery"}}));
        let mut ids = BTreeMap::<String, String>::new();
        let mut frames = Vec::new();
        for line in guide["structuredContent"]["markdown"]
            .as_str()
            .unwrap()
            .lines()
            .filter(|line| line.starts_with('{'))
        {
            let mut input = line.to_owned();
            for (name, id) in &ids {
                input = input.replace(&format!("${name}"), id);
            }
            let params: Value = serde_json::from_str(&input).unwrap();
            let result = call(params.clone());
            let value = &result["structuredContent"];
            match params["name"].as_str().unwrap() {
                "project_create" => {
                    ids.insert("PROJECT".into(), value["id"].as_str().unwrap().into());
                }
                "layer_add" => {
                    let layer = &value["layer"];
                    assert!(matches!(layer["kind"].as_str(), Some("shape" | "text")));
                    ids.insert(
                        layer["name"].as_str().unwrap().into(),
                        layer["id"].as_str().unwrap().into(),
                    );
                }
                "layer_list" => {
                    let rows = value["layers"].as_array().unwrap();
                    assert_eq!(rows.iter().filter(|r| r["kind"] == "text").count(), 2);
                    assert!(rows
                        .iter()
                        .any(|r| r["children"].as_array().is_some_and(|c| c.len() == 6)));
                }
                "layer_get" => assert_eq!(value["effects"].as_array().unwrap().len(), 1),
                "project_preview" => {
                    let bytes = STANDARD
                        .decode(result["content"][1]["data"].as_str().unwrap())
                        .unwrap();
                    let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
                    assert_eq!(image.dimensions(), (640, 640));
                    if let Some(dir) = std::env::var_os("EXOALIGHT_GALLERY_REVIEW") {
                        let file = PathBuf::from(dir).join(format!("gallery-{}.png", frames.len()));
                        fs::write(file, bytes).unwrap();
                    }
                    frames.push(image);
                }
                _ => (),
            }
        }
        let project = active_project().unwrap();
        let zip = crate::archive::zip(&project).unwrap();
        let restored = crate::archive::read(&zip).unwrap();
        assert_eq!(restored.metadata[LAYERS_KEY], project.metadata[LAYERS_KEY]);
        if let Some(dir) = std::env::var_os("EXOALIGHT_GALLERY_REVIEW") {
            let dir = PathBuf::from(dir);
            fs::write(dir.join("Last-Light.zip"), zip).unwrap();
            crate::export::native::write_frames(
                restored,
                crate::export::Format::Mp4,
                &dir.join("Last-Light.mp4"),
                |_| Ok(()),
            )
            .unwrap();
        }
        assert_eq!(frames.len(), 4);
        assert!(frames[0] != frames[1], "Blur must affect pixels at frame 6");
        assert!(frames[1] != frames[2], "Sun and title should animate");
        assert!(
            frames[2] == frames[3],
            "Last frame should hold the finished design"
        );
    });
}

#[test]
fn preview_flags_image_only_designs_and_keeps_intentional_assets() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(32, 32, image::Rgba([25, 70, 133, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let asset = format!(
            "data:image/png;base64,{}",
            STANDARD.encode(bytes.into_inner())
        );
        let preview = || call_tool("project_preview", &json!({"max_size":64})).unwrap();
        assert!(preview().get("editing_hint").is_none());
        call_tool("image_add", &json!({"name":"Painting","data_url":asset})).unwrap();
        assert!(preview()["editing_hint"].is_string());
        call_tool("layer_add", &json!({"kind":"text","text":"Exhibition"})).unwrap();
        assert!(preview().get("editing_hint").is_none());
        assert_eq!(
            call_tool("layer_list", &json!({})).unwrap()["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    });
}

#[test]
fn remote_zip_includes_user_imports_made_before_connection() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let mut state = workspace::editor(active_project().unwrap()).unwrap();
        let mut image = Cursor::new(Vec::new());
        image::RgbaImage::new(32, 24)
            .write_to(&mut image, image::ImageFormat::Png)
            .unwrap();
        let image = image.into_inner();
        let ctx = eframe::egui::Context::default();
        let layer = crate::media::Asset::read("Photo", image.clone())
            .unwrap()
            .insert(&ctx, &mut state)
            .unwrap();
        let video = include_bytes!("silent.mp4");
        crate::media::Asset::read("Take", video.to_vec())
            .unwrap()
            .insert(&ctx, &mut state)
            .unwrap();
        workspace::save(state).unwrap();

        let call = |name: &str, args: Value| {
            let mut reply = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
                20444).unwrap();
            assert_eq!(
                reply["result"]["isError"], false,
                "{name} {}",
                reply["result"]["content"][0]["text"]
            );
            reply["result"]["structuredContent"].take()
        };
        let info = call("media_list", json!({}));
        assert!(info["clips"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["layer_id"] == layer));
        assert_eq!(info["assets"].as_array().unwrap().len(), 2);
        assert!(!info.to_string().contains("data:"));
        let request = json!({"format":"zip","project_id":info["project_id"]});
        for cancel in [true, false] {
            let job = call("project_export", request.clone());
            let key = json!({"id":job["id"]});
            let started = std::time::Instant::now();
            while call("export_status", key.clone())["progress"] != 100 {
                assert!(started.elapsed().as_secs() < 15);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if cancel {
                call("export_download", json!({"id":job["id"],"length":20}));
                assert_eq!(call("export_discard", key.clone())["discarded"], true);
            } else {
                let part = call("export_download", key.clone());
                assert_eq!(part["released"], true);
                let zip = STANDARD
                    .decode(part["data_base64"].as_str().unwrap())
                    .unwrap();
                let copy = crate::archive::read(&zip).unwrap();
                assert_eq!(copy.media, active_project().unwrap().media);
                let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
                assert!(archive.by_name("project.xml").is_ok());
                for (prefix, original) in
                    [("images/", image.as_slice()), ("videos/", video.as_slice())]
                {
                    let name = archive
                        .file_names()
                        .find(|n| n.starts_with(prefix))
                        .unwrap()
                        .to_owned();
                    let mut bytes = Vec::new();
                    archive
                        .by_name(&name)
                        .unwrap()
                        .read_to_end(&mut bytes)
                        .unwrap();
                    assert_eq!(bytes, original);
                }
            }
            assert!(call_tool("export_status", &key).is_err());
            assert!(!projects_dir().join("Exports").exists());
        }
    });
}

#[test]
fn remote_cut_skill_renders_native_fx_and_adjacent_shots() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let mut ids = BTreeMap::<String, String>::new();
        let mut reviewed = Vec::new();
        let mut original = None;
        for line in CUTS_SKILL.lines().filter(|l| l.starts_with('{')) {
            let mut text = line.to_owned();
            for (key, id) in &ids {
                text = text.replace(&format!("${key}"), id);
            }
            let params: Value = serde_json::from_str(&text).unwrap();
            let response = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}),
                20444,
            )
            .unwrap();
            let result = &response["result"];
            assert_eq!(
                result["isError"], false,
                "{line} {}",
                result["content"][0]["text"]
            );
            let v = &result["structuredContent"];
            match params["name"].as_str().unwrap() {
                "project_create" => {
                    ids.insert("PROJECT".into(), v["id"].as_str().unwrap().into());
                }
                "layer_add" => {
                    ids.insert(
                        v["layer"]["name"].as_str().unwrap().into(),
                        v["layer"]["id"].as_str().unwrap().into(),
                    );
                }
                "scene_cut" => assert_eq!(v["effect"]["enabled"], true),
                "timeline_review" => {
                    assert_eq!(v["supported_effects"], 3);
                    assert_eq!(v["markers"], json!([0, 30, 60]));
                    assert_eq!(v["start_frames"], json!([0, 30, 60]));
                    assert_eq!(v["hints"], json!([]));
                    let p = active_project().unwrap();
                    let rows = &p.metadata[LAYERS_KEY];
                    assert_eq!(rows[0]["name"], "LAST");
                    assert_eq!(rows[1]["name"], "02 Pulse");
                    assert_eq!(rows[1]["children"].as_array().unwrap().len(), 2);
                    assert_eq!(rows[2]["name"], "FIRST");
                    let zip = crate::archive::zip(&p).unwrap();
                    let reopened = crate::archive::read(&zip).unwrap();
                    assert_eq!(reopened.metadata[LAYERS_KEY], p.metadata[LAYERS_KEY]);
                    if let Some(dir) = env::var_os("EXOALIGHT_CUT_REVIEW") {
                        let dir = PathBuf::from(dir);
                        fs::write(dir.join("Signal.zip"), zip).unwrap();
                        crate::export::native::write_frames(
                            reopened,
                            crate::export::Format::Mp4,
                            &dir.join("Signal.mp4"),
                            |_| Ok(()),
                        )
                        .unwrap();
                    }
                    original = Some(p);
                }
                "project_preview" => {
                    let f = v["frame"].as_u64().unwrap();
                    reviewed.push(f);
                    let n = v["effect_check"]["changed_pixels"].as_u64();
                    if matches!(f, 0 | 59 | 60) {
                        assert!(n.unwrap() > 0, "{v}");
                    }
                    if f == 29 {
                        assert_eq!(n, Some(0));
                    }
                    let png = STANDARD
                        .decode(result["content"][1]["data"].as_str().unwrap())
                        .unwrap();
                    if let Some(dir) = env::var_os("EXOALIGHT_CUT_REVIEW") {
                        fs::write(PathBuf::from(dir).join(format!("shot-{f}.png")), png).unwrap();
                        eprintln!("Frame {f} effect delta {n:?}");
                    }
                }
                _ => (),
            }
        }
        assert_eq!(reviewed, [0, 29, 30, 59, 60, 89]);
        let original = original.unwrap();
        assert_eq!(active_project().unwrap(), original);
        let invalid = json!({"project_id":ids["PROJECT"],"layer_ids":[ids["FIRST"]],"start_frame":3,"end_frame":26});
        assert!(call_tool("scene_cut", &invalid)
            .unwrap_err()
            .contains("Existing boxblur"));
        assert_eq!(active_project().unwrap(), original);
        assert!(call_tool(
            "scene_cut",
            &json!({"project_id":"other","layer_ids":[ids["LAST"]],"start_frame":60,"end_frame":80})
        )
        .is_err());
        assert!(call_tool(
            "layer_add",
            &json!({"kind":"text","start_frame":5,"end_frame":5})
        )
        .is_err());
        assert_eq!(active_project().unwrap(), original);
    });
}

#[test]
fn timeline_review_flags_flat_stacks_and_respects_clean_cuts() {
    with_temporary_library(|| {
        let call = |name: &str, args: Value| call_tool(name, &args).unwrap();
        let p = call(
            "project_create",
            json!({"title":"Intervals","fps":30,"width":320,"height":320}),
        );
        call("project_settings", json!({"duration_frames":90}));
        let a = call("layer_add", json!({"kind":"text","text":"A"}))["layer"]["id"].clone();
        let b = call("layer_add", json!({"kind":"text","text":"B"}))["layer"]["id"].clone();
        let editor = call("editor_get", json!({}));
        assert_eq!(
            editor["editing_review"]["hints"].as_array().unwrap().len(),
            2
        );
        let clean = call(
            "scene_cut",
            json!({"project_id":p["id"],"layer_ids":[a],"transition":"clean","start_frame":0,"end_frame":30}),
        );
        assert!(clean["group_id"].is_null() && clean["effect"].is_null());
        call(
            "scene_cut",
            json!({"project_id":p["id"],"layer_ids":[b],"start_frame":40,"end_frame":90,"marker":true}),
        );
        let review = call("timeline_review", json!({}));
        assert_eq!(review["uncovered_ranges"], json!([[30, 40]]));
        assert_eq!(review["supported_effects"], 1);
        assert_eq!(review["markers"], json!([40]));
        assert_eq!(review["hints"].as_array().unwrap().len(), 1);
    });
}

#[test]
fn remote_media_receipts_reopen_and_separate_original_sound() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let call = |name: &str, args: Value| {
            let reply=tunnel::remote_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),20444).unwrap();
            let r = &reply["result"];
            assert_eq!(r["isError"], false, "{name} {}", r["content"][0]["text"]);
            r["structuredContent"].clone()
        };
        assert_eq!(
            call("skill_read", json!({"topic":"media"}))["markdown"],
            MEDIA_SKILL
        );
        let p = call(
            "project_create",
            json!({"title":"Sound check","width":320,"height":180,"fps":30}),
        );
        let root = projects_dir().join("Media");
        let mp4 = env::var_os("EXOALIGHT_TEST_MP4")
            .map(|p| fs::read(p).unwrap())
            .unwrap_or_else(|| include_bytes!("silent.mp4").to_vec());
        let mut response = Value::Null;
        for block in mp4.chunks(transfer::CHUNK.min(mp4.len() / 2)) {
            let mut a = if response.is_null() {
                json!({"name":"Reference","mime":"video/mp4","bytes":mp4.len(),"offset":0})
            } else {
                json!({"upload_id":response["upload_id"],"offset":response["next_offset"]})
            };
            a["data_base64"] = json!(STANDARD.encode(block));
            response = call("media_upload", a);
            if response["complete"] != true {
                assert!(!root.exists());
            }
        }
        assert_eq!(response["has_audio"], true);
        assert_eq!(response["inserted"], false);
        assert_eq!(
            fs::read(root.join(response["asset_id"].as_str().unwrap())).unwrap(),
            mp4
        );
        // Reuse only the permanent ID, with no dependence on an upload session.
        let placed = call(
            "audio_track_add",
            json!({"project_id":p["id"],"name":"Sound only","asset_id":response["asset_id"],"frame":3}),
        );
        assert_eq!(placed["frame"], 3);
        assert_eq!(placed["mime"], "audio/mp4");
        let sound = fs::read(root.join(placed["asset_id"].as_str().unwrap())).unwrap();
        assert_eq!(sound, crate::audio::soundtrack(&mp4).unwrap());
        let saved = load_project(&project_file_path(p["id"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(saved.tracks.len(), 1);
        assert_eq!(saved.media.len(), 1);
        assert_eq!(crate::audio::bytes(&saved.media[0].uri).unwrap(), sound);
        let audio = call(
            "media_import",
            json!({"name":"Direct M4A","data_url":format!("data:audio/mp4;base64,{}",STANDARD.encode(&sound))}),
        );
        assert_eq!(audio["asset_id"], placed["asset_id"]);
        let v = call(
            "media_layer_add",
            json!({"upload_id":response["upload_id"],"frame":8}),
        );
        let a = call(
            "audio_extract",
            json!({"project_id":p["id"],"layer_id":v["layer_id"]}),
        );
        assert_eq!(a["asset_id"], placed["asset_id"]);
        assert_eq!(a["frame"], 8);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        let inv = call("media_list", json!({}));
        assert!(inv["assets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["has_audio"] == true));
        assert!(inv["clips"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["layer_id"] == v["layer_id"] && c["muted"] == true));
        assert!(call_tool("media_layer_add", &json!({"asset_id":"../settings.json"})).is_err());
        assert!(call_tool(
            "media_import",
            &json!({"name":"bad","data_url":"data:audio/mpeg;base64,YWJj"})
        )
        .is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    });
}

#[test]
fn media_receipts_distinguish_video_only_and_reject_invalid_data() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let call = |name: &str, a: Value| call_tool(name, &a).unwrap();
        call(
            "project_create",
            json!({"title":"Check sources","width":320,"height":180,"fps":30}),
        );
        let mut video = include_bytes!("silent.mp4").to_vec();
        let pos = video.windows(4).position(|x| x == b"soun").unwrap();
        video[pos..pos + 4].copy_from_slice(b"meta");
        let v = call(
            "media_import",
            json!({"name":"Video only","data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(video))}),
        );
        assert_eq!(v["has_audio"], false);
        let before = active_project().unwrap();
        assert!(
            call_tool("audio_clip_add", &json!({"upload_id":v["upload_id"]}))
                .unwrap_err()
                .contains("No audio stream")
        );
        assert_eq!(active_project().unwrap(), before);
        let mut b = Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2)
            .write_to(&mut b, image::ImageFormat::Png)
            .unwrap();
        let uri = format!("data:image/png;base64,{}", STANDARD.encode(b.get_ref()));
        let pic = call("media_import", json!({"name":"../unsafe","data_url":uri}));
        assert_eq!(
            &fs::read(
                projects_dir()
                    .join("Media")
                    .join(pic["asset_id"].as_str().unwrap())
            )
            .unwrap(),
            b.get_ref()
        );
        assert_eq!(
            call("image_add", json!({"name":"Direct","data_url":uri}))["asset_id"],
            pic["asset_id"]
        );
        assert_eq!(
            call(
                "media_layer_add",
                json!({"asset_id":pic["asset_id"],"frame":0})
            )["asset_id"],
            pic["asset_id"]
        );
    });
}
