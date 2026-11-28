#!/bin/sh
# codehead installer.
#
#   curl -fsSL https://codehead.sh/install | sh                        latest release
#   curl -fsSL https://codehead.sh/install | sh -s -- 0.3.216          a given version
#   curl -fsSL https://codehead.sh/install | sh -s -- --with-extras    + the optional tools
#   curl -fsSL https://codehead.sh/install | sh -s -- --help           usage
#
# What it does, in order:
#   1. finds the release build for this OS and CPU on github.com/hansfuchs/codehead
#   2. downloads it with its .sha256 file and compares the two
#   3. with a logged-in `gh`: checks the build's GitHub attestation too
#   4. puts the `codehead` binary into $CODEHEAD_INSTALL_DIR (default ~/.local/bin)
#   5. prints which optional tools it found, and 1 install line for each missing one
# Without --with-extras: 0 sudo, 0 other files touched. The body runs only once the whole
# script is here.
#
# --with-extras also installs the optional tools it can (portless, yazi, gitleaks, osv-scanner,
# hyperfine: npm -g, brew, go install, cargo), each step printed before it runs, and offers
# `portless trust` (a local CA into the OS trust store) and `rtk init`, each after a yes. The
# extras come unpinned: the newest version at the time of the run.

set -eu

REPO=hansfuchs/codehead
# set in install_codehead: --help works with 0 $HOME
DEST=

say() { printf '  %s\n' "$*"; }
good() { printf '  [ok] %s\n' "$*"; }
warn() { printf '  [!]  %s\n' "$*"; }
fail() {
  printf 'codehead install: %s\n' "$*" >&2
  exit 1
}

need() {
  for c in "$@"; do
    command -v "$c" >/dev/null 2>&1 || fail "missing tool: $c"
  done
}

get() {
  # https only, also after redirects; HTTP errors fail
  curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL --retry 3 "$@"
}

checksum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    fail "missing tool: sha256sum or shasum"
  fi
}

detect_target() {
  os=$(uname -s)
  cpu=$(uname -m)
  case "$os" in
    Linux) os=unknown-linux-gnu ;;
    Darwin) os=apple-darwin ;;
    *) fail "no build for $os (Linux and macOS only)" ;;
  esac
  case "$cpu" in
    aarch64 | arm64) cpu=aarch64 ;;
    x86_64 | amd64) cpu=x86_64 ;;
    *) fail "no build for CPU $cpu" ;;
  esac
  # an x86_64 shell under Rosetta on Apple silicon: take the arm64 build
  if [ "$os" = apple-darwin ] && [ "$cpu" = x86_64 ] && [ "$(sysctl -in sysctl.proc_translated 2>/dev/null)" = 1 ]; then
    cpu=aarch64
  fi
  echo "$cpu-$os"
}

# The tag behind /releases/latest, and the repo's real owner/name (attestations use it).
latest_tag() {
  url=$(get -o /dev/null -w '%{url_effective}' -I "https://github.com/$REPO/releases/latest") || fail "github.com unreachable"
  case "$url" in
    */releases/tag/v*) echo "$url" ;;
    *) fail "0 releases yet: https://github.com/$REPO/releases" ;;
  esac
}

# The `rtk init` flags of harness binary $1, checked against rtk 97e68d5 (2026-11-25). 0 kimi,
# 0 hermes: rtk writes their files into the current directory, here the directory of the install.
rtk_flags() {
  case "$1" in
    claude) echo "-g" ;;
    codex) echo "-g --codex" ;;
    opencode) echo "-g --opencode" ;;
    cursor-agent) echo "-g --agent cursor" ;;
    pi) echo "-g --agent pi" ;;
    omp) echo "-g --agent omp" ;;
  esac
}

