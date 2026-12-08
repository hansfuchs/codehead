"""Glyph-ramp videos (trace.so-style "dither"): a 3D subject ray marched, drawn as glyphs.

Each frame: ray march the subject at cell resolution (2x2 supersampled), map each cell's light to
1 glyph of a 7-step ramp, tint the glyph by the same light. Dust drifts in front and behind.
Every motion is periodic in the clip length: the loop is seamless.

Subjects:
- eva: the agent EVA (regi:47): a 4-point star slab, the steel hexagon of 7 eyes on its front,
  floating and nodding slowly; the eyes wake, stare, chase and die out (`eyes`).
- blob: 7 metaballs on closed orbits.
- monolith: a slab with a sloped front, 1 full turn.

    python3 scripts/glyph_video.py out.mp4 --subject eva [--palette ember|lavender] [--seconds 12]
"""

import argparse
import subprocess

import numpy as np

CELL = 8

# (ink, hot, paper): ember is the site's palette, lavender EVA's own in the TUI.
PALETTES = {
    "ember": ((0xCC, 0x5C, 0x10), (0xFF, 0xD8, 0xB0), (0x12, 0x07, 0x00)),
    "lavender": ((0x8A, 0x78, 0xD8), (0xF0, 0xEC, 0xFF), (0x0C, 0x0A, 0x14)),
}

# 8x8 bitmaps, dark to bright: blank, tick, colon, bars, hollow box, block, ring with bar.
RAMP = [
    "........|........|........|........|........|........|........|........",
    "........|........|........|...#....|...#....|........|........|........",
    "........|........|...#....|........|........|...#....|........|........",
    "........|........|.######.|........|........|.######.|........|........",
    "........|.######.|.#....#.|.#....#.|.#....#.|.######.|........|........",
    "........|.######.|.######.|.######.|.######.|.######.|........|........",
    "..####..|.##..##.|##.##.##|##.##.##|##.##.##|##.##.##|.##..##.|..####..",
]

# Camera: at ORIGIN, looking down +z; FOCAL over the screen's half height.
ORIGIN = {"eva": np.array([0.0, 0.0, -8.6]), "blob": np.array([0.0, 0.0, -5.6]), "monolith": np.array([0.0, 0.0, -5.6])}
FOCAL = 4.0
# The subject's screen x (0..1). EVA: centered in the hero card. The others: right of center, room for copy.
CENTER_X = {"eva": 0.5, "blob": 0.62, "monolith": 0.62}

# EVA: the star's outline (lab/src/avatar/regi.rs Solid::Star4, 1 unit = 5 dots), its half depth.
STAR = np.array([
    ((6.8 if i % 2 else 3.9) * np.cos(-np.pi / 4 + np.pi / 4 * i), (7.6 if i % 2 else 3.9) * np.sin(-np.pi / 4 + np.pi / 4 * i))
    for i in range(8)
]) / 5.0
STAR_DEPTH = 0.18
# Steel hexagon (regi.rs Pattern::Steel), x right, y down, 1 = 2 dots; on the star: 0.36 units.
# Eye patterns (src/domain/avatar/regi/eyes.rs) × 0.4, each: its dots, its ring clockwise from the top.
PATTERNS = {
    "steel": ([(-0.5, -1.0), (0.5, -1.0), (-1.0, 0.0), (0.0, 0.0), (1.0, 0.0), (-0.5, 1.0), (0.5, 1.0)], [0, 1, 4, 6, 5, 2]),
    # ice: top and bottom 0.5 from the center, the row's own step, not the sprite's 1.0
    "ice": ([(0.0, -0.5), (-1.0, 0.0), (-0.5, 0.0), (0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 0.5)], [0, 4, 5, 6, 2, 1]),
}
EYES = np.array(PATTERNS["steel"][0]) * 0.4
# Astroid: logo 37 (canvas round 2), concave quadratic sides, its tips HALF out, its controls CONTROL out.
ASTROID_HALF = 1.45
# EVA's light: dim (lit from behind, the hero) or bright (a front fill on the face).
LIGHTING = "dim"
ASTROID_CONTROL = 0.37


