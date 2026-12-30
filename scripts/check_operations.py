"""Stage 30. Disposable projects, no live providers or secrets."""

import os
from pathlib import Path
import sys
import tempfile
import time

from check_storage import check
from check_planning import wait
from check_training import org
from check_oversight import act, feed
from synthetic import MODEL


def submitted(plan):
    """Both opening tasks are approved and queued."""
    return all(n["state"] == "submitted" for n in plan["nodes"][:2])


def scenario(r, cli, restart):
    def project(name):
        pid = r(name, "project.create", name=name)["project_id"]
        r("gm" + name, "session.create", project_id=pid)
        return pid

    def create(pid, key, goal):
        request = dict(project_id=pid, goal=goal)
        draft = r("draft", "plan.preview", **request)
        plan = r(key, "plan.create", request=request, preview_hash=draft["preview_hash"])
        return dict(project_id=pid, plan_id=plan["plan_id"])

    def read(pid):
        return r("board", "operations.get", project_id=pid)

    def policy(pid, key, priority=1, suspended=False, cap=None, error=None):
        p = dict(
            project_id=pid,
            revision=read(pid)["revision"],
            priority=priority,
            suspended=suspended,
            cap=cap,
            reason="合成營運決策",
        )
        result = r(key, "operations.set", error, **p)
        if not error:
            assert result == r(key, "operations.set", **p)
            r("old-" + key, "operations.set", "operations_stale", **p)
        return result

    def slots(n, key, error=None):
        r(
            key,
            "limits.set",
            error,
            max_active=n,
            limit_usd_micro=200000,
            period=r("status", "system.status")["period"],
        )

    a, b = project("Orbit Commerce"), project("Atlas Research")
    assert len(r("portfolio", "operations.list")["items"]) == 2
    assert read(a)["cap"] is None
    r(
        "fake",
        "operations.set",
        "invalid_request",
        project_id=a,
        priority=2,
        revision=0,
        suspended=False,
        reason="x",
    )
    policy(a, "invalid", 3, error="invalid_request")
    slots(3, "invalid-slots", "invalid_request")
    one = create(a, "one", "訂閱費用試算器與年度方案")
    two = create(b, "two", "企業採購平台市場研究")
    slots(0, "fund")
    first = read(a)["plans"][0]
    assert first["id"] == one["plan_id"] and len(first["nodes"][2]["needs"]) == 2
    assert first["nodes"][0]["load"] == 1 and read(a)["forecast"] == 5
    dept = next(
        x["department_id"]
        for x in r("roster", "performance.list", project_id=a)["items"]
        if x["session_id"] == first["nodes"][0]["session_id"]
    )
    new = org(r, "hire", "hire", department_id=dept, name="Sky", placement=dict(project_id=a))
    node = read(a)["plans"][0]["nodes"][0]
    assert node["candidate"]["session_id"] == new["session_id"]
    assert (
        r("pick", "plan.preview", project_id=a, goal="訂閱試算")["nodes"][0]["session_id"]
        == new["session_id"]
    )
    d = dict(
        **one, revision=first["revision"], node="market", session_id=new["session_id"], reason="平衡工作量"
    )
    r("impostor", "operations.transfer", "invalid_request", **d, actor="gm")
    r("foreign", "operations.transfer", "operations_stale", **{**d, "project_id": b})
    gm = r("company", "org.snapshot")["gm"]
    act(r, "freeze", agent_id=gm)
    r("gm-frozen", "operations.transfer", "operations_stale", **d)
    act(r, "restore", agent_id=gm)
    act(r, "freeze", agent_id=new["agent_id"])
    r("frozen", "operations.transfer", "operations_stale", **d)
    act(r, "restore", agent_id=new["agent_id"])
    policy(b, "priority", 2)
    policy(a, "pause", 0, True, 1000)
    if "--studio" in sys.argv:
        from check_operations_studio import exercise

        exercise(cli)
        return
    restart(clean=True)
    assert read(b)["priority"] == 2 and read(a)["suspended"]
    moved = r("move", "operations.transfer", **d)
    assert r("move", "operations.transfer", **d) == moved
    r("old-move", "operations.transfer", "operations_stale", **d)
    assert moved["previous_session"] == node["session_id"]
    slots(0, "zero")
    r("resume", "system.resume", reason="合成管線")
    wait(r, two, submitted)
    assert all(n["state"] == "waiting" for n in read(a)["plans"][0]["nodes"])
    policy(a, "resume-a", 0, cap=1000)
    queued = wait(r, one, submitted)
    assert queued["nodes"][0]["session_id"] == new["session_id"]
    assert read(a)["plans"][0]["nodes"][0]["candidate"] is None
    rid = queued["nodes"][0]["attempts"][0]["run_id"]
    act(r, "hold", run_id=rid)
    assert read(a)["plans"][0]["nodes"][0]["held"]
    slots(2, "two-workers")
    for _ in range(150):
        if r("status", "system.status")["active_count"] == 2:
            break
        time.sleep(0.03)
    else:
        raise AssertionError("No overlap between distinct projects")
    # The first two dispatches after reopening must be from distinct projects.
    starts = sorted((e for e in feed(r)["items"] if e["kind"] == "run.running"), key=lambda e: e["seq"])
    assert {e["project_id"] for e in starts[:2]} == {a, b}
    assert r("state", "run.get", project_id=a, run_id=rid)["state"] == "queued"
    act(r, "release", run_id=rid)
    wait(r, one, lambda p: p["state"] == "review")
    wait(r, two, lambda p: p["state"] == "review")
    # Queue low first. With one slot only the later, high priority project should start.
    slots(0, "zero2")
    low = create(a, "low", "續約規則")
    earlier = wait(r, low, submitted)
    high = create(b, "high", "市場分析")
    later = wait(r, high, submitted)
    runs = {n["attempts"][0]["run_id"] for p in (earlier, later) for n in p["nodes"] if n["attempts"]}
    assert len(runs) == 4
    slots(1, "single")
    for _ in range(100):
        starts = [e for e in feed(r)["items"] if e["kind"] == "run.running" and e["run_id"] in runs]
        if starts:
            assert min(starts, key=lambda e: e["seq"])["project_id"] == b
            break
        time.sleep(0.04)
    else:
        raise AssertionError("No prioritized dispatch")
    wait(r, high, lambda p: p["state"] == "review")
    wait(r, low, lambda p: p["state"] == "review")
    # Two new project sessions for one employee still share one execution slot.
    slots(0, "stop-shared")
    shared = []
    for name in ("Forest", "Delta"):
        pid = project(name)
        staff = org(r, "assign-" + name, "assign", agent_id=new["agent_id"],
                    placement=dict(project_id=pid, profile_id=MODEL))
        ref = create(pid, "plan-" + name, "使用者訪談")
        plan = wait(r, ref, submitted)
        market, research = plan["nodes"][:2]
        assert market["session_id"] == staff["session_id"]
        act(r, "hold", run_id=research["attempts"][0]["run_id"])
        shared.append((ref, market["attempts"][0]["run_id"]))
    assert read(pid)["plans"][0]["nodes"][0]["load"] == 2
    slots(2, "shared-workers")
    for ref, _ in shared:
        wait(r, ref, lambda p: p["nodes"][0]["state"] == "verified")
    events = [
        e["kind"]
        for e in reversed(feed(r)["items"])
        if e["run_id"] in {run for _, run in shared} and e["kind"] in ("run.running", "run.completed")
    ]
    assert events == ["run.running", "run.completed"] * 2, events
    print(
        "Operations, priority, assignments, dependencies, freeze, recovery and parallel plan claims OK",
        flush=True,
    )


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch30-") as root:
        check(Path(root), scenario)
