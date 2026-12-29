"""Stage 19. Verify the scheduler against a real disposable Core and PostgreSQL."""
from pathlib import Path
import os
import sys
import tempfile
import time

from check_storage import check


def wait(request, reference, condition):
    for _ in range(180):
        plan = request("status", "plan.get", **reference)
        if condition(plan):
            return plan
        time.sleep(.06)
    raise AssertionError([(n["key"], n["state"], n["reason"]) for n in plan["nodes"]])


def tree(request, cli, restart):
    from check_oversight import act
    from check_training import org

    project = request("north", "project.create", name="North")["project_id"]
    other = request("south", "project.create", name="South")["project_id"]
    placement = dict(project_id=project)
    top = org(request, "top", "establish", template="hr", name="Tara", placement=placement)
    middle = org(request, "middle", "establish", template="finance", name="Finn",
                 placement=placement, parent_id=top["department_id"])
    leaf = org(request, "leaf", "establish", template="market", name="Mina",
               placement=placement, parent_id=middle["department_id"])
    worker = org(request, "worker", "hire", name="Lee", placement=placement,
                 department_id=leaf["department_id"])
    for member in (top, leaf, worker):
        org(request, "assign-" + member["agent_id"], "assign", agent_id=member["agent_id"],
            placement=dict(project_id=other))
    goal = dict(project_id=project, goal="開發訂閱費用試算器")
    # Even with both a worker and a local lead, the missing middle manager
    # disqualifies this branch in the second project.
    cross = request("cross", "plan.preview", project_id=other, goal=goal["goal"])
    assert cross["nodes"][0]["department_id"] is None
    draft = request("draft", "plan.preview", **goal)
    market = draft["nodes"][0]
    assert market["department_id"] == leaf["department_id"] and market["department"].count(" / ") == 2
    assert market["lead_id"] == leaf["agent_id"] and market["session_id"] == worker["session_id"]
    created = request("start", "plan.create", request=goal, preview_hash=draft["preview_hash"])
    ref = dict(project_id=project, plan_id=created["plan_id"])
    for manager in (top, middle):
        request("release-" + manager["agent_id"], "org.change", "busy",
                revision=request("snapshot", "org.snapshot")["revision"],
                plan=dict(action="release", session_id=manager["session_id"]))
    act(request, "freeze", agent_id=top["agent_id"])
    request("on", "system.resume", reason="test")
    partial = wait(request, ref, lambda p: p["nodes"][1]["state"] == "submitted")
    assert partial["nodes"][0]["dispatch_hold"] == "lead_suspended"
    assert not partial["nodes"][0]["attempts"]
    act(request, "restore", agent_id=top["agent_id"])
    dispatched = wait(request, ref, lambda p: p["nodes"][0]["state"] == "submitted")
    assert dispatched["nodes"][0]["attempts"][0]["session_id"] == worker["session_id"]
    request("stop", "plan.decide", **ref, revision=dispatched["revision"], action=dict(kind="cancel"))
    org(request, "released", "release", session_id=middle["session_id"])
    print("Nested project delegation, ancestor suspension and release OK")