def astroid(italic: float, steps: int = 8) -> np.ndarray:
    """The astroid outline, y up, sheared ITALIC degrees: top to the right."""
    half, control = ASTROID_HALF, ASTROID_CONTROL
    tips = [(0.0, half), (half, 0.0), (0.0, -half), (-half, 0.0)]
    controls = [(control, control), (control, -control), (-control, -control), (-control, control)]
    outline = []

    for side in range(4):
        start, bend, end = (np.array(point) for point in (tips[side], controls[side], tips[(side + 1) % 4]))

        for step in range(steps):
            share = step / steps

            outline.append((1 - share) ** 2 * start + 2 * (1 - share) * share * bend + share**2 * end)

    shape = np.array(outline)
    shape[:, 0] += np.tan(np.radians(italic)) * shape[:, 1]

    return shape
EYE_RADIUS = 0.06
CENTER_EYE = 3
RING = PATTERNS["steel"][1]


def glyph_atlas() -> np.ndarray:
    rows = [[[ch == "#" for ch in line] for line in glyph.split("|")] for glyph in RAMP]
    return np.array(rows, dtype=np.float32)


def rotate_y(points: np.ndarray, angle: float) -> np.ndarray:
    cos, sin = np.cos(angle), np.sin(angle)
    x, y, depth = points[..., 0], points[..., 1], points[..., 2]
    return np.stack([cos * x + sin * depth, y, -sin * x + cos * depth], axis=-1)


def tilt_x(points: np.ndarray, angle: float) -> np.ndarray:
    cos, sin = np.cos(angle), np.sin(angle)
    x, y, depth = points[..., 0], points[..., 1], points[..., 2]
    return np.stack([x, cos * y - sin * depth, sin * y + cos * depth], axis=-1)


def roll_z(points: np.ndarray, angle: float) -> np.ndarray:
    cos, sin = np.cos(angle), np.sin(angle)
    x, y, depth = points[..., 0], points[..., 1], points[..., 2]
    return np.stack([cos * x - sin * y, sin * x + cos * y, depth], axis=-1)


def stone(points: np.ndarray) -> np.ndarray:
    """Signed distance to a slab with a sloped front, rounded edges."""
    half = np.array([0.55, 1.6, 0.22])
    slope = 0.12 * (points[..., 1] / half[1])
    shifted = points.copy()
    shifted[..., 2] = points[..., 2] - slope
    edge = np.abs(shifted) - half + 0.04
    outside = np.linalg.norm(np.maximum(edge, 0.0), axis=-1)
    inside = np.minimum(np.max(edge, axis=-1), 0.0)
    grain = 0.006 * np.sin(points[..., 1] * 41.0) * np.sin(points[..., 0] * 37.0 + points[..., 2] * 23.0)

    return outside + inside - 0.04 + grain


def blob(points: np.ndarray, turn: float) -> np.ndarray:
    """Smooth union of 7 spheres on closed orbits: TURN 0..2pi loops."""
    merged = None

    for ball in range(7):
        speed = 1 + ball % 3
        center = np.array([
            0.9 * np.sin(turn * speed + ball * 1.7),
            0.8 * np.cos(turn * (1 + (ball + 1) % 2) + ball * 2.3),
            0.6 * np.sin(turn * speed + ball * 0.9 + 1.0),
        ])
        dist = np.linalg.norm(points - center, axis=-1) - (0.45 + 0.08 * (ball % 3))

        if merged is None:
            merged = dist

            continue

        mix = np.clip(0.5 + 0.5 * (dist - merged) / 0.5, 0.0, 1.0)
        merged = dist + (merged - dist) * mix - 0.5 * mix * (1 - mix)

    return merged


