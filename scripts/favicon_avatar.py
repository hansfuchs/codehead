#!/usr/bin/env python3
"""The favicon: 1 avatar (7x4 braille cells) in the accent on the paper color, as an SVG of dots.

cd lab && cargo run -q -- avatar-frames 10 1 regi:33 | python3 ../scripts/favicon_avatar.py > ../site/public/favicon.svg
  stdin:  the lab's avatar-frames JSON (the 1st avatar)
  argv:   [status] [frame] (default: idle 0)
"""

import json
import sys

BG, ACCENT = "#120700", "#CC5C10"
# braille dot bit → (dx, dy) in the 2x4 cell
BITS = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)]


def main():
    status = sys.argv[1] if len(sys.argv) > 1 else "idle"
    frame = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    rows = json.load(sys.stdin)["avatars"][0]["status"][status][frame]
    dots = []

    for y, row in enumerate(rows):
        for x, glyph in enumerate(row):
            code = ord(glyph) - 0x2800

            if 0 <= code < 256:
                dots += [(x * 2 + dx, y * 4 + dy) for bit, (dx, dy) in enumerate(BITS) if code >> bit & 1]

    left, top = min(x for x, _ in dots), min(y for _, y in dots)
    wide = max(x for x, _ in dots) - left + 1
    high = max(y for _, y in dots) - top + 1
    # 1:1: the sprite centered, 1.5 dots of paper around its longer side
    size = max(wide, high) + 3
    shift_x, shift_y = (size - wide) / 2 - left + 0.5, (size - high) / 2 - top + 0.5
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}">',
           f'<rect width="100%" height="100%" fill="{BG}"/>', f'<g fill="{ACCENT}">']
    out += [f'<circle cx="{x + shift_x:g}" cy="{y + shift_y:g}" r="0.42"/>' for x, y in sorted(dots)]

    print("\n".join(out + ["</g>", "</svg>"]))


if __name__ == "__main__":
    main()
