"""Record the demo videos from the Markdown scripts in recordings/.

demo.py                     every recording → site/public/demo/<name>.{mp4,png}
demo.py stream ask          some recordings
demo.py --list              names and captions
demo.py --explore stream    4x speed, 0 video: PNG + screen text at each `shot` key
demo.py --jobs 3            recordings in parallel (default: 3)

Per recording: a fresh demo world (fixture.py), the fake harness turns and seeded threads of
its script, codehead in a pseudo terminal of 1920x1080 px (1 quarter of a 4K monitor), the
cast rendered to H.264.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import fixture
import script
from record import Driver
from term import Painter, Style

W, H = 1920, 1080
OUT = HERE.parents[1] / "site/public/demo"
STILLS = HERE.parents[1] / "site/public/shots"
# frontmatter `video: card`: a looping clip for a card on the page, 0 tab in the player; 0 tab row, 0 key hints (render.py --bare)
CARDS = HERE.parents[1] / "site/public/cards"
# the video starts here (s into the cast): codehead's 1st frame is drawn
START = 0.4
CACHE = Path(os.path.expanduser("~/.cache/codehead-demo"))
PY = str(CACHE / "venv/bin/python")


def run(name: str, explore: bool = False):
    rec = script.parse_all()[name]
    root = CACHE / f"w-{name}"
    # frontmatter `sandbox: off`: the demo world is a namespace of its own, 0 nested OS sandbox starts
    # there. A recording whose checks must run turns it off (the agent picker shows `unsandboxed` then).
    config = {"sandbox": rec.meta["sandbox"]} if "sandbox" in rec.meta else None

    # frontmatter `editor: hx`: the code tab runs it (default: off)
    if "editor" in rec.meta:
        config = {**(config or {}), "code_editor": rec.meta["editor"]}

    # frontmatter `gh: 7c2e91`: a fake gh with the pull requests of the demo world; that thread owns acme/acme#212
    fixture.build(root, rec.script(), rec.threads(), config, rec.meta.get("gh", ""))
    # frontmatter `font: 26` (px): fewer, larger cells (default 17 px: about 190 columns)
    # frontmatter `hide: ▏`: those characters are drawn as a blank
    painter = Painter(Style(font_px=int(rec.meta.get("font", 17)), hide=rec.meta.get("hide", "")))
    # frontmatter `screen: 840x1000` (px): a narrower terminal, for stills that a phone shows 1:2
    width, height = screen(rec.meta.get("screen", ""))
    cols, rows = painter.grid(width, height)
    shots = CACHE / "shots" / name
    cast = (shots if explore else CACHE / "casts") / f"{name}.cast"

    cast.parent.mkdir(parents=True, exist_ok=True)
    # frontmatter `cmd: sh`: start in a shell (the script types `codehead`), default: codehead
    env = fixture.env(root)

    # frontmatter `prompt: 2`: the empty thread prompt has 2 text rows (default: 1/4 of the screen)
    if rec.meta.get("prompt"):
        env["CODEHEAD_PROMPT_ROWS"] = str(rec.meta["prompt"])

    # a recording with seed threads starts in the view of its 1st one
    start = next((f"codehead --view {seed['id']}" for seed in rec.threads()), "codehead")
    d = Driver(fixture.argv(root, rec.meta.get("cmd", start)), env, "/", cols, rows, str(cast), speed=4.0 if explore else 1.0)
    n = [0]
    times = {}
    stills = still_boxes(rec.meta.get("still", ""), width, height)

    def shot(label):
        times[label] = d.t()

        if not explore:
            for still, box in stills.get(label, []):
                img = painter.frame(d.screen, width, height)

                STILLS.mkdir(parents=True, exist_ok=True)
                (img.crop(box) if box else img).save(STILLS / f"{still}.webp", quality=90, method=6)

            return

        n[0] += 1

        painter.frame(d.screen, width, height).save(shots / f"{n[0]:02d}-{label}.png")
        print(f"===== {n[0]:02d} {label}\n" + "\n".join(l.rstrip() for l in d.screen.display).rstrip() + "\n", flush=True)

    d.shot = shot

    try:
        rec.drive(d)
        d.sleep(0.5)
    finally:
        shot("end")
        d.close()

    if explore:
        print(f"shots: {shots}")
        return

    # frontmatter `video: off`: stills only, 0 clip (the site's player lists clips only)
    if rec.meta.get("video") == "off":
        print(f"{name}: stills {', '.join(still for found in stills.values() for still, _ in found)}", flush=True)
        return

    # frontmatter `bounce: 0,0,962,638`: that box of the frames from `start` on, forward then backward: a loop without a jump
    if "bounce" in rec.meta:
        return bounce(cast, CARDS / f"{name}.mp4", (width, height), times[rec.meta["start"]], painter.s, rec.meta["bounce"])

    out = CARDS if rec.meta.get("video") == "card" else OUT

    out.mkdir(parents=True, exist_ok=True)
    # frontmatter `poster: gate`: the video's poster is the frame at that `shot` key (default: 2 s before the end)
    poster = times.get(rec.meta.get("poster", ""))
    # frontmatter `start: changes`: the video starts at that `shot` key, the keys before it are setup
    begin = times[rec.meta["start"]] if "start" in rec.meta else START
    r = subprocess.run([PY, str(HERE / "render.py"), str(cast), str(out / f"{name}.mp4"), f"{width}x{height}", "--start", str(begin),
                        "--font", str(painter.s.font_px), "--hide", painter.s.hide] + (["--bare"] if out == CARDS else []) + (["--poster", str(max(0.0, poster - begin))] if poster else []),
                       capture_output=True, text=True)

    print(f"{name}: {r.stdout.strip() or r.stderr.strip()[-400:]}", flush=True)
    loop_clip(rec.meta.get("loop", ""), times, begin, out / f"{name}.mp4")


def bounce(cast: Path, out: Path, size: tuple[int, int], start: float, style: Style, box: str):
    """The cast from START on, cropped to BOX (x,y,width,height), forward then backward, as OUT."""
    whole = cast.with_suffix(".mp4")
    x, y, w, h = map(int, box.split(","))

    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run([PY, str(HERE / "render.py"), str(cast), str(whole), f"{size[0]}x{size[1]}", "--start", str(start),
                    "--font", str(style.font_px), "--hide", style.hide, "--hold", "0"], check=True, capture_output=True)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(whole), "-filter_complex",
                    f"crop={w}:{h}:{x}:{y},split[a][b];[b]reverse[r];[a][r]concat", "-an",
                    "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-tune", "animation", "-pix_fmt", "yuv420p",
                    "-movflags", "+faststart", str(out)], check=True, capture_output=True)
    print(f"{out.stem}: {out}", flush=True)


def loop_clip(text: str, times: dict, begin: float, video: Path):
    """Frontmatter `loop: working 3`: the 3 s after `shot working` as <name>-loop.mp4, for a spot
    of the site that plays 1 state in a loop (the screen must hold still there but for a spinner)."""

    if not text.strip():
        return

    label, seconds = text.split()
    start = max(0.0, times[label] - begin)
    out = video.with_name(f"{video.stem}-loop.mp4")
    r = subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(video), "-ss", f"{start:.3f}", "-t", seconds, "-an",
                        "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-tune", "animation", "-pix_fmt", "yuv420p",
                        "-movflags", "+faststart", str(out)], capture_output=True, text=True)

    print(f"{video.stem}: {r.stderr.strip()[-400:] or out}", flush=True)


def screen(text: str) -> tuple[int, int]:
    """Frontmatter `screen: 840x1000`: the terminal's size in px (default: W x H)."""

    if not text.strip():
        return W, H

    width, _, height = text.strip().partition("x")
    return int(width), int(height)


