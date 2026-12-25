"""Verify desktop and mobile icon resources before packaging."""
from pathlib import Path
from xml.etree import ElementTree
from PIL import Image

root = Path(__file__).resolve().parents[1]
brand = root / "app/assets/brand"
android = root / "packaging/android"
for xml in [brand / "exoalight.svg", *android.rglob("*.xml")]:
    ElementTree.parse(xml)
for size, file in [(128, "window.png"), (1024, "exoalight.png")]:
    icon = Image.open(brand / file)
    assert icon.size == (size, size) and icon.mode == "RGBA"
    assert icon.getpixel((0, 0))[3] == 0 and icon.getpixel((size//2, size//2))[3] == 255
ico = Image.open(brand / "exoalight.ico").ico
for size in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256):
    assert (size, size) in ico.sizes()
    ico.getimage((size, size)).load()
for dpi, scale in (("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4)):
    icon = Image.open(android / f"res/mipmap-{dpi}/ic_launcher.png")
    assert icon.size == (int(48 * scale),) * 2
    mark = Image.open(android / f"res/drawable-{dpi}/ic_foreground.png")
    assert mark.size == (int(108 * scale),) * 2
    alpha = mark.getchannel("A")
    center = mark.width / 2
    radius = max(((x + .5 - center)**2 + (y + .5 - center)**2)**.5 / scale
                 for y in range(mark.height) for x in range(mark.width) if alpha.getpixel((x, y)) > 0)
    assert 26 < radius < 33, (dpi, radius)
    print(f"{dpi} foreground extent {radius:.2f} dp")
print("Desktop, ICO and Android assets passed")
