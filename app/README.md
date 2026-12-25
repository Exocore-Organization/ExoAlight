# ExoAlight native editor

Run `cargo run` from the workspace to launch the editor. The same process
runs the loopback MCP API. The UI uses WGPU and native file dialogs.
Save your work and close older instances before switching versions.

## MCP access

Desktop and Android Release use `http://localhost:20343`. Android Debug uses
`http://localhost:20344`. Open the editor before sending a request.

| Request | Purpose |
| --- | --- |
| GET /mcp | API information |
| POST /mcp | MCP JSON-RPC |
| GET /mcp/docs | Workflow guide and tool schemas |
| GET /mcp/tools | JSON tool definitions |
| POST /api/tool | Short form for a tool call |
| GET /api/projects | Library and sync token |
| GET /api/project | Active project and ETag |

For example, inspect the active editor from another terminal.

```sh
curl -sS -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"editor_get","arguments":{}}}' \
  http://localhost:20343/mcp
```

Use HTTP for navigation and live UI commands. Only connect trusted local
clients. The app binds to IPv4 loopback. Set `EXOALIGN_MCP_PORT` before
launching to change the port.

### Temporary remote access

Open the project you want to share, then choose **MCP → Start temporary
tunnel**. Use **Test remote** after the URL appears. Copy the HTTPS endpoint
and put the session token in your trusted client's secret store as a Bearer
credential. The request header is `Authorization: Bearer <token>`.
Keep it out of conversation messages, screenshots and query strings.
Clients need support for JSON responses to HTTP POST requests and custom
authorization headers. This connection does not provide an OAuth login or SSE.

Anyone with those details can see previews and edit the active project.
Use `tools/list` for the remote subset. The local library, imports, disk exports
and file APIs remain on the device. Stop sharing before opening another
project. The tunnel is off by default. **Start a new tunnel each launch**
creates fresh connection details at startup. **Stop tunnel** ends this
session. Uncheck automatic startup to prevent future sessions.

Android uses a foreground service while the app is open and notifications
are enabled. The notification can stop background keep-alive and the tunnel.
Keep the app in the task switcher during editing. Closing the task, losing
network connectivity or Android stopping the process can end a session.

[Packaging details](../docs/cloudflared.md) cover the bundled helper.

### Standard input/output

Build with `cargo build --release`. Configure a client with the absolute
path to `target/release/exoalight` (or `exoalight.exe` on Windows) and the
single argument `mcp-stdio`. Send one JSON-RPC message per line. Use
`resources/list` then `resources/read` to read the guide directly.
Keep that process running when polling an export job.

## Library

The native editor and stdio clients share the project library under
`~/exocore/ExoAlight` or `%USERPROFILE%\exocore\ExoAlight`. To use a
separate library, set both `EXOALIGHT_PROJECTS_DIR` and
`EXOALIGHT_PROJECT_PATH` in all clients. The latter defaults to
`exoalight-active-project.json` in the system temporary directory.
The XML projects and imported asset directories are the durable copies.

## Verification

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo build --release --locked
```
