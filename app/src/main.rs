fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("mcp-stdio") => exoalight_app::server::run_stdio().map_err(Into::into),
        Some("help" | "--help" | "-h") => {
            println!("ExoAlight Motion Editor\n\nUsage:\n  cargo run                Launch the native editor with the local MCP API\n  cargo run -- mcp-stdio   Serve MCP over standard input and output");
            Ok(())
        }
        Some(other) => {
            Err(format!("unknown command {other:?}; use `--help` to list commands").into())
        }
        None => exoalight_app::run_native(),
    }
}
