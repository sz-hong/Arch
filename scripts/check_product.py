"""Stage 22. Synthetic five-role product reviews with real isolated Python."""
from concurrent.futures import ThreadPoolExecutor
import os
import time
from pathlib import Path
import sys
import tempfile

from check_planning import wait
from check_deployment import configure
from check_storage import check
import check_workspace as ws

EXAMPLES = Path(__file__).resolve().parents[1] / "examples/products"
LOGIN = (EXAMPLES / "login.py").read_text()
TODO = (EXAMPLES / "todo.py").read_text()
BAD = "def login(account, code):\n    return True\n"


def setup(r, objective="完成登入與 Todo 互動原型"):
    project = r("p", "project.create", name="Orbit Studio")["project_id"]
    configure(r, project)
    r("session", "session.create", project_id=project)
    goal = dict(project_id=project, goal=objective)
    preview = r("preview", "plan.preview", **goal)
    plan = r("create", "plan.create", request=goal, preview_hash=preview["preview_hash"])
    r("start", "system.resume", reason="test")
    r("cap", "limits.set", max_active=1, limit_usd_micro=100000,
      period=r("status", "system.status")["period"])
    ref = dict(project_id=project, plan_id=plan["plan_id"])
    team = wait(r, ref, lambda p: p["state"] == "review")
    assert [n["key"] for n in team["nodes"]] == ["market", "research", "product", "engineering", "qa"]
    assert all(n["state"] == "verified" for n in team["nodes"])
    return ref, team


