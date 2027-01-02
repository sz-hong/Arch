"""Linux integration tests for run dispatch and streaming. The model is a local synthetic endpoint."""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import sys
import tempfile
import time

from check_storage import check
from synthetic import MODEL, PREFIX


def scenario(request, cli, restart):
    p = request("a", "project.create", name="測試")["project_id"]
    other = request("b", "project.create", name="隔離")["project_id"]
    sid = request("s", "session.create", project_id=p)["session_id"]
    second = request("s2", "session.create", project_id=p)["session_id"]
    prompt = "🍵繁體中文" * 50
    args = dict(project_id=p, session_id=sid, profile_id=MODEL, prompt=prompt, max_output_tokens=4096)

    def start(key, **changes):
        return request(key, "run.start", **{**args, **changes})["run_id"]

    def get(rid):
        return request("status", "run.get", project_id=p, run_id=rid)

    def cancel(key, rid):
        return request(key, "run.cancel", project_id=p, run_id=rid)["state"]

    def read(rid, field="output"):
        return request("read", "run.read", project_id=p, run_id=rid, field=field, offset=0)["text"]

    def watch(rid, after=0):
        data = dict(v=1, method="events.subscribe", id="sub",
                    params=dict(project_id=p, run_id=rid, after_seq=after))
        frames = [json.loads(line) for line in cli("--watch", input=json.dumps(data), check=True).stdout.splitlines()]
        assert frames[0]["result"]["subscription_id"]
        assert all(frame["run_id"] == rid for frame in frames[1:])
        return frames[1:]

    def wait_output(rid, length):
        for _ in range(250):
            state = get(rid)
            if state["output_bytes"] >= length:
                return state
            time.sleep(0.01)
        raise AssertionError(state)

    initial = request("status", "system.status")
    assert initial["paused"] and initial["limits"]["max_active"] == 0
    request("paused", "run.start", "paused", **args)
    request("on", "system.resume", reason="測試")
    period = datetime.now(timezone.utc).strftime("%Y-%m")
    request("no-budget", "run.start", "budget_exceeded", **args)
    request("fund", "limits.set", period=period, limit_usd_micro=1000, max_active=0)
    assert not json.loads(cli("--connect").stdout)["paused"]
    q = start("queued")
    assert get(q)["state"] == "queued"
    assert cancel("cancel-q", q) == "cancelled"
    assert get(q)["usage"]["status"] == "released"
    assert [e["event"] for e in watch(q)] == ["run.queued", "run.cancelled"]
    request("limit", "limits.set", period=period, limit_usd_micro=1000, max_active=1)
    rid = start("job")
    assert start("job") == start("job") == rid
    request("job", "run.start", "id_conflict", **{**args, "prompt": "其他"})
    request("busy", "run.start", "busy", **args)
    request("wrong", "run.start", "not_found", **{**args, "project_id": other})
    request("wrong", "run.get", "not_found", project_id=other, run_id=rid)
    request("wrong", "events.subscribe", "not_found", project_id=other, run_id=rid, after_seq=0)
    events = watch(rid)
    kinds = [e["event"] for e in events]
    assert kinds[:2] == ["run.queued", "run.running"] and kinds[-1] == "run.completed", kinds
    assert kinds.count("run.running") == 1
    assert events[2:] == watch(rid, events[1]["seq"])
    assert not watch(rid, events[-1]["seq"])
    state = get(rid)
    assert state["prompt"] == prompt and state["max_output_tokens"] == 4096
    assert state["profile_id"] == MODEL
    sessions = request("titles", "session.list", project_id=p)["items"]
    assert next(s for s in sessions if s["session_id"] == sid)["title"] == prompt[:40]
    assert request("titles", "session.list", project_id=other)["items"] == []
    assert state["usage"]["actual"] == 1 and state["usage"]["status"] == "settled"
    output = read(rid)
    assert output == PREFIX + prompt
    data = output.encode()
    offset = 0
    assert events[-2]["event"] == "run.provider" and events[-2]["data"]["reported_model"] == "synthetic"
    for frame in events[2:-2]:
        assert frame["event"] == "run.delta" and frame["data"]["offset"] == offset
        end = frame["data"]["end_offset"]
        assert data[offset:end].decode()
        offset = end
    assert offset == len(data) == state["output_bytes"]
    request("bad", "run.read", "invalid_request", project_id=p, run_id=rid, field="output", offset=8)
    assert cancel("late", rid) == "completed"
    assert start("job") == rid
    partial = start("first", prompt="首字取消" * 500)
    wait_output(partial, 1)
    assert cancel("c1", partial) == "cancelling"
    saved = read(partial)
    assert watch(partial)[-1]["event"] == "run.cancelled"
    assert saved == read(partial) and get(partial)["usage"]["status"] == "pending"
    assert prompt in read(partial, "input_snapshot")
    near = start("near", prompt="結束前")
    wait_output(near, len((PREFIX + "結束前").encode()))
    assert cancel("c2", near) == "cancelling"
    assert watch(near)[-1]["event"] == "run.cancelled"
    limited = start("short", max_output_tokens=8)
    assert watch(limited)[-1]["event"] == "run.failed"
    assert get(limited)["error_code"] == "output_limit" and read(limited) == PREFIX + "🍵繁體"
    assert "首字取消" not in read(limited, "input_snapshot")
    long_run = start("long", prompt="中斷" * 3000, max_output_tokens=8000)
    wait_output(long_run, 1)
    waiting = start("next", session_id=second)
    assert get(waiting)["state"] == "queued"
    restart()
    # Queued paid work needs a new review after a restart.
    assert get(waiting)["error_code"] == "interrupted" and get(waiting)["usage"]["status"] == "released"
    waiting = start("again", session_id=second)
    assert get(long_run)["state"] == "interrupted" and read(long_run)
    assert [e["event"] for e in watch(long_run)].count("run.running") == 1
    assert watch(waiting)[-1]["event"] == "run.completed"
    assert "中斷" not in read(waiting, "input_snapshot")
    page = request("page", "run.list", project_id=p, session_id=sid, limit=1)
    assert page["items"][0]["run_id"] == long_run
    more = request("next-page", "run.list", project_id=p, session_id=sid, cursor=page["next_cursor"])
    assert len(more["items"]) == 5
    request("oversized", "run.start", "context_limit", **{**args, "max_output_tokens": 65536})
    # More than 32 events crosses a replay page and exceeds the 3 s handshake deadline.
    steady = start("steady", prompt="🌱" * 2600)
    request("detach", "events.subscribe", project_id=p, run_id=steady, after_seq=0)
    live = watch(steady)
    assert len(live) > 32 and live[-1]["event"] == "run.completed"
    assert watch(steady) == live
    shutdown = start("shutdown", prompt="測試" * 500)
    wait_output(shutdown, 1)
    restart(clean=True)
    assert get(shutdown)["state"] == "interrupted" and read(shutdown)
    active = start("active")
    wait_output(active, 1)
    pending = start("pending", session_id=second)
    request("off", "system.pause", reason="暫停")
    assert get(pending)["state"] == "cancelled"
    assert watch(active)[-1]["event"] == "run.cancelled"
    restart()
    assert json.loads(cli("--connect").stdout)["paused"]


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account")
    with tempfile.TemporaryDirectory(prefix="arch-03-") as directory:
        check(Path(directory), scenario)
    print("Runtime, replay, UTF-8, scope, cancellation, pause and crash recovery OK")
