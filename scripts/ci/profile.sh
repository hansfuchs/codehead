#!/usr/bin/env bash
# CI profiles: codehead without Claude Code. The tutorial (scripted agents) and every side job
# must pass with only Codex (codex-only: a stand-in `codex`, 0 login) or only an Ollama server
# (ollama-only: 0 harness on PATH, side jobs over `api:ollama:<model>`).
# Usage: scripts/ci/profile.sh codex-only|ollama-only   (after `cargo build --locked`)
set -euo pipefail

profile="${1:?profile: codex-only or ollama-only}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
bin="$root/target/debug/codehead"
sandbox="$(mktemp -d)"
trap 'rm -rf "$sandbox"' EXIT

# 0 claude: only the system dirs (git, curl) and the profile's own bins
path="/usr/bin:/bin"
model="${OLLAMA_MODEL:-qwen2.5:0.5b}"
side=()

case "$profile" in
  codex-only)
    path="$root/scripts/ci/codex-only:$path"

    ;;
  ollama-only)
    curl -fsS --max-time 5 http://localhost:11434/api/version >/dev/null || {
      (ollama serve >"$sandbox/ollama.log" 2>&1 &)
      for _ in $(seq 1 30); do curl -fsS --max-time 1 http://localhost:11434/api/version >/dev/null && break; sleep 1; done
    }
    for job in REVIEW CLASSIFY COMMIT HANDOFF; do side+=("CODEHEAD_$job=api:ollama:$model"); done
    side+=("CODEHEAD_WORKERS=off")

    ;;
  *) echo "unknown profile $profile" >&2; exit 2 ;;
esac

if PATH="$path" command -v claude >/dev/null; then
  echo "claude on the profile's PATH: $(PATH="$path" command -v claude)" >&2
  exit 1
fi

run() {
  env -i HOME="$sandbox/home" PATH="$path" TERM=xterm \
    CODEHEAD_HOME="$sandbox/data" CODEHEAD_CONFIG="$sandbox/codehead.toml" "${side[@]}" "$@"
}

echo "## $profile: side jobs"
mkdir -p "$sandbox/repo" "$sandbox/home"
git -C "$sandbox/repo" init -q
(cd "$sandbox/repo" && run "$bin" side-jobs --check)

echo "## $profile: tutorial"
crew='{"dry":false,"crew":[{"name":"ADA","role":"builder","harness":"codex","avatar":"","color":"red"},{"name":"NOVA","role":"reviewer","harness":"codex","avatar":"","color":"blue"}]}'
(cd "$sandbox" && run "$bin" tutorial --check "$crew" | tail -5)
