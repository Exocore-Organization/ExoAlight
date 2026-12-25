"""Exercise the Linux release in a private Xvfb display and disposable project."""

import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time

from PIL import Image
from Xlib import X, XK, display
from Xlib.ext import xtest


ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "target/editor-checks"


def run_editor(directory):
    screen = display.Display()
    root = screen.screen().root
    OUTPUT.mkdir(exist_ok=True, parents=True)
    project = directory / "session.exoalign"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(
        os.environ,
        EXOALIGHT_PROJECT_PATH=str(project),
        EXOALIGHT_PROJECTS_DIR=str(directory / "projects"),
        EXOALIGN_MCP_PORT=str(port),
        WINIT_X11_SCALE_FACTOR="1",
        XDG_SESSION_TYPE="x11",
        LP_NUM_THREADS="2",
    )
    env.pop("WAYLAND_DISPLAY", None)
    software_driver = Path("/usr/share/vulkan/icd.d/lvp_icd.json")
    if software_driver.is_file():
        env["VK_DRIVER_FILES"] = str(software_driver)
    proc = subprocess.Popen([ROOT / "target/release/exoalight"], cwd=ROOT, env=env)

    def wait(seconds=1.2):
        screen.sync()
        time.sleep(seconds)
        if proc.poll() is not None:
            raise RuntimeError(f"Editor exited with code {proc.returncode}")

    def capture(name):
        wait()
        pixels = root.get_image(0, 0, 1440, 900, X.ZPixmap, 0xFFFFFFFF)
        image = Image.frombytes("RGB", (1440, 900), pixels.data, "raw", "BGRX")
        image.save(OUTPUT / f"native-{name}.png")
        return image

    def click(x, y):
        xtest.fake_input(screen, X.MotionNotify, x=x, y=y)
        wait(0.35)
        xtest.fake_input(screen, X.ButtonPress, 1)
        wait(0.25)
        xtest.fake_input(screen, X.ButtonRelease, 1)
        wait()

    try:
        for _ in range(100):
            windows = [
                w for w in root.query_tree().children
                if w.get_attributes().map_state == X.IsViewable and w.get_wm_name() == "ExoAlight"
            ]
            if windows:
                break
            wait(0.2)
        assert windows, "No ExoAlight window"
        windows[0].set_input_focus(X.RevertToParent, X.CurrentTime)
        wait()
        capture("home")
        key = screen.keysym_to_keycode(XK.string_to_keysym("n"))
        xtest.fake_input(screen, X.KeyPress, key)
        wait(0.35)
        xtest.fake_input(screen, X.KeyRelease, key)
        for _ in range(8):
            r, g, b = capture("create").getpixel((595, 570))
            if r < 75 and g > 110 and b > 65:
                break
        else:
            raise AssertionError("Create Project dialog did not become visible")
        click(658, 582)
        capture("empty")
        click(1346, 651)
        capture("add")
        click(1113, 86)
        capture("actions")
        click(988, 651)
        image = capture("multi")
        row = (image.getpixel((x, 10)) for x in range(50, 1050))
        assert sum(r < 60 and g > 225 and b > 130 for r, g, b in row) > 900, "Mint header missing"
        layers = json.loads(project.read_text())["metadata"]["exoalign.editor.layers"]
        assert len(layers) == 1 and layers[0]["shape"] == "Circle", "Saved shape mismatch"
        print("Native project creation, add shape, autosave and multi-select passed")
        click(73, 21)  # Close multi-selection
        click(1346, 651)
        click(1225, 86)
        click(988, 651)
        click(625, 736)
        click(1206, 21)
        capture("group")
        layers = json.loads(project.read_text())["metadata"]["exoalign.editor.layers"]
        assert len(layers) == 1 and len(layers[0]["children"]) == 2, "Group missing"
        for route, x, y in (("inline", 1049, 709), ("header", 967, 21), ("inspector", 1193, 210)):
            click(x, y)
            image = capture("edit-" + route)
            # A second cyan track is visible only inside this group.
            r, g, b = image.getpixel((655, 736))
            assert r < 100 and g > 150 and b > 150, f"Edit Group via {route} failed"
            click(100, 21)  # Project breadcrumb
            click(815, 709)
        click(898, 21)
        capture("ungroup")
        layers = json.loads(project.read_text())["metadata"]["exoalign.editor.layers"]
        assert [item["shape"] for item in layers] == ["Rectangle", "Circle"], "Ungroup failed"
        print("Native grouping, three Edit Group routes, breadcrumbs and ungroup passed")
    finally:
        proc.terminate()
        proc.wait(timeout=10)
        screen.close()


if __name__ == "__main__":
    # Keep synthetic keyboard and pointer events off the user's desktop.
    if len(sys.argv) == 1:
        subprocess.run([
            "xvfb-run", "-a", "-s", "-screen 0 1440x900x24 -nolisten tcp",
            sys.executable, __file__, "--private-display",
        ], check=True)
    elif sys.argv[1:] == ["--private-display"]:
        with tempfile.TemporaryDirectory(prefix="exo-native-qa-") as tmp:
            run_editor(Path(tmp))