setup_rtk() {
  # another project named rtk exists: the real one answers `rtk gain`
  if ! command -v rtk >/dev/null 2>&1 || ! rtk gain >/dev/null 2>&1; then
    say "rtk not found: fewer tokens per tool call (https://github.com/rtk-ai/rtk):"
    say "  curl -fsSL https://raw.githubusercontent.com/rtk-ai/rtk/refs/heads/master/install.sh | sh"
    say "  then run this installer again"
    return 0
  fi
  if ! (: </dev/tty) 2>/dev/null; then
    warn "0 terminal: run 'rtk init -g' (and --codex, --opencode, …) per harness later"
    return 0
  fi
  for h in claude codex opencode cursor-agent pi omp; do
    command -v "$h" >/dev/null 2>&1 || continue
    flags=$(rtk_flags "$h")
    # rtk installs the opencode plugin only next to the Claude Code hook
    also=""
    [ "$h" = opencode ] && also=" + claude"
    printf '  rtk init %s (filter tool output for %s%s)? [y/N] ' "$flags" "$h" "$also" >/dev/tty
    read -r answer </dev/tty || answer=n
    # shellcheck disable=SC2086 # $flags: 1-3 words, split on purpose
    case "$answer" in
      y | Y | yes) if rtk init $flags </dev/tty >/dev/tty 2>&1; then good "rtk: $h"; else warn "rtk init $flags failed"; fi ;;
      *) say "rtk: $h skipped" ;;
    esac
  done
}

usage() {
  cat <<'USAGE'
codehead installer

  sh install.sh [version] [--with-extras]

  version         a release, e.g. 0.3.216 (default: the latest)
  --with-extras   also install the optional tools (portless, yazi, gitleaks, osv-scanner,
                  hyperfine); asks before `portless trust` and `rtk init`
  -h, --help      this text

  CODEHEAD_INSTALL_DIR   where the binary goes (default ~/.local/bin)

Without --with-extras: 1 file is written, the codehead binary. 0 sudo.
USAGE
}

# 1 row of the tools table: tool $1 (binary $2), what codehead does without it $3, install $4.
tool_row() {
  if command -v "$2" >/dev/null 2>&1; then
    printf '  %-12s found\n' "$1"
  else
    printf '  %-12s missing   %s\n               %s\n' "$1" "$3" "$4"
  fi
}

# What codehead works with, found or missing. Nothing here installs or changes a file.
tools_table() {
  printf '\nOptional tools (codehead runs without them):\n'
  tool_row gh gh "0 pull requests and CI in the changes view" "https://cli.github.com"
  tool_row gitleaks gitleaks "the secrets check shows -" "https://github.com/gitleaks/gitleaks#installing"
  tool_row osv-scanner osv-scanner "the deps check shows -" "https://google.github.io/osv-scanner/installation/"
  tool_row hyperfine hyperfine "the benches show -" "https://github.com/sharkdp/hyperfine#installation"
  tool_row yazi yazi "0 file browser (menu: yazi)" "https://yazi-rs.github.io/docs/installation"
  tool_row portless portless "agents use \$CODEHEAD_PORT, 0 https://*.localhost" "npm install -g portless (Node 24+)"
  tool_row rtk rtk "tool output reaches the agents unfiltered" "https://github.com/rtk-ai/rtk"
  printf '\n  portless, yazi, gitleaks, osv-scanner and hyperfine in 1 run:\n  curl -fsSL https://codehead.sh/install | sh -s -- --with-extras\n'
}

