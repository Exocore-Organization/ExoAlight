//! Select a surface-capable device before loading project textures. Keep the
//! graphics startup marker separate from project and session recovery.
use super::*;
use eframe::wgpu::{self, Backends, DeviceType, Limits};
use std::{fs, sync::Arc};

#[cfg(any(target_os = "android", test))]
fn android_backends(vulkan: bool, gles: bool, constrained: bool) -> Backends {
    if !vulkan && !gles {
        Backends::empty()
    } else if !vulkan || (gles && constrained) {
        Backends::GL
    } else if gles {
        Backends::VULKAN | Backends::GL
    } else {
        Backends::VULKAN
    }
}

// A crash in a native driver can abort the process before Rust gets an error.
// Hold a non-blocking lock so another live window isn't mistaken for a crash.
struct Watch {
    _lock: fs::File,
    marker: PathBuf,
}
impl Watch {
    fn open(dir: &std::path::Path) -> Option<Self> {
        fs::create_dir_all(dir).ok()?;
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(".graphics-lock"))
            .ok()?;
        file.try_lock().ok()?;
        Some(Self {
            _lock: file,
            marker: dir.join(".graphics-startup"),
        })
    }

    fn recovery(&self) -> bool {
        self.marker.is_dir()
    }

    fn set(&self, pending: bool) {
        // Never truncate a user file or follow a symlink in the project directory.
        if pending {
            let _ = fs::create_dir(&self.marker);
        } else {
            let _ = fs::remove_dir(&self.marker);
        }
    }
}

fn limits(available: &Limits) -> Limits {
    // The editor draws a textured 2D mesh. It needs neither compute shaders
    // nor storage buffers. Keep enough resolution for the actual display.
    Limits {
        max_texture_dimension_2d: available.max_texture_dimension_2d.clamp(2048, 8192),
        ..Limits::downlevel_webgl2_defaults()
    }
}

fn rank(kind: DeviceType, backend: wgpu::Backend, low_power: bool) -> (u8, bool) {
    let tier = match kind {
        DeviceType::IntegratedGpu if low_power => 0,
        DeviceType::DiscreteGpu if !low_power => 0,
        DeviceType::IntegratedGpu | DeviceType::DiscreteGpu => 1,
        DeviceType::Cpu => 3,
        _ => 2,
    };
    (tier, backend == wgpu::Backend::Gl)
}

fn configure(options: &mut eframe::NativeOptions, backends: Backends, constrained: bool) {
    let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
    else {
        return;
    };
    setup.instance_descriptor.backends = backends;
    let low_power = constrained
        || cfg!(target_os = "android")
        || setup.power_preference == wgpu::PowerPreference::LowPower;
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        adapters
            .iter()
            .filter(|adapter| {
                let available = adapter.limits();
                limits(&available).check_limits(&available)
                    && surface.is_none_or(|s| {
                        adapter.is_surface_supported(s)
                            && !s.get_capabilities(adapter).formats.is_empty()
                    })
            })
            .min_by_key(|adapter| {
                let info = adapter.get_info();
                rank(info.device_type, info.backend, low_power)
            })
            .cloned()
            .ok_or_else(|| format!("No compatible graphics adapter for {backends:?}"))
    }));
    setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
        label: Some("ExoAlight"),
        required_limits: limits(&adapter.limits()),
        memory_hints: if constrained || cfg!(target_os = "android") {
            wgpu::MemoryHints::MemoryUsage
        } else {
            wgpu::MemoryHints::Performance
        },
        ..Default::default()
    });
}

