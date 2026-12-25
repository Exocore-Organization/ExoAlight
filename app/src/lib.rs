#[cfg(target_os = "android")]
mod android;
mod animation;
mod app;
mod archive;
mod audio;
mod effect_menu;
mod export;
mod fonts;
mod gallery;
mod inspector;
mod key_editor;
mod media;
mod media_actions;
mod mobile;
mod motion_effects;
mod pixel_effects;
mod preview;
mod rig;
mod shapes;
mod state;
mod text_tool;
mod theme;
mod timeline;
mod vector;
mod viewport;
mod widgets;

pub mod server;

pub fn run_native(
    #[cfg(target_os = "android")] activity: android_activity::AndroidApp,
) -> Result<(), Box<dyn std::error::Error>> {
    // Keep the editor usable when loopback is blocked or another app owns the port.
    let (_listener, reused_port) = match server::start_for_native() {
        Ok((port, None)) => (None, Some(port)),
        Ok((_, listener)) => (listener, None),
        Err(error) => {
            eprintln!("Local MCP API unavailable: {error}. Continuing with the native editor.");
            (None, None)
        }
    };
    app::run_native(
        reused_port,
        _listener.is_some(),
        #[cfg(target_os = "android")]
        activity,
    )?;
    Ok(())
}
