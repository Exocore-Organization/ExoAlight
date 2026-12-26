#!/usr/bin/env bash
# Manage projects through the running local editor. Only upload commands read a selected local file.
set -euo pipefail
case "${1:-list}" in
    list|trash|delete|restore|permanent|media|download|upload|soundtrack) ;;
    --help|-h) echo "bash scripts/projects.sh [list | media | upload FILE | soundtrack FILE [FRAME] | download ACTIVE_ID > project.zip | trash | delete ID... | restore ID... | permanent ID]"; exit 0 ;;
    *) echo "Use --help for project commands." >&2; exit 2 ;;
esac
python3 - "$@" <<'PY'
import base64, http.client, json, os, sys, time
op, *ids = sys.argv[1:] or ["list"]
port = int(os.environ.get("EXOALIGN_MCP_PORT", "20343"))

def call(name, args):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=45)
    req = {"jsonrpc":"2.0","method":"tools/call","id":1,"params":{"name":name,"arguments":args}}
    try:
        conn.request("POST", "/mcp", json.dumps(req), {"Content-Type":"application/json"})
        res = conn.getresponse()
        if res.status != 200:
            sys.exit(f"MCP HTTP {res.status}")
        reply = json.load(res)
    except (OSError, ValueError, http.client.HTTPException) as error:
        sys.exit(f"Open ExoAlight with local MCP on port {port}. {error}")
    finally:
        conn.close()
    if "error" in reply:
        sys.exit(reply["error"]["message"])
    result = reply["result"]
    if result.get("isError"):
        sys.exit(result["content"][0]["text"])
    return result["structuredContent"]

if op in ("upload","soundtrack"):
    from pathlib import Path
    if len(ids) != 1 and not (op=="soundtrack" and len(ids)==2 and ids[1].isascii() and ids[1].isdecimal()):
        sys.exit("Use upload FILE or soundtrack FILE [FRAME].")
    path = Path(ids[0])
    mime = {".mp4":"video/mp4", ".m4a":"audio/mp4", ".mp3":"audio/mpeg",
            ".jpg":"image/jpeg", ".jpeg":"image/jpeg", ".png":"image/png",
            ".gif":"image/gif", ".bmp":"image/bmp", ".webp":"image/webp"}.get(path.suffix.lower())
    if not mime or not path.is_file() or (op == "soundtrack" and mime.startswith("image/")):
        sys.exit("Choose a supported local file. Soundtrack accepts MP4, MP3 or M4A.")
    size = path.stat().st_size
    if not 0 < size <= 20*1024*1024:
        sys.exit("Choose a nonempty file up to 20 MiB.")
    if op == "soundtrack":
        project = call("media_list", {})["project_id"]
    args = dict(name=path.name, mime=mime, bytes=size, offset=0)
    with path.open("rb") as src:
        while args["offset"] < size:
            chunk = src.read(min(393216, size - args["offset"]))
            if not chunk:
                sys.exit("Unexpected end of file.")
            result = call("media_upload", dict(args, data_base64=base64.b64encode(chunk).decode("ascii")))
            pos = args["offset"] + len(chunk)
            if result["next_offset"] != pos or result["complete"] != (pos == size):
                sys.exit("Unexpected upload offset.")
            args = dict(upload_id=result["upload_id"],offset=pos)
    print(json.dumps(result, indent=2))
    if op == "soundtrack":
        if not result.get("has_audio"):
            sys.exit("This upload has no audio stream. Check the original and project media.")
        clip = call("audio_track_add", dict(project_id=project, asset_id=result["asset_id"],
                                           name=path.stem, frame=int(ids[1]) if len(ids)>1 else 0))
        print(json.dumps(clip, indent=2))
    sys.exit(0)

if op == "media" and not ids:
    print(json.dumps(call("media_list", {}), indent=2))
    sys.exit(0)

if op == "download" and len(ids) == 1:
    if sys.stdout.isatty():
        sys.exit("Pipe the ZIP to a reader or redirect stdout to a new ZIP file.")
    job = call("project_export", {"project_id":ids[0], "format":"zip"})
    key = {"id":job["id"]}
    released = False
    try:
        while True:
            status = call("export_status", key)
            if status["progress"] == 100:
                break
            time.sleep(0.5)
        offset = 0
        while offset < status["bytes"]:
            part = call("export_download", dict(key, offset=offset, length=393216))
            data = base64.b64decode(part["data_base64"], validate=True)
            end = offset + len(data)
            if (not data or part["offset"] != offset or part["next_offset"] != end
                    or end > status["bytes"] or part["eof"] != (end == status["bytes"])):
                sys.exit("Incomplete ZIP. Retry with a new download.")
            released = part.get("released", False)
            sys.stdout.buffer.write(data)
            offset = end
        sys.stdout.buffer.flush()
    finally:
        if not released:
            call("export_discard", key)
    sys.exit(0)

if op in ("media","download"):
    sys.exit("Use --help for project commands.")
if op in ("list", "trash") and ids or op in ("delete","restore","permanent") and not ids:
    sys.exit("Use --help for project commands.")
if len(ids) != len(set(ids)) or op == "permanent" and len(ids) != 1:
    sys.exit("Use distinct IDs. Permanent deletion accepts exactly one ID.")
section = "projects" if op in ("list","delete") else "trash"
rows = {row["id"]:row for row in call("project_list", {})[section]}
for key in ids or rows:
    if key not in rows:
        sys.exit(f"Missing ID in {section}. Refresh the list.")
    print(key, ascii(rows[key]["title"]))
if not ids:
    if not rows:
        print("Empty")
    sys.exit(0)
args = {"action":{"delete":"trash","restore":"restore","permanent":"delete_permanently"}[op],"ids":ids}
if op in ("delete","permanent"):
    expected = ids[0] if op == "permanent" else "yes"
    prompt = ("Cannot undo. Type the exact project ID" if op == "permanent" else "Move to Trash? Type yes")
    with open("/dev/tty", "r") as terminal:
        print(prompt, file=sys.stderr, flush=True)
        if terminal.readline().strip() != expected:
            sys.exit("Canceled.")
    if op == "permanent":
        args["confirm_id"] = ids[0]
call("project_manage", args)
print("Done", args["action"], len(ids))
PY