pub(crate) fn run(
    reused_port: Option<u16>,
    owner: bool,
    #[cfg(target_os = "android")] activity: android_activity::AndroidApp,
) -> eframe::Result<()> {
    #[cfg(target_os = "android")]
    let (dir, normal, constrained) = {
        let (vk, gl, low) = crate::android::graphics_profile();
        let compatible = android_backends(vk, gl, low);
        if compatible.is_empty() {
            return Err(eframe::Error::AppCreation(
                "Device needs OpenGL ES 3 or Vulkan 1.1".into(),
            ));
        }
        (
            activity
                .internal_data_path()
                .unwrap_or_else(std::env::temp_dir),
            compatible,
            low,
        )
    };
    #[cfg(not(target_os = "android"))]
    let (dir, normal, constrained) = (
        crate::server::projects_dir(),
        if cfg!(target_os = "macos") {
            Backends::METAL
        } else if cfg!(windows) {
            Backends::DX12 | Backends::GL
        } else {
            Backends::VULKAN | Backends::GL
        },
        std::thread::available_parallelism().is_ok_and(|n| n.get() <= 2),
    );
    let watch = Watch::open(&dir).map(Arc::new);
    let can_retry = normal.contains(Backends::GL) && normal != Backends::GL;
    let recovery = can_retry && watch.as_ref().is_some_and(|w| w.recovery());
    let mut backends = if recovery { Backends::GL } else { normal };
    #[cfg(not(target_os = "android"))]
    let forced = Backends::from_env().filter(|b| !b.is_empty());
    #[cfg(target_os = "android")]
    let forced: Option<Backends> = None;
    if let Some(b) = forced {
        backends = b;
    }
    let created = std::cell::Cell::new(false);
    loop {
        let mut options = eframe::NativeOptions {
            #[cfg(target_os = "android")]
            android_app: Some(activity.clone()),
            renderer: eframe::Renderer::Wgpu,
            viewport: egui::ViewportBuilder::default()
                .with_title("ExoAlight")
                .with_app_id("ExoAlight")
                .with_icon(widgets::launcher_icon())
                .with_inner_size([1440.0, 900.0])
                .with_min_inner_size([280.0, 420.0]),
            ..Default::default()
        };
        configure(&mut options, backends, constrained);
        let safe = backends == Backends::GL && can_retry && forced.is_none();
        let initialized = &created;
        let guard = watch.clone().filter(|_| can_retry && forced.is_none());
        if let Some(w) = &guard {
            // On failure during recovery, don't get trapped in a GL crash loop.
            w.set(!safe);
        }
        let result = eframe::run_native(
            "ExoAlight",
            options,
            Box::new(move |cc| {
                initialized.set(true);
                let mut app = Box::<MotionApp>::default();
                let info = cc.wgpu_render_state.as_ref().map(|s| s.adapter.get_info());
                let cpu = info
                    .as_ref()
                    .is_some_and(|i| i.device_type == DeviceType::Cpu);
                let backend = info.map_or("Graphics", |i| {
                    eprintln!(
                        "ExoAlight graphics: {:?} {:?} {}",
                        i.backend, i.device_type, i.name
                    );
                    match i.backend {
                        wgpu::Backend::Gl if cfg!(target_os = "android") => "OpenGL ES",
                        wgpu::Backend::Gl => "OpenGL",
                        wgpu::Backend::Vulkan => "Vulkan",
                        wgpu::Backend::Metal => "Metal",
                        wgpu::Backend::Dx12 => "DirectX 12",
                        _ => "Graphics",
                    }
                });
                app.startup = Some(Loading {
                    watch: guard,
                    safe,
                    owner,
                    backend,
                    stage: 0,
                    last_frame: None,
                    workspace: None,
                });
                app.low_quality_preview = constrained || cpu;
                app.remote.reused_port = reused_port;
                Ok(app)
            }),
        );
        // winit reuses its event loop. Never restart an editor that already
        // opened, and never override an explicit desktop backend selection.
        if matches!(&result, Err(eframe::Error::Wgpu(_)))
            && can_retry
            && !safe
            && forced.is_none()
            && !created.get()
        {
            eprintln!("Graphics initialization failed ({result:?}). Retrying with OpenGL.");
            backends = Backends::GL;
            continue;
        }
        if !created.get() && can_retry && forced.is_none() {
            if let Some(w) = &watch {
                w.set(false);
            }
        }
        return result;
    }
}

struct Workspace {
    #[cfg(target_os = "android")]
    resume: Option<session::Resume>,
    library: Option<Result<serde_json::Value, String>>,
}

impl Workspace {
    fn read() -> Self {
        #[cfg(target_os = "android")]
        let resume = session::Resume::read();
        #[cfg(target_os = "android")]
        let editor = resume.as_ref().is_some_and(|s| s.has_project());
        #[cfg(not(target_os = "android"))]
        let editor = false;
        Self {
            #[cfg(target_os = "android")]
            resume,
            library: (!editor).then(crate::server::ui_projects),
        }
    }

    fn install(self, app: &mut MotionApp, _ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        app.apply_session(_ctx, self.resume);
        match self.library {
            Some(Ok(data)) => app.apply_library(data),
            Some(Err(error)) => {
                app.projects_loaded = true;
                app.status = format!("Could not list projects. {error}");
            }
            None => (),
        }
    }
}

