#!/usr/bin/env python3
"""Threads in codehead's sandbox today (bwrap here) against 1 shared Lima VM (bwrap in the guest).

  bench.py host [REPO]   the baseline
  bench.py vm [REPO]     creates the VM `codehead-bench`, measures, deletes it

The same agent process runs the same load on both sides; only where it runs differs.
Memory is what the host pays (PSS): the sandboxes' processes, or QEMU + Lima's own processes.
"""

import json
import os
import shutil
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

VM = "codehead-bench"
COUNTS = [1, 2, 4, 8]
# what 1 idle harness keeps to itself, and the balloon's sizes: the guest itself, then per thread
HARNESS_MB = int(os.environ.get("HARNESS_MB", "160"))
BASE_MB = int(os.environ.get("BASE_MB", "1024"))
THREAD_MB = int(os.environ.get("THREAD_MB", "1024"))
CEILING_MB = BASE_MB + THREAD_MB * COUNTS[-1]
BALLOON = "-device virtio-balloon-pci,id=balloon0,free-page-reporting=on,deflate-on-oom=on"


def run(*args, **options):
    return subprocess.run(args, check=True, capture_output=True, text=True, **options).stdout


def timed(work):
    started = time.perf_counter()

    work()

    return round((time.perf_counter() - started) * 1000, 2)


# --- the load: runs on the host or in the guest ---


def sandbox(tree, *command):
    """The shape of src/infra/sandbox/bwrap.rs without the owner's hide rules."""
    return ["bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--unshare-pid", "--proc", "/proc",
            "--new-session", "--die-with-parent", "--unshare-ipc", "--unshare-uts", "--unshare-net",
            "--cap-drop", "ALL", "--bind", str(tree), str(tree), "--chdir", str(tree), *command]


def hold(megabytes):
    memory = bytearray(os.urandom(1 << 20) * megabytes)

    print("ready", flush=True)
    sys.stdin.read()
    del memory


