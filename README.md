# ExoAlight

ExoAlight is an open-source motion editor built with Rust and egui. This
repository contains the Rust workspace for the native editor, its WebAssembly
frontend, shared project types, and command-line tools.

The native editor and browser editor share the same Rust UI. The browser build
renders to WebGL through eframe and is served locally by the app. Its small
HTML bootstrap is embedded in the Rust server; generated JavaScript and
WebAssembly files are built locally and are not tracked in this repository.

## Features

- Responsive Home, Projects, Templates, and Tutorials screens.
- Native desktop editor and browser-based WebAssembly editor.
- Light, Dark, and System appearance modes.
- Project creation, import, local project library, and project editing.
- Local HTTP and MCP server for project and editor tools.
- Inter, JetBrains Mono, and other bundled assets with their own license files.

Some capabilities remain in progress, including full effect rendering,
video/audio decoding and playback, and encoded video export.

## Requirements

- Rust 1.95 or newer.
- For the browser build: the `wasm32-unknown-unknown` Rust target and
  `wasm-bindgen` CLI.

## Run the native app

From this directory:

```sh
cargo run
```

The native app also starts or reuses the local browser/MCP server.

## Run the browser app

Build the WebAssembly package and start the local server:

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-web.sh
cargo run -- server
```

Open <http://127.0.0.1:20343/> in a browser. The build script generates local
assets under `app/web/`; that directory is git-ignored. The server binds to
loopback (`127.0.0.1`) only.

## Workspace

- `app/` — native and WebAssembly editor, local server, and web loader.
- `shared/` — shared project and data types.
- `tools/` — command-line tools.

## Development checks

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
```

## Contributing and security

Please read [POLICY.md](POLICY.md) before opening issues or contributing.
Do not post credentials, private project files, or unpatched vulnerability
details in public issues.

## License

The Rust workspace is licensed under the [MIT License](LICENSE). Bundled fonts
and other third-party assets remain under their respective licenses; see the
license files alongside those assets.