install_codehead() {
  extras=
  wanted=
  for arg in "$@"; do
    case "$arg" in
      -h | --help) usage; exit 0 ;;
      --with-extras) extras=1 ;;
      -*) fail "unknown option: $arg (see --help)" ;;
      *) wanted=$arg ;;
    esac
  done

  DEST=${CODEHEAD_INSTALL_DIR:-${HOME:?HOME is not set}/.local/bin}
  need curl tar uname mktemp awk
  [ "$(id -u)" -ne 0 ] || fail "run as your own user: the binary goes into your home"

  target=$(detect_target)
  # a given version: 0 request for the latest tag
  owner_repo=$REPO
  version=$wanted
  if [ -z "$version" ]; then
    tag_url=$(latest_tag)
    owner_repo=$(printf '%s' "$tag_url" | sed -e 's#^https://github.com/##' -e 's#/releases/.*##')
    version=${tag_url##*/tag/v}
  fi
  version=${version#v}
  printf '%s' "$version" | grep -Eq '^[0-9]+(\.[0-9]+)*$' || fail "bad version: $version"

  file="codehead-$version-$target.tar.gz"
  base="https://github.com/$REPO/releases/download/v$version"
  work=$(mktemp -d "${TMPDIR:-/tmp}/codehead.XXXXXX")
  trap 'rm -rf "$work" "$DEST/.codehead-new.$$"' EXIT
  trap 'exit 130' INT TERM

  printf 'codehead %s for %s\n' "$version" "$target"
  get -o "$work/$file" "$base/$file" || fail "no $target build in v$version"
  get -o "$work/sum" "$base/$file.sha256" || fail "no checksum file for $file"
  [ "$(awk '{print $1}' "$work/sum")" = "$(checksum "$work/$file")" ] || fail "checksum of $file does not match: not installed"
  good "sha256 matches"

  if command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
    if gh attestation --help >/dev/null 2>&1; then
      gh attestation verify "$work/$file" --repo "$owner_repo" >/dev/null 2>&1 || fail "attestation check of $file failed: not installed (a release from before attestations? sign out of gh or pick a newer version)"
      good "attestation: built by github.com/$owner_repo"
    else
      warn "this gh has 0 'attestation' command: build provenance not checked (update gh)"
    fi
  fi

  # 1 file in the archive, a regular file called codehead
  [ "$(tar -tzf "$work/$file")" = codehead ] || fail "$file holds more than the binary"
  tar -xzf "$work/$file" -C "$work"
  [ -f "$work/codehead" ] && [ ! -L "$work/codehead" ] || fail "$file: no regular codehead binary"
  chmod 0755 "$work/codehead"
  shown=$("$work/codehead" --version 2>/dev/null) || fail "the binary does not start on this machine"

  # copy next to the target, then rename over it: a running codehead keeps its old file
  mkdir -p "$DEST"
  cp "$work/codehead" "$DEST/.codehead-new.$$"
  mv -f "$DEST/.codehead-new.$$" "$DEST/codehead"
  good "$shown -> $DEST/codehead"

  case ":$PATH:" in
    *":$DEST:"*)
      found=$(command -v codehead || true)
      [ "$found" = "$DEST/codehead" ] || warn "$found is first on PATH: remove it to run this one"
      ;;
    *)
      warn "$DEST is not on PATH. Add it, for example:"
      shell=${SHELL:-}
      case "${shell##*/}" in
        fish) say "fish_add_path \"$DEST\"" ;;
        "") say "export PATH=\"$DEST:\$PATH\"" ;;
        *) say "export PATH=\"$DEST:\$PATH\"    # in ~/.${shell##*/}rc" ;;
      esac
      ;;
  esac

  found_harness=
  for h in claude codex opencode goose cursor-agent pi omp devin grok kimi amp hermes openclaw; do
    command -v "$h" >/dev/null 2>&1 && found_harness=1
  done
  [ -n "$found_harness" ] || warn "0 harnesses on PATH (claude, codex, opencode, goose, …): https://codehead.sh/docs/requirements/"

  # the agents' OS sandbox: bubblewrap on Linux (macOS: Seatbelt, built in)
  if [ "$(uname -s)" = "Linux" ]; then
    if ! command -v bwrap >/dev/null 2>&1; then
      warn "bwrap not found: agents run unsandboxed (cards show ⚠ unsandboxed). Install bubblewrap: https://codehead.sh/docs/requirements/#sandbox"
    elif bwrap --ro-bind / / --dev /dev --unshare-pid --proc /proc true >/dev/null 2>&1; then
      good "bwrap: $(bwrap --version 2>/dev/null | head -1)"
    else
      warn "bwrap cannot start (user namespaces off?): agents run unsandboxed. https://codehead.sh/docs/requirements/#sandbox"
    fi
    command -v socat >/dev/null 2>&1 || warn "socat not found: Claude Code's own sandbox stays off (codehead's sandbox still runs)"
  fi

  if [ -z "$extras" ]; then
    tools_table
    printf '\nNext: run codehead in a git repository.\n'
    return 0
  fi

  # portless: dev servers at https://<worktree>.<app>.localhost, 1 per worktree (needs Node 24+)
  if command -v portless >/dev/null 2>&1; then
    good "portless: $(portless --version 2>/dev/null | head -1)"
  elif command -v npm >/dev/null 2>&1 && [ "$(node -p 'process.versions.node.split(".")[0]' 2>/dev/null || echo 0)" -ge 24 ]; then
    say "installing portless (npm -g) …"
    if npm install -g portless >/dev/null 2>&1; then good "portless: installed"; else warn "npm install -g portless failed: https://github.com/vercel-labs/portless"; fi
  else
    warn "portless needs Node 24+ and npm: https://github.com/vercel-labs/portless (agents use \$CODEHEAD_PORT meanwhile)"
  fi
  # its local CA in the OS trust store: https://*.localhost without browser warnings (once)
  if command -v portless >/dev/null 2>&1; then
    if portless doctor --json 2>/dev/null | grep -q "Local CA is trusted"; then
      good "portless: local CA trusted"
    elif (: </dev/tty) 2>/dev/null; then
      # curl | sh: stdin is the script, so the prompt reads the terminal
      printf '  portless trust: add its local CA to the OS trust store (may ask for your password)? [y/N] ' >/dev/tty
      read -r answer </dev/tty || answer=n
      case "$answer" in
        y | Y | yes)
          if portless trust </dev/tty >/dev/tty 2>&1; then good "portless: local CA trusted"; else warn "portless trust failed: run 'portless trust' later"; fi
          ;;
        *) say "portless trust skipped: run 'portless trust' later for https://*.localhost" ;;
      esac
    else
      warn "0 terminal: run 'portless trust' once for https://*.localhost"
    fi
  fi

  # rtk: filters tool output (tests, git, ls, …) before it reaches the agent's context. codehead
  # calls the rtk binary, never vendors it: `rtk init` per harness on PATH, after a yes.
  setup_rtk

  # yazi: the file browser (menu: yazi)
  if command -v yazi >/dev/null 2>&1; then
    good "yazi: $(yazi --version 2>/dev/null | head -1)"
  elif command -v brew >/dev/null 2>&1; then
    say "installing yazi (brew) …"
    if brew install yazi >/dev/null 2>&1; then good "yazi: installed"; else warn "brew install yazi failed: https://yazi-rs.github.io/docs/installation"; fi
  elif command -v cargo-binstall >/dev/null 2>&1; then
    say "installing yazi (cargo binstall; may build from source: 1-2 min) …"
    if cargo binstall -y yazi-build >/dev/null 2>&1; then good "yazi: installed"; else warn "cargo binstall yazi-build failed: https://yazi-rs.github.io/docs/installation"; fi
  else
    warn "yazi not found: install it for the file browser (https://yazi-rs.github.io/docs/installation)"
  fi
  # gitleaks, osv-scanner: the ledger's secrets and deps checks (codehead runs them, 0 tokens)
  setup_scanner gitleaks gitleaks github.com/zricethezav/gitleaks/v8@latest https://github.com/gitleaks/gitleaks#installing
  setup_scanner osv-scanner osv-scanner github.com/google/osv-scanner/v2/cmd/osv-scanner@latest https://google.github.io/osv-scanner/installation/
  # hyperfine: the benches, base vs branch (codehead runs them, 0 tokens)
  setup_hyperfine
  printf '\nNext: run codehead in a git repository.\n'
}

