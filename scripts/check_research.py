"""Stage 24. Disposable company and synthetic R&D workloads only."""
import os
from pathlib import Path
import sys
import tempfile
import time

from check_storage import check
from check_oversight import act, wait
from synthetic import METERED, MODEL


def team(r, pid, template, name, model=MODEL):
    return r("hire-"+template, "org.change", revision=r("org", "org.snapshot")["revision"],
             plan=dict(action="establish", template=template, name=name,
                       placement=dict(project_id=pid, profile_id=model)))


def setup(r, model=METERED, staffed=True):
    pid = r("p", "project.create", name="Orbit Pricing")["project_id"]
    r("s", "session.create", project_id=pid)
    staff = team(r, pid, "market", "Mira", model)
    if staffed:
        team(r, pid, "research", "Rowan")
        team(r, pid, "qa", "Quinn")
    r("slots", "limits.set", max_active=1, limit_usd_micro=500000,
      period=r("status", "system.status")["period"])
    r("resume", "system.resume", reason="合成資料")
    return dict(project_id=pid, session_id=staff["session_id"]), staff["agent_id"]


def job(r, scope, key, text, model=METERED, fail=False):
    params = dict(**scope, profile_id=model, max_output_tokens=1 if fail else 32,
                  prompt=text, context=dict(history_turns=0))
    estimate = r("estimate", "run.estimate", **params)
    if estimate.get("approval"):
        params["approval"] = estimate["approval"]
    run = r(key, "run.start", **params)
    assert r(key, "run.start", **params) == run
    wait(r, scope["project_id"], run["run_id"], "failed" if fail else "completed")


def items(r, pid):
    return r("list", "research.list", project_id=pid)["items"]


def until(r, pid, state, kind="Script"):
    for _ in range(120):
        rows = items(r, pid)
        for row in rows:
            if row["contract"]["kind"] == kind and row["state"] == state:
                return row
        time.sleep(.06)
    raise AssertionError(rows)


def decide(r, name, row, error=None):
    params = dict(project_id=row["project_id"], study_id=row["id"], revision=row["revision"],
                  reason="獨立複核結果", action=name)
    key = name+str(row["seq"])+"-"+str(row["revision"])
    answer = r(key, "research.change", error, **params)
    if not error:
        assert r(key, "research.change", **params) == answer
        return answer


