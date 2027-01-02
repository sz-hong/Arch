"""Stage 31. Local GM reports, independent oversight and Owner decisions."""

import os
from pathlib import Path
import sys
import tempfile
import time

from check_storage import check
from check_training import org
from check_oversight import act, feed
from synthetic import METERED, MODEL


def scenario(r, cli, restart, home):
    def project(name):
        p = r(name, "project.create", name=name)["project_id"]
        r("gm" + name, "session.create", project_id=p)
        return p

    def data(pid, **kw):
        return r("view", "management.get", project_id=pid, **kw)

    def plan(pid, key, goal):
        q = dict(project_id=pid, goal=goal)
        preview = r("preview", "plan.preview", **q)
        return r(key, "plan.create", request=q, preview_hash=preview["preview_hash"])["plan_id"]

    def strategy(pid, hours=0, auto=False, error=None):
        old = data(pid)
        return r(
            "mandate-" + pid + str(old["strategy"]["revision"]),
            "management.strategy",
            error,
            project_id=pid,
            revision=old["strategy"]["revision"],
            goal_revision=old["mission"]["revision"],
            interval_hours=hours,
            auto_balance=auto,
            objective="依序完成定價與通路驗證",
            reason="先檢查交付能力",
        )

    def inspect(pid, key, error=None):
        args = dict(project_id=pid, revision=data(pid)["strategy"]["revision"])
        result = r(key, "management.run", error, **args)
        if not error:
            assert r(key, "management.run", **args) == result
            return result["report_id"]

    def decide(pid, rid, key, approve=True, error=None):
        q = dict(project_id=pid, report_id=rid, approve=approve, reason="確認本輪建議")
        result = r(key, "management.decide", error, **q)
        if not error:
            assert result == r(key, "management.decide", **q)
            r("again-" + key, "management.decide", "management_stale", **q)
        return result

    a = project("Orbit Commerce")
    b = project("Atlas Research")
    assert data(a)["strategy"]["revision"] == 0 and not data(a)["reports"]
    inspect(a, "unconfigured", "management_stale")
    goal = dict(goal="提升訂閱產品的續約率", revision=0, reason="本季方向")
    r("secret", "management.goal", "sensitive_input", **{**goal, "goal": "api_key: synthetic"})
    r("actor", "management.goal", "invalid_request", **goal, actor="gm")
    r("goal", "management.goal", **goal)
    r("old-goal", "management.goal", "management_stale", **goal)
    strategy(a, 0, True, "invalid_request")
    strategy(a, 2, False, "invalid_request")
    one = plan(a, "first", "試算器訂閱方案")
    plan(a, "second", "企業訂閱方案")
    market = r("board", "operations.get", project_id=a)["plans"][0]["nodes"][0]
    dept = next(
        x["department_id"]
        for x in r("staff", "performance.list", project_id=a)["items"]
        if x["session_id"] == market["session_id"]
    )
    sky = org(r, "sky", "hire", name="Sky", department_id=dept, placement=dict(project_id=a))
    org(
        r,
        "marketing",
        "establish",
        template="marketing",
        name="行銷主管",
        placement=dict(project_id=b, profile_id=METERED),
    )
    plan(b, "launch", "產品上市推廣")
    r("small", "limits.set", period=r("s", "system.status")["period"], max_active=0, limit_usd_micro=100)
    strategy(b, 6)
    rid = inspect(b, "cost")
    report = data(b)["reports"][0]
    assert report["snapshot"]["risk"] == "company" and report["review"] == "owner_required"
    assert report["snapshot"]["proposal"]["action"] == "suspend" and report["decision"] is None
    assert not r("read", "operations.get", project_id=b)["suspended"]
    assert next(x for x in r("all", "operations.list")["items"] if x["project_id"] == b)["management_pending"]
    decide(a, rid, "foreign", error="management_stale")
    if "--studio" in sys.argv:
        from check_management_studio import exercise

        exercise(cli)
        return
    decide(b, rid, "reject", False)
    # Simulate elapsed time in the disposable database only. Clock control is
    # deliberately unavailable to the production app role.
    import psycopg

    def advance_clock(report_id):
        with psycopg.connect(
            host=str(home / ".arch-ipc"),
            dbname="postgres",
            user="arch_admin",
            password=(home / "data/Arch/database.key").read_text(),
        ) as db:
            assert (
                db.execute(
                    "UPDATE management_report SET created_at=now()-interval '2 days' WHERE id=%s",
                    (report_id,),
                ).rowcount
                == 1
            )

    old = inspect(b, "retry")
    r(
        "limit",
        "operations.set",
        project_id=b,
        revision=0,
        priority=1,
        suspended=False,
        cap=0,
        reason="先不支出",
    )
    decide(b, old, "stale", error="management_stale")
    fresh = inspect(b, "review")
    assert data(b)["reports"][0]["snapshot"]["risk"] == "project"
    decide(b, fresh, "suspend")
    board = r("board", "operations.get", project_id=b)
    assert board["suspended"] and board["cap"] == 0 and board["held"] == 0
    r("fund", "limits.set", period=r("s", "system.status")["period"], max_active=0, limit_usd_micro=200000)
    strategy(a, 1, True)
    # Company pause blocks the automatic cycle. A manual report only proposes.
    manual = inspect(a, "manual")
    before = data(a)["reports"]
    assert len(before) == 1 and before[0]["review"] == "owner_required"
    assert before[0]["snapshot"]["proposal"]["to"] == "Sky"
    assert before[0]["snapshot"]["work"]["total"] == 10
    gm = feed(r)["gm"]
    act(r, "freeze", agent_id=gm)
    inspect(a, "frozen", "agent_suspended")
    decide(a, manual, "no-approval", error="agent_suspended")
    assert data(a)["frozen"]
    act(r, "restore", agent_id=gm)
    r(
        "new-goal",
        "management.goal",
        **{**goal, "revision": data(a)["mission"]["revision"], "goal": "降低年度方案成本"}
    )
    assert not data(a)["strategy"]["current_goal"]
    inspect(a, "old-mandate", "management_stale")
    decide(a, manual, "old-decision", error="management_stale")
    strategy(a, 1, True)
    r("go", "system.resume", reason="啟動排程")
    for _ in range(100):
        reports = data(a)["reports"]
        if reports[0]["scheduled"]:
            break
        time.sleep(0.05)
    auto = reports[0]
    assert auto["scheduled"] and auto["review"] == "cleared", auto
    assert auto["decision"]["actor"] == "gm"
    assert auto["decision"]["outcome"]["session_id"] == sky["session_id"]
    assert r("check", "plan.get", project_id=a, plan_id=one)["nodes"][0]["session_id"] == sky["session_id"]
    assert not data(b)["strategy"]["current_goal"] and len(data(b)["reports"]) == 3
    audit = next(e for e in feed(r, scope="open")["items"] if e["kind"] == "management.moved")
    assert audit["role"] == "gm" and audit["risk"] == "delegation"
    assert any(
        e["kind"] == "management.checked" and e["role"] == "oversight" for e in feed(r, project_id=a)["items"]
    )
    restart(clean=True)
    assert data(a)["reports"] == reports
    # An open GM oversight case vetoes the next otherwise eligible auto transfer.
    r("stop", "system.pause", reason="調整分工")
    c = project("Beacon")
    plan(c, "third", "通路調查")
    plan(c, "fourth", "產品研究")
    org(r, "sam", "hire", name="Sam", department_id=dept, placement=dict(project_id=c, profile_id=MODEL))
    strategy(c, 6, True)
    r("go-again", "system.resume", reason="驗證監察")
    for _ in range(100):
        rows = data(c)["reports"]
        if rows:
            break
        time.sleep(0.05)
    assert rows and rows[0]["review"] == "oversight_hold" and rows[0]["decision"] is None, rows
    act(r, "close", seq=audit["seq"])
    advance_clock(rows[0]["id"])
    for _ in range(120):
        history = data(c)["reports"]
        if len(history) > 1:
            break
        time.sleep(0.05)
    assert len(history) == 2 and history[0]["scheduled"] and history[0]["review"] != "inspection_failed"
    # The earlier suggested task can already be queued by now. A later pass
    # may move the other waiting task once the oversight case is closed.
    if history[0]["decision"]:
        assert history[0]["review"] == "cleared"
        assert history[0]["snapshot"]["proposal"]["plan_id"] != rows[0]["snapshot"]["proposal"]["plan_id"]
        assert history[0]["snapshot"]["proposal"]["state"] in ("waiting", "approval")
        assert history[0]["decision"]["actor"] == "gm"
    # Keep a declined recommendation from resurfacing on every timer tick.
    r("pause-decline", "system.pause", reason="準備檢查額度")
    r(
        "reopen",
        "operations.set",
        project_id=b,
        revision=board["revision"],
        priority=1,
        suspended=False,
        cap=0,
        reason="暫不增加支出",
    )
    strategy(b, 24)
    cost_review = inspect(b, "cost-again")
    decide(b, cost_review, "decline-again", False)
    r("resume-decline", "system.resume", reason="繼續檢查")
    for _ in range(120):
        latest = data(b)["reports"][0]
        if latest["scheduled"]:
            break
        time.sleep(0.05)
    assert latest["review"] == "declined" and latest["snapshot"]["proposal"] is None, latest
    assert not r("read", "operations.get", project_id=b)["suspended"]
    print("GM mandates, snapshots, cost escalation, scoped balance, independent veto and restart OK")


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch31-") as root:
        check(Path(root), lambda *args: scenario(*args, Path(root)))
