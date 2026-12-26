//! Opt-in Quick Tunnel. Only an isolated, authenticated MCP listener is exposed.
//! Never point cloudflared at the local editor or its storage/export endpoints.
use super::*;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

pub(crate) struct Tunnel {
    stop: Arc<AtomicBool>,
    events: Receiver<Result<String, String>>,
    pub(crate) url: Option<String>,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

mod helper;
pub(crate) use helper::binary;
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) use helper::install;

fn tunnel_url(line: &str) -> Option<String> {
    let (_, rest) = line.split_once("https://")?;
    let (label, tail) = rest.split_once(".trycloudflare.com")?;
    if label.is_empty()
        || label.len() > 63
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || !tail
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || matches!(c, '/' | '|' | '"'))
    {
        return None;
    }
    Some(format!("https://{label}.trycloudflare.com"))
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Tunnel {
    pub(crate) fn start(ctx: eframe::egui::Context, port: u16) -> Result<Self, String> {
        let executable = binary().ok_or("Cloudflared is missing or not executable.")?;
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| "Cannot generate a session key")?;
        let key: String = bytes.iter().map(|v| format!("{v:02x}")).collect();
        let (sender, events) = mpsc::sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        let shutdown = stop.clone();
        std::thread::Builder::new()
            .name("MCP tunnel".into())
            .spawn(move || {
                let run = || -> Result<(), String> {
                    let listener = bind_local_listener(0).map_err(|e| e.to_string())?;
                    let addr = listener.local_addr().map_err(|e| e.to_string())?;
                    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                    let mut cmd = Command::new(executable);
                    // Ignore inherited named-tunnel settings and user's existing credentials.
                    for (name, _) in env::vars_os() {
                        if name.to_string_lossy().starts_with("TUNNEL_") {
                            cmd.env_remove(name);
                        }
                    }
                    cmd.current_dir(dir.path())
                        .env("HOME", dir.path())
                        .args([
                            "tunnel",
                            "--no-autoupdate",
                            "--protocol",
                            "http2",
                            "--url",
                            &format!("http://{addr}"),
                        ])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped());
                    let mut child = Process(
                        cmd.spawn()
                            .map_err(|e| format!("Cloudflared could not run. {e}"))?,
                    );
                    let log = child.0.stderr.take().unwrap();
                    let (tx, rx) = mpsc::sync_channel(1);
                    std::thread::Builder::new()
                        .name("Tunnel log".into())
                        .spawn(move || {
                            let mut sent = false;
                            for line in BufReader::new(log).lines().map_while(Result::ok) {
                                if !sent {
                                    if let Some(url) = tunnel_url(&line) {
                                        sent = true;
                                        let _ = tx.try_send(url);
                                    }
                                }
                            }
                        })
                        .map_err(|e| e.to_string())?;
                    let start = Instant::now();
                    let mut ready = false;
                    while !shutdown.load(Ordering::Acquire) {
                        if child.0.try_wait().map_err(|e| e.to_string())?.is_some() {
                            return Err(
                                "Cloudflare disconnected. Check your connection and start again."
                                    .into(),
                            );
                        }
                        if !ready {
                            if let Ok(url) = rx.try_recv() {
                                ready = true;
                                let _ = sender.try_send(Ok(format!("{url}/s/{key}/mcp")));
                                ctx.request_repaint();
                            } else if start.elapsed() > Duration::from_secs(45) {
                                return Err("Cloudflare did not return a temporary address.".into());
                            }
                        }
                        match listener.accept() {
                            Ok((stream, _)) => {
                                stream
                                    .set_read_timeout(Some(Duration::from_secs(4)))
                                    .map_err(|e| e.to_string())?;
                                stream
                                    .set_write_timeout(Some(Duration::from_secs(6)))
                                    .map_err(|e| e.to_string())?;
                                let _ = serve_request(
                                    stream,
                                    port,
                                    Some((&key, &shutdown)),
                                    |_, _| unreachable!(),
                                );
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(Duration::from_millis(80))
                            }
                            Err(e) => return Err(e.to_string()),
                        }
                    }
                    Ok(())
                };
                if let Err(e) = run() {
                    let _ = sender.try_send(Err(e));
                    ctx.request_repaint();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            events,
            url: None,
        })
    }
    pub(crate) fn poll(&mut self) -> Result<(), String> {
        match self.events.try_recv() {
            Ok(result) => self.url = Some(result?),
            Err(mpsc::TryRecvError::Disconnected) => return Err("Tunnel stopped.".into()),
            _ => {}
        }
        Ok(())
    }
}

