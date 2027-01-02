"""Linux single-GM PSS baseline. No provider, account or desktop needed."""
import hashlib
import json
import os
from pathlib import Path
from statistics import median
import sys
import tempfile
import time

from check_storage import BUILD, CORE, check
from synthetic import MODEL, PREFIX


def pss(pid):
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
        if line.startswith("Pss:"):
            return int(line.split()[1])
    raise RuntimeError("PSS not available")


def sample(core, postmaster):
    # PostgreSQL workers are forked by the postmaster. Do not count other clusters.
    def children():
        ids = []
        for path in Path("/proc").glob("[0-9]*/stat"):
            try:
                # Field 2 may contain whitespace or ')'. Field 4 is PPID.
                if int(path.read_text().rsplit(")", 1)[1].split()[1]) == postmaster:
                    ids.append(int(path.parent.name))
            except (PermissionError, FileNotFoundError, ProcessLookupError):
                continue
        return sorted(ids)

    for _ in range(5):
        before = children()
        try:
            database = pss(postmaster) + sum(pss(pid) for pid in before)
        except (ProcessLookupError, FileNotFoundError):
            continue
        if before == children() and before:
            return pss(core), database
    raise RuntimeError("Unstable PostgreSQL process tree")


def trial(home):
    result = {}
    service = []

    def observe(core, postmaster):
        service.extend([core, postmaster])

    def scenario(request, cli, restart):
        def measure(name, rid=None):
            rows = []
            started = time.monotonic()
            while True:
                c, db = sample(*service)
                rows.append((c, db, c + db))
                if rid:
                    info = request("state", "run.get", project_id=project, run_id=rid)
                    if info["state"] == "completed":
                        assert info["output_bytes"] == len((PREFIX + prompt).encode())
                        break
                    assert info["state"] in ("running", "queued"), info["state"]
                elif len(rows) == 10:
                    break
                if time.monotonic() - started > 30:
                    raise TimeoutError(name)
                time.sleep(.1)
            result[name] = dict(samples=len(rows), elapsed_ms=round(1000 * (time.monotonic() - started)),
                                median_kib=[median(col) for col in zip(*rows)],
                                peak_kib=[max(col) for col in zip(*rows)])

        project = request("project", "project.create", name="合成量測")["project_id"]
        sessions = [request(f"s{i}", "session.create", project_id=project)["session_id"] for i in range(9)]
        period = request("read", "system.status")["period"]

        def slots(key, n):
            request(key, "limits.set", period=period, max_active=n, limit_usd_micro=1000)

        def begin(key, session, text):
            return request(key, "run.start", project_id=project, session_id=session,
                           profile_id=MODEL, prompt=text, max_output_tokens=4096)["run_id"]

        slots("open", 1)
        request("enable", "system.resume", reason="baseline")
        time.sleep(1)
        measure("idle")
        prompt = "測試" * 600
        measure("active", begin("first", sessions[0], prompt))
        for i in range(7):
            rid = begin(f"h{i}", sessions[0], "history")
            frames = dict(v=1, id="watch", method="events.subscribe",
                          params=dict(project_id=project, run_id=rid, after_seq=0))
            response = cli("--watch", input=json.dumps(frames), check=True)
            assert json.loads(response.stdout.splitlines()[-1])["event"] == "run.completed"
        slots("hold", 0)
        for i, sid in enumerate(sessions[1:]):
            begin(f"q{i}", sid, "queue")
        state = request("status", "system.status")
        assert state["queue_depth"] == 8 and state["active_count"] == 0
        measure("history8_queue8")
        request("pause", "system.pause", reason="baseline")
        assert request("status", "system.status")["queue_depth"] == 0
        measure("paused")

    check(home, scenario, started=observe)
    return result


def main():
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account with assertions enabled")
    runs = []
    for _ in range(3):
        with tempfile.TemporaryDirectory(prefix="arch07-") as directory:
            runs.append(trial(Path(directory)))
    summary = {}
    for name in runs[0]:
        rows = [r[name] for r in runs]
        summary[name] = dict(median_ms=median(r["elapsed_ms"] for r in rows),
                             median_kib=[median(col) for col in zip(*(r["median_kib"] for r in rows))],
                             peak_kib=[max(col) for col in zip(*(r["peak_kib"] for r in rows))])
    print(json.dumps(dict(build=BUILD, sha256=hashlib.sha256(CORE.read_bytes()).hexdigest(),
                          columns=["core", "postgres", "total"], summary=summary, runs=runs), indent=2))


if __name__ == "__main__":
    main()
