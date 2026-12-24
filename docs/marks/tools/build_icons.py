#!/usr/bin/env python3
"""Make the app icons in packaging/ from the SVGs in docs/marks/assets.

macOS only: `sips` draws the SVGs and `iconutil` packs the .icns, and both come
with the system. The results are committed, so run this only when the logo
changes, after build_vector_assets.py:

    python3 docs/marks/tools/build_icons.py

On Windows, sizes up to 32 pixels use the favicon's simpler two-sheet drawing.

macOS gets no 16 or 32 pixel drawing at all. Since macOS 26 the system shrinks a
.icns icon onto a grey plate when it does not recognise the shape as an app
icon, and at those two sizes it recognises none that this script can draw. With
the sizes left out it scales a larger drawing down, and that has no plate.
"""

from __future__ import annotations

import struct
import subprocess
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
ASSETS = REPO / "docs/marks/assets"
PACKAGING = REPO / "packaging"

VIEW_BOX = 'viewBox="0 0 512 512"'
# Windows and Linux draw no margin of their own, so the big icon loses most of its.
SNUG_ICON = 'viewBox="40 40 432 432"'


def reframed(name: str, view_box: str, folder: Path) -> Path:
    svg = (ASSETS / f"{name}.svg").read_text(encoding="utf-8")
    if VIEW_BOX not in svg:
        raise SystemExit(f"{name}.svg has no {VIEW_BOX}")
    path = folder / f"{name}-{abs(hash(view_box))}.svg"
    path.write_text(svg.replace(VIEW_BOX, view_box), encoding="utf-8")
    return path


def draw(svg: Path, size: int, output: Path) -> Path:
    subprocess.run(
        ["sips", "-s", "format", "png", "-z", str(size), str(size), str(svg), "--out", str(output)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    return output


def build_macos(folder: Path) -> None:
    large = reframed("azdocs-app-icon-light", VIEW_BOX, folder)
    icons = folder / "AppIcon.iconset"
    icons.mkdir()
    for points in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            if points * scale > 32:
                draw(large, points * scale, icons / f"icon_{points}x{points}{suffix}.png")
    subprocess.run(
        ["iconutil", "--convert", "icns", "--output", str(PACKAGING / "macos/AppIcon.icns"), str(icons)],
        check=True,
    )


def build_windows(folder: Path) -> None:
    large = reframed("azdocs-app-icon-light", SNUG_ICON, folder)
    small = reframed("azdocs-favicon", VIEW_BOX, folder)
    # Explorer shows the first one it can use, so the common size leads.
    sizes = (32, 16, 24, 48, 64, 256)
    images = [
        draw(small if size <= 32 else large, size, folder / f"windows-{size}.png").read_bytes()
        for size in sizes
    ]
    offset = 6 + 16 * len(sizes)
    entries = b""
    for size, image in zip(sizes, images):
        # A width or height of 0 means 256.
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset)
        offset += len(image)
    header = struct.pack("<HHH", 0, 1, len(sizes))
    (PACKAGING / "windows/AppIcon.ico").write_bytes(header + entries + b"".join(images))


def build_linux(folder: Path) -> None:
    draw(reframed("azdocs-app-icon-light", SNUG_ICON, folder), 512, PACKAGING / "linux/icon.png")


def main() -> None:
    with tempfile.TemporaryDirectory() as name:
        folder = Path(name)
        build_macos(folder)
        build_windows(folder)
        build_linux(folder)


if __name__ == "__main__":
    main()
