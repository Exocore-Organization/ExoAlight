"""Render all launcher assets from the ExoAlight SVG. Requires PyGObject, librsvg and Pillow."""
from io import BytesIO
from pathlib import Path
from xml.etree import ElementTree as ET
import gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf
from PIL import Image

root = Path(__file__).resolve().parents[1]
brand = root / "app/assets/brand"
res = root / "packaging/android/res"
svg = ET.parse(brand / "exoalight.svg").getroot()


def render(size):
    loader = GdkPixbuf.PixbufLoader.new_with_type("svg")
    loader.set_size(size, size)
    loader.write(ET.tostring(svg))
    loader.close()
    return Image.open(BytesIO(loader.get_pixbuf().save_to_bufferv("png", [], [])[1])).convert("RGBA")


def write(image, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    output = BytesIO()
    image.save(output, format="PNG", optimize=True)
    if not path.exists() or path.read_bytes() != output.getvalue():
        path.write_bytes(output.getvalue())


icon = render(1024)
write(icon, brand / "exoalight.png")
write(render(128), brand / "window.png")
# Keep small launcher icons sharp even when the system has no SVG loader.
for size in (16, 22, 24, 32, 48, 64, 96, 192, 256, 512):
    write(icon.resize((size, size), Image.Resampling.LANCZOS),
          root / f"packaging/linux/icons/{size}.png")
sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
ico = brand / "exoalight.ico"
data = BytesIO()
icon.save(data, format="ICO", sizes=[(s, s) for s in sizes])
if not ico.exists() or ico.read_bytes() != data.getvalue():
    ico.write_bytes(data.getvalue())
# The system masks adaptive icons. Keep the glyph inside the 66dp safe circle.
svg.remove(svg.find("./*[@id='tile']"))
svg.set("viewBox", "-123 -112 736 736")
for dpi, scale in (("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4)):
    write(icon.resize((int(48 * scale),) * 2, Image.Resampling.LANCZOS),
          res / f"mipmap-{dpi}/ic_launcher.png")
    write(render(int(108 * scale)), res / f"drawable-{dpi}/ic_foreground.png")
