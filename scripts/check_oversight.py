"""Stage 23. Synthetic decisions, persistent interventions and isolated TLS tests."""
import os
from pathlib import Path
import sys
import tempfile
import time

from check_storage import check
from check_skills import EXAMPLE
from synthetic import METERED, MODEL


def setup(r):
    p = r("p", "project.create", name="Orbit Payments")["project_id"]
    session = r("gm", "session.create", project_id=p)
    scope = dict(project_id=p, session_id=session["session_id"])
    team = r("org", "org.change", revision=0, plan=dict(action="establish", template="engineering",
             name="Alex", placement=dict(project_id=p, profile_id=MODEL)))
    r("go", "system.resume", reason="test")
    return scope, team


def feed(r, **filters):
    return r("feed", "oversight.list", **filters)


def act(r, kind, **target):
    rev = feed(r)["revision"]
    params = dict(revision=rev, reason="合成裁決理由", action=dict(kind=kind, **target))
    result = r("change"+str(rev), "oversight.change", **params)
    assert r("change"+str(rev), "oversight.change", **params) == result
    return result


def wait(r, project, rid, state):
    for _ in range(240):
        job = r("state", "run.get", project_id=project, run_id=rid)
        if job["state"] == state:
            return job
        time.sleep(.03)
    raise AssertionError(job)


def scenario(r, cli, restart):
    scope, team = setup(r)
    p = scope["project_id"]
    emp = dict(project_id=p, session_id=team["session_id"])
    extra = r("p2", "project.create", name="Second")["project_id"]
    second = dict(project_id=extra, session_id=r("second", "session.create", project_id=extra)["session_id"])
    view = feed(r)
    assert not view["enabled"] and view["office"] != view["gm"] and not view["frozen"]
    gm = dict(agent_id=view["gm"])
    assert any(t["kind"] == "org.changed" and t["gm_id"] == view["gm"] for t in feed(r, scope="gm")["items"])
    r("fake", "oversight.change", "invalid_request", action=dict(kind="enable"), revision=0, actor="gm", reason="x")
    r("deny", "oversight.change", "oversight_denied", action=dict(kind="freeze", agent_id=view["office"]), revision=0, reason="x")
    r("secret", "oversight.change", "sensitive_input", action=dict(kind="enable"), revision=0, reason="api_key: x")
    r("bad", "oversight.list", "invalid_request", scope="raw")
    grant = dict(capability="workspace.read", version="1.0.0")
    gid = r("grant", "tool.grant", **grant, **scope, ttl_seconds=300, snapshot="Private sample")["grant_id"]
    call = dict(**grant, **scope, grant_id="unknown", args=dict(max_bytes=100))
    r("badtool", "tool.invoke", "tool_denied", **call)
    issue = feed(r, scope="open")["items"][0]
    assert issue["risk"] == "access" and issue["agent_id"] == view["gm"]
    assert r("s", "system.status")["oversight_open"] == 1
    seq = issue["seq"]
    act(r, "request", seq=seq)
    r("early", "oversight.change", "oversight_stale", revision=1, reason="x", action=dict(kind="close", seq=seq))
    act(r, "respond", seq=seq)
    act(r, "close", seq=seq)
    assert feed(r)["open"] == 0
    detail = r("detail", "oversight.get", seq=seq)
    assert [x["kind"] for x in detail["history"]] == ["close","respond","request"]
    assert "Private sample" not in str(detail)
    r("old", "oversight.change", "oversight_stale", revision=0, reason="x", action=dict(kind="enable"))
    data = dict(profile_id=MODEL, prompt="私有內容", max_output_tokens=64)
    r("cost", "run.start", "budget_exceeded", **scope, **{**data, "profile_id":METERED})
    assert feed(r, scope="open")["items"][0]["risk"] == "cost"
    r("fund", "limits.set", period=r("s", "system.status")["period"], limit_usd_micro=100, max_active=0)
    rid = r("queue", "run.start", **data, **scope)["run_id"]
    act(r, "hold", run_id=rid)
    assert feed(r, scope="active")["items"][0]["held"]
    # A restart never sends queued paid work without a new review.
    restart(clean=True)
    lost = wait(r, p, rid, "failed")
    assert lost["error_code"] == "interrupted" and lost["usage"]["status"] == "released"
    assert not feed(r, scope="active")["items"]
    rid = r("requeue", "run.start", **data, **scope)["run_id"]
    act(r, "hold", run_id=rid)
    r("open", "limits.set", period=r("s", "system.status")["period"], limit_usd_micro=200000, max_active=1)
    unrelated = r("unrelated", "run.start", **data, **emp)["run_id"]
    wait(r, p, unrelated, "completed")
    wait(r, p, rid, "queued")
    act(r, "release", run_id=rid)
    wait(r, p, rid, "completed")
    quote = r("quote-grant", "tool.grant", **second, capability="cost.quote", version="1.0.0", ttl_seconds=300)
    grant_id = quote["grant_id"]
    r("server", "mcp.register", **second, grant_id=grant_id, channel=dict(transport="server_stdio"))
    skill = r("skill", "skill.install", markdown=EXAMPLE.read_text())
    r("bind", "skill.bind", **second, skill_id=skill["skill_id"], grant_ids=[grant_id], ttl_seconds=300)
    long = dict(profile_id=MODEL, prompt="模擬"*1000, max_output_tokens=3000)
    other = r("more", "run.start", **second, **long)["run_id"]
    wait(r, extra, other, "running")
    outcome = act(r, "freeze", **gm)
    assert outcome["effects"]["grants"] == 2 and outcome["effects"]["stopping"] == 1
    assert outcome["effects"]["skills"] == outcome["effects"]["mcp"] == 1
    wait(r, extra, other, "cancelled")
    restart(clean=True)
    assert feed(r)["frozen"][0]["agent_id"] == gm["agent_id"]
    for a in (scope,second):
        r("frozen", "run.start", "agent_suspended", **a, **data)
    r("blocked", "plan.preview", "agent_suspended", project_id=p, goal="新功能")
    r("denied", "tool.invoke", "tool_denied", **{**call,"grant_id":gid})
    done = r("independent", "run.start", **emp, **data)["run_id"]
    wait(r,p,done,"completed")
    r("pending", "oversight.change", "reconciliation_required", revision=feed(r)["revision"],
      action=dict(kind="restore", **gm), reason="x")
    r("resolve", "usage.resolve", run_id=other, actual_usd_micro=1, evidence_ref="invoice-confirmed")
    act(r,"restore",**gm)
    assert not r("tools", "tool.list", **scope)["items"]
    assert not r("mcp", "mcp.list", **second)["items"] and not r("skills", "skill.list", **second)["items"]
    assert not feed(r)["frozen"]
    assert feed(r, department_id=team["department_id"], profile_id=MODEL)["items"]
    rows = feed(r)
    assert len(rows["items"]) == 30 and rows["before_seq"]
    page = feed(r, before_seq=rows["before_seq"])
    assert page["items"] and page["items"][0]["seq"] < rows["before_seq"]
    assert "私有內容" not in str(rows) and "Private sample" not in str(page)
    assert all(item["project_id"] == extra for item in feed(r, project_id=extra)["items"])
    r("protect", "org.change", "organization_denied", revision=r("org", "org.snapshot")["revision"],
      plan=dict(action="archive", agent_id=view["office"], handover="PRIVATE_HANDOVER", confirm_revoke=True))
    denied = feed(r, scope="open")["items"][0]
    assert denied["risk"] == "interference" and denied["actor"] == "owner"
    assert "PRIVATE_HANDOVER" not in str(denied)
    r("idle", "limits.set", period=r("s", "system.status")["period"], limit_usd_micro=200000, max_active=0)
    queued = r("stop", "run.start", **emp, **data)["run_id"]
    act(r, "stop", run_id=queued)
    wait(r, p, queued, "cancelled")
    r("free", "limits.set", period=r("s", "system.status")["period"], limit_usd_micro=200000, max_active=1)
    act(r, "freeze", agent_id=team["agent_id"])
    r("freeze-employee", "run.start", "agent_suspended", **emp, **data)
    wait(r,p,r("gm-back","run.start", **scope,**data)["run_id"],"completed")


