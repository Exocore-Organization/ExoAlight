fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("server") => exoalign_app::run_server().map_err(Into::into),
        Some("help" | "--help" | "-h") => {
            println!("ExoAlight Motion Editor\n\nUsage:\n  cargo run              Launch the native Rust editor\n  cargo run -- server    Launch the browser Rust editor and MCP server");
            Ok(())
        }
        Some(other) => Err(format!("unknown command {other:?}; use `server` or no command").into()),
        None => exoalign_app::run_native(),
    }
}