// Only the exact private URL grants access. Never accept query parameters,
// a prefix of the key, or a key supplied in an unrelated header.
pub(super) fn private_route<'a>(headers: &'a str, key: &str) -> Option<&'a str> {
    let target = headers
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .split('?')
        .next()?;
    let path = target.strip_prefix("/s/")?;
    let end = path.find('/')?;
    let (provided, route) = path.split_at(end);
    if key.is_empty() || provided.len() != key.len() {
        return None;
    }
    let diff = key
        .bytes()
        .zip(provided.bytes())
        .fold(0u8, |d, (a, b)| d | (a ^ b));
    (diff == 0).then_some(route)
}

// Only these tools can be invoked from a private link.
fn allowed(tool: &str) -> bool {
    super::transfer::handles(tool)
        || matches!(
            tool,
            "editor_get"
                | "skill_read"
                | "scene_cut"
                | "timeline_review"
                | "home_get"
                | "project_create"
                | "project_list"
                | "project_manage"
                | "project_open"
                | "project_duplicate"
                | "layer_delete"
                | "layer_delete_many"
                | "layer_select"
                | "layer_locate"
                | "layer_copy"
                | "layer_cut"
                | "layer_trim"
                | "marker_add"
                | "marker_remove"
                | "image_add"
                | "video_add"
                | "audio_add"
                | "audio_extract"
                | "font_add"
                | "media_action"
                | "template_list"
                | "template_download"
                | "template_open"
                | "editor_view"
                | "project_preview"
                | "frame_preview"
                | "project_set_title"
                | "project_settings"
                | "layer_add"
                | "layer_update"
                | "layer_duplicate"
                | "layer_split"
                | "layer_list"
                | "layer_get"
                | "layer_move"
                | "layer_group"
                | "layer_ungroup"
                | "layer_parent"
                | "layer_align"
                | "layer_timing"
                | "layer_preset_save"
                | "layer_preset_apply"
                | "timeline_set_playhead"
                | "timeline_markers"
                | "camera_settings"
                | "effect_list"
                | "effect_get"
                | "effect_favorite"
                | "layer_effect_add"
                | "layer_effect_update"
                | "layer_effect_remove"
        )
}

