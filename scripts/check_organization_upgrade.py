"""Upgrade a disposable Stage 17 or 18 company and verify old binaries refuse the new schema."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import check_storage


def before(request, cli, restart):
    pid = request("p", "project.create", name="既有公司")["project_id"]
    gm = request("s", "session.create", project_id=pid)
    scope = dict(project_id=pid, session_id=gm["session_id"])
    memory = request("m", "memory.publish", **scope, text="既有知識", visibility="project")
    staff = None
    if "--stage18" in sys.argv:
        office = request("office", "org.change", revision=0,
                         plan=dict(action="establish", name="市場主管", template="market",
                                   placement=dict(project_id=pid)))
        staff = request("hire", "org.change", revision=request("org", "org.snapshot")["revision"],
                        plan=dict(action="hire", name="分析師", department_id=office["department_id"],
                                  placement=dict(project_id=pid)))
    return gm, scope, memory["source_id"], staff


def verify(request, cli, restart):
    gm, scope, source, staff = previous
    assert request("s", "session.create", project_id=scope["project_id"]) == gm
    assert request("read", "memory.get", **scope, source_id=source)["text"] == "既有知識"
    company = request("org", "org.snapshot")
    assert company["gm"] == gm["agent_id"] and company["oversight"] != company["gm"]
    draft = request("plan", "plan.preview", project_id=scope["project_id"], goal="訂閱定價")
    if staff:
        assert draft["nodes"][0]["session_id"] == staff["session_id"]
    else:
        assert not company["employees"]
    request("new", "org.change", revision=company["revision"],
            plan=dict(action="establish", name="研發主管", template="research",
                      placement=dict(project_id=scope["project_id"])))
    restart(clean=True)
    assert request("read", "memory.get", **scope, source_id=source)["text"] == "既有知識"
    assert request("org", "org.snapshot")["oversight"] == company["oversight"]


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__ or len(sys.argv) < 2 or sys.argv[2:] not in ([], ["--stage18"]):
        raise SystemExit("Use non-root Linux with assertions and pass a trusted arch-core path [--stage18]")
    with tempfile.TemporaryDirectory(prefix="arch18-up-") as root:
        new = check_storage.CORE
        old = Path(sys.argv[1]).resolve(strict=True)
        check_storage.CORE = old
        previous = check_storage.check(Path(root), before)
        check_storage.CORE = new
        check_storage.check(Path(root), verify)
        env = dict(os.environ, HOME=root, XDG_DATA_HOME=root+"/data")
        blocked = subprocess.run([old, "--serve"], env=env, capture_output=True, timeout=20)
        assert blocked.returncode != 0 and b"unsupported Arch schema" in blocked.stderr
    print("Upgrade retained GM, receipts, memories and prior staffing, downgrade rejected OK")
