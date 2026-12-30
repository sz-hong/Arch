"""Stage 13 synthetic function-calling provider. Run via check_gateway.py --agent."""
from http.server import BaseHTTPRequestHandler
import json
import subprocess
import threading
import time

import psycopg
from check_storage import CORE

calls = []
waiting, release = threading.Event(), threading.Event()
args = dict(input_tokens=80, output_tokens=50, input_micro_per_million=250000,
            output_micro_per_million=1000000)


class Provider(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert self.path == "/v1/chat/completions"
        assert self.headers["Authorization"] == "Bearer " + self.server.test_key
        assert self.headers["Accept"] == "application/json"
        assert body["stream"] is False and body["parallel_tool_calls"] is False
        assert body["model"] == "sample" and body["max_tokens"] == 128
        assert len(body["tools"]) == 1 and body["tools"][0]["function"]["name"] == "cost_quote"
        assert "grant_id" not in str(body) and "project_id" not in str(body)
        rows = body["messages"]
        prompt = rows[1]["content"]
        step = len(rows) // 2
        calls.append((prompt, step))
        if step > 1:
            assert rows[-1]["role"] == "tool"
            assert rows[-2]["tool_calls"][0]["id"] == rows[-1]["tool_call_id"]
            assert json.loads(rows[-1]["content"]) == {"quoted_usd_micro": 70 + step - 2}
        if (prompt in ("cancel", "crash", "timeout") and step == 2) or prompt == "revoke":
            waiting.set()
            if prompt == "revoke":
                release.wait(8)
            else:
                time.sleep(4)
                return
        if prompt == "direct" or (step > 1 and prompt not in ("loop", "reuse", "limit", "multi", "unknown")) or step == 3:
            reason = "stop"
            message = dict(role="assistant", content="費用試算完成 🍵")
        else:
            values = dict(args)
            if prompt == "scope":
                values["grant_id"] = "other"
            if prompt == "invalid":
                values["input_tokens"] = -1
            if prompt != "loop":
                values["output_tokens"] += step-1
            name = "workspace.read" if prompt == "denied" else "cost_quote"
            call = dict(id=f"call_{step}", type="function",
                        function=dict(name=name, arguments=json.dumps(values)))
            if prompt == "reuse":
                call["id"] = "same-id"
            if prompt == "credential":
                call["id"] = self.server.test_key
            message = dict(role="assistant", content=None, tool_calls=[call])
            if prompt == "parallel":
                message["tool_calls"].append(call)
            if prompt == "mixed":
                message["content"] = "do not forward this"
            reason = "tool_calls"
        reply = dict(model="sample-v3", choices=[dict(index=0, finish_reason=reason, message=message)],
                     usage=dict(prompt_tokens=101, completion_tokens=20, total_tokens=121))
        if prompt == "unknown" and step == 2:
            del reply["usage"]
        if prompt == "over":
            reply["usage"] = dict(prompt_tokens=9000, completion_tokens=20)
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(reply).encode())


def audit_ui(connect_studio, cli):
    from check_studio import expect, run

    def exercise(page):
        connect_studio(page, cli)
        page.locator(".children").get_by_text("multi", exact=True).click()
        steps = page.locator(".agentSteps details")
        expect(steps).to_have_count(3)
        steps.first.locator("summary").click()
        expect(steps.first.locator("dl")).to_contain_text("$0.000046")
        expect(steps.first.locator(".quoteResult")).to_contain_text("$0.000070")
        expect(steps.last).to_contain_text("最終回覆")
        expect(page.locator(".inspector .cost")).to_contain_text("$0.000138")
        assert page.locator(".agentSteps").evaluate("el=>el.scrollWidth===el.clientWidth")
        from check_tool_center import exercise as tools_ui
        tools_ui(page, calls)

    run(exercise)
    print("Studio agent step audit and separate quote/charge display OK")


