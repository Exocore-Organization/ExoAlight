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
    let job = tool("project_export", json!({"format":"zip"}));
    let started = std::time::Instant::now();
    let path = loop {
        let status = tool("export_status", json!({"id":job["id"]}));
        if status["progress"] == 100 {
            break PathBuf::from(status["path"].as_str().unwrap());
        }
        assert!(started.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let zip = fs::read(&path).unwrap();
    let restored = tool(
        "project_archive_import",
        json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(zip))}),
    );
    assert_ne!(restored["id"], v_before);
    let after = tool("editor_get", json!({}));
    assert_eq!(after["fonts"], json!(["Sample"]));
    assert_eq!(after["audio_tracks"].as_array().unwrap().len(), 2);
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
    let auth = "Authorization: Bearer session\r\n";
    assert!(run("/mcp", "", false).starts_with("HTTP/1.1 401"));
    assert!(run("/mcp", "Authorization: Bearer invalid\r\n", false).starts_with("HTTP/1.1 401"));
    assert!(run("/mcp", &format!("{auth}{auth}"), false).starts_with("HTTP/1.1 401"));
    assert!(run("/api/storage", auth, false).starts_with("HTTP/1.1 405"));
    assert!(run("/api/exports/files", auth, false).starts_with("HTTP/1.1 405"));
    assert!(run("/mcp", auth, true).is_empty());
    assert!(run("/mcp", auth, false).contains("\"result\":{}"));
}