def polygon(flat: np.ndarray, corners: np.ndarray) -> np.ndarray:
    """Signed distance in 2D to the closed polygon CORNERS (iq): negative inside."""
    nearest = np.full(flat.shape[:-1], np.inf)
    inside = np.zeros(flat.shape[:-1], dtype=bool)

    for index, start in enumerate(corners):
        end = corners[index - 1]
        edge = end - start
        offset = flat - start
        along = np.clip((offset @ edge) / (edge @ edge), 0.0, 1.0)
        nearest = np.minimum(nearest, np.linalg.norm(offset - along[..., None] * edge, axis=-1))
        above = flat[..., 1] >= start[1]
        below = flat[..., 1] < end[1]
        turn = edge[0] * offset[..., 1] - edge[1] * offset[..., 0] > 0
        crosses = (above & below & turn) | (~above & ~below & ~turn)
        inside ^= crosses

    return np.where(inside, -nearest, nearest)


def star(local: np.ndarray) -> np.ndarray:
    """EVA's body: the star outline extruded, rounded edges, 7 shallow eye sockets in its front."""
    rounding = 0.04
    flat = polygon(local[..., :2], STAR) + rounding
    deep = np.abs(local[..., 2]) - STAR_DEPTH + rounding
    pair = np.stack([np.maximum(flat, 0.0), np.maximum(deep, 0.0)], axis=-1)
    body = np.linalg.norm(pair, axis=-1) + np.minimum(np.maximum(flat, deep), 0.0) - rounding
    sockets = np.full(body.shape, np.inf)

    for eye_x, eye_y in EYES:
        center = np.array([eye_x, -eye_y, -STAR_DEPTH - 0.03])
        sockets = np.minimum(sockets, np.linalg.norm(local - center, axis=-1) - EYE_RADIUS)

    return np.maximum(body, -sockets)


def eva_local(points: np.ndarray, pose: dict) -> np.ndarray:
    lifted = points - np.array([0.0, pose["bob"], 0.0])
    return roll_z(tilt_x(rotate_y(lifted, pose["yaw"]), pose["pitch"]), pose["roll"])


def eva_world(local: np.ndarray, pose: dict) -> np.ndarray:
    """The inverse of `eva_local`."""
    turned = rotate_y(tilt_x(roll_z(local, -pose["roll"]), -pose["pitch"]), -pose["yaw"])
    return turned + np.array([0.0, pose["bob"], 0.0])


def scene(points: np.ndarray, pose: dict) -> np.ndarray:
    if pose["subject"] == "eva":
        return star(eva_local(points, pose))

    if pose["subject"] == "blob":
        return blob(rotate_y(points, pose["turn"]), pose["turn"])

    return stone(rotate_y(tilt_x(points, 0.18), pose["turn"] + 0.6))


def normals(points: np.ndarray, pose: dict) -> np.ndarray:
    step = 0.002
    grads = []

    for axis in range(3):
        offset = np.zeros(3)
        offset[axis] = step

        grads.append(scene(points + offset, pose) - scene(points - offset, pose))

    grad = np.stack(grads, axis=-1)
    return grad / (np.linalg.norm(grad, axis=-1, keepdims=True) + 1e-9)


def march(origin: np.ndarray, rays: np.ndarray, pose: dict) -> tuple[np.ndarray, np.ndarray]:
    travel = np.zeros(rays.shape[:-1])
    hit = np.zeros(rays.shape[:-1], dtype=bool)

    for _ in range(100):
        dist = scene(origin + rays * travel[..., None], pose)
        hit |= dist < 0.001
        travel = np.where(hit, travel, travel + dist * 0.9)

        if np.all(hit | (travel > 16.0)):
            break

    return hit & (travel < 16.0), travel


def unit(vector: list[float]) -> np.ndarray:
    array = np.array(vector)
    return array / np.linalg.norm(array)


