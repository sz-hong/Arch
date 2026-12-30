"""Stage 12 real Core with a disposable company. No network or model required."""
from functools import partial
import json
import os
from pathlib import Path
import platform
import tempfile
import time

import psycopg
from check_storage import check
from synthetic import MODEL

SKILL = Path(__file__).resolve().parents[1] / "examples/skills/quote-review/SKILL.md"


def scenario(home, request, cli, restart):
    p = request("project", "project.create", name="context")["project_id"]
    s = request("session", "session.create", project_id=p)["session_id"]
    other = request("other", "session.create", project_id=p)["session_id"]
    foreign = request("foreign", "project.create", name="foreign")["project_id"]
    scope = dict(project_id=p, session_id=s)
    base = dict(**scope, profile_id=MODEL, max_output_tokens=128)
    period = request("status", "system.status")["period"]

    def slots(key, count):
        request(key, "limits.set", period=period, max_active=count, limit_usd_micro=50000)

    def wait(rid, state="completed"):
        deadline = time.monotonic() + 40
        while time.monotonic() < deadline:
            info = request("get", "run.get", project_id=p, run_id=rid)
            if info["state"] == state:
                return info
            time.sleep(.15)
        raise AssertionError((info["state"], info["error_code"], info["output_bytes"]))

    def run(key, prompt, **params):
        data = dict(base, prompt=prompt, **params)
        started = request(key, "run.start", **data)
        assert request(key, "run.start", **data) == started
        return wait(started["run_id"])

    def snapshot(rid, error=None):
        return request("read", "run.read", error, project_id=p, run_id=rid,
                       field="input_snapshot", offset=0)

    slots("go", 1)
    request("resume", "system.resume", reason="test")
    for policy in ({"history_turns": 33}, {"window_tokens": 0}, {"extra": True}, [], None):
        request("bad", "run.estimate", "invalid_request", **base, prompt="x", context=policy)
    probe = dict(**base, prompt="多位元組 🍵")
    q = request("q", "run.estimate", **probe)
    assert q["input_tokens"] is None and q["context"]["counter"] == "utf8_estimate"
    needed = q["context"]["window_tokens"] - q["context"]["remaining_tokens"]
    exact = request("q", "run.estimate", **probe, context=dict(window_tokens=needed))
    assert exact["context"]["remaining_tokens"] == 0
    request("too-small", "run.start", "context_limit", **probe, context=dict(window_tokens=needed-1))
    assert request("st", "system.status")["budget"]["held"] == 0
    # Repeated UTF-8 diagnostics exceed an 8K window and a 32 KiB page.
    logs = "失敗🍵案例中文測試請重跑\n"*950 + "case-17 尚未修復"
    large = run("large", logs, session_id=other, max_output_tokens=16384)
    review = run("8k", "檢查 case-17", session_id=other, max_output_tokens=1024,
                 context=dict(window_tokens=8192))
    stats = review["context"]
    assert stats["before_units"] > 8192 and stats["folded"] == 1
    assert sum(stats[k] for k in ("input_units", "remaining_tokens", "margin_tokens", "framing_tokens")) + 1024 == 8192
    assert "case-17 尚未修復" in snapshot(review["run_id"])["text"]
    page = dict(project_id=p, run_id=review["run_id"], source_run_id=large["run_id"], field="prompt")
    one = request("one-page", "run.source", **page, offset=0)
    two = request("two-page", "run.source", **page, offset=one["next_offset"])
    assert not one["eof"] and two["eof"] and one["text"] + two["text"] == logs
    print(f"8K repeated log: {stats['before_units']} -> {stats['input_units']} input units, "
          f"{len(logs.encode())} original bytes recovered")
    alien = run("alien", "never here", session_id=other)
    request("private", "run.estimate", "context_denied", **base, prompt="private-note", context=dict(local_only=True))
    original = "失敗 case-A 🍵\n"*80 + "保留最後一行"
    log = run("log", original, max_output_tokens=2048)
    first = run("one", "same")
    second = run("two", "same")
    review = dict(**base, prompt="summary", context=dict(window_tokens=1500))
    plan = request("q", "run.estimate", **review)["context"]
    assert plan["before_units"] > plan["input_units"] and plan["remaining_tokens"] >= 0, plan
    assert [t["reason"] for t in plan["history"]] == ["kept", "duplicate", "folded"], plan
    rid = request("review", "run.start", **review)["run_id"]
    assert wait(rid)["context"] == plan
    data = snapshot(rid)["text"]
    messages = json.loads(data)
    assert len(data.encode()) == plan["input_units"]
    assert "失敗 case-A" in data and "保留最後一行" in data and "identical lines omitted" in data
    assert "never here" not in data and "private-note" not in data
    assert [v["role"] for v in messages] == ["system", "user", "assistant", "user", "assistant", "user"]
    assert messages[-1]["content"] == "summary" and messages[-3]["content"] == "same"
    source = dict(project_id=p, run_id=rid, source_run_id=log["run_id"], field="prompt", offset=0)
    restart()
    assert request("source", "run.source", **source)["text"] == original
    request("misaligned", "run.source", "invalid_request", **dict(source, offset=1))
    request("cross", "run.source", "not_found", **dict(source, project_id=foreign))
    request("cross", "run.source", "not_found", **dict(source, source_run_id=alien["run_id"]))
    for entry in (first, second):
        assert request("dup", "run.source", **dict(source, source_run_id=entry["run_id"]))["text"] == "same"
    assert request("q", "run.estimate", **probe, context=dict(window_tokens=needed))["context"]["kept"] == 0
    plain = request("q", "run.estimate", **probe, context=dict(history_turns=0))
    assert plain["messages"] == 2 and plain["context"]["more_history"]
    request("sensitive", "run.estimate", "sensitive_input", **base, prompt="API_KEY=synthetic")
    remote = request("provider", "profile.create", kind="chat_completions", model="test",
                     endpoint="https://example.invalid/v1/chat/completions",
                     limits=dict(context_tokens=8192, max_output_tokens=256,
                                 input_micro_per_million=1, output_micro_per_million=1, price_version="test"))
    external = dict(probe, profile_id=remote["profile_id"])
    quote = request("preview", "run.estimate", **external)
    assert "synthetic" not in str(quote) and "private-note" not in str(quote)
    assert quote["context"]["margin_tokens"] == 256
    request("secret", "run.estimate", "sensitive_input", **dict(external, prompt="Authorization: Bearer synthetic"))
    grant = request("g", "tool.grant", **scope, capability="cost.quote", version="1.0.0", ttl_seconds=300)
    skill = request("install", "skill.install", markdown=SKILL.read_text())
    binding = request("bind", "skill.bind", **scope, skill_id=skill["skill_id"],
                      grant_ids=[grant["grant_id"]], ttl_seconds=300)
    policy = dict(skill_binding_id=binding["binding_id"], history_turns=0)
    if platform.machine() == "x86_64":
        client = request("client", "mcp.register", **scope, grant_id=grant["grant_id"],
                         channel=dict(transport="client_stdio"))
        policy["mcp_client_id"] = client["mcp_id"]
        request("mcp", "run.estimate", "context_denied", **dict(probe, session_id=other),
                context=dict(mcp_client_id=client["mcp_id"]))
    request("cross", "run.estimate", "context_denied", **dict(probe, session_id=other), context=policy)
    request("never", "run.estimate", "context_denied", **external, context=policy)
    with psycopg.connect(host=str(home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                         password=(home / "data/Arch/database.key").read_text(), autocommit=True) as db:
        for table in ("event", "receipt", "run_context"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE '%case-A%'").fetchone()
        db.execute("UPDATE run SET prompt='changed' WHERE id=%s", (log["run_id"],))
        request("tamper", "run.source", "integrity_error", **source)
        db.execute("UPDATE run SET input_snapshot='changed' WHERE id=%s", (rid,))
        snapshot(rid, "integrity_error")
    print("Context budgets, folding, scoped sources, approval and denied local attachments OK")


if __name__ == "__main__":
    if not __debug__ or platform.system() != "Linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account with assertions enabled")
    with tempfile.TemporaryDirectory(prefix="arch-12-") as folder:
        home = Path(folder)
        check(home, partial(scenario, home))
