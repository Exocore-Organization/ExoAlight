//! One connection panel shared by the project library and editor.
use super::*;
use crate::server::tunnel::Tunnel;
use semver::Version;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpStream},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/Exocore-Organization/ExoAlight/releases";
type Response<T> = Result<T, String>;

fn latest(body: &str) -> Response<Option<Version>> {
    let data: Value = serde_json::from_str(body).map_err(|_| "Invalid GitHub reply")?;
    if data["draft"] == true || data["prerelease"] == true {
        return Ok(None);
    }
    let tag = data["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or("Invalid release tag")?;
    let ver = Version::parse(tag).map_err(|_| "Invalid release version")?;
    Ok(
        (ver.pre.is_empty() && ver.build.is_empty() && ver > Version::parse(CURRENT).unwrap())
            .then_some(ver),
    )
}

#[cfg(not(target_os = "android"))]
fn https(url: &str, token: Option<&str>) -> Response<String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "--proto",
        "=https",
        "--fail",
        "--silent",
        "--max-time",
        "10",
        "--max-filesize",
        "524288",
        "--user-agent",
        concat!("ExoAlight/", env!("CARGO_PKG_VERSION")),
    ]);
    if token.is_some() {
        cmd.args([
            "-H",
            "@-",
            "-H",
            "Content-Type: application/json",
            "--data",
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        ]);
    }
    let mut child = cmd
        .arg(url)
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| "Install curl to check HTTPS connections.")?;
    if let Some(key) = token {
        // The key must not appear in process arguments.
        let _ = writeln!(child.stdin.take().unwrap(), "Authorization: Bearer {key}");
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Connection failed. Check your network and try again.".into());
    }
    String::from_utf8(out.stdout).map_err(|_| "Invalid response".into())
}
fn update() -> Response<Option<Version>> {
    #[cfg(target_os = "android")]
    let body = crate::android::latest_release()?;
    #[cfg(not(target_os = "android"))]
    let body = https(
        "https://api.github.com/repos/Exocore-Organization/ExoAlight/releases/latest",
        None,
    )?;
    latest(&body)
}
fn ping_local(port: u16) -> Response<String> {
    let attempt = || -> std::io::Result<String> {
        let timeout = Duration::from_secs(4);
        let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        let body = json!({"jsonrpc":"2.0","id":1,"method":"ping"}).to_string();
        write!(stream,"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len())?;
        let mut data = String::new();
        stream.take(8192).read_to_string(&mut data)?;
        Ok(data
            .split_once("\r\n\r\n")
            .map_or(String::new(), |(_, s)| s.to_owned()))
    };
    attempt().map_err(|e| format!("Local MCP unavailable. {e}"))
}
fn test(port: u16, remote: Option<(String, String)>) -> Response<String> {
    let (label, body) = if let Some((url, key)) = remote {
        #[cfg(target_os = "android")]
        let body = crate::android::check_tunnel(&url, &key)?;
        #[cfg(not(target_os = "android"))]
        let body = https(&url, Some(&key))?;
        ("Remote", body)
    } else {
        ("Local", ping_local(port)?)
    };
    let v: Value = serde_json::from_str(&body).map_err(|_| "Invalid MCP response")?;
    if v["jsonrpc"] == "2.0" && v["id"] == 1 && v["result"].is_object() {
        Ok(format!("{label} MCP connected"))
    } else {
        Err(format!("{label} MCP test failed"))
    }
}

fn worker<T: Send + 'static>(
    ctx: &egui::Context,
    task: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        if tx.send(task()).is_ok() {
            ctx.request_repaint()
        }
    });
    rx
}