def remote(r, cli, restart, endpoint, bind):
    scope, _ = setup(r)
    profile = r("prof", "profile.create", kind="chat_completions", endpoint=endpoint, model="sample",
                limits=dict(context_tokens=8192, max_output_tokens=128, input_micro_per_million=250000,
                            output_micro_per_million=1000000, price_version="fixture"))["profile_id"]
    bind(profile)
    r("slots", "limits.set", period=r("s", "system.status")["period"], limit_usd_micro=300000, max_active=1)
    grant = r("grant", "tool.grant", **scope, capability="cost.quote", version="1.0.0", ttl_seconds=300)
    context = dict(history_turns=0, agent=dict(grant_id=grant["grant_id"], allow_quote_result=True, max_steps=3,
                                               max_total_tokens=30000, max_cost_usd_micro=6528, timeout_seconds=15))
    def denied(i):
        data = dict(**scope, profile_id=profile, max_output_tokens=128, prompt="denied", context=context)
        quote = r("quote", "run.estimate", **data)
        rid = r("try"+str(i), "run.start", **data, approval=quote["approval"])["run_id"]
        assert wait(r, scope["project_id"], rid, "failed")["error_code"] == "tool_denied"
    denied(1)
    denied(2)
    assert not feed(r)["frozen"]
    act(r,"enable")
    denied(3)
    assert not feed(r)["frozen"]
    denied(4)
    view = feed(r)
    assert view["frozen"][0]["agent_id"] == view["gm"]
    alert = next(item for item in view["items"] if item["risk"] == "emergency")
    detail = r("ev","oversight.get",seq=alert["seq"])
    assert detail["action"]["actor"] == "oversight" and detail["action"]["effects"]["grants"] == 1
    restart(clean=True)
    act(r,"disable")
    assert feed(r)["frozen"]
    act(r,"restore",agent_id=view["gm"])
    assert not r("tools","tool.list",**scope)["items"]
    print("Opt-in model-only repeated denials, automatic GM suspension and irreversible withdrawal OK")


if __name__ == "__main__":
    if sys.platform!="linux" or os.getuid()==0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch23-") as root:
        check(Path(root), scenario)
    print("Oversight, follow-up, selective hold, GM suspension, recovery, cost and history OK")
