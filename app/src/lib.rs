mod app;
mod inspector;
mod state;
mod theme;
mod timeline;
mod viewport;
mod widgets;

#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
pub mod server;

#[cfg(not(target_arch = "wasm32"))]
pub fn run_native() -> Result<(), Box<dyn std::error::Error>> {
    let (_, server) = server::start_for_native()?;
    app::run_native()?;
    drop(server);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_server() -> std::io::Result<()> {
    server::run()
}
