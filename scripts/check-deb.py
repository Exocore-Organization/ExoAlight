"""Exercise application discovery and icon lookup on an isolated, unpacked DEB."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gio, Gtk

with tempfile.TemporaryDirectory() as tmp:
    subprocess.run(["dpkg-deb", "--extract", sys.argv[1], tmp], check=True)
    usr = Path(tmp) / "usr"
    os.environ["PATH"] = str(usr / "bin") + os.pathsep + os.environ["PATH"]
    share = usr / "share"
    entry = share / "applications/ExoAlight.desktop"
    info = Gio.DesktopAppInfo.new_from_filename(str(entry))
    name = info.get_icon().to_string()
    assert name == entry.stem == info.get_startup_wm_class() == "ExoAlight"
    assert info.get_executable() == "exoalight"
    subprocess.run([usr / "bin/exoalight", "--help"], check=True)
    assert (share / f"pixmaps/{name}.png").samefile(
        share / f"icons/hicolor/128x128/apps/{name}.png")
    theme = Gtk.IconTheme.new()
    theme.set_search_path([str(share / "icons"), "/usr/share/icons"])
    theme.set_custom_theme("hicolor")
    for size in (16, 22, 24, 32, 48, 64, 96, 128, 192, 256, 512):
        image = theme.lookup_icon(name, size, Gtk.IconLookupFlags.NO_SVG)
        assert Path(image.get_filename()) == share / f"icons/hicolor/{size}x{size}/apps/{name}.png"
        pixels = image.load_icon()
        assert (pixels.get_width(), pixels.get_height()) == (size, size)
        assert pixels.get_has_alpha()
    print("ExoAlight desktop entry, 11 PNG sizes and pixmaps fallback passed")
