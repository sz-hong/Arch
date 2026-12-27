"""Observe Stage 44 delivery boundaries in disposable projects, without cloud calls.

This is a snapshot probe, not a requirement that future versions preserve gaps.
Run as a non-root Linux user after building arch-core, with the same dependencies
as check_development.py. Only the local release simulator is used.
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from check_deployment import configure
from check_product import LOGIN, setup
from check_release import COSTS, INDEX, save
from check_orders import CATALOG, api, setup as setup_shop
from check_storage import CORE, check


def accept(r, ref):
    plan = r("view", "plan.get", **ref)
    if blocker := (plan.get("delivery") or {}).get("blocker"):
        r("accept", "plan.decide", "build_required", **ref, revision=plan["revision"], action={"kind": "accept"})
        return {"plan": plan["state"], "checks": len(plan["checks"]), "blocker": blocker}
    result = r("accept", "plan.decide", **ref, revision=plan["revision"], action={"kind": "accept"})
    state = r("view", "plan.get", **ref)["state"]
    return {"plan": state, "checks": len(result["checks"]), "nodes": len(result["manifest"])}


def unlinked(r, cli, restart):
    ref, plan = setup(r, "建立圖片庫與標籤篩選功能")
    r("propose", "build.propose", "unsupported_goal", **ref, revision=plan["revision"], head="")
    status = r("ws", "workspace.status", project_id=ref["project_id"])
    assert status["head"] == ""
    return {"engineering": "unsupported_goal", "code_commits": 0, **accept(r, ref)}


def changed_target(r, cli, restart):
    ref, plan = setup(r, "完成登入互動原型")
    p = ref["project_id"]
    scope = dict(project_id=p)
    head = r("save", "workspace.save", **scope, head="", path="login.py", content=LOGIN)["oid"]
    report = r("build", "build.check", **scope, head=head, recipe="login",
               plan=dict(plan_id=ref["plan_id"], revision=plan["revision"]))
    assert report["passed"] and report["oid"] == head
    old = r("ws", "workspace.status", **scope)["deployment"]["current"]
    new = configure(r, p, head, old["oid"], environment="production")
    assert new["oid"] != old["oid"]
    check_row, = r("view", "plan.get", **ref)["checks"]
    return {"environments": [old["targets"]["environment"], new["targets"]["environment"]],
            "same_code": check_row["oid"] == head, "current": check_row["current"], **accept(r, ref)}


def standalone(r, cli, restart):
    p = r("p", "project.create", name="Orbit Static")["project_id"]
    configure(r, p)
    r("on", "system.resume", reason="local simulation")
    head = save(r, p, "", "Audit")
    request = dict(project_id=p, head=head, source=head, files=[INDEX], provider="local",
                   repository="", vercel="", costs=COSTS, limit=2000)
    quote = r("preview", "release.plan", **request)
    state = r("open", "release.open", request=request, approval=quote["approval"])
    for action in ["approve", "deploy", "check"]:
        state = r(action, "release.act", project_id=p, action=action, revision=state["revision"],
                  confirmation="")
    plans = r("plans", "plan.list", project_id=p)["items"]
    reports = r("ws", "workspace.status", project_id=p)["products"]["reports"]
    return {"provider": request["provider"], "phase": state["phase"], "plans": len(plans),
            "reports": len(reports)}


def cold_copy():
    """Exercise the README backup list and a complete cold copy on one host."""
    def connect(r, p, head):
        service = r("start-shop", "orders.start", project_id=p, head=head)
        ticket = r("ticket", "orders.ticket", project_id=p, session_id=service["session_id"],
                   account="customer")
        return service, api(service, "login", body=ticket)["token"]

    def seed(r, cli, restart):
        p = setup_shop(r)
        s = r("session", "session.create", project_id=p)
        mem = r("memory", "memory.publish", **scope(p, s), text="Orbit demo")
        head = r("save", "workspace.save", project_id=p, head="", path="shop.json", content=CATALOG)["oid"]
        service, token = connect(r, p, head)
        order = api(service, "orders", token, {"nonce": "synthetic-order-01", "cart": {"latte": 1}})
        r("stop-shop", "orders.stop", project_id=p, session_id=service["session_id"])
        return p, s, mem, head, order

    def scope(p, s):
        return {"project_id": p, "session_id": s["session_id"]}

    def read(r, cli, restart):
        p, s, mem, head, order = seeded
        assert r("p", "project.create", name="Mori Studio")["project_id"] == p
        assert r("read", "workspace.read", project_id=p, head=head, path="shop.json")["content"] == CATALOG
        assert r("mem", "memory.get", **scope(p, s), source_id=mem["source_id"])["text"] == "Orbit demo"
        service, token = connect(r, p, head)
        restored, = api(service, "orders", token)["orders"]
        assert (restored["id"], restored["total"]) == (order["id"], order["total"])
        r("stop-shop-after", "orders.stop", project_id=p, session_id=service["session_id"])

    with tempfile.TemporaryDirectory(prefix="arch-copy-") as folder:
        src, dst = (Path(folder) / name for name in ("src", "dst"))
        src.mkdir(mode=0o700)
        dst.mkdir(mode=0o700)
        seeded = check(src, seed)
        base, copy = src / "data/Arch", dst / "data/Arch"
        assert not (base / "postgres/postmaster.pid").exists()
        shutil.copytree(base, copy, ignore=shutil.ignore_patterns("managed-v1"))
        env = dict(os.environ, HOME=str(dst), XDG_DATA_HOME=str(dst / "data"))
        rejected = subprocess.run([CORE, "--serve"], env=env, capture_output=True, timeout=15)
        assert rejected.returncode != 0 and b"incomplete Arch cluster" in rejected.stderr
        shutil.copy2(base / "managed-v1", copy)
        check(dst, read)
        return {"without_marker": "incomplete Arch cluster", "with_marker": ["receipt", "git", "memory", "order"]}


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    for scenario in (unlinked, changed_target, standalone):
        with tempfile.TemporaryDirectory(prefix="arch-audit-") as folder:
            observed = check(Path(folder), scenario)
            print(json.dumps({scenario.__name__: observed}, sort_keys=True), flush=True)
    print(json.dumps({"cold_copy": cold_copy()}, sort_keys=True), flush=True)
