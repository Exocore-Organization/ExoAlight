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
    pub(crate) token: String,
    pub(crate) url: Option<String>,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn binary() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        PathBuf::from(env::var_os("EXOALIGHT_NATIVE_LIB_DIR").unwrap_or_default())
            .join("libcloudflared.so")
    }
    #[cfg(not(target_os = "android"))]
    {
        let name = if cfg!(windows) {
            "cloudflared.exe"
        } else {
            "cloudflared"
        };
        if let Ok(exe) = env::current_exe() {
            let beside = exe.with_file_name(name);
            if beside.is_file() {
                return beside;
            }
        }
        let packaged = PathBuf::from("/usr/lib/exoalight/cloudflared");
        if packaged.is_file() {
            return packaged;
        }
        PathBuf::from(name)
    }
}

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
    Some(format!("https://{label}.trycloudflare.com/mcp"))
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
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| "Cannot generate a session key")?;
        let token: String = bytes.iter().map(|v| format!("{v:02x}")).collect();
        let (sender, events) = mpsc::sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        let shutdown = stop.clone();
        let key = token.clone();
        std::thread::Builder::new()
            .name("MCP tunnel".into())
            .spawn(move || {
                let run = || -> Result<(), String> {
                    let listener = bind_local_listener(0).map_err(|e| e.to_string())?;
                    let addr = listener.local_addr().map_err(|e| e.to_string())?;
                    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                    let mut cmd = Command::new(binary());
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
                    let mut child = Process(cmd.spawn().map_err(|e| {
                        format!(
                            "Could not start cloudflared. Install the tunnel-enabled build. {e}"
                        )
                    })?);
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
                        #[cfg(target_os = "android")]
                        if crate::android::take_tunnel_stop() {
                            return Err("Stopped from the Android notification.".into());
                        }
                        if child.0.try_wait().map_err(|e| e.to_string())?.is_some() {
                            return Err(
                                "Cloudflare disconnected. Check your connection and start again."
                                    .into(),
                            );
                        }
                        if !ready {
                            if let Ok(url) = rx.try_recv() {
                                ready = true;
                                let _ = sender.try_send(Ok(url));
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
            token,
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

pub(super) fn authorized(headers: &str, key: &str) -> bool {
    let mut auth = headers.lines().filter_map(|line| {
        let (name, val) = line.split_once(':')?;
        name.eq_ignore_ascii_case("Authorization")
            .then_some(val.trim())
    });
    let Some((scheme, value)) = auth.next().and_then(|a| a.split_once(' ')) else {
        return false;
    };
    scheme.eq_ignore_ascii_case("Bearer")
        && value.len() == key.len()
        && auth.next().is_none()
        && key
            .bytes()
            .zip(value.bytes())
            .fold(0u8, |d, (a, b)| d | (a ^ b))
            == 0
}

// Web sessions edit the active project. Keep bulk import, library management,
// arbitrary project switching and disk exports on the trusted local transport.
fn allowed(tool: &str) -> bool {
    matches!(
        tool,
        "editor_get"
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

pub(super) fn remote_rpc(req: Value, port: u16) -> Option<Value> {
    if req["method"] == "tools/call" && !allowed(req["params"]["name"].as_str().unwrap_or_default())
    {
        return req.get("id").map(|id|json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"This tool is local only."}}));
    }
    let mut reply = rpc(req, port)?;
    if let Some(instructions) = reply.pointer_mut("/result/instructions") {
        *instructions = json!("Use tools/list for available remote tools. Read editor_get first. Work on the open project only. Inspect project_preview before and after edits. Discover effects with effect_list and check effect_get before applying them.");
    }
    if let Some(list) = reply
        .pointer_mut("/result/tools")
        .and_then(Value::as_array_mut)
    {
        list.retain(|t| allowed(t["name"].as_str().unwrap_or_default()));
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
            "https://some-test-123.trycloudflare.com/mcp"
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
            "project_manage",
            "project_open",
            "project_import",
            "project_export",
            "layer_delete",
        ] {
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
