"""Exercise the real Linux Worker with disposable, owner-controlled files only."""
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from hashlib import sha256
import fcntl
import json
import resource
import subprocess
import os
from pathlib import Path
import platform
import signal
import sys
import tempfile
import threading
import time

import psycopg

from check_storage import CORE, check


def workers():
    found = []
    for path in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            args = path.read_bytes().split(b"\0")
        except (PermissionError, ProcessLookupError, FileNotFoundError):
            continue
        if args[1:2] == [b"--sandbox-read"] and args[2:3] == [str(service[0]).encode()]:
            found.append(int(path.parent.name))
    return found


def exercise(home, request, cli, restart):
    root = home / "data/Arch"
    project = request("A", "project.create", name="研究")["project_id"]
    other = request("B", "project.create", name="行銷")["project_id"]
    session = request("S", "session.create", project_id=project)["session_id"]
    scope = dict(project_id=project, session_id=session)
    spec = dict(**scope, capability="workspace.file.read", version="1.0.0")
    work = root / "workspaces" / project
    outside = root / "workspaces" / other
    (work / "docs").mkdir(parents=True)
    outside.mkdir()
    content = "合成報表🍵".encode()
    name = "docs/測試.txt"
    target = work / name
    target.write_bytes(content)
    sibling = outside / "other.txt"
    # Even matching bytes must never authorize access to another workspace.
    sibling.write_bytes(content)
    request("enable", "system.resume", reason="synthetic")
    period = request("status", "system.status")["period"]
    request("limit", "limits.set", limit_usd_micro=0, period=period, max_active=1)

    def grant(key, path=name, data=content, error=None, ttl=300):
        return request(key, "tool.grant", error, **spec, ttl_seconds=ttl,
                       relative_path=path, sha256=sha256(data).hexdigest())

    def invoke(key, g, error=None, limit=32768):
        return request(key, "tool.invoke", error, **spec, grant_id=g["grant_id"],
                       args=dict(max_bytes=limit))

    for path in ["", "/etc/hosts", "../x", "docs/../x", "a//b", "./x", "C:\\file", "f\nx"]:
        grant("invalid", path, error="invalid_request")
    request("bad", "tool.grant", "invalid_request", **spec, ttl_seconds=1, relative_path=name, sha256="0")
    # Make the policy impossible to install. Setup must fail before any bytes are read.
    def lower_hard_limit():
        resource.setrlimit(resource.RLIMIT_NOFILE, (15, 15))

    failure = subprocess.run([CORE, "--sandbox-read", str(os.getpid())], cwd=root, env={},
                             input=f"32768\nworkspaces/{project}/{name}".encode(), capture_output=True,
                             timeout=3, preexec_fn=lower_hard_limit)
    assert failure.returncode == 70 and not failure.stdout
    g = grant("grant")
    assert request("list", "tool.list", **scope)["items"] == [g]
    assert g["path_hash"] == sha256(name.encode()).hexdigest()
    assert g["file_sha256"] == sha256(content).hexdigest()
    reply = invoke("first", g)
    assert reply["text"].encode() == content and reply["bytes"] == len(content)
    assert reply["sandbox"]["backend"] == "linux-x86_64-seccomp-v1"
    assert reply["output_sha256"] == g["file_sha256"]
    invoke("short", g, "output_limit", len(content)-1)
    request("cross", "tool.invoke", "tool_denied", **{**spec, "project_id": other},
            grant_id=g["grant_id"], args=dict(max_bytes=32768))
    target.write_bytes(b"new version")
    invoke("changed", g, "integrity_error")
    target.unlink()
    assert invoke("first", g) == reply
    target.symlink_to(sibling)
    invoke("swap", g, "tool_denied")
    target.unlink()
    target.hardlink_to(sibling)
    invoke("hardlink", g, "tool_denied")
    target.unlink()
    target.write_bytes(content)
    (work / "linked").symlink_to(outside, target_is_directory=True)
    os.mkfifo(work / "fifo")
    for i, path in enumerate(["linked/other.txt", "fifo", "docs", "missing"]):
        invoke(f"denied{i}", grant(f"path{i}", path), "tool_denied")
    for i, data in enumerate([b"\xff", b"bad\x00text", b"x"*32769]):
        (work / "unsafe").write_bytes(data)
        invoke(f"bad{i}", grant(f"unsafe{i}", "unsafe", data),
               "output_limit" if i == 2 else "invalid_text")
    (work / "full").write_bytes(b"x"*32768)
    assert invoke("full", grant("full-g", "full", b"x"*32768))["bytes"] == 32768

    # A write lease stalls only the worker opening our synthetic file. SIGIO
    # proves it reached open. No production sleep hooks or timing guesses.
    blocked = threading.Event()
    signal.signal(signal.SIGIO, lambda *_: blocked.set())
    # A second dependency is needed even when dispatching the file tool.
    skill = request("skill", "skill.install", markdown=(
        "---\nname: review\ndescription: 測試\nallowed-tools: workspace.file.read cost.quote\n---\nRead and quote."
    ))["skill_id"]
    for case in ("dependency", "unbind", "disable"):
        dep = request("dep-"+case, "tool.grant", **scope, capability="cost.quote",
                      version="1.0.0", ttl_seconds=300)["grant_id"]
        binding = request("bind-"+case, "skill.bind", **scope, skill_id=skill,
                          grant_ids=[dep, g["grant_id"]], ttl_seconds=300)["binding_id"]
        params = dict(**spec, skill_binding_id=binding, grant_id=g["grant_id"], args={"max_bytes": 1024})
        blocked.clear()
        with target.open("r+b") as f, ThreadPoolExecutor(max_workers=1) as pool:
            fcntl.fcntl(f, fcntl.F_SETLEASE, fcntl.F_WRLCK)
            pending = pool.submit(request, "run-"+case, "tool.invoke", "worker_interrupted", **params)
            assert blocked.wait(1)
            if case == "dependency":
                request("drop-dep", "tool.revoke", **scope, grant_id=dep)
            elif case == "unbind":
                request("unbind", "skill.unbind", **scope, binding_id=binding)
            else:
                request("disable", "skill.disable", skill_id=skill)
            pending.result(timeout=3)
            assert not workers()
        request("retry-"+case, "tool.invoke", "skill_denied", **params)
    history = request("audit-skill", "skill.history", skill_id=skill)["items"]
    assert sum(e["event"] == "tool.interrupted" for e in history) == 3

    for action in ("timeout", "expiry", "pause", "revoke"):
        key = "stall-" + action
        expected = {"timeout": "worker_timeout", "expiry": "tool_denied"}.get(action, "worker_interrupted")
        current = grant("short-grant", ttl=1) if action == "expiry" else g
        blocked.clear()
        with target.open("r+b") as f, ThreadPoolExecutor(max_workers=1) as pool:
            fcntl.fcntl(f, fcntl.F_SETLEASE, fcntl.F_WRLCK)
            future = pool.submit(invoke, key, current, expected)
            assert blocked.wait(1), (action, future.exception() if future.done() else "no lease notification")
            pid, = workers()
            for r, value in [(resource.RLIMIT_AS, 96 << 20), (resource.RLIMIT_CPU, 1),
                             (resource.RLIMIT_NOFILE, 16), (resource.RLIMIT_CORE, 0),
                             (resource.RLIMIT_NPROC, 0)]:
                assert resource.prlimit(pid, r) == (value, value)
            assert not Path(f"/proc/{pid}/environ").read_bytes()
            assert request("state", "system.status")["active_count"] == 1
            invoke(key, current, "in_progress")
            invoke(key, current, "id_conflict", 123)
            invoke("occupied-"+action, g, "busy")
            if action == "pause":
                request("pause", "system.pause", reason="test")
                request("resume", "system.resume", reason="test")
            elif action == "revoke":
                request("revoke", "tool.revoke", **scope, grant_id=g["grant_id"])
            future.result(timeout=3)
            assert not workers()
        invoke(key, current, expected)
        assert request("state", "system.status")["active_count"] == 0
    invoke("first", g, "tool_denied")
    audit = request("history", "tool.history", **scope)["items"]
    assert {"tool.dispatched","tool.failed","tool.interrupted","tool.revoked"} <= {e["event"] for e in audit}
    config = dict(host=str(home / ".arch-ipc"), port=5432, dbname="postgres", user="arch_admin",
                  password=(root / "database.key").read_text(), autocommit=True)
    with psycopg.connect(**config) as db:
        for table in ("event", "receipt"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE '%合成報表%'").fetchone()
        assert db.execute("SELECT count(*) FROM tool_file_result").fetchone() == (2,)
        assert db.execute("SELECT count(*) FROM tool_pending").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM usage").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM event WHERE kind='tool.dispatched' AND payload_json->>'operation_id'=%s",
                          (reply["operation_id"],)).fetchone() == (1,)
    # Crash after dispatch, before any result is available. The parent-death
    # signal must stop the worker and the next Core must settle without replay.
    new = grant("restart-grant")
    blocked.clear()
    with target.open("r+b") as f, ThreadPoolExecutor(max_workers=1) as pool:
        fcntl.fcntl(f, fcntl.F_SETLEASE, fcntl.F_WRLCK)
        future = pool.submit(invoke, "crash", new)
        assert blocked.wait(1)
        pid, = workers()
        restart()
        assert isinstance(future.exception(timeout=3), subprocess.CalledProcessError)
        for _ in range(50):
            try:
                if Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0] == "Z":
                    break
            except FileNotFoundError:
                break
            time.sleep(0.01)
        else:
            raise AssertionError("worker still running")
    invoke("crash", new, "worker_interrupted")
    assert request("state", "system.status")["active_count"] == 0
    assert invoke("after-restart", new)["text"].encode() == content
    restart(clean=True)
    assert invoke("after-restart", new)["text"].encode() == content
    invoke("first", g, "tool_denied")
    print("Worker controls, file isolation, caps, expiry, cancellation, replay and crash recovery OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or platform.machine() != "x86_64" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux x86_64 with assertions enabled")
    service = []
    with tempfile.TemporaryDirectory(prefix="arch-09-") as directory:
        home = Path(directory)
        check(home, partial(exercise, home), started=lambda pid, pg: service.append(pid))