fn auto_path() -> PathBuf {
    crate::server::projects_dir().join(".mcp-tunnel-on-launch")
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    port: Option<u16>,
    owner: bool,
    auto: bool,
    tunnel: Option<Tunnel>,
    checking: Option<Receiver<Response<Option<Version>>>>,
    testing: Option<Receiver<Response<String>>>,
    notice: String,
    pub(super) update_status: String,
    available: Option<Version>,
}
impl Panel {
    pub(super) fn start(&mut self, ctx: &egui::Context, port: Option<u16>, owner: bool) {
        self.port = port;
        self.owner = owner;
        self.check(ctx);
        if owner {
            #[cfg(target_os = "android")]
            if let Err(e) = crate::android::set_keep_alive(true) {
                self.notice = e
            }
            self.auto = auto_path().is_file();
            if self.auto {
                self.connect(ctx)
            }
        }
    }
    pub(super) fn check(&mut self, ctx: &egui::Context) {
        if self.checking.is_none() {
            self.checking = Some(worker(ctx, update));
            self.update_status = "Checking GitHub…".into();
        }
    }
    fn connect(&mut self, ctx: &egui::Context) {
        let Some(port) = self.port else { return };
        self.notice.clear();
        // A Stop notification may have arrived while no tunnel was running.
        #[cfg(target_os = "android")]
        let _ = crate::android::take_tunnel_stop();
        match Tunnel::start(ctx.clone(), port) {
            Ok(t) => self.tunnel = Some(t),
            Err(e) => self.notice = e,
        }
    }
    pub(super) fn trigger(&mut self, ui: &mut egui::Ui, r: egui::Rect) -> bool {
        let live = self.tunnel.as_ref().is_some_and(|t| t.url.is_some());
        let accent = theme::palette().accent;
        let response = ui.place(
            r,
            egui::Button::new(
                RichText::new("MCP")
                    .font(theme::font_semibold(11.))
                    .color(if live { theme::palette().panel } else { accent }),
            )
            .fill(if live {
                accent
            } else {
                accent.gamma_multiply(0.12)
            })
            .corner_radius(9.),
        );
        if response.on_hover_text("Connect an AI editor").clicked() {
            self.open = true;
            return true;
        }
        false
    }
    fn copy(&mut self, ctx: &egui::Context, text: String) {
        #[cfg(target_os = "android")]
        {
            let _ = ctx;
            if let Err(e) = crate::android::copy_text(&text) {
                self.notice = e;
                return;
            }
        }
        #[cfg(not(target_os = "android"))]
        ctx.copy_text(text);
        self.notice = "Copied to clipboard".into();
    }
    fn contents(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(port) = self.port else {
            ui.label("MCP could not start. Check the local port and restart the editor.");
            return;
        };
        let local = format!("http://127.0.0.1:{port}/mcp");
        ui.strong("On this device");
        ui.monospace(&local);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy URL").clicked() {
                self.copy(&ctx, local.clone())
            }
            if ui.button("Copy docs").clicked() {
                self.copy(&ctx, format!("{local}/docs"))
            }
            if ui
                .add_enabled(self.testing.is_none(), egui::Button::new("Test MCP"))
                .clicked()
            {
                self.testing = Some(worker(&ctx, move || test(port, None)));
            }
        });
        if self.owner {
            #[cfg(target_os = "android")]
            {
                let mut keep = crate::android::keep_alive_active();
                if ui
                    .checkbox(&mut keep, "Keep MCP active in the background")
                    .changed()
                {
                    if let Err(e) = crate::android::set_keep_alive(keep) {
                        self.notice = e
                    }
                }
            }
            ui.separator();
            ui.strong("Cloudflare Quick Tunnel");
            ui.label("Trusted AI clients with your URL and bearer token can view and edit the active project. Traffic passes through Cloudflare.");
            if let Some(t) = &self.tunnel {
                let ready = t.url.clone();
                if let Some(url) = ready {
                    let key = t.token.clone();
                    ui.add(egui::Label::new(RichText::new(&url).monospace()).wrap());
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Copy URL").clicked() {
                            self.copy(&ctx, url.clone())
                        }
                        if ui.button("Copy token").clicked() {
                            self.copy(&ctx, key.clone())
                        }
                        if ui
                            .add_enabled(self.testing.is_none(), egui::Button::new("Test remote"))
                            .clicked()
                        {
                            self.testing = Some(worker(&ctx, move || test(port, Some((url, key)))));
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Connecting…");
                    });
                }
                if ui.button("Stop tunnel").clicked() {
                    self.tunnel = None;
                    self.testing = None;
                    self.notice = "Tunnel stopped".into();
                }
            } else if ui.button("Start temporary tunnel").clicked() {
                self.connect(&ctx)
            }
            if ui
                .checkbox(&mut self.auto, "Start a new tunnel each launch")
                .changed()
            {
                let path = auto_path();
                let written = if self.auto {
                    std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| {
                        std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(path)
                            .map(drop)
                    })
                } else {
                    std::fs::remove_file(path)
                };
                if let Err(err) = written {
                    self.auto = !self.auto;
                    self.notice = err.to_string()
                } else if self.auto && self.tunnel.is_none() {
                    self.connect(&ctx)
                }
            }
        } else {
            ui.label("Manage the tunnel in the first ExoAlight window.");
        }
        if self.testing.is_some() {
            ui.label("Testing connection…");
        } else if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        ui.separator();
        ui.label("Try asking your AI to preview the current frame, soften the entry with Box Blur, then check the next keyframe.");
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, home: bool) {
        if let Some(result) = self.checking.as_ref().and_then(|r| r.try_recv().ok()) {
            self.checking = None;
            self.update_status = match result {
                Ok(Some(version)) => {
                    self.available = Some(version);
                    "Update available".to_owned()
                }
                Ok(None) => format!("v{CURRENT} is up to date"),
                Err(_) => "Couldn’t check GitHub. Try again later.".to_owned(),
            }
        }
        if let Some(result) = self.testing.as_ref().and_then(|r| r.try_recv().ok()) {
            self.testing = None;
            self.notice = result.unwrap_or_else(|e| e);
        }
        if let Some(tunnel) = &mut self.tunnel {
            if let Err(e) = tunnel.poll() {
                self.notice = e;
                self.tunnel = None;
                self.testing = None;
            }
        }
        let width = (ctx.content_rect().width() - 44.).clamp(130., 386.);
        if self.open {
            let modal = egui::Modal::new(egui::Id::unique("connection-panel")).show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.heading("MCP connections");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.open = false
                        }
                    });
                });
                ui.spacing_mut().item_spacing.y = 9.;
                ui.spacing_mut().interact_size.y = 32.;
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 98.).max(70.))
                    .show(ui, |ui| self.contents(ui));
            });
            if modal.should_close() {
                self.open = false
            }
        } else if home {
            if let Some(version) = self.available.clone() {
                let modal = egui::Modal::new(egui::Id::unique("new-release")).show(ctx, |ui| {
                    ui.set_width(width);
                    ui.heading(format!("ExoAlight v{version} is available"));
                    ui.label(format!(
                        "You’re using v{CURRENT}. Open the GitHub release to download the update."
                    ));
                    ui.add_space(8.);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Later").clicked() {
                            self.available = None;
                        }
                        if ui.button("Update Now").clicked() {
                            let url = format!("{RELEASES}/tag/v{version}");
                            #[cfg(target_os = "android")]
                            if let Err(e) = crate::android::open_url(&url) {
                                self.update_status = e;
                            }
                            #[cfg(not(target_os = "android"))]
                            ctx.open_url(egui::OpenUrl::new_tab(url));
                            self.available = None;
                        }
                    });
                });
                if modal.should_close() {
                    self.available = None;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_stable_releases_prompt() {
        for tag in ["v0.2.9", "v0.3.0", "v0.4.0-rc.1"] {
            assert_eq!(latest(&json!({"tag_name":tag}).to_string()).unwrap(), None)
        }
        assert_eq!(
            latest(r#"{"tag_name":"v0.10.0"}"#).unwrap().unwrap().minor,
            10
        );
        assert!(latest(r#"{"tag_name":"v0.4.0","draft":true}"#)
            .unwrap()
            .is_none());
        assert!(latest(r#"{"tag_name":"v0.4.0","prerelease":true}"#)
            .unwrap()
            .is_none());
        assert!(latest(r#"{"tag_name":"v1.0.0/other"}"#).is_err());
        assert!(latest("{}").is_err());
    }
}
