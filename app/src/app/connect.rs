//! One connection panel shared by the project library and editor.
use super::*;
#[cfg(target_os = "android")]
use crate::android::background::ServiceTunnel as Tunnel;
use crate::server::tunnel as helper;
#[cfg(not(target_os = "android"))]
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
fn https(url: &str, ping: bool) -> Response<String> {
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
    if ping {
        cmd.args([
            "-H",
            "Content-Type: application/json",
            "--data",
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        ]);
    }
    let mut child = cmd
        .args(["--config", "-"])
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| "Install curl to check HTTPS connections.")?;
    // Cloudflare host names are validated and the private path is hex.
    // Never expose the link in process arguments.
    writeln!(child.stdin.take().unwrap(), "url = \"{url}\"").map_err(|e| e.to_string())?;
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
        false,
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
fn test(port: u16, remote: Option<String>) -> Response<String> {
    let (label, body) = if let Some(url) = remote {
        #[cfg(target_os = "android")]
        let body = crate::android::check_tunnel(&url)?;
        #[cfg(not(target_os = "android"))]
        let body = https(&url, true)?;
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

fn section(ui: &mut egui::Ui, title: &str, status: &str, live: bool) {
    let p = theme::palette();
    let color = if live { p.accent } else { p.text_muted };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::font_semibold(15.))
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::Frame::new()
                .fill(color.gamma_multiply(0.10))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(9, 4))
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 12.;
                    ui.label(
                        RichText::new(status)
                            .color(color)
                            .font(theme::font_semibold(11.)),
                    );
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(6., 6.), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3., color);
                });
        });
    });
}
fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(theme::font_regular(12.5))
                .color(theme::palette().text_muted),
        )
        .wrap(),
    );
}
fn primary(ui: &mut egui::Ui, label: &str, stop: bool) -> bool {
    let p = theme::palette();
    let text = RichText::new(label)
        .font(theme::font_semibold(13.))
        .color(if stop { p.danger } else { p.panel });
    ui.add_sized(
        [ui.available_width(), 38.],
        egui::Button::new(text)
            .fill(if stop { p.danger_soft } else { p.accent })
            .stroke(egui::Stroke::NONE)
            .corner_radius(9),
    )
    .clicked()
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    port: Option<u16>,
    owner: bool,
    auto: bool,
    tunnel: Option<Tunnel>,
    checking: Option<Receiver<Response<Option<Version>>>>,
    testing: Option<(bool, Receiver<Response<String>>)>,
    installing: Option<Receiver<Response<()>>>,
    has_helper: bool,
    allow_permanent: bool,
    notes: [Option<Response<String>>; 2],
    pub(super) update_status: String,
    available: Option<Version>,
}
impl Panel {
    pub(super) fn start(&mut self, ctx: &egui::Context, port: Option<u16>, owner: bool) {
        #[cfg(not(target_os = "android"))]
        {
            self.port = port;
        }
        #[cfg(target_os = "android")]
        let _ = port;
        self.owner = owner;
        self.check(ctx);
        if owner {
            self.auto = auto_path().is_file();
            #[cfg(not(target_os = "android"))]
            if self.auto {
                self.connect(ctx)
            }
        }
    }
    pub(super) fn update_card(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let busy = self.checking.is_some();
        egui::Frame::new()
            .fill(p.surface)
            .corner_radius(18.)
            .inner_margin(14.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 10.;
                let (header, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 42.),
                    egui::Sense::hover(),
                );
                let icon = egui::Rect::from_min_size(header.min, Vec2::splat(42.));
                widgets::paint_icon(ui.painter(), widgets::Icon::Brand, icon, p.text);
                let title = icon.right_top() + egui::vec2(11., 0.);
                ui.painter().text(
                    title,
                    egui::Align2::LEFT_TOP,
                    "ExoAlight",
                    theme::font_semibold(16.),
                    p.text,
                );
                ui.painter().text(
                    title + egui::vec2(0., 23.),
                    egui::Align2::LEFT_TOP,
                    concat!("Version ", env!("CARGO_PKG_VERSION")),
                    theme::font_regular(12.),
                    p.text_muted,
                );
                if !self.update_status.is_empty() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.;
                        let (dot, _) =
                            ui.allocate_exact_size(egui::vec2(10., 16.), egui::Sense::hover());
                        if busy {
                            egui::Spinner::new()
                                .color(p.accent)
                                .paint_at(ui, dot.expand(1.));
                        } else {
                            ui.painter().circle_filled(
                                dot.center(),
                                3.5,
                                if self.update_status.starts_with("Could") {
                                    p.text_muted
                                } else {
                                    p.accent
                                },
                            );
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.update_status)
                                    .font(theme::font_regular(13.))
                                    .color(p.text),
                            )
                            .wrap(),
                        );
                    });
                }
                let label = if busy {
                    "Checking…"
                } else {
                    "Check for updates"
                };
                let button = egui::Button::new(
                    RichText::new(label)
                        .font(theme::font_semibold(13.))
                        .color(p.ink),
                )
                .corner_radius(10.)
                .stroke(egui::Stroke::NONE)
                .fill(p.mint);
                let hit = ui
                    .add_enabled_ui(!busy, |ui| {
                        ui.add_sized([ui.available_width(), 40.], button)
                    })
                    .inner;
                if hit.clicked() {
                    self.check(ui.ctx());
                }
            });
    }
    fn check(&mut self, ctx: &egui::Context) {
        if self.checking.is_none() {
            self.checking = Some(worker(ctx, update));
            self.update_status = "Checking GitHub…".into();
        }
    }
    fn connect(&mut self, ctx: &egui::Context) {
        let Some(port) = self.port else { return };
        self.notes[1] = None;
        self.has_helper = helper::binary().is_some();
        if !self.has_helper {
            return;
        }
        match Tunnel::start(ctx.clone(), port) {
            Ok(t) => self.tunnel = Some(t),
            Err(e) => self.feedback(true, Err(e)),
        }
    }
    pub(super) fn open_panel(&mut self) {
        self.has_helper = helper::binary().is_some();
        self.allow_permanent = helper::permanent_permission().is_file();
        self.open = true;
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
            self.open_panel();
            return true;
        }
        false
    }
    fn copy(&mut self, ctx: &egui::Context, text: String, remote: bool, label: &str) {
        #[cfg(target_os = "android")]
        {
            let _ = ctx;
            if let Err(e) = crate::android::copy_text(&text) {
                self.feedback(remote, Err(e));
                return;
            }
        }
        #[cfg(not(target_os = "android"))]
        ctx.copy_text(text);
        self.feedback(remote, Ok(format!("{label} copied")));
    }
    fn feedback(&mut self, remote: bool, result: Response<String>) {
        self.notes[remote as usize] = Some(result);
    }
    fn feedback_ui(&self, ui: &mut egui::Ui, remote: bool) {
        let p = theme::palette();
        if let Some(note) = &self.notes[remote as usize] {
            let (text, color) = match note {
                Ok(msg) => (msg, p.accent),
                Err(msg) => (msg, p.danger),
            };
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(theme::font_medium(12.))
                        .color(color),
                )
                .wrap(),
            );
        }
    }
    fn endpoint(&mut self, ui: &mut egui::Ui, port: u16, remote: bool, url: String) {
        let ctx = ui.ctx().clone();
        let p = theme::palette();
        egui::Frame::new()
            .fill(p.input_bg)
            .inner_margin(8)
            .corner_radius(7)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            url.split_once("/s/")
                                .map_or_else(|| url.clone(), |(host, _)| format!("{host}/…/mcp")),
                        )
                        .font(theme::font_mono(if ui.available_width() < 200. {
                            10.
                        } else {
                            12.
                        }))
                        .color(p.text),
                    )
                    .wrap(),
                );
            });
        let pending = self.testing.as_ref().is_some_and(|(r, _)| *r == remote);
        let compact = ui.available_width() < 244.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let w = ((ui.available_width() - 10.) / 3.).floor();
            let action = |ui: &mut egui::Ui, label: &str, primary: bool| {
                let text = RichText::new(label)
                    .font(theme::font_semibold(if compact { 10.5 } else { 12. }))
                    .color(if primary { p.accent } else { p.text });
                ui.add_sized(
                    [w, 34.],
                    egui::Button::new(text)
                        .corner_radius(8)
                        .fill(if primary {
                            p.accent.gamma_multiply(0.12)
                        } else {
                            p.card
                        })
                        .stroke(if primary {
                            egui::Stroke::NONE
                        } else {
                            egui::Stroke::new(1., p.border)
                        }),
                )
                .clicked()
            };
            if action(ui, "Copy URL", true) {
                self.copy(&ctx, url.clone(), remote, "URL")
            }
            if action(ui, if compact { "Docs" } else { "Copy docs" }, false) {
                self.copy(&ctx, format!("{url}/docs"), remote, "Docs link")
            }
            let label = if pending {
                "Testing…"
            } else if compact {
                "Test"
            } else if remote {
                "Test remote"
            } else {
                "Test MCP"
            };
            if ui
                .add_enabled_ui(self.testing.is_none(), |ui| action(ui, label, false))
                .inner
            {
                self.notes[remote as usize] = None;
                let link = remote.then_some(url);
                self.testing = Some((remote, worker(&ctx, move || test(port, link))));
            }
        });
    }
    fn contents(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let card = egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1., p.border))
            .corner_radius(14)
            .inner_margin(12);
        let width = ui.available_width();
        card.show(ui, |ui| {
            ui.set_width(width - 26.);
            section(
                ui,
                "This device",
                if self.port.is_some() {
                    "Local"
                } else {
                    "Offline"
                },
                self.port.is_some(),
            );
            if let Some(port) = self.port {
                self.endpoint(ui, port, false, format!("http://127.0.0.1:{port}/mcp"));
                #[cfg(target_os = "android")]
                if self.owner {
                    let mut keep = crate::android::keep_alive_active();
                    if ui
                        .checkbox(&mut keep, "Keep MCP active in the background")
                        .changed()
                    {
                        if let Err(e) = crate::android::set_keep_alive(keep) {
                            self.feedback(false, Err(e))
                        }
                    }
                }
            } else {
                hint(
                    ui,
                    "MCP could not start. Check the local port and restart the editor.",
                );
            }
            self.feedback_ui(ui, false);
        });
        let Some(port) = self.port else { return };
        card.show(ui, |ui| {
            ui.set_width(width - 26.);
            self.cloudflare(ui, port);
        });
    }
    fn cloudflare(&mut self, ui: &mut egui::Ui, port: u16) {
        let ctx = ui.ctx().clone();
        let url = self.tunnel.as_ref().and_then(|t| t.url.clone());
        let status = if !self.owner {
            "Shared"
        } else if url.is_some() {
            "Live"
        } else if self.tunnel.is_some() {
            "Starting"
        } else if self.installing.is_some() {
            "Installing"
        } else if !self.has_helper {
            "Setup"
        } else {
            "Off"
        };
        section(ui, "Cloudflare", status, url.is_some());
        if !self.owner {
            hint(ui, "Manage remote access in the first ExoAlight window.");
            return;
        }
        if self.tunnel.is_some() {
            if let Some(url) = url {
                self.endpoint(ui, port, true, url);
                hint(ui,"Copy the full private URL into your MCP client. Anyone with the link can edit, download and move projects to Trash.");
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    hint(ui, "Requesting a temporary link…");
                });
            }
            if primary(ui, "Stop tunnel", true) {
                #[cfg(target_os = "android")]
                if let Err(e) = Tunnel::stop() {
                    self.feedback(true, Err(e));
                    return;
                }
                self.tunnel = None;
                if self.testing.as_ref().is_some_and(|(remote, _)| *remote) {
                    self.testing = None;
                }
                self.notes[1] = None;
            }
        } else if self.has_helper {
            hint(
                ui,
                "Anyone with the private URL can edit, download and move projects to Trash.",
            );
            if primary(ui, "Start temporary tunnel", false) {
                self.connect(&ctx)
            }
        } else if self.installing.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                hint(ui, "Downloading and verifying cloudflared…");
            });
        } else {
            self.setup(ui);
        }
        self.feedback_ui(ui, true);
        ui.separator();
        if ui
            .checkbox(
                &mut self.allow_permanent,
                "Allow permanent deletion over MCP tunnels",
            )
            .changed()
        {
            let path = helper::permanent_permission();
            let result = if self.allow_permanent {
                std::fs::create_dir_all(path.parent().unwrap())
                    .and_then(|_| std::fs::File::create_new(&path).map(drop))
            } else {
                std::fs::remove_file(&path)
            };
            self.allow_permanent = path.is_file();
            if let Err(e) = result {
                self.feedback(true, Err(e.to_string()));
            }
        }
        if self.allow_permanent {
            hint(ui, "A trusted client can permanently erase trashed projects and their assets. This permission stays on across launches.");
        }
        let can_change = self.has_helper || self.auto;
        let start = ui.add_enabled_ui(can_change, |ui| {
            let p = theme::palette();
            let (r, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.), egui::Sense::click());
            let title = if r.width() < 224. {
                "Start on launch"
            } else {
                "New tunnel each launch"
            };
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, can_change, self.auto, title)
            });
            ui.painter().text(
                r.left_center(),
                egui::Align2::LEFT_CENTER,
                title,
                theme::font_medium(12.),
                p.text,
            );
            let center = r.right_center() - Vec2::X * 18.;
            ui.painter().rect_filled(
                egui::Rect::from_center_size(center, Vec2::new(36., 20.)),
                10,
                if self.auto { p.accent } else { p.text_dim },
            );
            let t = ui.ctx().animate_bool(response.id, self.auto);
            ui.painter().circle_filled(
                center + (t - 0.5) * Vec2::X * 16.,
                7.,
                if self.auto { p.panel } else { Color32::WHITE },
            );
            response
                .on_hover_text("Start a new tunnel each launch")
                .clicked()
        });
        if start.inner {
            self.auto = !self.auto;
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
                self.feedback(true, Err(err.to_string()));
            } else if self.auto && self.tunnel.is_none() {
                self.connect(&ctx)
            }
        }
    }
    fn setup(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_os = "android"))]
        let ctx = ui.ctx().clone();
        #[cfg(all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        {
            hint(ui,"Remote access needs cloudflared. Download a verified copy from GitHub for this user.");
            if primary(ui, "Install cloudflared", false) {
                self.notes[1] = None;
                self.installing = Some(worker(&ctx, helper::install));
            }
        }
        #[cfg(target_os = "android")]
        {
            hint(ui,"This APK needs the bundled cloudflared helper. Install the full APK for your current variant.");
            if primary(ui, "Open GitHub releases", false) {
                if let Err(e) = crate::android::open_url(RELEASES) {
                    self.feedback(true, Err(e))
                }
            }
        }
        #[cfg(not(any(
            target_os = "android",
            all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        )))]
        {
            hint(
                ui,
                "Install cloudflared beside ExoAlight or on PATH, then check again.",
            );
            if primary(ui, "Get cloudflared", false) {
                ctx.open_url(egui::OpenUrl::new_tab(
                    "https://github.com/cloudflare/cloudflared/releases/latest",
                ));
            }
        }
        if ui
            .add_sized(
                [ui.available_width(), 30.],
                egui::Button::new("Check again").corner_radius(8),
            )
            .clicked()
        {
            self.has_helper = helper::binary().is_some();
            self.notes[1] = if self.has_helper {
                None
            } else {
                Some(Err("Executable not found.".into()))
            };
        }
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, home: bool) {
        if let Some(result) = self.checking.as_ref().and_then(|r| r.try_recv().ok()) {
            self.checking = None;
            self.update_status = match result {
                Ok(Some(version)) => {
                    self.available = Some(version);
                    "Update available".to_owned()
                }
                Ok(None) => "You’re up to date".into(),
                Err(_) => "Couldn’t check GitHub. Try again later.".to_owned(),
            }
        }
        if let Some((remote, result)) = self
            .testing
            .as_ref()
            .and_then(|(remote, r)| r.try_recv().ok().map(|v| (*remote, v)))
        {
            self.testing = None;
            self.feedback(remote, result);
        }
        if let Some(result) = self.installing.as_ref().and_then(|r| r.try_recv().ok()) {
            self.installing = None;
            self.has_helper = helper::binary().is_some();
            self.feedback(true, result.map(|_| "Cloudflared installed".to_owned()));
        }
        #[cfg(target_os = "android")]
        if self.owner {
            if !crate::android::background::connected() {
                self.port = None;
                self.tunnel = None;
            } else if self.port.is_none() {
                self.port = crate::server::configured_port().ok();
                match Tunnel::existing() {
                    Ok(None) if self.auto => self.connect(ctx),
                    Ok(existing) => self.tunnel = existing,
                    Err(e) => self.feedback(true, Err(e)),
                }
            }
        }
        if let Some(tunnel) = &mut self.tunnel {
            if let Err(e) = tunnel.poll() {
                self.feedback(true, Err(e));
                self.tunnel = None;
                self.testing = None;
            }
        }
        let width = (ctx.content_rect().width() - 48.).clamp(136., 402.);
        if self.open {
            let p = theme::palette();
            let modal = egui::Modal::new(egui::Id::unique("connection-panel"))
                .frame(
                    egui::Frame::new()
                        .fill(p.panel_alt)
                        .inner_margin(14)
                        .corner_radius(19)
                        .stroke(egui::Stroke::new(1., p.border)),
                )
                .show(ctx, |ui| {
                    ui.set_width(width);
                    // A modal starts at 400 points tall. Allow all controls to
                    // fit when there is room and scroll only on short screens.
                    ui.set_max_height((ctx.content_rect().height() - 48.).max(120.));
                    ui.style_mut().interaction.selectable_labels = false;
                    ui.spacing_mut().item_spacing = egui::vec2(7., 9.);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("MCP connections")
                                .font(theme::font_bold(if width < 236. { 16. } else { 19. }))
                                .color(p.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_button(ui, widgets::Icon::Close, false, "Close")
                                .clicked()
                            {
                                self.open = false
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .max_height((ctx.content_rect().height() - 91.).max(70.))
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
    #[cfg(not(target_os = "android"))]
    #[test]
    fn desktop_copy_sends_only_the_requested_value_and_keeps_feedback_private() {
        let mut panel = Panel::default();
        let ctx = egui::Context::default();
        for (label, text, remote) in [
            ("URL", "http://127.0.0.1:20343/mcp", false),
            ("Docs link", "http://127.0.0.1:20343/mcp/docs", false),
            ("URL", "https://example.invalid/mcp", true),
            (
                "URL",
                "https://test.trycloudflare.com/s/dummy-private-link/mcp",
                true,
            ),
        ] {
            let out = ctx.run_ui(Default::default(), |_| {
                panel.copy(&ctx, text.to_owned(), remote, label);
            });
            assert_eq!(
                out.platform_output.commands,
                [egui::OutputCommand::CopyText(text.to_owned())]
            );
            assert_eq!(
                panel.notes[remote as usize],
                Some(Ok(format!("{label} copied")))
            );
            out.drop_without_applying_deltas();
        }
    }

    #[test]
    fn panel_preserves_actions_in_narrow_layouts() {
        for (w, h, helper) in [
            (258, 574, true),
            (360, 716, false),
            (540, 480, true),
            (700, 650, true),
        ] {
            let ctx = egui::Context::default();
            if w == 360 || w == 700 {
                theme::apply(&ctx)
            } else {
                theme::apply_light(&ctx)
            }
            let mut panel = Panel {
                open: true,
                port: Some(20343),
                owner: true,
                has_helper: helper,
                auto: w == 700,
                ..Default::default()
            };
            let size = Vec2::new(w as f32, h as f32);
            let mut labels = Vec::new();
            for n in 0..5 {
                let out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        time: Some(n as f64 * 0.15),
                        ..Default::default()
                    },
                    |_ui| panel.show(&ctx, true),
                );
                if n == 4 {
                    for s in &out.shapes {
                        if let egui::Shape::Text(t) = &s.shape {
                            labels.push((
                                t.galley.text().to_string(),
                                egui::Rect::from_min_size(t.pos, t.galley.size()),
                            ));
                        }
                    }
                }
                out.drop_without_applying_deltas();
            }
            assert!(labels.iter().any(|(s, _)| s == "Copy URL"), "{labels:?}");
            assert_eq!(
                labels.iter().any(|(s, _)| s == "Start temporary tunnel"),
                helper
            );
            for (label, r) in labels {
                assert!(
                    r.left() >= 0. && r.right() <= size.x && r.top() >= 0. && r.bottom() <= size.y,
                    "{size:?}: {label} at {r:?}"
                );
            }
        }
    }

    #[test]
    fn only_newer_stable_releases_prompt() {
        for tag in ["v0.4.0", "v0.5.0", "v0.6.0-rc.1"] {
            assert_eq!(latest(&json!({"tag_name":tag}).to_string()).unwrap(), None)
        }
        assert_eq!(
            latest(r#"{"tag_name":"v0.10.0"}"#).unwrap().unwrap().minor,
            10
        );
        assert!(latest(r#"{"tag_name":"v0.6.0","draft":true}"#)
            .unwrap()
            .is_none());
        assert!(latest(r#"{"tag_name":"v0.6.0","prerelease":true}"#)
            .unwrap()
            .is_none());
        assert!(latest(r#"{"tag_name":"v1.0.0/other"}"#).is_err());
        assert!(latest("{}").is_err());
    }
}
