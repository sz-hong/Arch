"""Exercise the single-company ledger with a priced local synthetic model."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys
import tempfile
import time
from check_storage import check
from synthetic import METERED


def scenario(request, cli, restart):
    def status():
        return request("read", "system.status")

    state = status()
    assert state["budget"]["available"] == 0 and state["paused"]
    period = state["period"]

    def limits(key, amount=3000, active=1, error=None, **caps):
        return request(key, "limits.set", error, period=period, limit_usd_micro=amount,
                       max_active=active, **caps)

    def wait(rid, expected):
        for _ in range(250):
            result = request("state", "run.get", project_id=project, run_id=rid)
            if result["state"] == expected:
                return result
            time.sleep(.02)
        raise AssertionError(result)

    project = request("pr", "project.create", name="經費驗證")["project_id"]
    sessions = [request(f"s{i}", "session.create", project_id=project)["session_id"] for i in range(3)]
    args = dict(project_id=project, profile_id=METERED, prompt="a"*20, max_output_tokens=46)
    request("on", "system.resume", reason="test")
    estimate = request("e", "run.estimate", session_id=sessions[0], **args)
    assert estimate["reserved_usd_micro"] == 2094, estimate
    request("empty", "run.start", "budget_exceeded", session_id=sessions[0], **args)
    limits("limit", active=0)
    limits("bad", amount=2**53, error="invalid_request")
    limits("cpu", cpu_percent=101, error="invalid_request")

    def submit(i):
        data = dict(v=1, id=f"job{i}", method="run.start", params=dict(args, session_id=sessions[i]))
        return json.loads(cli("--request", input=json.dumps(data), check=True).stdout)

    with ThreadPoolExecutor(2) as pool:
        replies = list(pool.map(submit, range(2)))
    assert sorted(r.get("error", {}).get("code", "ok") for r in replies) == ["budget_exceeded", "ok"], replies
    i = next(i for i, r in enumerate(replies) if "result" in r)
    rid = replies[i]["result"]["run_id"]
    assert submit(i) == replies[i]
    assert status()["budget"]["held"] == 2094 and status()["queue_reason"] == "slots_disabled"
    limits("too-low", amount=2093, error="budget_exceeded")
    limits("ram", ram_mib=1)
    limits("keep")
    assert status()["limits"]["ram_mib"] == 1
    assert status()["queue_reason"] in ("ram_limit", "ram_unavailable")
    limits("gpu", ram_mib=None, gpu_percent=0)
    state = status()
    if state["metrics"]["gpu_percent"] is None:
        assert state["queue_reason"] == "gpu_unavailable"
        assert state["enforcement"]["gpu_percent"] == "unavailable"
    assert state["queue_depth"] == 1
    limits("go", gpu_percent=None)
    done = wait(rid, "completed")
    spent = done["usage"]["actual"]
    usage = done["usage"]
    assert usage["output_tokens"] == 25 and 0 < spent < 100, done
    assert spent == -(-(usage["input_tokens"] * 250000 + 25 * 1000000) // 1000000)
    assert status()["budget"] == dict(period=period, spent=spent, held=0, available=3000 - spent, limit_usd_micro=3000)
    assert submit(i) == replies[i]
    assert status()["budget"]["spent"] == spent
    too_long = {**args, "max_output_tokens": 65536}
    request("too-long", "run.start", "context_limit", session_id=sessions[2], **too_long)
    assert status()["budget"]["held"] == 0
    truncated = request("truncate", "run.start", session_id=sessions[2],
                        **{**args, "max_output_tokens": 3})
    failed = wait(truncated["run_id"], "failed")
    assert failed["error_code"] == "output_limit" and failed["usage"]["output_tokens"] == 3
    spent += failed["usage"]["actual"]
    assert status()["budget"]["spent"] == spent

    limits("raise", amount=20000, active=0)
    queued = request("release", "run.start", session_id=sessions[2], **args)
    request("cancel-q", "run.cancel", project_id=project, run_id=queued["run_id"])
    assert status()["budget"]["held"] == 0
    limits("enable", amount=20000)
    args.update(prompt="測試"*500, max_output_tokens=1100)
    run = request("pending", "run.start", session_id=sessions[2], **args)
    rid = run["run_id"]
    wait(rid, "running")
    for _ in range(100):
        if wait(rid, "running")["output_bytes"]:
            break
        time.sleep(.01)
    limits("freeze", amount=20000, cpu_percent=0)
    checkpoint = wait(rid, "running")["output_bytes"]
    time.sleep(.3)
    assert wait(rid, "running")["output_bytes"] == checkpoint
    request("stop", "run.cancel", project_id=project, run_id=rid)
    assert wait(rid, "cancelled")["usage"]["status"] == "pending"
    restart()
    state = status()
    assert state["budget"]["held"] == run["reserved_usd_micro"] and state["pending_count"] == 1
    assert not state["ledger_mismatch"]
    resolve = dict(run_id=rid, actual_usd_micro=50, evidence_ref="fixture/1")
    paid = request("bill", "usage.resolve", **resolve)
    watch = dict(id="w", v=1, method="events.subscribe", params=dict(project_id=project,run_id=rid,after_seq=0))
    frames = cli("--watch", input=json.dumps(watch), check=True).stdout.splitlines()
    assert json.loads(frames[-1])["event"] == "usage.resolved"
    assert paid == request("bill", "usage.resolve", **resolve)
    request("again", "usage.resolve", "not_found", **resolve)
    request("bill", "usage.resolve", "id_conflict", **{**resolve, "actual_usd_micro": 49})
    assert status()["budget"]["spent"] == spent + 50 and status()["budget"]["held"] == 0
    limits("unfreeze", amount=20000, cpu_percent=None)
    run = request("over", "run.start", session_id=sessions[2], **args)
    rid = run["run_id"]
    wait(rid, "running")
    restart()
    assert wait(rid, "interrupted")["usage"]["status"] == "pending"
    request("excess", "usage.resolve", run_id=rid, actual_usd_micro=run["reserved_usd_micro"]+1,
            evidence_ref="fixture/2")
    assert status()["overrun"]
    request("blocked", "run.start", "reconciliation_required", session_id=sessions[2], **args)
    limits("review", amount=20000)
    assert not status()["overrun"]
    limits("park", amount=20000, active=0)
    parked = request("parked", "run.start", session_id=sessions[2], **args)
    request("pause", "system.pause", reason="test")
    restart(clean=True)
    state = status()
    assert state["paused"] and state["queue_reason"] == "paused"
    assert state["budget"]["held"] == 0 and state["budget"]["limit_usd_micro"] == 20000
    assert wait(parked["run_id"], "cancelled")["usage"]["status"] == "released"
    request("paused", "run.start", "paused", session_id=sessions[2], **args)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account")
    with tempfile.TemporaryDirectory(prefix="arch-05-") as directory:
        check(Path(directory), scenario)
    print("Concurrent holds, actuals, checkpoints, pending recovery, reconciliation and overrun OK")