# Scanner $1 (brew formula $2, go package $3, docs $4): brew, else go install, else a hint.
setup_scanner() {
  if command -v "$1" >/dev/null 2>&1; then
    good "$1: found"
  elif command -v brew >/dev/null 2>&1; then
    say "installing $1 (brew) …"
    if brew install "$2" >/dev/null 2>&1; then good "$1: installed"; else warn "brew install $2 failed: $4"; fi
  elif command -v go >/dev/null 2>&1; then
    say "installing $1 (go install) …"
    if go install "$3" >/dev/null 2>&1; then good "$1: installed (\$(go env GOPATH)/bin on PATH?)"; else warn "go install $3 failed: $4"; fi
  else
    warn "$1 not found: the ledger skips its check until you install it ($4)"
  fi
}

# hyperfine: brew, else cargo binstall, else cargo install, else a hint.
setup_hyperfine() {
  docs=https://github.com/sharkdp/hyperfine#installation
  if command -v hyperfine >/dev/null 2>&1; then
    good "hyperfine: $(hyperfine --version 2>/dev/null | head -1)"
  elif command -v brew >/dev/null 2>&1; then
    say "installing hyperfine (brew) …"
    if brew install hyperfine >/dev/null 2>&1; then good "hyperfine: installed"; else warn "brew install hyperfine failed: $docs"; fi
  elif command -v cargo-binstall >/dev/null 2>&1; then
    say "installing hyperfine (cargo binstall) …"
    if cargo binstall -y hyperfine >/dev/null 2>&1; then good "hyperfine: installed"; else warn "cargo binstall hyperfine failed: $docs"; fi
  elif command -v cargo >/dev/null 2>&1; then
    say "installing hyperfine (cargo install, builds from source: 1-2 min) …"
    if cargo install --locked hyperfine >/dev/null 2>&1; then good "hyperfine: installed"; else warn "cargo install hyperfine failed: $docs"; fi
  else
    warn "hyperfine not found: the ledger skips the benches until you install it ($docs)"
  fi
}

install_codehead "$@"