def scenario(home, endpoint, bind, connect_studio, request, cli, restart):
    p = request("p", "project.create", name="Stage13")["project_id"]
    s = request("s", "session.create", project_id=p)["session_id"]
    scope = dict(project_id=p, session_id=s)
    other = request("other", "session.create", project_id=p)["session_id"]
    profile = request("profile", "profile.create", kind="chat_completions", endpoint=endpoint,
                      model="sample", limits=dict(context_tokens=8192, max_output_tokens=128,
                      input_micro_per_million=250000, output_micro_per_million=1000000,
                      price_version="fixture"))["profile_id"]
    request("go", "system.resume", reason="test")
    period = request("st", "system.status")["period"]

    def slots(key, active):
        request(key, "limits.set", period=period, limit_usd_micro=300000, max_active=active)

    def grant(key):
        return request(key, "tool.grant", **scope, capability="cost.quote", version="1.0.0",
                       ttl_seconds=300)["grant_id"]

    grant_id = grant("g")
    base = dict(**scope, profile_id=profile, max_output_tokens=128)
    plan = dict(grant_id=grant_id, allow_quote_result=True, max_steps=3,
                max_total_tokens=30000, max_cost_usd_micro=6528, timeout_seconds=15)

    def spec(prompt, **changes):
        return dict(**base, prompt=prompt, context=dict(history_turns=0, agent=dict(plan, **changes)))

    def submit(prompt, **changes):
        data = spec(prompt, **changes)
        q = request("q", "run.estimate", **data)
        assert q["context"]["agent"]["policy"] == data["context"]["agent"]
        assert q["reserved_usd_micro"] == 2176 * changes.get("max_steps", 3)
        data["approval"] = q["approval"]
        receipt = request(prompt, "run.start", **data)
        assert request(prompt, "run.start", **data) == receipt
        return receipt["run_id"]

    def wait(rid, status="completed", error=None):
        for _ in range(300):
            info = request("status", "run.get", run_id=rid, project_id=p)
            if info["state"] not in ("queued", "running", "cancelling"):
                assert info["state"] == status and info["error_code"] == error, info
                return info
            time.sleep(.03)
        raise AssertionError(info)

    request("cross", "run.estimate", "tool_denied", **dict(spec("x"), session_id=other))
    request("unknown", "run.estimate", "not_found", **dict(spec("x"), profile_id="missing"))
    for changes, error in [({"max_steps": 7}, "invalid_request"), ({"allow_quote_result": False}, "approval_required"),
                           ({"max_cost_usd_micro": 6527}, "budget_exceeded"), ({"timeout_seconds": 0}, "invalid_request"),
                           ({"max_total_tokens": 8319}, "token_limit"), ({"tool": "shell"}, "invalid_request")]:
        request("bad", "run.estimate", error, **spec("x", **changes))
    bad = spec("x")
    bad["context"]["agent"] = list(plan.values())
    request("array", "run.estimate", "invalid_request", **bad)
    preview = request("preview", "run.estimate", **spec("x"))
    request("changed", "run.start", "approval_required", **spec("x", max_steps=2), approval=preview["approval"])
    request("funds", "run.start", "budget_exceeded", **spec("x"), approval=preview["approval"])
    assert not calls
    bind(profile)
    slots("fund", 1)
    rid = submit("multi")
    info = wait(rid)
    assert calls == [("multi", 1), ("multi", 2), ("multi", 3)], calls
    assert request("result", "run.read", project_id=p, run_id=rid, field="output", offset=0)["text"] == "費用試算完成 🍵"
    # Per-call rounding: ceil(101 * .25 + 20) = 46, three calls cost 138.
    assert info["usage"]["actual"] == 138 and info["usage"]["status"] == "settled"
    assert info["usage"]["input_tokens"] == 303 and info["usage"]["output_tokens"] == 60
    assert [e["decision"]["kind"] for e in info["agent_steps"]] == ["tool", "tool", "answer"]
    assert info["agent_steps"][0]["decision"]["quoted_usd_micro"] == 70
    history = request("audit", "tool.history", **scope)["items"]
    assert history[0]["event"] == "run.tool_completed" and history[0]["actor"] == "core"
    stream = dict(v=1, id="watch", method="events.subscribe", params=dict(project_id=p, run_id=rid, after_seq=0))
    events = [json.loads(x)["event"] for x in cli("--watch", input=json.dumps(stream), check=True).stdout.splitlines()[1:]]
    assert events.count("run.model_requested") == 3 and events.count("run.tool_completed") == 2
    assert events[-1] == "run.completed"
    answered = rid
    if connect_studio:
        audit_ui(connect_studio, cli)
    assert wait(submit("direct"))["usage"]["actual"] == 46
    for name, code, count, changes in [
            ("loop", "loop_detected", 2, {}), ("limit", "step_limit", 2, {"max_steps": 2}),
            ("reuse", "loop_detected", 2, {}), ("credential", "invalid_tool_call", 1, {}),
            ("tokens", "token_limit", 1, {"max_total_tokens": 8320}),
            ("denied", "tool_denied", 1, {}), ("scope", "invalid_tool_call", 1, {}),
            ("invalid", "invalid_tool_call", 1, {}), ("parallel", "invalid_tool_call", 1, {}),
            ("mixed", "invalid_tool_call", 1, {}), ("over", "token_limit", 1, {})]:
        stopped = submit(name, **changes)
        info = wait(stopped, "failed", code)
        assert len(info["agent_steps"]) == count and info["output_bytes"] == 0
        assert sum(prompt == name for prompt, _ in calls) == count
        assert info["agent_steps"][-1]["decision"]["error"] == code
        assert info["usage"]["status"] == "settled" and info["usage"]["actual"] == (2270 if name == "over" else count*46)
    # The approved prefix fits exactly, but the tool result expands the next body.
    tight = spec("overflow")
    estimate = request("before", "run.estimate", **tight)
    tight["context"]["window_tokens"] = 8192 - estimate["context"]["remaining_tokens"]
    tight["approval"] = request("tight", "run.estimate", **tight)["approval"]
    rid = request("overflow", "run.start", **tight)["run_id"]
    info = wait(rid, "failed", "context_limit")
    assert info["usage"]["actual"] == 46 and ("overflow", 2) not in calls
    unknown = submit("unknown")
    info = wait(unknown, "failed", "usage_unknown")
    assert info["usage"]["status"] == "pending" and len(info["agent_steps"]) == 2
    assert info["agent_steps"][1]["decision"] is None
    assert info["provider"]["observed_steps"] == 1 and info["provider"]["requested_steps"] == 2
    request("under", "usage.resolve", "invalid_request", run_id=unknown, actual_usd_micro=45, evidence_ref="test")
    request("resolve", "usage.resolve", run_id=unknown, actual_usd_micro=90, evidence_ref="test")
    for name, status, code in [("cancel", "cancelled", None), ("timeout", "failed", "deadline_exceeded"),
                               ("crash", "interrupted", "interrupted")]:
        waiting.clear()
        rid = submit(name, timeout_seconds=2 if name == "timeout" else 15)
        assert waiting.wait(6)
        if name == "cancel":
            request("stop", "run.cancel", project_id=p, run_id=rid)
        if name == "crash":
            restart()
            assert submit(name) == rid
        info = wait(rid, status, code)
        assert info["usage"]["status"] == "pending" and len(info["agent_steps"]) == 2
        assert calls.count((name, 2)) == 1
        request("resolve-"+name, "usage.resolve", run_id=rid, actual_usd_micro=46, evidence_ref="fixture")
    waiting.clear()
    rid = submit("revoke")
    assert waiting.wait(5)
    request("revoke-live", "tool.revoke", **scope, grant_id=grant_id)
    release.set()
    assert wait(rid, "failed", "tool_denied")["usage"]["actual"] == 46
    assert ("revoke", 2) not in calls
    slots("block", 0)
    temporary = grant("g2")
    rid = submit("queued", grant_id=temporary)
    request("revoke-queued", "tool.revoke", **scope, grant_id=temporary)
    slots("resume", 1)
    assert wait(rid, "failed", "approval_required")["usage"]["status"] == "released"
    assert not any(name == "queued" for name, _ in calls)
    assert request("st", "system.status")["budget"]["held"] == 0
    with psycopg.connect(host=str(home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                         password=(home / "data/Arch/database.key").read_text()) as db:
        # PostgreSQL xmin identifies the transaction that wrote each row.
        # Neither a final answer nor a rejected last tool may be visible alone.
        for run_id, state in [(answered, "completed"), (stopped, "failed")]:
            assert db.execute("""
                SELECT o.xmin=r.xmin AND o.xmin=u.xmin AND o.xmin=e.xmin
                FROM agent_observation o JOIN run r ON r.id=o.run_id
                JOIN usage u ON u.run_id=r.id JOIN event e ON e.run_id=r.id
                WHERE r.id=%s AND e.kind=%s AND o.decision->>'kind' IN ('answer','stopped')
            """, (run_id, "run." + state)).fetchall() == [(True,)]
        for table in ("agent_call", "agent_observation", "event", "receipt"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE '%do not forward%'").fetchone()
    subprocess.run([CORE, "--forget-key", profile], check=True)
    print("Agent HTTPS function calls, billing, stop conditions, revocation and crash recovery OK")