def surface(normal: np.ndarray, rays: np.ndarray, points: np.ndarray, subject: str) -> np.ndarray:
    """Light of a lit surface: key, rim, fresnel, a hard highlight. EVA: dim, lit from behind."""
    key = unit([-0.7, 0.6, -0.4])
    rim = unit([0.9, 0.3, 0.8])
    diffuse = np.clip(normal @ key, 0.0, 1.0)
    edge = np.clip(normal @ rim, 0.0, 1.0) ** 3
    facing = 1.0 - np.clip(-(normal * rays).sum(-1), 0.0, 1.0)
    halfway = key - rays
    halfway /= np.linalg.norm(halfway, axis=-1, keepdims=True)
    shine = np.clip((normal * halfway).sum(-1), 0.0, 1.0) ** 24

    if subject == "eva":
        # stone grain: the flat front reads as a surface, not as 1 flat tone
        grain = 0.06 * np.sin(points[..., 0] * 23.0 + points[..., 1] * 7.0) * np.sin(points[..., 1] * 29.0 - points[..., 2] * 11.0)
        below = np.clip(0.5 - points[..., 1] * 0.35, 0.2, 1.0)

        if LIGHTING == "bright":
            # a front fill: the whole face reads, the rim and the eyes still lead
            fill = np.clip(-(normal * rays).sum(-1), 0.0, 1.0)
            return (0.34 + 0.65 * diffuse + 0.15 * fill + 0.3 * grain) * np.clip(0.8 - points[..., 1] * 0.25, 0.5, 1.0) + 1.0 * edge + 0.6 * facing**3 + 0.6 * shine

        return (0.28 + 0.6 * diffuse**1.2 + 0.3 * grain) * below + 1.0 * edge + 0.6 * facing**3 + 0.5 * shine

    shade = 0.12 + 0.9 * diffuse**1.5 + 1.1 * edge + 0.5 * facing**3 + 0.8 * shine

    return shade * np.clip(1.2 - 0.3 * (points[..., 1] + 1.6), 0.45, 1.0)


def eye_glow(points: np.ndarray, hit: np.ndarray, pose: dict) -> np.ndarray:
    """EVA's lit sockets, 0 light past their rim: the face around them stays stone."""
    local = eva_local(points, pose)
    glow = np.zeros(points.shape[:-1])

    for eye, (eye_x, eye_y) in enumerate(EYES):
        power = pose["eyes"][eye]
        center = np.array([eye_x, -eye_y, -STAR_DEPTH])
        dist = np.linalg.norm(local - center, axis=-1)
        glow = np.maximum(glow, power * (dist < EYE_RADIUS * 1.15))

    return np.where(hit, glow, 0.0)


def screen(cols: int, rows: int, center_x: float) -> tuple[np.ndarray, np.ndarray]:
    """Per subsample: its ray. 2x2 subsamples per cell."""
    sub_x = (np.arange(cols * 2) + 0.5) / (cols * 2)
    sub_y = (np.arange(rows * 2) + 0.5) / (rows * 2)
    aspect = cols / rows
    screen_x, screen_y = np.meshgrid((sub_x - center_x) * 2 * aspect, (0.5 - sub_y) * 2)
    rays = np.stack([screen_x, screen_y, np.full_like(screen_x, FOCAL)], axis=-1)

    return rays / np.linalg.norm(rays, axis=-1, keepdims=True), np.array([aspect])


def light(cols: int, rows: int, pose: dict) -> tuple[np.ndarray, np.ndarray | None]:
    """Per cell: body light 0..1, eye light 0..1 (None: 0 eyes). 2x2 supersampled."""
    rays, _ = screen(cols, rows, CENTER_X[pose["subject"]])
    origin = ORIGIN[pose["subject"]]
    hit, travel = march(origin, rays, pose)
    points = origin + rays * travel[..., None]
    image = np.where(hit, surface(normals(points, pose), rays, points, pose["subject"]), 0.0)

    def cells(samples: np.ndarray) -> np.ndarray:
        return samples.reshape(rows, 2, cols, 2).mean(axis=(1, 3))

    if pose["subject"] != "eva":
        return cells(image), None

    return cells(image), cells(eye_glow(points, hit, pose))


