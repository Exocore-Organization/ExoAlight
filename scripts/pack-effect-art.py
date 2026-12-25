"""Build the offline WebP catalog from local thumbnails and reference sprites."""
import json
import subprocess
from pathlib import Path
import struct

root = Path(__file__).resolve().parents[1]
source = root.parent / "shared/assets/effects/thumb"


def still(data):
    if data[12:16] != b"VP8X" or not data[20] & 2:
        return data
    pos = 12
    while pos < len(data):
        tag, size = struct.unpack_from("<4sI", data, pos)
        if tag == b"ANMF":
            frame = data[pos + 8:pos + 8 + size]
            # Skip blank lead frames. VP8X is required when alpha is separate.
            dims = frame[6:12]
            if int.from_bytes(dims[:3], "little") > 8:
                body = frame[16:]
                if body.startswith(b"ALPH"):
                    body = b"VP8X" + struct.pack("<II", 10, 16) + dims + body
                return b"RIFF" + struct.pack("<I", len(body) + 4) + b"WEBP" + body
        pos += 8 + size + size % 2
    return data


keys = json.loads((root / "shared/assets/effects/index.json").read_text())
# The reference captures use different sample art than the catalog. Only
# package the visible tile sprites, never the phone chrome or text.
tiles = {
    "brightnesscontrast": ("165220", 52, 208, 160, 160),
    "bumpmap": ("165220", 274, 247, 154, 118),
    "colorbalance": ("165220", 492, 208, 160, 160),
    "temperature": ("165220", 52, 437, 160, 160),
    "colorwheels": ("165220", 272, 437, 160, 160),
    "colorize": ("165220", 492, 437, 160, 160),
    "box": ("165224", 52, 208, 160, 153),
    "cube": ("165224", 272, 208, 160, 153),
    "cylinder": ("165224", 492, 208, 160, 153),
}


def sprite(stamp, x, y, w, h):
    path = next((root.parents[1] / "effects").glob(f"*{stamp}_*.png"))
    return subprocess.check_output([
        "ffmpeg", "-v", "error", "-threads", "1", "-i", str(path),
        "-filter_threads", "1", "-vf", f"crop={w}:{h}:{x}:{y}:exact=1",
        "-frames:v", "1", "-c:v", "libwebp", "-quality", "92", "-f", "webp", "-"
    ])


output = bytearray()
for key in keys:
    art = sprite(*tiles[key]) if key in tiles else still((source / (key + ".webp")).read_bytes())
    output += struct.pack("<HI", len(key.encode()), len(art))
    output += key.encode()
    output += art
(root / "app/assets/effect-art.bin").write_bytes(output)
