#!/usr/bin/env python3
"""EVA's mark: 1 frame of the hero video (site/public/hero/eva.mp4) as a cutout, and the site's
logo assets from that cutout.

    python3 scripts/eva_mark.py cut [seconds]   # default 4.0 (frame F4)
    python3 scripts/eva_mark.py assets

cut: renders the frame again, lossless and without dust, into site/brand/eva/:
  frame.png         the full 960x960 frame, paper background
  frame@4x.png      same, 4x nearest neighbor
  cutout@4x.png     the star only, transparent outside, 4x nearest neighbor: refine this by hand
  mask@4x.png       the cutout's alpha as black and white

assets: reads MARK_SOURCE (cutout-v1@4x.png: the refined cutout with larger glyph eyes and brighter
accents; cutout@4x.png is the original, its assets in site/brand/eva/v0/) and writes into site/public/:
  eva-mark.png          the star, 144 px tall (the header shows it at 72 px)
  favicon-32.png        the star on paper, 32 px
  favicon.png           64 px
  apple-touch-icon.png  180 px
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import glyph_video as video  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BRAND = ROOT / "site/brand/eva"
PUBLIC = ROOT / "site/public"
SIZE, SECONDS, SCALE = 960, 12.0, 4
# the hero video's flags: --pattern ice --shape astroid --italic 14 --lighting bright --eye-color ink
ITALIC, PATTERN, PALETTE, EYE_COLOR = 14.0, "ice", "ember", "ink"
MARK_HEIGHT, ICON_MARGIN = 144, 0.12
MARK_SOURCE = BRAND / "cutout-v1@4x.png"


def setup() -> None:
    video.LIGHTING = "bright"
    eyes, video.RING = np.array(video.PATTERNS[PATTERN][0]) * 0.4, video.PATTERNS[PATTERN][1]
    video.STAR = video.astroid(ITALIC)
    # same shear as glyph_video.main: upper eyes move right
    video.EYES = eyes + np.stack([-np.tan(np.radians(ITALIC)) * eyes[:, 1], np.zeros(len(eyes))], axis=-1)


def render(seconds: float) -> tuple[np.ndarray, np.ndarray]:
    """The frame as RGB, and per cell: True where a glyph shows (the star as seen, eyes included)."""
    cols = rows = SIZE // video.CELL
    pose = video.pose_at("eva", seconds / SECONDS, SECONDS)
    body, eyes = video.light(cols, rows, pose)
    frame = video.draw(body, eyes, video.glyph_atlas(), PALETTE, EYE_COLOR)
    paper = np.array(video.PALETTES[PALETTE][2], dtype=int)
    ink = np.abs(frame.astype(int) - paper).max(axis=-1) > 0
    covered = ink.reshape(rows, video.CELL, cols, video.CELL).any(axis=(1, 3))

    return frame, filled(covered)


def filled(cells: np.ndarray) -> np.ndarray:
    """CELLS with every hole closed: a cell stays out only if the border reaches it."""
    outside = np.zeros_like(cells)

    outside[0, :], outside[-1, :], outside[:, 0], outside[:, -1] = (~cells[0, :], ~cells[-1, :], ~cells[:, 0], ~cells[:, -1])

    while True:
        grown = outside.copy()
        grown[1:, :] |= outside[:-1, :]
        grown[:-1, :] |= outside[1:, :]
        grown[:, 1:] |= outside[:, :-1]
        grown[:, :-1] |= outside[:, 1:]
        grown &= ~cells

        if (grown == outside).all():
            return ~outside

        outside = grown


def nearest(image: Image.Image) -> Image.Image:
    return image.resize((image.width * SCALE, image.height * SCALE), Image.NEAREST)


def cut(seconds: float) -> None:
    setup()
    frame, covered = render(seconds)
    alpha = np.kron(covered, np.ones((video.CELL, video.CELL), dtype=bool))
    ys, xs = np.nonzero(alpha)
    # 1 cell of margin around the star
    top, left = ys.min() - video.CELL, xs.min() - video.CELL
    bottom, right = ys.max() + 1 + video.CELL, xs.max() + 1 + video.CELL
    rgba = np.dstack([frame, alpha.astype(np.uint8) * 255])[top:bottom, left:right]

    BRAND.mkdir(parents=True, exist_ok=True)
    Image.fromarray(frame).save(BRAND / "frame.png")
    nearest(Image.fromarray(frame)).save(BRAND / "frame@4x.png")
    nearest(Image.fromarray(rgba, "RGBA")).save(BRAND / "cutout@4x.png")
    nearest(Image.fromarray(rgba[..., 3])).save(BRAND / "mask@4x.png")
    print(f"{BRAND}: star {right - left}x{bottom - top} px, x{SCALE}")


def trimmed(cutout: Image.Image) -> Image.Image:
    return cutout.crop(cutout.getchannel("A").getbbox())


def shrink(image: Image.Image, width: int, height: int) -> Image.Image:
    """Premultiplied, so transparent pixels never darken the edge."""
    premultiplied = image.convert("RGBa").resize((width, height), Image.LANCZOS, reducing_gap=3.0)

    return premultiplied.convert("RGBA")


def icon(star: Image.Image, size: int) -> Image.Image:
    paper = tuple(int(channel) for channel in video.PALETTES[PALETTE][2])
    side = round(max(star.size) * (1 + 2 * ICON_MARGIN))
    canvas = Image.new("RGBA", (side, side), paper + (255,))

    canvas.alpha_composite(star, ((side - star.width) // 2, (side - star.height) // 2))

    return shrink(canvas, size, size).convert("RGB")


def assets() -> None:
    star = trimmed(Image.open(MARK_SOURCE).convert("RGBA"))
    width = round(star.width * MARK_HEIGHT / star.height)

    shrink(star, width, MARK_HEIGHT).save(PUBLIC / "eva-mark.png", optimize=True)

    for size, name in ((32, "favicon-32.png"), (64, "favicon.png"), (180, "apple-touch-icon.png")):
        icon(star, size).save(PUBLIC / name, optimize=True)

    print(f"eva-mark.png {width}x{MARK_HEIGHT}, favicons 32 64 180")


def main() -> None:
    command = sys.argv[1] if len(sys.argv) > 1 else ""

    if command == "cut":
        cut(float(sys.argv[2]) if len(sys.argv) > 2 else 4.0)
    elif command == "assets":
        assets()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