def scenario(request, cli, restart):
    a = request("project", "project.create", name="Orbit")["project_id"]
    b = request("other", "project.create", name="Pulse")["project_id"]
    goal = dict(project_id=a, goal="開發訂閱費用試算器")
    request("bad", "plan.preview", "sensitive_input", project_id=a, goal="api_key: test")
    request("fake", "plan.preview", "invalid_request", **goal, actor="gm")
    draft = request("preview", "plan.preview", **goal)
    assert draft["template"] == "pricing.v1" and len(draft["nodes"]) == 5
    assert not request("org", "org.snapshot")["employees"]
    request("stale", "plan.create", "plan_stale", request=goal, preview_hash="0"*64)
    args = dict(request=goal, preview_hash=draft["preview_hash"])
    created = request("go", "plan.create", **args)
    assert request("go", "plan.create", **args) == created
    request("dup", "plan.create", "plan_stale", **args)
    org = request("org", "org.snapshot")
    assert len(org["employees"]) == 10 and len(org["departments"]) == 5
    reference = dict(project_id=a, plan_id=created["plan_id"])
    request("other", "plan.get", "not_found", project_id=b, plan_id=reference["plan_id"])
    assert not request("list", "plan.list", project_id=b)["items"]
    request("archive", "project.archive", "plan_active", project_id=a)
    paused = request("get", "plan.get", **reference)
    assert all(n["state"] == "waiting" for n in paused["nodes"])
    request("release", "org.change", "busy", revision=org["revision"],
            plan=dict(action="release", session_id=paused["nodes"][0]["session_id"]))
    request("early", "plan.decide", "plan_stale", **reference, revision=1, action=dict(kind="accept"))
    from check_oversight import act, feed
    gm = feed(request)["gm"]
    lead = paused["nodes"][0]["lead_id"]
    assert lead and lead != gm
    act(request, "freeze", agent_id=lead)
    request("on", "system.resume", reason="test")
    partial = wait(request, reference, lambda p: p["nodes"][1]["state"] == "submitted")
    assert partial["nodes"][0]["dispatch_hold"] == "lead_suspended"
    assert not partial["nodes"][0]["attempts"] and not partial["nodes"][1]["dispatch_hold"]
    act(request, "restore", agent_id=lead)
    queued = wait(request, reference, lambda p: p["revision"] == 3)
    assert [n["state"] for n in queued["nodes"]] == ["submitted"]*2 + ["waiting"]*3
    first = queued["nodes"][0]["attempts"][0]["run_id"]
    act(request, "freeze", agent_id=gm)
    restart(clean=True)
    held = request("held", "plan.get", **reference)
    assert all(n["dispatch_hold"] == "gm_suspended" for n in held["nodes"])
    request("limits", "limits.set", period=request("s", "system.status")["period"],
            limit_usd_micro=100000, max_active=1)
    act(request, "freeze", agent_id=lead)
    act(request, "restore", agent_id=gm)
    progress = wait(request, reference, lambda p: p["nodes"][1]["state"] == "verified")
    assert progress["nodes"][0]["attempts"][0]["state"] == "queued"
    assert progress["nodes"][0]["dispatch_hold"] == "lead_suspended"
    act(request, "restore", agent_id=lead)
    done = wait(request, reference, lambda p: p["state"] == "review")
    assert done["nodes"][0]["attempts"][0]["run_id"] == first
    assert all(n["state"] == "verified" and len(n["digest"]) == 64 for n in done["nodes"])
    assert done["nodes"][0]["digest"] in done["nodes"][2]["attempts"][0]["output"]
    assert done["nodes"][0]["digest"] not in done["nodes"][3]["attempts"][0]["output"]
    assert all(n["session_id"] for n in request("preview", "plan.preview", **goal)["nodes"])
    assert all(not n["session_id"] for n in request("preview", "plan.preview", project_id=b, goal=goal["goal"])["nodes"])
    retry = dict(**reference, revision=done["revision"],
                 action=dict(kind="rework", node="market", reason="補充年繳限制", replace=True))
    decision = request("back", "plan.decide", **retry)
    assert set(decision["affected"]) == {"market", "product", "qa"}
    assert request("back", "plan.decide", **retry) == decision
    request("stale-review", "plan.decide", "plan_stale", **reference,
            revision=done["revision"], action=dict(kind="accept"))
    new = wait(request, reference, lambda p: p["state"] == "review")
    assert new["nodes"][0]["session_id"] != done["nodes"][0]["session_id"]
    assert [len(n["attempts"]) for n in new["nodes"]] == [2, 1, 2, 1, 2]
    assert "補充年繳限制" in new["nodes"][0]["attempts"][1]["output"]
    assert new["nodes"][3]["digest"] == done["nodes"][3]["digest"]
    qa = dict(kind="rework", node="qa", reason="補反例", replace=False)
    request("qa", "plan.decide", **reference, revision=new["revision"], action=qa)
    final = wait(request, reference, lambda p: p["state"] == "review")
    request("third", "plan.decide", "rework_limit", **reference, revision=final["revision"], action=qa)
    accepted = request("accept", "plan.decide", **reference, revision=final["revision"], action=dict(kind="accept"))
    assert accepted["manifest"]["qa"]["attempt"] == 3
    qa_member = next(x for x in final["nodes"] if x["key"] == "qa")
    stats = request("trace", "performance.get", project_id=a, session_id=qa_member["session_id"])["mock"]
    assert stats["attempts"] == 3 and stats["units"] == 1 and stats["repeats"] == 2
    assert stats["decided"] == 0
    assert request("list", "plan.list", project_id=a)["items"][0]["state"] == "accepted"
    audit = request("audit", "org.audit")["items"]
    assert any(e["plan_id"] == reference["plan_id"] and e["decision_kind"] == "accept" for e in audit)
    assert "補反例" not in str(audit) and goal["goal"] not in str(audit)
    # Opting into team review keeps simulations distinct and only hands off digests.
    team = dict(**goal, team_review=True)
    draft = request("preview", "plan.preview", **team)
    plan = request("team", "plan.create", request=team, preview_hash=draft["preview_hash"])
    team_ref = dict(project_id=a, plan_id=plan["plan_id"])
    simulated = wait(request, team_ref, lambda x: x["state"] == "review")
    assert simulated["briefing"]["simulated"] == 5 and simulated["briefing"]["passed"] == 0
    assert simulated["briefing"]["handoffs"] == 5
    assert all(h["mode"] == "digest" for n in simulated["nodes"] for h in n["attempts"][0]["handoffs"])
    request("accept-team", "plan.decide", **team_ref, revision=simulated["revision"], action=dict(kind="accept"))
    request("off", "limits.set", period=request("s", "system.status")["period"], max_active=0, limit_usd_micro=100000)
    draft = request("preview", "plan.preview", **goal)
    reference["plan_id"] = request("second", "plan.create", request=goal, preview_hash=draft["preview_hash"])["plan_id"]
    wait(request, reference, lambda p: p["revision"] == 3)
    request("cancel", "plan.decide", **reference, revision=3, action=dict(kind="cancel"))
    cancelled = request("cancelled", "plan.get", **reference)
    assert cancelled["state"] == "cancelled"
    assert all(n["state"] == "cancelled" for n in cancelled["nodes"])
    assert not request("status", "system.status")["queue_depth"]
    request("close", "project.archive", project_id=a)

    # A metered simulation needs its own consent and a real budget hold.
    org = request("org", "org.snapshot")
    request("marketing", "org.change", revision=org["revision"],
            plan=dict(action="establish", name="推廣主管", template="marketing",
                      placement=dict(project_id=b, profile_id="mock-metered")))
    period = request("s", "system.status")["period"]
    request("zero", "limits.set", period=period, max_active=1, limit_usd_micro=0)
    launch = dict(project_id=b, goal="上市推廣")
    draft = request("preview", "plan.preview", **launch)
    created = request("campaign", "plan.create", request=launch, preview_hash=draft["preview_hash"])
    ref = dict(project_id=b, plan_id=created["plan_id"])
    ready = wait(request, ref, lambda p: p["nodes"][3]["state"] == "approval")
    quote = request("quote", "plan.quote", **ref, node="marketing")
    assert quote["origin"] is None and quote["reserved"] > 0
    action = dict(kind="authorize", node="marketing", approval=quote["approval"])
    request("denied", "plan.decide", "budget_exceeded", **ref, revision=ready["revision"], action=action)
    assert not request("get", "plan.get", **ref)["nodes"][3]["attempts"]
    request("fund", "limits.set", period=period, max_active=1, limit_usd_micro=100000)
    request("grant", "plan.decide", **ref, revision=ready["revision"], action=action)
    done = wait(request, ref, lambda p: p["state"] == "review")
    assert 0 < done["nodes"][3]["attempts"][0]["actual"] <= quote["reserved"]