pub(super) struct Loading {
    watch: Option<Arc<Watch>>,
    safe: bool,
    owner: bool,
    backend: &'static str,
    stage: u8,
    last_frame: Option<u64>,
    workspace: Option<std::sync::mpsc::Receiver<Workspace>>,
}

impl Loading {
    pub(super) fn advance(&mut self, app: &mut MotionApp, ui: &mut egui::Ui) -> bool {
        let ctx = ui.ctx();
        let nr = ctx.cumulative_frame_nr();
        let label = match self.stage {
            0 if self.safe => "Recovery mode",
            0 => "Starting graphics",
            1 => "Loading settings",
            2 => "Opening workspace",
            _ => "Starting editor",
        };
        let rect = ui.max_rect();
        let center = rect.center();
        let painter = ui.painter();
        painter.rect_filled(rect, 0., Color32::from_rgb(17, 24, 50));
        widgets::paint_icon(
            painter,
            widgets::Icon::Brand,
            egui::Rect::from_center_size(center - egui::vec2(0., 53.), Vec2::splat(76.)),
            Color32::WHITE,
        );
        painter.text(
            center + egui::vec2(0., 13.),
            egui::Align2::CENTER_CENTER,
            "ExoAlight",
            egui::FontId::proportional(26.),
            Color32::WHITE,
        );
        painter.text(
            center + egui::vec2(0., 49.),
            egui::Align2::CENTER_CENTER,
            format!("{label}  ·  {}", self.backend),
            egui::FontId::proportional(13.),
            Color32::from_rgb(186, 198, 224),
        );
        let bar = egui::Rect::from_center_size(center + egui::vec2(0., 78.), egui::vec2(192., 4.));
        painter.rect_filled(bar, 2., Color32::from_rgb(47, 57, 88));
        painter.rect_filled(
            egui::Rect::from_min_size(
                bar.min,
                egui::vec2(bar.width() * (self.stage + 1) as f32 / 4., bar.height()),
            ),
            2.,
            Color32::from_rgb(0, 236, 186),
        );
        if self.stage == 2 && !app.feed.reduced {
            let phase = ctx.input(|i| (i.time * 1.4).fract()) as f32;
            let x = egui::lerp(bar.left()..=bar.left() + bar.width() * 0.75, phase);
            painter.circle_filled(egui::pos2(x, bar.center().y), 2.0, Color32::WHITE);
        }
        if self.last_frame.replace(nr) == Some(nr) {
            return false;
        }
        match self.stage {
            0 => (), // Let the first frame present before reading the project.
            1 => {
                if let Some(w) = self.watch.take() {
                    w.set(self.safe);
                }
                theme::apply(ctx);
                app.load_preferences();
                app.apply_theme(ctx);
                let (send, recv) = std::sync::mpsc::sync_channel(1);
                let wake = ctx.clone();
                let job = std::thread::Builder::new()
                    .name("exo-workspace".into())
                    .spawn(move || {
                        let _ = send.send(Workspace::read());
                        wake.request_repaint();
                    });
                if job.is_ok() {
                    self.workspace = Some(recv);
                }
            }
            2 => {
                use std::sync::mpsc::TryRecvError;
                match &self.workspace {
                    Some(rx) => match rx.try_recv() {
                        Err(TryRecvError::Empty) => {
                            ctx.request_repaint_after(std::time::Duration::from_millis(
                                if app.feed.reduced { 150 } else { 33 },
                            ));
                            return false;
                        }
                        Err(TryRecvError::Disconnected) => {
                            app.status = "Could not resume the previous session".into();
                        }
                        Ok(workspace) => workspace.install(app, ctx),
                    },
                    None => Workspace::read().install(app, ctx),
                }
            }
            _ => {
                let port = if self.owner {
                    crate::server::configured_port().ok()
                } else {
                    app.remote.reused_port
                };
                app.connections.start(ctx, port, self.owner);
                app.previous_frame = Instant::now();
                ctx.request_repaint();
                return true;
            }
        }
        ctx.request_repaint();
        self.stage += 1;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_uses_the_report_before_driver_loading() {
        assert!(android_backends(false, false, false).is_empty());
        assert_eq!(android_backends(false, true, false), Backends::GL);
        assert_eq!(android_backends(true, true, true), Backends::GL);
        assert_eq!(android_backends(true, false, true), Backends::VULKAN);
        assert_eq!(
            android_backends(true, true, false),
            Backends::GL | Backends::VULKAN
        );
    }

    #[test]
    fn modest_texture_limits_and_hardware_are_preferred_to_cpu() {
        let mut caps = Limits::downlevel_webgl2_defaults();
        caps.max_texture_dimension_2d = 4096;
        assert!(limits(&caps).check_limits(&caps));
        caps.max_texture_dimension_2d = 1024;
        assert!(!limits(&caps).check_limits(&caps));
        assert!(
            rank(DeviceType::IntegratedGpu, wgpu::Backend::Gl, false)
                < rank(DeviceType::Cpu, wgpu::Backend::Vulkan, false)
        );
        assert!(
            rank(DeviceType::IntegratedGpu, wgpu::Backend::Vulkan, true)
                < rank(DeviceType::DiscreteGpu, wgpu::Backend::Vulkan, true)
        );
    }

    #[test]
    fn incomplete_boot_is_distinct_from_a_second_window() {
        let dir = tempfile::tempdir().unwrap();
        let first = Watch::open(dir.path()).unwrap();
        assert!(!first.recovery());
        first.set(true);
        assert!(Watch::open(dir.path()).is_none());
        drop(first);
        let retry = Watch::open(dir.path()).unwrap();
        assert!(retry.recovery());
        retry.set(false);
        drop(retry);
        assert!(!Watch::open(dir.path()).unwrap().recovery());
    }

    #[test]
    fn loading_paints_before_restoring_an_isolated_workspace() {
        crate::server::with_temporary_library(|| {
            let dir = crate::server::projects_dir();
            for (w, h) in [(320, 640), (1280, 720)] {
                let ctx = egui::Context::default();
                let mut app = MotionApp::default();
                let watch = Arc::new(Watch::open(&dir).unwrap());
                watch.set(true);
                let mut loading = Loading {
                    watch: Some(watch.clone()),
                    safe: false,
                    owner: false,
                    backend: "OpenGL",
                    stage: 0,
                    last_frame: None,
                    workspace: None,
                };
                let started = Instant::now();
                while loading.stage < 3 {
                    let before = loading.stage;
                    let out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(w as f32, h as f32),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            if loading.stage < 3 {
                                assert!(!loading.advance(&mut app, ui));
                            }
                        },
                    );
                    assert!(!out.shapes.is_empty());
                    if before == 0 {
                        assert!(watch.recovery());
                        assert!(app.preferences.is_none() && !app.projects_loaded);
                        if let Some(folder) = std::env::var_os("EXOALIGHT_SPLASH_REVIEW") {
                            let textures = out
                                .textures_delta
                                .set
                                .iter()
                                .filter_map(|(id, deltas)| {
                                    let delta = deltas.first()?;
                                    let egui::ImageData::Color(src) = &delta.image;
                                    Some((*id, src.clone()))
                                })
                                .collect();
                            let mut image = image::RgbaImage::new(w, h);
                            let items = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
                            exoalight_raster::compose(
                                &mut image,
                                [0, 0, 0, 255],
                                &items,
                                &textures,
                            )
                            .unwrap();
                            image
                                .save(PathBuf::from(folder).join(format!("splash-{w}.png")))
                                .unwrap();
                        }
                    }
                    out.drop_without_applying_deltas();
                    assert!(started.elapsed().as_secs() < 10);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                assert!(app.preferences.is_some() && app.projects_loaded);
                assert!(!watch.recovery());
            }
        });
    }

    #[test]
    #[ignore = "requires a local GPU or software graphics driver"]
    fn renderer_initializes_on_selected_driver() {
        pollster::block_on(async {
            let mut options = eframe::NativeOptions::default();
            configure(
                &mut options,
                Backends::from_env().unwrap_or(Backends::GL | Backends::VULKAN),
                true,
            );
            let config = &options.wgpu_options;
            let instance = config.wgpu_setup.new_instance().await;
            let state =
                eframe::egui_wgpu::RenderState::create(config, &instance, None, Default::default())
                    .await
                    .unwrap();
            let info = state.adapter.get_info();
            eprintln!(
                "Tested {:?} {:?} {}",
                info.backend, info.device_type, info.name
            );
            assert!(state.device.limits().max_texture_dimension_2d >= 2048);
        });
    }
}
