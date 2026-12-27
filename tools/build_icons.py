#!/usr/bin/env python3
"""从 assets/brand 的 SVG 生成 macOS .icns 和 Windows .ico。

只在改图标时运行，需要 macOS、Google Chrome 和 ffmpeg：
    python3 tools/build_icons.py
"""

import struct
import subprocess
import tempfile
from pathlib import Path

BRAND = Path(__file__).resolve().parent.parent / "assets" / "brand"
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
# 不超过这个尺寸时改用笔画更粗的小尺寸版
SMALL = 32
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def run(*args):
    return subprocess.run([str(a) for a in args], check=True, capture_output=True).stdout


def render(svg: Path, out: Path, tmp: Path):
    """用浏览器渲染成 1024 透明底 PNG，模糊滤镜的效果与原图一致。"""
    page = tmp / "page.html"
    page.write_text(
        f'<style>*{{margin:0}}img{{display:block}}</style><img src="{svg.as_uri()}" width=1024 height=1024>'
    )
    subprocess.run(
        [CHROME, "--headless=new", f"--user-data-dir={tmp / 'chrome'}", "--no-first-run",
         "--hide-scrollbars", "--allow-file-access-from-files", "--window-size=1024,1024",
         "--force-device-scale-factor=1", "--default-background-color=00000000",
         f"--screenshot={out}", page.as_uri()],
        check=True, capture_output=True, timeout=30,
    )


def resize(src: Path, size: int, out: Path):
    run("sips", "-z", size, size, src, "--out", out)


def bmp_entry(png: Path, size: int) -> bytes:
    """ICO 里的 32 位 BMP：像素自下而上，后面跟一张透明掩码。"""
    raw = run("ffmpeg", "-v", "error", "-i", png, "-f", "rawvideo", "-pix_fmt", "bgra", "-")
    stride = size * 4
    rows = [raw[y * stride:(y + 1) * stride] for y in range(size)]
    mask_stride = (size + 31) // 32 * 4
    mask = bytearray()
    for row in reversed(rows):
        line = bytearray(mask_stride)
        for x in range(size):
            if row[x * 4 + 3] == 0:
                line[x // 8] |= 0x80 >> (x % 8)
        mask += line
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    return header + b"".join(reversed(rows)) + bytes(mask)


def write_ico(pngs: dict[int, Path], out: Path):
    images = [
        (size, png.read_bytes() if size == 256 else bmp_entry(png, size))
        for size, png in sorted(pngs.items())
    ]
    offset = 6 + 16 * len(images)
    head, body = struct.pack("<HHH", 0, 1, len(images)), b""
    for size, data in images:
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
        body += data
    out.write_bytes(head + body)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        for name in ("logo", "logo-small", "icon-macos", "icon-macos-small"):
            render(BRAND / f"{name}.svg", tmp / f"{name}.png", tmp)

        iconset = tmp / "xhot-todo.iconset"
        iconset.mkdir()
        for point in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                size = point * scale
                src = "icon-macos-small" if size <= SMALL else "icon-macos"
                suffix = "@2x" if scale == 2 else ""
                resize(tmp / f"{src}.png", size, iconset / f"icon_{point}x{point}{suffix}.png")
        run("iconutil", "-c", "icns", iconset, "-o", BRAND / "xhot-todo.icns")

        pngs = {}
        for size in ICO_SIZES:
            pngs[size] = tmp / f"ico_{size}.png"
            resize(tmp / f"{'logo-small' if size <= SMALL else 'logo'}.png", size, pngs[size])
        write_ico(pngs, BRAND / "xhot-todo.ico")
        resize(tmp / "logo.png", 512, BRAND / "logo.png")


if __name__ == "__main__":
    main()
