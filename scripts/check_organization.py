"""Stage 18. Disposable company, real PostgreSQL, synthetic names and tasks."""
from pathlib import Path
import os
import sys
import tempfile
import time

from check_skills import EXAMPLE
from check_storage import check
from synthetic import METERED, MODEL


def scenario(request, cli, restart):
    def snapshot():
        return request("snapshot", "org.snapshot")

    def change(key, action, error=None, **fields):
        return request(key, "org.change", error, revision=snapshot()["revision"],
                       plan=dict(action=action, **fields))

    def scope(data):
        return dict(project_id=data["project_id"], session_id=data["session_id"])

    a = request("a", "project.create", name="Orbit")["project_id"]
    b = request("b", "project.create", name="Pulse")["project_id"]
    pa, pb = dict(project_id=a), dict(project_id=b)
    gm = request("session", "session.create", **pa)
    initial = snapshot()
    assert initial["gm"] == gm["agent_id"] != initial["oversight"]
    assert len(initial["templates"]) == 9 and not initial["employees"]
    change("bad", "establish", "organization_denied", template="oversight", name="A", placement=pa)
    change("bad", "establish", "invalid_request", template="qa", name="A", actor="owner", placement=pa)
    plan = dict(action="establish", name="Aria", template="research", placement=pa)
    request("no-model", "org.change", "profile_required", revision=0, plan=plan)
    plan["placement"] = dict(**pa, profile_id=MODEL)
    lead = request("first", "org.change", revision=0, plan=plan)
    assert request("first", "org.change", revision=0, plan=plan) == lead
    request("stale", "org.change", "organization_stale", revision=0, plan=plan)
    dept = lead["department_id"]
    staff = change("join", "hire", department_id=dept, name="Kai", placement=pa)
    other = change("qa", "establish", parent_id=dept, template="qa", name="Yuna", placement=dict(**pa,profile_id=METERED))
    agent = staff["agent_id"]
    second = change("assign", "assign", agent_id=agent, placement=dict(**pb, profile_id=MODEL))
    change("dup", "assign", "organization_denied", agent_id=agent, placement=pa)
    assert len(snapshot()["assignments"]) == 4
    for office in [initial["gm"], initial["oversight"]]:
        change("protected", "archive", "organization_denied", agent_id=office,
               handover="無待辦", confirm_revoke=True)
        change("protected", "assign", "organization_denied", agent_id=office,
               placement=dict(**pa, profile_id=MODEL))
    request("go", "system.resume", reason="test")
    old = scope(staff)
    def publish(key, owner, visibility):
        return request(key, "memory.publish", **scope(owner), visibility=visibility,
                       text="驗證樣本不包含客戶資料")["source_id"]

    shared = publish("shared", staff, "department")
    private = publish("private", staff, "session")
    original = publish("gm-doc", gm, "project")
    request("read", "memory.get", **scope(lead), source_id=shared)
    for target, doc in [(lead, private), (staff, original), (gm, shared), (other, shared), (second, shared)]:
        request("cross", "memory.get", "memory_denied", **scope(target), source_id=doc)
        assert not request("search", "memory.search", **scope(target), query=doc)["items"]
    request("bad-share", "memory.publish", "memory_denied", **old, visibility="project", text="test")
    request("config", "memory.configure", "memory_denied", **old, model_hash="off",
            idle_seconds=15, confirm_company=True)
    grant = dict(capability="cost.quote", version="1.0.0", ttl_seconds=300)
    gid = request("grant", "tool.grant", **old, **grant)["grant_id"]
    sid = request("install", "skill.install", markdown=EXAMPLE.read_text())["skill_id"]
    bid = request("bind", "skill.bind", **old, skill_id=sid, grant_ids=[gid], ttl_seconds=300)["binding_id"]
    mid = request("mcp", "mcp.register", **old, grant_id=gid, channel=dict(transport="server_stdio"))["mcp_id"]
    request("mcp-read", "mcp.describe", mcp_id=mid)
    read = dict(binding_id=bid, max_bytes=65536)
    request("load", "skill.load", **old, **read)
    request("cross", "skill.load", "skill_denied", **scope(lead), **read)
    assert not request("tools", "tool.list", **scope(lead))["items"]
    run = dict(**old, profile_id=MODEL, prompt="內部實驗", max_output_tokens=128,
               context=dict(history_turns=0))
    for method in ("run.estimate", "run.start"):
        request("wrong", method, "not_found", **{**run, "profile_id": METERED})
    request("attached", "run.estimate", "context_denied", **{**run, "context": dict(memory_ids=[private])})
    request("limit", "limits.set", period=request("s", "system.status")["period"],
            limit_usd_micro=1000, max_active=0)
    rid = request("run", "run.start", **run)["run_id"]
    move = dict(agent_id=agent, department_id=other["department_id"], placement=pa, confirm_revoke=True)
    change("busy", "transfer", "busy", **move)
    request("open", "limits.set", period=request("s", "system.status")["period"],
            limit_usd_micro=1000, max_active=1)
    for _ in range(100):
        if request("r", "run.get", **pa, run_id=rid)["state"] == "completed":
            break
        time.sleep(.04)
    snapshot_read = dict(**pa, run_id=rid, field="input_snapshot", offset=0)
    assert "研發工程師" in request("read", "run.read", **snapshot_read)["text"]
    change("failed", "transfer", "organization_denied", **{**move, "placement":dict(**pa, profile_id="bad")})
    request("load", "skill.load", **old, **read)
    moved = change("move", "transfer", **move)
    assert moved["model_source"] == "project_lead" and moved["profile_id"] == METERED
    assert moved["withdrawn"] == 2 and moved["session_id"] != old["session_id"]
    restart(clean=True)
    assert "內部實驗" in request("read", "run.read", **snapshot_read)["text"]
    request("denied", "run.start", "not_found", **run)
    request("grant2", "tool.grant", "not_found", **old, **grant)
    request("load", "skill.load", "skill_denied", **old, **read)
    request("mcp-read", "mcp.describe", "mcp_denied", mcp_id=mid)
    for target in [staff, moved, second]:
        request("get", "memory.get", "memory_denied", **scope(target), source_id=shared)
    request("dept", "memory.get", **scope(lead), source_id=shared)
    change("release", "release", session_id=moved["session_id"])
    new = change("back", "assign", agent_id=agent, placement=pa)
    assert new["session_id"] != moved["session_id"]
    assert new["profile_id"] == METERED
    request("budget", "run.estimate", **scope(new), profile_id=METERED, prompt="test", max_output_tokens=32)
    change("archive", "archive", agent_id=agent, handover="無未結事項", confirm_revoke=True)
    change("restore", "assign", "organization_denied", agent_id=agent, placement=pa)
    assert agent not in [x["agent_id"] for x in snapshot()["employees"]]
    entries = []
    params = {}
    while True:
        page = request("audit", "org.audit", **params)
        entries.extend(page["items"])
        if not page["before_seq"]:
            break
        params = dict(before_seq=page["before_seq"])
    assert any(e["agent_id"] == initial["gm"] for e in entries)
    assert any(e["run_id"] == rid and e["agent_id"] == agent for e in entries)
    assert sum(e["kind"] == "org.changed" for e in entries) == 8
    assert "內部實驗" not in str(entries)
    profile = request("remote", "profile.create", kind="chat_completions", model="example",
                      endpoint="https://example.invalid/v1/chat/completions",
                      limits=dict(context_tokens=8192, max_output_tokens=2048, input_micro_per_million=1,
                                  output_micro_per_million=1, price_version="test"))["profile_id"]
    remote = change("analyst", "establish", template="market", name="Nora",
                    placement=dict(**pa, profile_id=profile))
    analyst = change("analyst2", "hire", department_id=remote["department_id"], name="Yuki", placement=pa)
    assert analyst["profile_id"] == profile
    args = dict(**scope(analyst), prompt="規劃訪談", profile_id=profile, max_output_tokens=64)
    preview = request("price", "run.estimate", **args)
    assert "市場分析師" in preview["preview"][0]["content"] and preview["approval"]
    request("consent", "run.start", "approval_required", **args)
    request("disable", "profile.disable", profile_id=profile)
    request("deny-disabled", "run.estimate", "not_found", **args)
    change("fallback", "hire", "profile_required", department_id=remote["department_id"], name="Robin", placement=pa)
    request("archive-p", "project.archive", **pa)
    assert not snapshot()["assignments"]


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch18-") as root:
        check(Path(root), scenario)
    print("Organization, roles, access, reassignment, handover and oversight OK")
