# ExoAlight Motion Editor

The editor UI is written once in Rust/egui and shared by the native desktop app and browser build. Native uses eframe/wgpu; the browser build uses eframe/Glow with WebGL. The browser build compiles the same Rust UI to WebAssembly. Its minimal HTML canvas loader is embedded in the Rust server, while the generated JavaScript and WebAssembly package is created locally under `app/web/pkg` and is not tracked.

The browser UI adapts to phone-sized viewports with a horizontally scrollable, touch-sized editor toolbar and a full-width inspector sheet; desktop panel layouts remain unchanged.

## Run

From the Rust workspace:

```sh
# Native Rust editor and local Web/MCP server.
cargo run

# Browser and MCP server only.
cargo run -- server
```

For browser mode, first build the WebAssembly package:

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-web.sh
cargo run -- server
```

Then open `http://127.0.0.1:20343/`. `wasm-bindgen` CLI must be installed. The native app starts or reuses the same loopback server and saves project changes to the shared active session. Browser UI edits that session through `/api/project`; native and browser poll and apply changes when their local editor is clean.

## Projects and endpoints

The Rust Projects screen supports creating projects, opening projects from the project library, and importing `.exoalign`/JSON project files. Imported and created projects are saved in the project library and become the active shared project. Set `EXOALIGHT_PROJECTS_DIR` to choose its location; the default is `$XDG_DATA_HOME/exoalight/projects` or `$HOME/.local/share/exoalight/projects`.

Set `EXOALIGHT_PROJECT_PATH` to choose the active shared project file; the default is `${TMPDIR}/exoalight-active-project.json`. Set `EXOALIGN_MCP_PORT` to choose the server port (default `20343`).

- `GET /`: minimal loader for the Rust/WASM editor.
- `/pkg/exoalign_app.js` and `.wasm`: locally generated browser package under `app/web/pkg`.
- `/api/project`: read or save the active shared project.
- `/api/projects`: list the active project and project library.
- `/api/projects/open`, `/api/projects/import`, `POST /api/projects`: switch, import, or create a project.
- `POST /api/tool`: project/layer actions.
- `POST /mcp/` (also `/mcp`): MCP JSON-RPC endpoint.
- `GET /mcp/`: MCP service information; `GET /mcp/tools`: tool schemas.

The server binds to `127.0.0.1` only. Media import and project file dialogs use native dialogs on desktop and browser file dialogs in WebAssembly. Project sync and library switching use the same Rust server APIs from either build.

Video/audio decoding and playback, full effect rendering, encoded video export, and some workflows from the supplied laptop-mode HTML reference remain incomplete. Shared Rust UI code prevents the native and browser editors from diverging, but exact visual comparison against that separate reference and media acceleration have not been verified.

## Build and verification

The app requires Rust 1.95 or newer.

```sh
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo build --release
./scripts/build-web.sh
```