class Load:
    def __init__(self, bundle):
        # beside this file: a real disk on both sides, never a tmpfs
        self.root = Path(tempfile.mkdtemp(prefix=".bench-", dir=Path(__file__).resolve().parent))
        self.clone = self.root / "clone"
        self.bundle = bundle
        self.threads = []

    def ping(self):
        return {}

    def clone_repo(self):
        return {"clone_ms": timed(lambda: run("git", "clone", "-q", "--no-checkout", self.bundle, str(self.clone)))}

    def add(self):
        """1 more thread: its worktree, then its sandboxed harness until that is ready."""
        tree = self.root / f"thread-{len(self.threads)}"
        worktree = timed(lambda: run("git", "-C", str(self.clone), "worktree", "add", "-q", "--detach", str(tree)))
        started = time.perf_counter()
        process = subprocess.Popen(sandbox(tree, sys.executable, os.path.abspath(__file__), "hold", str(HARNESS_MB)),
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

        self.threads.append((process, tree))

        if process.stdout.readline() != "ready\n":
            raise RuntimeError("the sandboxed harness did not start")

        return {"worktree_ms": worktree, "harness_ms": round((time.perf_counter() - started) * 1000, 1)}

    def work(self):
        """1 tool call each: a bare sandbox, git over the tree, a C build on every core."""
        tree = self.threads[0][1]
        sources = tree / "bench-c"

        sources.mkdir()

        for i in range(64):
            body = "\n".join(f"int f{i}_{j}(int x) {{ for (int y = 0; y < x; y++) x ^= y * {j}; return x; }}" for j in range(800))

            (sources / f"{i}.c").write_text(body)

        build = f"ls bench-c/*.c | xargs -P {os.cpu_count()} -I% cc -O2 -c % -o %.o"
        spawn = [timed(lambda: run(*sandbox(tree, "true"))) for _ in range(30)]
        status = [timed(lambda: run(*sandbox(tree, "git", "status", "--short"))) for _ in range(10)]
        result = {"sandbox_ms": statistics.median(spawn), "git_status_ms": statistics.median(status),
                  "build_ms": timed(lambda: run(*sandbox(tree, "sh", "-c", build)))}

        shutil.rmtree(sources)

        return result

    def end(self):
        for process, _ in self.threads:
            process.stdin.close()
            process.wait()

        for _, tree in self.threads:
            run("git", "-C", str(self.clone), "worktree", "remove", "--force", str(tree))

        self.threads = []

        return {}


def agent(bundle):
    """Takes 1 method name per line, answers 1 JSON line."""
    load = Load(bundle)

    try:
        for line in sys.stdin:
            print(json.dumps(getattr(load, line.strip())()), flush=True)
    finally:
        for process, _ in load.threads:
            process.kill()

        shutil.rmtree(load.root, ignore_errors=True)


# --- the measuring side: always on the host ---


class Agent:
    def __init__(self, command):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(self, name):
        self.process.stdin.write(name + "\n")
        self.process.stdin.flush()
        answer = self.process.stdout.readline()
        if not answer:
            raise RuntimeError(f"the load ended at {name!r}")

        return json.loads(answer)

    def close(self):
        self.process.stdin.close()
        self.process.wait()


def descendants(roots):
    children = {}

    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            children.setdefault(int(stat.read_text().rsplit(")", 1)[1].split()[1]), []).append(int(stat.parent.name))
        except OSError:
            continue

    found, queue = set(), list(roots)

    while queue:
        pid = queue.pop()

        if pid not in found:
            found.add(pid)
            queue += children.get(pid, [])

    return found


def pss_mb(pids):
    """A process that ended between the listing and the read counts 0; one we may not read raises."""
    total = 0

    for pid in pids:
        try:
            rollup = Path(f"/proc/{pid}/smaps_rollup").read_text()
        except (FileNotFoundError, ProcessLookupError):
            continue

        total += int(next(line for line in rollup.splitlines() if line.startswith("Pss:")).split()[1])

    return round(total / 1024)


def balloon(directory, megabytes):
    """Sets the running guest's memory. Lima opens this socket only for a moment at start and stop."""

    with socket.socket(socket.AF_UNIX) as link:
        link.settimeout(10)
        link.connect(str(directory / "qmp.sock"))
        lines = link.makefile("rw")

        lines.readline()

        for call in ({"execute": "qmp_capabilities"}, {"execute": "balloon", "arguments": {"value": megabytes << 20}}):
            lines.write(json.dumps(call) + "\n")
            lines.flush()

            while "return" not in (answer := json.loads(lines.readline())):
                if "error" in answer:
                    raise RuntimeError(answer["error"]["desc"])


def measure(load, memory, resize):
    load.ask("ping")
    results = {"idle_mb": memory(), **load.ask("clone_repo"), "threads": []}
    pings = [timed(lambda: load.ask("ping")) for _ in range(100)]
    results["ping_ms"] = statistics.median(pings)
    active = 0

    for count in COUNTS:
        resized = timed(lambda: resize(count))

        while active < count:
            last = load.ask("add")
            active += 1

        time.sleep(3)
        results["threads"].append({"count": count, "memory_mb": memory(), "resize_ms": resized, **last})

    results["work"] = load.ask("work")
    results["after_work_mb"] = memory()

    load.ask("end")
    results["ended_mb"] = memory()

    resize(0)

    for seconds in (5, 30):
        time.sleep(seconds)
        results[f"ended_{seconds}s_after_resize_mb"] = memory()

    return results


def bundle_of(repo, directory):
    bundle = Path(directory) / "repo.bundle"

    run("git", "-C", repo, "bundle", "create", "-q", str(bundle), "HEAD")

    return str(bundle)


def host(repo):
    with tempfile.TemporaryDirectory() as directory:
        load = Agent([sys.executable, os.path.abspath(__file__), "agent", bundle_of(repo, directory)])

        try:
            return measure(load, lambda: pss_mb(descendants([load.process.pid])), lambda count: None)
        finally:
            load.close()


def lima(*args, **options):
    return run("limactl", "--tty=false", *args, **options)


def vm(repo):
    if not os.access("/dev/kvm", os.R_OK | os.W_OK):
        sys.exit("0 access to /dev/kvm: without it QEMU emulates the CPU and the numbers mean nothing")

    if VM in lima("list", "--quiet").split():
        sys.exit(f"the VM {VM} exists already: limactl delete -f {VM}")

    directory = Path(os.environ.get("LIMA_HOME", Path.home() / ".lima")) / VM
    qemu = os.environ.get("QEMU_SYSTEM_X86_64", "qemu-system-x86_64")
    environment = {**os.environ, "QEMU_SYSTEM_X86_64": f"{qemu} {BALLOON}"}
    template = Path(__file__).resolve().with_name("lima.yaml")

    def pids():
        return descendants(int((directory / name).read_text()) for name in ("qemu.pid", "ha.pid"))

    def start():
        lima("start", VM, env=environment)

    try:
        lima("create", f"--name={VM}", f"--cpus={os.cpu_count()}", f"--memory={CEILING_MB / 1024}", str(template))
        first = timed(start)

        lima("stop", VM)
        boot = timed(start)

        with tempfile.TemporaryDirectory() as scratch:
            lima("copy", bundle_of(repo, scratch), os.path.abspath(__file__), f"{VM}:/home/dev/")

        shell = ["limactl", "--tty=false", "shell", "--workdir", "/home/dev", VM]
        connect = statistics.median(timed(lambda: run(*shell, "true")) for _ in range(10))
        results = {"first_start_ms": first, "boot_ms": boot, "connect_ms": connect, "booted_mb": pss_mb(pids())}

        balloon(directory, BASE_MB)
        time.sleep(10)
        load = Agent([*shell, "env", f"HARNESS_MB={HARNESS_MB}", "python3", "bench.py", "agent", "repo.bundle"])

        try:
            return {**results, **measure(load, lambda: pss_mb(pids()),
                                         lambda count: balloon(directory, BASE_MB + THREAD_MB * count))}
        finally:
            load.close()
    finally:
        subprocess.run(["limactl", "--tty=false", "delete", "-f", VM], check=False)


def main():
    command, *rest = sys.argv[1:] or ["help"]

    if command == "hold":
        return hold(int(rest[0]))

    if command == "agent":
        return agent(rest[0])

    if command not in ("host", "vm"):
        sys.exit(__doc__)

    # ctrl+c and kill both delete the VM
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    results = {"host": host, "vm": vm}[command](os.path.abspath(rest[0] if rest else "."))

    print(json.dumps({"side": command, "harness_mb": HARNESS_MB, **results}, indent=2))


if __name__ == "__main__":
    main()
