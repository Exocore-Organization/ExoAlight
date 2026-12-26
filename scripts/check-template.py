"""Check the packaged native editor without launching it or extracting user media."""
from pathlib import Path
import mmap
import sys
import zipfile


# ELF class and e_machine for the little-endian Android and Debian builds.
targets = {
    "arm64-v8a": (2, 183), "arm64": (2, 183),
    "armeabi-v7a": (1, 40), "armhf": (1, 40),
    "x86": (1, 3), "i386": (1, 3),
    "x86_64": (2, 62), "amd64": (2, 62),
}

abi, binary = sys.argv[1:]
assets = Path(__file__).resolve().parents[1] / "app/assets"
with Path(binary).open("rb") as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as editor:
    if (editor[:4] != b"\x7fELF" or editor[5] != 1
            or (editor[4], int.from_bytes(editor[18:20], "little")) != targets[abi]):
        raise SystemExit(f"Wrong editor architecture for {abi}")
    for name in ("magnetic.zip", "magnetic.jpg"):
        data = (assets / name).read_bytes()
        if not data or editor.find(data) < 0:
            raise SystemExit(f"{name} missing or stale in {binary}")

with zipfile.ZipFile(assets / "magnetic.zip") as template:
    files = {f.filename for f in template.infolist() if f.file_size}
    for prefix in ("project.xml", "audio/", "fonts/"):
        if not any(name.startswith(prefix) for name in files):
            raise SystemExit(f"Magnetic is missing {prefix}")
    if template.testzip() is not None:
        raise SystemExit("Damaged Magnetic archive")
print(f"Verified {abi} editor with embedded Magnetic project, audio, font and cover")
