"""Upgrade a disposable Stage 17 through 46 company and verify old binaries refuse the new schema."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import check_storage

# With no stage flag the original upgrade fixture targets Stage 17.
STAGES = {f"--stage{n}": n for n in range(18, 47)}
STAGE = STAGES.get(sys.argv[2], 0) if len(sys.argv) == 3 else 17
HAS_MEETING = STAGE >= 20
HAS_WORKSPACE = STAGE >= 21
HAS_POLICY = STAGE >= 23
HAS_RESEARCH = STAGE >= 24
HAS_TRAINING = STAGE >= 25


def before(request, cli, restart):
    pid = request("p", "project.create", name="既有公司")["project_id"]
    gm = request("s", "session.create", project_id=pid)
    scope = dict(project_id=pid, session_id=gm["session_id"])
    memory = request("m", "memory.publish", **scope, text="既有知識", visibility="project")
    staff = None
    if STAGE >= 18:
        office = request("office", "org.change", revision=0,
                         plan=dict(action="establish", name="市場主管", template="market",
                                   placement=dict(project_id=pid)))
        staff = request("hire", "org.change", revision=request("org", "org.snapshot")["revision"],
                        plan=dict(action="hire", name="分析師", department_id=office["department_id"],
                                  placement=dict(project_id=pid)))
    plan = None
    if STAGE >= 19:
        goal = dict(project_id=pid, goal="訂閱定價")
        draft = request("draft", "plan.preview", **goal)
        plan = request("stage19", "plan.create", request=goal, preview_hash=draft["preview_hash"])
    if HAS_MEETING:
        current = request("prior", "plan.get", project_id=pid, plan_id=plan["plan_id"])
        request("room", "collab.open", project_id=pid, kind="meeting", agenda="原有會議",
                members=[m["session_id"] for m in current["nodes"][:2]], minutes=15)
    if STAGE >= 40:
        from check_deployment import TARGETS
        request("original-deployment", "deployment.confirm", project_id=pid, head="", previous="", targets=TARGETS)
    if HAS_WORKSPACE:
        request("old-code", "workspace.save", project_id=pid, head="", path="old.py", content="x = 42")
    if HAS_POLICY:
        from check_research import job
        request("slots", "limits.set", max_active=1, limit_usd_micro=100000,
                period=request("state", "system.status")["period"])
        request("resume", "system.resume", reason="合成舊資料")
        for i in range(3):
            job(request, scope, "old-"+str(i), f"批次加總 1 {i}", model="mock")
        request("prior-policy", "oversight.change", revision=0, action=dict(kind="enable"), reason="保留設定")
    if HAS_RESEARCH:
        from check_research import until, decide
        decide(request, "adopt", until(request, pid, "verified", "Algorithm"))
    if HAS_TRAINING:
        from check_training import roster
        study = until(request, pid, "adopt", "Algorithm")
        dept = office["department_id"]
        q = dict(project_id=pid, study_id=study["id"])
        request("teach", "training.change", **q, revision=study["revision"], course=0,
                department_id=dept, action="publish", reason="合成課程")
        roster(request, q, dept, "分析師", "passed")
    if STAGE >= 30:
        request("schedule","operations.set",project_id=pid,revision=0,priority=2,suspended=True,cap=50000,reason="保留既有排程")
    return gm, scope, memory["source_id"], staff, plan


def verify(request, cli, restart):
    gm, scope, source, staff, plan = previous
    board = request("ops", "operations.get", project_id=scope["project_id"])
    if STAGE >= 30:
        assert board["priority"] == 2 and board["suspended"]
        assert board["cap"] == 50000 and board["history"][0]["reason"] == "保留既有排程"
    else:
        assert board["priority"] == 1 and not board["suspended"]
        assert board["cap"] is None and not board["history"]
    management = request("management", "management.get", project_id=scope["project_id"])
    assert not management["reports"] and not management["strategy"]["revision"] and not management["mission"]["revision"]
    if HAS_POLICY:
        assert request("limits", "system.status")["max_active"] == 1
    assert request("s", "session.create", project_id=scope["project_id"]) == gm
    assert request("read", "memory.get", **scope, source_id=source)["text"] == "既有知識"
    company = request("org", "org.snapshot")
    assert company["gm"] == gm["agent_id"] and company["oversight"] != company["gm"]
    feed = request("feed", "oversight.list")
    assert feed["items"] and feed["office"] == company["oversight"] and feed["enabled"] == HAS_POLICY
    if HAS_POLICY:
        from check_research import until
        study = until(request, scope["project_id"], "adopt" if HAS_RESEARCH else "verified", "Algorithm")
        if HAS_RESEARCH:
            q = dict(project_id=scope["project_id"], study_id=study["id"])
            if HAS_TRAINING:
                history = request("old-profile", "performance.get", **scope)
                assert history["mock"]["attempts"]==3
                assert bool(history["history"][0]["system_hash"]) == (STAGE >= 26)
                assert request("lab","experiment.list",**scope)["items"]==[]
                growth = request("growth","learning.get",**scope)
                assert not growth["groups"] and not growth["log"] and growth["plan"] is None
                legacy = request("opportunities","autonomy.list",project_id=scope["project_id"])["items"]
                assert legacy and legacy[0]["fresh"] == (STAGE >= 28) and not legacy[0]["budgets"]
                learner = request("learner", "performance.get", project_id=scope["project_id"],
                                  session_id=staff["session_id"])
                assert any(a["action"]=="passed" for a in learner["assets"])
            else:
                assert not request("empty", "training.list", **q)["history"]
            assert request("local", "research.use", **q, revision=study["revision"],
                           session_id=scope["session_id"], input="批次加總 1 12")["output"] == "13"
        assert study["metrics"]["attempts"] == 3
    draft = request("plan", "plan.preview", project_id=scope["project_id"], goal="訂閱定價")
    if staff:
        assert draft["nodes"][0]["session_id"] == staff["session_id"]
    else:
        assert not company["employees"]
    if plan:
        pid = scope["project_id"]
        if STAGE >= 32:
            assert request("stage19", "plan.create", request=dict(project_id=pid, goal="訂閱定價"),
                           preview_hash=plan["preview_hash"]) == plan
            account = request("account", "governance.get", project_id=pid, session_id=staff["session_id"])
            assert account["cap"] is None and not account["active"]
        current = request("previous", "plan.get", plan_id=plan["plan_id"], project_id=pid)
        assert not current["developing"]
        assert not current["team_review"] and "briefing" not in current
        assert current["nodes"][0]["session_id"] == staff["session_id"]
        request("meet", "collab.open", project_id=pid, kind="meeting", agenda="升級驗證",
                members=[m["session_id"] for m in current["nodes"][:2]], minutes=15)
    else:
        request("new", "org.change", revision=company["revision"],
                plan=dict(action="establish", name="研發主管", template="research",
                          placement=dict(project_id=scope["project_id"])))
    pid = scope["project_id"]
    status = request("ws", "workspace.status", project_id=pid)
    assert status["products"]["project_report"] is None
    assert status["products"]["batches"] == []
    assert status["products"]["reports"] == []
    if HAS_WORKSPACE:
        assert request("old-file", "workspace.read", project_id=pid, head=status["head"], path="old.py")["content"] == "x = 42"
    else:
        assert status["head"] == ""
    from check_deployment import configure
    if STAGE >= 40:
        original = status["deployment"]["current"]
        assert original["targets"]["frontend"] == "Vercel" and original["roadmap"] is None
        request("blocked","workspace.save","roadmap_required",project_id=pid,head=status["head"],path="new.py",content="test")
        configure(request, pid, status["head"], original["oid"])
    else:
        assert status["deployment"]["current"] is None
        request("blocked","workspace.save","deployment_required",project_id=pid,head=status["head"],path="new.py",content="test")
        configure(request,pid,status["head"])
    version = request("save", "workspace.save", project_id=pid, head=status["head"], path="demo.txt", content="升級完成")
    restart(clean=True)
    assert request("ws", "workspace.status", project_id=pid)["head"] == version["oid"]
    assert request("read", "memory.get", **scope, source_id=source)["text"] == "既有知識"
    assert request("org", "org.snapshot")["oversight"] == company["oversight"]
    assert len(request("list", "collab.list", project_id=scope["project_id"])["items"]) == int(bool(plan)) + int(HAS_MEETING)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__ or len(sys.argv) not in (2, 3) or not STAGE:
        raise SystemExit("Use non-root Linux with assertions and pass a trusted arch-core path [--stage18 through --stage46]")
    with tempfile.TemporaryDirectory(prefix="arch18-up-") as root:
        new = check_storage.CORE
        old = Path(sys.argv[1]).resolve(strict=True)
        check_storage.CORE = old
        previous = check_storage.check(Path(root), before, model=False)
        check_storage.CORE = new
        check_storage.check(Path(root), verify, model=False)
        env = dict(os.environ, HOME=root, XDG_DATA_HOME=root+"/data")
        blocked = subprocess.run([old, "--serve"], env=env, capture_output=True, timeout=20)
        assert blocked.returncode != 0 and b"unsupported Arch schema" in blocked.stderr
    if STAGE >= 22:
        # The very first startup must install all migration guards, before any restart.
        with tempfile.TemporaryDirectory(prefix="arch23-fresh-") as root:
            check_storage.check(Path(root), lambda request, *_: request("feed", "oversight.list"), model=False)
            env = dict(os.environ, HOME=root, XDG_DATA_HOME=root+"/data")
            blocked = subprocess.run([old, "--serve"], env=env, capture_output=True, timeout=20)
            assert blocked.returncode != 0 and b"unsupported Arch schema" in blocked.stderr
    print("Upgrade retained GM, receipts, memories and prior staffing, downgrade rejected OK")