def still_boxes(text: str, width: int = W, height: int = H) -> dict:
    """Frontmatter `still: review=green 0,0,1920,1080; ask=ask`: at `shot green` the frame, cropped to
    x,y,width,height (0 box: the whole frame), goes to site/public/shots/review.webp."""
    found = {}

    for part in filter(None, (p.strip() for p in text.split(";"))):
        target, _, box = part.partition(" ")
        still, _, label = target.partition("=")
        x, y, w, h = map(int, box.split(",")) if box.strip() else (0, 0, width, height)

        found.setdefault(label, []).append((still, (x, y, x + w, y + h)))

    return found


def job(name: str) -> str:
    r = subprocess.run([PY, "-u", str(HERE / "demo.py"), "--one", name], capture_output=True, text=True)
    return (r.stdout + r.stderr).strip()[-2000:]


def main():
    ap = argparse.ArgumentParser()

    ap.add_argument("names", nargs="*")
    ap.add_argument("--jobs", type=int, default=3)
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--explore")
    ap.add_argument("--one")
    a = ap.parse_args()

    if a.list:
        for name, rec in script.parse_all().items():
            print(f"{name:10} {rec.caption()}")

        return

    if a.explore:
        return run(a.explore, explore=True)

    if a.one:
        try:
            return run(a.one)
        except Exception as e:  # noqa: BLE001
            print(f"{a.one}: FAILED {type(e).__name__}: {str(e)[:1500]}")
            sys.exit(1)

    names = a.names or list(script.parse_all())

    with ThreadPoolExecutor(a.jobs) as ex:
        for line in ex.map(job, names):
            print(line, flush=True)

    # the README's GIF and the link preview are cut from the loop video and its review still
    if "loop" in names:
        subprocess.run(["just", "demo-gif", "site-og"], check=False)


if __name__ == "__main__":
    main()