def remote(request, cli, restart, endpoint, bind):
    # Local TLS provider from check_gateway. No third-party model or real API key.
    p = request("project", "project.create", name="Launch")["project_id"]
    profile = request("profile", "profile.create", kind="chat_completions", model="sample", endpoint=endpoint,
                      limits=dict(context_tokens=8192, max_output_tokens=32, input_micro_per_million=1000000,
                                  output_micro_per_million=2000000, price_version="test"))["profile_id"]
    bind(profile)
    team = request("team", "org.change", revision=0, plan=dict(action="establish", name="Mira", template="market",
            placement=dict(project_id=p, profile_id=profile)))
    request("go", "system.resume", reason="test")
    request("fund", "limits.set", period=request("s", "system.status")["period"], max_active=1, limit_usd_micro=200000)
    goal = dict(project_id=p, goal="產品上市")
    draft = request("preview", "plan.preview", **goal)
    plan = request("create", "plan.create", request=goal, preview_hash=draft["preview_hash"])
    ref = dict(project_id=p, plan_id=plan["plan_id"])
    ready = wait(request, ref, lambda p: p["nodes"][1]["state"] == "verified")
    assert ready["nodes"][0]["state"] == "approval" and not ready["nodes"][0]["attempts"]
    quote = request("quote", "plan.quote", **ref, node="market")
    assert quote["reserved"] == 8256 and len(quote["messages"]) == 2 and quote["origin"] == endpoint.removesuffix("/v1/chat/completions")
    action = dict(kind="authorize", node="market", approval="0"*64)
    request("invalid", "plan.decide", "approval_required", **ref, revision=ready["revision"], action=action)
    # A quote is bound to the exact assignee even for the same profile and prompt.
    from check_training import org
    new = org(request, "specialist", "hire", department_id=team["department_id"],
              name="Sky", placement=dict(project_id=p, profile_id=profile))
    request("move", "operations.transfer", **ref, revision=ready["revision"], node="market",
            session_id=new["session_id"], reason="改由同部門專員處理")
    ready = wait(request, ref, lambda p: p["nodes"][0]["state"] == "approval")
    assert ready["nodes"][0]["session_id"] == new["session_id"]
    action["approval"] = quote["approval"]
    request("obsolete", "plan.decide", "approval_required", **ref, revision=ready["revision"], action=action)
    action["approval"] = request("new-quote", "plan.quote", **ref, node="market")["approval"]

    def board():
        return request("board", "operations.get", project_id=p)

    def policy(key, cap, paused=False, error=None):
        request(key, "operations.set", error, project_id=p, revision=board()["revision"],
                priority=2, suspended=paused, cap=cap, reason="核對額度")

    from check_oversight import act
    act(request, "freeze", agent_id=team["agent_id"])
    request("held-quote", "plan.quote", "plan_stale", **ref, node="market")
    request("held-approval", "plan.decide", "plan_stale", **ref, revision=ready["revision"], action=action)
    assert board()["held"] == 0
    act(request, "restore", agent_id=team["agent_id"])
    assert board()["forecast"] == 8256
    policy("low", 8255)
    request("too-small", "plan.decide", "project_budget", **ref, revision=ready["revision"], action=action)
    assert board()["held"] == 0
    policy("pause", 8256, True)
    request("paused", "plan.decide", "project_suspended", **ref, revision=ready["revision"], action=action)
    policy("exact", 8256)
    period = request("s", "system.status")["period"]
    request("stop-queue", "limits.set", period=period, max_active=0, limit_usd_micro=200000)
    request("authorize", "plan.decide", **ref, revision=ready["revision"], action=action)
    assert board()["held"] == 8256 and board()["forecast"] == 0
    policy("below-held", 8255, error="project_budget")
    policy("hold-queue", 8256, True)
    request("start-queue", "limits.set", period=period, max_active=1, limit_usd_micro=200000)
    time.sleep(.25)
    assert board()["plans"][0]["nodes"][0]["run"] == "queued"
    policy("release-queue", 8256)
    review = wait(request, ref, lambda p: p["nodes"][0]["state"] == "review")
    assert review["nodes"][0]["attempts"][0]["output"] == "茶🍵"
    assert review["nodes"][2]["state"] == "waiting"
    unrelated = request("direct", "run.estimate", project_id=p, session_id=review["nodes"][0]["session_id"],
                        profile_id=profile, prompt="new", max_output_tokens=32)["preview"]
    assert len(unrelated) == 2 and "茶🍵" not in str(unrelated)
    request("verify", "plan.decide", **ref, revision=review["revision"], action=dict(kind="verify", node="market"))
    done = wait(request, ref, lambda p: p["state"] == "review")
    assert "茶🍵" in done["nodes"][2]["attempts"][0]["output"]
    assert request("s", "system.status")["budget"]["spent"] == 21
    totals = board()
    assert (totals["spent"], totals["held"], totals["forecast"]) == (21, 0, 0)
    node = totals["plans"][0]["nodes"][0]
    assert node["passed"] == node["decided"] == 1 and node["candidate"] is None
    policy("below-spent", 20, error="project_budget")
    stats = request("verified", "performance.get", project_id=p, session_id=review["nodes"][0]["session_id"])["real"]
    assert stats["accepted"] == 1 and stats["unit_cost"] == 21
    print("Plan consent, real local TLS dispatch, review and scoped handoff OK")


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch-tree-") as root:
        check(Path(root), tree)
    with tempfile.TemporaryDirectory(prefix="arch19-") as root:
        check(Path(root), scenario)
    print("DAG, assignment isolation, queue recovery, rework, acceptance and cancellation OK")
