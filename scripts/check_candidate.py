"""Record local release evidence. Never publishes, signs or calls a paid API."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "apps/studio/dist"
RELEASE = ROOT / "target/release"
EXT = ".exe" if os.name == "nt" else ""
CORE = RELEASE / ("arch-core" + EXT)
DESKTOP = RELEASE / ("arch-desktop" + EXT)


def output(*command):
    return subprocess.check_output(command, cwd=ROOT, text=True).strip()


def artifacts():
    files = [CORE, DESKTOP, DIST / "index.html", DIST / "mark.svg"]
    assets = sorted(p for p in (DIST / "assets").rglob("*") if p.is_file())
    if not any(p.suffix == ".js" for p in assets):
        raise SystemExit("Studio not built")
    results = {}
    for path in files + assets:
        if not path.is_file() or path.stat().st_size == 0:
            raise SystemExit(f"Missing artifact: {path.name}")
        with path.open("rb") as handle:
            results[path.relative_to(ROOT).as_posix()] = hashlib.file_digest(handle, "sha256").hexdigest()
    return results


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--linux-suite", action="store_true", help="exercise the release Core and built Studio")
    args = parser.parse_args()
    if args.linux_suite and (sys.platform != "linux" or os.getuid() == 0):
        raise SystemExit("Linux suite requires a non-root Linux account")
    before = artifacts()
    expected = json.loads((ROOT / "packages/protocol/reply.json").read_text())
    if json.loads(output(CORE, "--probe")) != expected:
        raise SystemExit("Core protocol/version mismatch")
    revision = output("git", "rev-parse", "HEAD")
    if output("git", "status", "--porcelain", "--", "apps", "crates", "packages",
              "Cargo.toml", "Cargo.lock", "pnpm-lock.yaml", "docs/v0.1.0/schema.sql"):
        raise SystemExit("Commit application and schema changes before recording a candidate")
    report = {
        "revision": revision,
        "dirty": bool(output("git", "status", "--porcelain")),
        "utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "platform": platform.system(), "kernel": platform.release(), "arch": platform.machine(),
        "core_version": expected["result"]["core_version"],
        "sha256": before,
        "passed": ["core --probe"],
        "scope": "linux-local" if args.linux_suite else "manifest-only",
        "native_webview": "not_run", "external_provider": "not_run", "owner_approval": "pending",
    }
    if args.linux_suite:
        env = dict(os.environ, ARCH_TEST_BUILD="release")
        env.pop("PYTHONOPTIMIZE", None)
        pg = Path(env.get("ARCH_PG_BIN", "")) / "postgres"
        report["postgres"] = output(pg, "--version")
        import shutil
        browser = env.get("CHROMIUM") or shutil.which("chromium")
        if browser:
            report["browser"] = output(browser, "--version")
        report["os"] = platform.freedesktop_os_release()["PRETTY_NAME"]
        report["cpu"] = next((line.partition(":")[2].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                              if line.startswith("model name")), "unknown")
        report["host_memory_kib"] = int(Path("/proc/meminfo").read_text().splitlines()[0].split()[1])
        for key in ("cpu.max", "memory.max"):
            path = Path("/sys/fs/cgroup") / key
            if path.is_file():
                report[key] = path.read_text().strip()
        checks = ["check_storage", "check_runtime", "check_budget", "check_gateway", "check_gateway --agent --studio",
                  "check_gateway --studio", "check_studio", "check_native_tools", "check_skills", "check_context",
                  "check_memory"]
        if platform.machine() == "x86_64":
            checks.extend(["check_sandbox", "check_mcp"])
        checks.append("measure_core")
        for name in checks:
            script, *flags = name.split()
            print(f"Running {name}", file=sys.stderr, flush=True)
            command = [sys.executable, "-B", f"scripts/{script}.py", *flags]
            result = subprocess.check_output(command, cwd=ROOT, text=True, env=env, timeout=240)
            if script == "measure_core":
                memory = json.loads(result)
                if memory["sha256"] != before["target/release/arch-core"]:
                    raise SystemExit("Wrong binary measured")
                report["memory"] = memory
            report["passed"].append(name)
    if before != artifacts() or revision != output("git", "rev-parse", "HEAD"):
        raise SystemExit("Revision or artifacts changed during checks")
    print(json.dumps(report, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