// Legacy local sessions can contain source paths. Keep file references and
// local storage diagnostics out of both the MCP text and structured payload.
pub(super) fn client_result(name: &str, result: Result<Value, String>) -> Result<Value, String> {
    fn strip_sources(value: &mut Value) {
        match value {
            Value::Object(obj) => {
                for (key, val) in obj {
                    if matches!(key.as_str(), "source" | "fill_media_source" | "uri") {
                        if val
                            .as_str()
                            .is_some_and(|s| !s.starts_with("data:") && !s.starts_with("builtin:"))
                        {
                            *val = Value::Null;
                        }
                    } else {
                        strip_sources(val);
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(strip_sources),
            _ => (),
        }
    }
    let mut value = result.map_err(|msg| {
        if msg.contains('/') || msg.contains('\\') {
            "Request failed. Check the requested project, media and storage in the app.".to_owned()
        } else {
            msg
        }
    })?;
    if name == "project_set_title" {
        return Ok(json!({"id":value["id"],"title":value["title"]}));
    }
    if name == "home_get" {
        // A library listing does not need the user's local UI search and selection.
        value.as_object_mut().unwrap().remove("ui");
    }
    if name.starts_with("layer_") {
        strip_sources(&mut value);
    }
    Ok(value)
}

pub(crate) fn permanent_permission() -> PathBuf {
    projects_dir().join(".mcp-allow-permanent-delete")
}

pub(super) fn remote_rpc(req: Value, port: u16) -> Option<Value> {
    let name = req["params"]["name"].as_str().unwrap_or_default();
    if req["method"] == "tools/call"
        && name == "project_manage"
        && req["params"]["arguments"]["action"] == "delete_permanently"
        && !permanent_permission().is_file()
    {
        return req.get("id").map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Permanent deletion is disabled for tunnels. Ask the owner to enable it in MCP settings."}}));
    }
    if req["method"] == "tools/call"
        && (!allowed(name)
            || (name == "media_action" && req["params"]["arguments"]["action"] == "save_element"))
    {
        return req.get("id").map(|id|json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"This tool is local only."}}));
    }
    let mut reply = rpc_response(req, port, true)?;
    if let Some(instructions) = reply.pointer_mut("/result/instructions") {
        *instructions = json!(format!("{EDITING_INSTRUCTIONS} Use editor_get to verify the requested project. Use project_manage trash and restore for recoverable deletion. Only delete_permanently after explicit confirmation for one trashed ID."));
    }
    if let Some(list) = reply
        .pointer_mut("/result/tools")
        .and_then(Value::as_array_mut)
    {
        list.retain(|t| allowed(t["name"].as_str().unwrap_or_default()));
        if !permanent_permission().is_file() {
            if let Some(tool) = list.iter_mut().find(|t| t["name"] == "project_manage") {
                tool["description"] = json!("Rename, duplicate, move projects to Trash or restore them by ID. Permanent deletion disabled.");
                tool["inputSchema"]["properties"]["action"]["enum"] =
                    json!(["rename", "duplicate", "trash", "restore"]);
                tool["inputSchema"]["properties"]
                    .as_object_mut()
                    .unwrap()
                    .remove("confirm_id");
            }
        }
        if let Some(tool) = list.iter_mut().find(|t| t["name"] == "media_action") {
            tool["description"] =
                json!("Apply a media command. For clipping, place the source above a stencil.");
            if let Some(options) =
                tool["inputSchema"]["properties"]["action"]["enum"].as_array_mut()
            {
                options.retain(|item| item != "save_element");
            }
        }
    }
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_url_is_strict() {
        assert_eq!(
            tunnel_url(" | https://some-test-123.trycloudflare.com |").unwrap(),
            "https://some-test-123.trycloudflare.com"
        );
        for bad in [
            "https://foo.trycloudflare.com.fake",
            "https://host/a.trycloudflare.com",
            "https://trycloudflare.com",
        ] {
            assert!(tunnel_url(bad).is_none());
        }
    }
    #[test]
    fn remote_tools_match_policy() {
        let tools = remote_rpc(json!({"id":1,"method":"tools/list"}), 20343).unwrap();
        let names = tools["result"]["tools"].as_array().unwrap();
        assert!(names.iter().any(|t| t["name"] == "project_preview"));
        for name in [
            "project_create",
            "home_get",
            "project_manage",
            "project_open",
            "project_export",
            "scene_cut",
            "timeline_review",
            "layer_delete",
            "layer_select",
            "media_list",
            "media_upload",
            "marker_add",
            "template_download",
        ] {
            assert!(names.iter().any(|t| t["name"] == name), "{name}");
        }
        for name in ["project_import", "project_archive_import", "effect_inspect"] {
            assert!(!names.iter().any(|t| t["name"] == name));
            assert!(remote_rpc(
                json!({"id":1,"method":"tools/call","params":{"name":name}}),
                20343
            )
            .unwrap()
            .get("error")
            .is_some());
        }
    }
}
