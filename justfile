# List recipes.
default:
    @just --list

# rustfmt, clippy (warnings fail), tests + tidy (tests/tidy), like CI.
check:
    cargo fmt --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo test --locked

# Git hooks of .githooks: pre-push runs the CI checks on each pushed commit.
hooks:
    git config core.hooksPath .githooks

# Build a release binary and link it into ~/.local/bin. Later release builds take effect at once.
install:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --release --locked
    target="{{justfile_directory()}}/target/release/codehead"
    mkdir -p ~/.local/bin
    ln -sfn "$target" ~/.local/bin/codehead
    echo "installed: $(command -v codehead) -> $(readlink "$(command -v codehead)")"
    codehead --version

# Website dev server (codehead.sh), http://localhost:4321.
site:
    cd site && bun install && bun run dev

# Website production build into site/dist.
site-build:
    cd site && bun install --frozen-lockfile && bun run build

# Link preview of every page (site/scripts/og.html) → site/public/og.png. CHROME: a Chromium binary.
site-og:
    "${CHROME:-chromium}" --headless --no-sandbox --disable-gpu --hide-scrollbars --allow-file-access-from-files --window-size=1200,630 --virtual-time-budget=3000 --screenshot="$PWD/site/public/og.png" "file://$PWD/site/scripts/og.html"

# PNG of the site's glyph-dither 3D models (site/src/lib/glyph3d.ts), all or the ones named: just site-models laptop e2b > models.png
site-models *models:
    node site/scripts/model-preview.ts {{models}}

# Demo videos of the real TUI (scripts/demo): fake harnesses, scripted keys → site/public/demo/.
demo *flows:
    cargo build --release --locked
    ~/.cache/codehead-demo/venv/bin/python scripts/demo/demo.py {{flows}}

# The README's GIF, cut from the loop video: just demo loop, then this. The cut times follow recordings/loop.md.
demo-gif:
    ffmpeg -y -loglevel error -ss 4.75 -to 48.95 -i site/public/demo/loop.mp4 -vf "setpts=PTS/1.59,fps=12,scale=1280:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" site/public/demo/readme.gif

# ASCII lab (lab/, own crate: 0 CI, 0 git hook, 0 tidy). Tabs: avatars, experiments, app (codehead's screens on a mock world). Hero: just lab monolith-frames 6 64 34 21 > site/public/monolith.json; favicon: (cd lab && cargo run -q -- avatar-frames 10 1 regi:33) | python3 scripts/favicon_avatar.py > site/public/favicon.svg
lab *args:
    @cargo run --release --quiet --manifest-path lab/Cargo.toml -- {{args}}

# Run outside any sandbox (a plain terminal): a skipped proof fails here, it never passes quietly.
# The sandbox proofs on this machine: bwrap / Seatbelt, seccomp, the policies of agents and jobs.
sandbox-proof:
    CODEHEAD_REQUIRE_SANDBOX=1 cargo test --locked --bin codehead sandbox -- --test-threads=4

# Left out: perf (`just perf`) and the manual tools `bench_draw`, `print_screens`,
# `dump_family_frames`, `spaces_design_dump_tests` (each one's `#[ignore]` or doc says how to run it).
# The `#[ignore]`d tests against live harnesses, GitHub and the keychain: before a release.
live *filter:
    cargo test --locked --bin codehead {{filter}} -- --ignored --skip perf::cases --skip every_frame --skip bench_draw --skip print_screens --skip dump_family_frames --skip spaces_design_dump_tests --test-threads=1

# Perf suite (src/perf/mod.rs): every case under 20 ms, cold call included. Release build, 1 thread.
# Then the full sweeps (`every_frame`) the debug test run samples.
# The release binary first: the thread start case starts real hosts with it.
perf *filter:
    cargo build --release --locked
    cargo test --release --locked --bin codehead perf::cases::{{filter}} -- --ignored --test-threads=1 --nocapture
    cargo test --release --locked --bin codehead every_frame -- --ignored