def scenario(r, cli, restart):
    ref, plan = setup(r)
    project = ref["project_id"]
    other = r("other", "project.create", name="Other")["project_id"]
    configure(r, other)
    scope = dict(project_id=project)
    head = ""

    def save(key, content, path="login.py"):
        nonlocal head
        head = r(key, "workspace.save", **scope, head=head, path=path, content=content)["oid"]

    def build(key, recipe="login", linked=True):
        revision = r("plan", "plan.get", **ref)["revision"]
        link = dict(plan_id=ref["plan_id"], revision=revision) if linked else None
        params = dict(**scope, recipe=recipe, head=head, plan=link)
        report = r(key, "build.check", **params)
        assert report == r(key, "build.check", **params)
        assert report["oid"] == head and len(report["sha256"]) == 64
        return report

    def accept(error=None):
        revision = r("plan", "plan.get", **ref)["revision"]
        return r("accept", "plan.decide", error, **ref, revision=revision, action=dict(kind="accept"))

    def preview(report, data, error=None):
        return r("try", "build.preview", error, **scope, head=head, report_id=report["report_id"], input=data)

    save("bad", BAD)
    invalid = dict(**scope, recipe="login", head=head)
    r("unknown", "build.check", "invalid_request", **invalid, command="other")
    r("cross", "build.check", "workspace_stale", project_id=other, head=head, recipe="login")
    r("bad-plan", "build.check", "plan_stale", **invalid, plan=dict(plan_id=ref["plan_id"], revision=1))
    failed = build("first")
    assert not failed["passed"] and sum(t["passed"] for t in failed["tests"]) == 2, failed
    entry = r("build-feed", "oversight.list", scope="open", **scope)["items"][0]
    assert entry["risk"] == "build" and entry["report_id"] == failed["report_id"]
    evidence = r("build-detail", "oversight.get", seq=entry["seq"])
    assert evidence["tests"] == failed["tests"] and evidence["related"]
    # Management reports expose only failed recipe names for the current head.
    mission = r("mission", "management.goal", revision=0, goal="完成登入", reason="檢查交付")
    strategy = r("mandate", "management.strategy", **scope, revision=0, goal_revision=mission["revision"],
                 objective="通過驗證", interval_hours=0, auto_balance=False, reason="檢視技術風險")

    def failures(key):
        r(key, "management.run", **scope, revision=strategy["revision"])
        return r("data", "management.get", **scope)["reports"][0]["snapshot"]["work"]["build_failures"]

    assert failures("before-fix") == ["login"]
    login = dict(kind="login", account="guest@example.test", code="246810")
    preview(failed, login, "build_required")
    accept("build_required")
    # Stage 21 dispatch to this plan's actual engineering specialist. The synthetic model returns the reference patch.
    engineering = plan["nodes"][3]["session_id"]
    task = ws.dispatch(r, "fix", dict(**scope, session_id=engineering, head=head, path="login.py",
                                      start=0, end=len(BAD.encode()), instruction=LOGIN))
    ws.wait(r, task)
    r("stage", "workspace.stage", **task)
    review = r("review", "workspace.review", **task)
    assert review["merged"] == LOGIN
    head = r("merge", "workspace.integrate", **task, review_hash=review["review_hash"], content=LOGIN)["oid"]
    first = build("fixed")
    assert first["passed"], first
    assert failures("after-fix") == []
    assert preview(first, login)["value"] is True
    assert preview(first, {**login, "code": "000000"})["value"] is False
    preview(first, {**login, "account": "personal@example.com"}, "invalid_request")
    save("todo", TODO, "todo.py")
    preview(first, login, "build_required")
    accept("build_required")
    todo = build("todo-check", "todo")
    assert todo["passed"], todo
    add = dict(kind="todo", action="add", items=[], value=" 驗收 ")
    items = preview(todo, add)["value"]
    assert items == [["驗收", False]]
    toggle = dict(kind="todo", action="toggle", items=items, value="0")
    assert preview(todo, toggle)["value"] == [["驗收", True]]
    assert preview(todo, {**toggle, "action": "remove"})["value"] == []
    preview(todo, {**toggle, "value": "-1"}, "invalid_request")
    preview(todo, login, "build_required")
    latest = build("login-again")
    restart(clean=True)
    assert preview(latest, login)["value"] is True
    current = r("plan", "plan.get", **ref)
    assert len(current["checks"]) == 2 and all(t["current"] for t in current["checks"])
    r("rework", "plan.decide", **ref, revision=current["revision"],
      action=dict(kind="rework", node="qa", reason="補充反例", replace=False))
    wait(r, ref, lambda p: p["state"] == "review")
    accept("build_required")
    assert build("qa-login")["passed"] and build("qa-todo", "todo")["passed"]
    accepted = accept()
    assert len(accepted["checks"]) == 2 and len(accepted["manifest"]) == 5
    assert r("s", "system.status")["budget"]["held"] == 0
    for name, content, error in [
        ("syntax", "def login(:", "compile"),
        ("exception", "def login(a,b):\n    return 1/0", "runtime"),
        ("file", "open('/etc/os-release')", "runtime"),
        ("network", "import _socket\n_socket.socket()", "worker_failed"),
        ("spawn", "import os\nos.fork()", "worker_failed"),
        ("output", "def login(a,b): return 'x'*20000", "output_limit"),
        ("loop", "while True: pass", ("worker_timeout", "worker_failed")),
    ]:
        save(name, content)
        report = build(name+"-run", linked=False)
        expected = (error,) if isinstance(error, str) else error
        assert not report["passed"] and report["error"] in expected, report
        if name == "syntax":
            assert report["line"] == 1
    with ThreadPoolExecutor(max_workers=1) as pool:
        job = pool.submit(r, "blocked", "build.check", "worker_interrupted", **scope, head=head, recipe="login")
        for _ in range(50):
            if r("status", "system.status")["active_count"]:
                break
            time.sleep(.005)
        else:
            raise AssertionError("Build slot never occupied")
        r("racing", "build.check", "busy", **scope, head=head, recipe="login")
        r("pause", "system.pause", reason="test")
        job.result(timeout=3)
    assert not r("status", "system.status")["active_count"]
    r("off", "build.check", "paused", **scope, head=head, recipe="login")
    assert not any("guest@example.test" in str(e) for e in r("audit", "org.audit")["items"])


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch22-") as root:
        check(Path(root), scenario)
    print("Isolated Python, five-role plan, repair, previews, stale/rework gates, limits and restart OK")
