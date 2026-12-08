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
#   5. runs `codehead tools`: which tools it found, and 1 install line for each missing one
# Without --with-extras: 0 other files touched. Never sudo, with or without it. The body runs
# only once the whole script is here.
#
# The list of tools lives in the binary, 1 place: `codehead tools` (this script), the setup
# wizard and the system notifications read it.
#
# --with-extras runs `codehead tools install`: the missing tools with a user-level install
# (npm -g, brew, go install, cargo), each command printed before it runs; a tool that needs a
# system package gets its `sudo …` line printed, never run. Then it offers `rtk init`, after a
# yes. The extras come unpinned: the newest version at the time of the run.
#
# portless's local CA: this script never touches the OS trust store. `codehead setup` asks;
# `codehead tools trust` does it later.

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
  --with-extras   also run `codehead tools install`: the missing tools that need 0 root
                  (portless, yazi, gitleaks, osv-scanner, hyperfine); asks before `rtk init`
  -h, --help      this text

  CODEHEAD_INSTALL_DIR   where the binary goes (default ~/.local/bin)

Without --with-extras: 1 file is written, the codehead binary. Never sudo, never a change to
the OS trust store: `codehead setup` asks about the tools and about `portless trust`.
USAGE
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

  # an older release has 0 `codehead tools`: there the word would open the TUI
  if ! "$DEST/codehead" --help 2>/dev/null | grep -q 'codehead tools'; then
    say "tools codehead works with: https://codehead.sh/docs/requirements/"
    printf '\nNext: codehead setup\n'
    return 0
  fi

  printf '\n'
  if [ -n "$extras" ]; then
    # each command printed before it runs, 0 root: a system package gets its line printed
    "$DEST/codehead" tools install </dev/null || warn "an install failed: codehead tools shows what is missing"
    # rtk: filters tool output before it reaches the agent's context. `rtk init` per harness on
    # PATH, after a yes
    setup_rtk
  else
    # the table: found / missing, 1 install line each. exit 1 (a required tool is missing) is
    # the table's news, never the installer's failure
    "$DEST/codehead" tools || true
  fi

  printf '\nNext: codehead setup (harnesses, missing tools, portless trust: each asked, 0 unasked)\n'
}

install_codehead "$@"