def dust(cols: int, rows: int, phase: float, rng_seed: int = 7) -> np.ndarray:
    """Drifting motes, some near (big, soft), most far (1 cell). PHASE 0..1 loops."""
    rng = np.random.default_rng(rng_seed)
    count = 45
    start_x = rng.random(count) * cols
    start_y = rng.random(count) * rows
    near = rng.random(count) ** 4
    laps = rng.integers(1, 3, count)
    x = (start_x + phase * laps * cols * 0.35 * (0.3 + near)) % cols
    y = (start_y - phase * laps * rows * 0.25 * (0.3 + near)) % rows
    flicker = 0.55 + 0.45 * np.sin(2 * np.pi * (phase * laps * 3 + rng.random(count)))
    grid_y, grid_x = np.mgrid[0:rows, 0:cols]
    image = np.zeros((rows, cols))

    for mote in range(count):
        radius = 0.4 + near[mote] * 2.2
        dist = np.hypot(grid_x - x[mote], grid_y - y[mote])
        image += flicker[mote] * (0.25 + 0.5 * near[mote]) * np.exp(-((dist / radius) ** 2))

    return image


def hash01(*numbers: int) -> float:
    value = 0x9E3779B97F4A7C15

    for number in numbers:
        value = ((value ^ number) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        value ^= value >> 31

    return (value & 0xFFFF) / 65535.0


def blinked(eye: int, seconds: float) -> bool:
    """Chase talk (regi.rs `blinks`): per slot of 0.45 s a 16 % chance of 1 blink of 0.09 s."""
    slot = 0.45 * (0.7 + 0.6 * hash01(eye, 1))
    shifted = seconds + hash01(eye, 2) * slot
    index = int(shifted // slot)
    at = shifted - index * slot

    if hash01(eye, index, 3) >= 0.16:
        return False

    start = hash01(eye, index, 4) * (slot - 0.09)

    return start <= at < start + 0.09


def ramp(seconds: float, start: float, length: float) -> float:
    return float(np.clip((seconds - start) / length, 0.0, 1.0))


def flicker(seconds: float, seed: int) -> float:
    """A light that catches: on, with short dips while it warms up."""
    return 0.25 if hash01(seed, int(seconds * 24)) < 0.3 else 1.0


def eyes(seconds: float, length: float) -> np.ndarray:
    """The 7 eyes' power at SECONDS on a timeline scaled to LENGTH (12 s at 1x): dark, the center
    wakes, the ring lights 1 by 1, all stare with chase blinks, a dark gap runs the ring twice, the
    ring dies and the center swells, a glare, then the ring dies out backwards. Ends dark: loops."""
    beat = seconds * 12.0 / length
    power = np.zeros(7)
    power[CENTER_EYE] = ramp(beat, 1.0, 0.8) * flicker(beat, 99) if beat < 2.2 else 1.0

    for order, eye in enumerate(RING):
        wake = 2.2 + 0.22 * order
        power[eye] = ramp(beat, wake, 0.12) * (flicker(beat, eye) if beat < wake + 0.4 else 1.0)

    if 3.6 <= beat < 6.6:
        power = np.array([0.0 if blinked(eye, seconds) else 1.0 for eye in range(7)])

    if 6.6 <= beat < 8.4:
        gap = int((beat - 6.6) / 0.15) % len(RING)
        power = np.ones(7)

        power[RING[gap]] = 0.0
        power[RING[gap - 1]] = 0.35
        power[CENTER_EYE] = 0.7 + 0.3 * np.cos((beat - 6.6) * 7.0)

    if 8.4 <= beat < 9.6:
        power = np.zeros(7)
        power[CENTER_EYE] = 1.0 + 0.5 * ramp(beat, 8.4, 1.2)

    if 9.6 <= beat < 10.2:
        power = np.full(7, 1.5 - 0.5 * ramp(beat, 9.6, 0.6))

    if beat >= 10.2:
        power = np.ones(7)

        for order, eye in enumerate(reversed(RING)):
            power[eye] = 1.0 - ramp(beat, 10.2 + 0.2 * order, 0.1)

        power[CENTER_EYE] = 1.0 - ramp(beat, 11.4, 0.4)

    return power


def pose_at(subject: str, phase: float, length: float) -> dict:
    """The subject's pose at PHASE 0..1 of the clip: every term periodic in 1 clip."""
    turn = 2 * np.pi * phase
    pose = {"subject": subject, "turn": turn}

    if subject == "eva":
        pose.update(
            yaw=0.3 + 0.16 * np.sin(turn),
            pitch=0.16 + 0.1 * np.sin(2 * turn + 0.6),
            roll=0.05 * np.sin(turn + 1.3),
            bob=0.14 * np.sin(2 * turn),
            eyes=eyes(phase * length, length),
        )

    return pose


def draw(levels: np.ndarray, eyes: np.ndarray | None, atlas: np.ndarray, palette: str, eye_color: str = "hot") -> np.ndarray:
    """Body cells in ink, eye cells hot: the body never reaches hot. 0 eyes (blob, monolith): brightest cells toward hot."""
    ink, hot, paper = (np.array(color, dtype=np.float32) for color in PALETTES[palette])

    lit = None if eyes is None else eyes > 0.2

    if lit is not None:
        levels = np.where(lit, 0.55 + 0.45 * eyes, np.minimum(levels, 0.74))

    steps = len(atlas)
    index = np.clip((np.clip(levels, 0.0, 1.0) ** 0.8 * (steps - 0.01)).astype(int), 0, steps - 1)
    rows, cols = levels.shape
    glyphs = atlas[index].transpose(0, 2, 1, 3).reshape(rows * CELL, cols * CELL)
    big = np.repeat(np.repeat(levels, CELL, 0), CELL, 1)
    tone = np.clip(0.35 + 0.8 * big, 0.0, 1.0)
    heat = np.repeat(np.repeat(lit, CELL, 0), CELL, 1) if lit is not None else np.clip((big - 0.75) * 2.0, 0.0, 1.0)
    lit_color = ink * 1.15 if eye_color == "ink" else hot
    color = ink + (np.minimum(lit_color, 255.0) - ink) * heat[..., None]
    mix = (glyphs * tone)[..., None]

    return (paper + (color - paper) * mix).astype(np.uint8)


def main() -> None:
    parser = argparse.ArgumentParser()

    parser.add_argument("out")
    parser.add_argument("--subject", choices=["eva", "blob", "monolith"], default="eva")
    parser.add_argument("--palette", choices=list(PALETTES), default="ember")
    parser.add_argument("--seconds", type=float, default=12.0)
    parser.add_argument("--fps", type=int, default=30)
    parser.add_argument("--width", type=int, default=1440)
    parser.add_argument("--height", type=int, default=680)
    parser.add_argument("--pattern", choices=list(PATTERNS), default="steel", help="EVA's eye pattern")
    parser.add_argument("--shape", choices=["star", "astroid"], default="star", help="EVA's outline")
    parser.add_argument("--italic", type=float, default=0.0, help="astroid shear in degrees, top to the right")
    parser.add_argument("--lighting", choices=["dim", "bright"], default="dim", help="EVA's light: from behind, or with a front fill")
    parser.add_argument("--eye-color", choices=["hot", "ink"], default="hot", help="EVA's lit eyes: pale hot, or the ink")
    args = parser.parse_args()

    global EYES, RING
    global STAR, LIGHTING
    LIGHTING = args.lighting
    EYES, RING = np.array(PATTERNS[args.pattern][0]) * 0.4, PATTERNS[args.pattern][1]

    if args.shape == "astroid":
        STAR = astroid(args.italic)
        # eye y points down, the outline's y up: the shear moves upper eyes right
        EYES = EYES + np.stack([-np.tan(np.radians(args.italic)) * EYES[:, 1], np.zeros(len(EYES))], axis=-1)

    cols, rows = args.width // CELL, args.height // CELL
    frames = int(args.seconds * args.fps)
    atlas = glyph_atlas()
    encoder = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{cols * CELL}x{rows * CELL}",
         "-r", str(args.fps), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20",
         "-preset", "slow", "-movflags", "+faststart", args.out],
        stdin=subprocess.PIPE,
    )

    for frame in range(frames):
        phase = frame / frames
        pose = pose_at(args.subject, phase, args.seconds)
        body, eyes = light(cols, rows, pose)

        encoder.stdin.write(draw(body + dust(cols, rows, phase), eyes, atlas, args.palette, args.eye_color).tobytes())

    encoder.stdin.close()
    encoder.wait()


if __name__ == "__main__":
    main()