def scenario(r, cli, restart):
    scope, agent = setup(r, staffed=False)
    pid = scope["project_id"]
    other = r("other", "project.create", name="Other")["project_id"]
    for i, price in enumerate([1200, 2400, 1200]):
        job(r, scope, "quote"+str(i), f"報價月均 TWD {price} 年繳")
    assert not items(r, pid)
    job(r, scope, "failed", "報價月均 TWD 9000 年繳", fail=True)
    opened = until(r, pid, "queued")
    assert opened["metrics"]["samples"] == 3 and opened["metrics"]["attempts"] == 4
    assert opened["metrics"]["completed"] == 3 and opened["metrics"]["cost"] > 0
    assert opened["metrics"]["avg_ms"] > 0 and opened["metrics"]["inputs"] > 0
    assert "9000 年繳" not in str(opened)
    assert not items(r, other)
    decide(r, "adopt", opened, "research_denied")
    r("pause", "system.pause", reason="隔離驗證暫停")
    team(r, pid, "research", "Rowan")
    qa = team(r, pid, "qa", "Quinn")
    act(r, "freeze", agent_id=qa["agent_id"])
    r("resume2", "system.resume", reason="測試")
    assert items(r, pid)[0]["state"] == "queued"
    act(r, "restore", agent_id=qa["agent_id"])
    verified = until(r, pid, "verified")
    assert verified["report"]["passed"] and len(verified["report"]["tests"]) == 5
    assert verified["report"]["author"] == "Rowan" and verified["report"]["qa"] == "Quinn"
    assert verified["report"]["baseline"] == verified["metrics"]
    decide(r, "adopt", opened, "research_stale")
    r("fake", "research.change", "invalid_request", project_id=pid, study_id=opened["id"],
      revision=verified["revision"], reason="測試", action="adopt", passed=True)
    r("secret", "research.change", "sensitive_input", project_id=pid, study_id=opened["id"],
      revision=verified["revision"], reason="api_key: synthetic", action="adopt")
    act(r, "freeze", agent_id=qa["agent_id"])
    decide(r, "adopt", verified, "research_denied")
    act(r, "restore", agent_id=qa["agent_id"])
    release = decide(r, "adopt", verified)
    use = dict(**scope, study_id=opened["id"], revision=release["revision"], input="報價月均 USD 101 年繳")
    r("cross", "research.use", "research_denied", **{**use, "project_id":other})
    r("wrong", "research.use", "research_denied", **{**use, "input":"庫存檢查 8 9"})
    r("bad", "research.use", "outside_contract", **{**use, "input":"報價月均 USD 101 促銷"})
    r("inject", "research.use", "invalid_request", **use, source="print(1)")
    restart(clean=True)
    before = r("cost", "system.status")["budget"]
    answer = r("use", "research.use", **use)
    assert answer["output"] == "USD 8.42 / 月（年繳）"
    assert r("use", "research.use", **use) == answer
    assert before == r("cost", "system.status")["budget"]
    assert items(r, pid)[0]["uses"] == 1
    r("pause-again", "system.pause", reason="停止本機執行")
    r("paused", "research.use", "paused", **use)
    r("resume-again", "system.resume", reason="解除暫停")
    assert act(r, "freeze", agent_id=agent)["effects"]["assets"] == 1
    r("use", "research.use", "research_denied", **use)
    act(r, "restore", agent_id=agent)
    retired = until(r, pid, "retire")
    assert retired["history"][0]["reason"] == "監察凍結撤銷採用"
    r("use", "research.use", "research_denied", **use)
    assert len(r("projects", "project.list")["items"]) == 2
    for i in range(3):
        job(r, scope, "stock"+str(i), f"庫存檢查 {i} 2")
        job(r, scope, "sum"+str(i), f"批次加總 {i} 20 30")
        job(r, scope, "plan"+str(i), f"比較報價 TWD {i} 200")
        job(r, scope, "skill"+str(i), f"私人範例機密資料 {i}")
    manual = until(r, pid, "manual", "Skill")
    decide(r, "adopt", manual, "research_denied")
    decide(r, "dismiss", manual)
    for kind in ("Workflow", "Rule", "Algorithm"):
        assert until(r, pid, "verified", kind)["report"]["passed"]
    assert "私人範例" not in str(items(r, pid))
    assert len(items(r, pid)) == 5
    assert len(r("page", "research.list", project_id=pid, before=manual["seq"])["items"]) == 4
    events = r("feed", "oversight.list", project_id=pid)["items"]
    assert any(e["kind"] == "research.checked" and e["study_id"] for e in events)


def remote(r, cli, restart, endpoint, bind, calls):
    profile = r("provider","profile.create",kind="chat_completions",model="sample",endpoint=endpoint,
                limits=dict(context_tokens=8192,max_output_tokens=32,input_micro_per_million=1000000,
                            output_micro_per_million=2000000,price_version="test"))["profile_id"]
    bind(profile)
    scope, _ = setup(r, profile)
    for i in range(3):
        job(r, scope, "direct"+str(i), f"庫存檢查 {i} 2", model=profile)
    row = until(r, scope["project_id"], "verified", "Rule")
    baseline = row["metrics"]
    assert (baseline["inputs"], baseline["outputs"], baseline["cost"], baseline["correct"]) == (51, 6, 63, 2)
    release = decide(r, "adopt", row)
    result = r("local", "research.use", **scope, study_id=row["id"], revision=release["revision"], input="庫存檢查 2 2")
    assert result["output"] == "充足" and result["tokens"] == 0
    assert len(calls) == 3 and r("budget", "system.status")["budget"]["spent"] == 63
    print("R&D over isolated TLS, usage records, independent quality check and local replacement OK")


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch24-") as home:
        check(Path(home), scenario)
    print("R&D grouping, trials, QA, adoption, restart, authority, retirement and private templates OK")
