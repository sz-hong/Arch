"""Smoke-test the real local Core with an isolated company and a Mock employee."""
import json
import os
import subprocess
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path

CORE = Path(__file__).resolve().parents[1] / "target/debug/arch-core"


def scenario(home):
    env = dict(os.environ, HOME=home, XDG_DATA_HOME=home + "/data")

    def cli(flag, data=None):
        return subprocess.run([CORE, flag], env=env, input=data, text=True,
                              capture_output=True, timeout=20)

    def start():
        child = subprocess.Popen([CORE, "--serve"], env=env)
        for _ in range(300):
            assert child.poll() is None
            if not cli("--connect").returncode:
                return child
            time.sleep(.05)
        child.kill()
        child.wait()
        raise TimeoutError("startup")

    def call(method, error=None, key=None, **params):
        body = dict(v=1, id=key or str(time.time_ns()), method=method, params=params)
        result = cli("--request", json.dumps(body))
        assert result.stdout, result.stderr
        reply = json.loads(result.stdout)
        if error:
            assert reply.get("error", {}).get("code") == error, reply
        else:
            assert "result" in reply, reply
            return reply["result"]

    child = start()
    try:
        project = call("project.create", name="Orbit")
        p = dict(project_id=project["project_id"])
        lead = call("org.change", revision=0, plan=dict(action="establish",
                    name="Aria", template="research", placement=p))
        dept = lead["department_id"]
        staff = call("org.change", revision=call("org.snapshot")["revision"],
                     plan=dict(action="hire", name="Kai", department_id=dept, placement=p))
        sid = staff["session_id"]
        title = next(x["title"] for x in call("org.snapshot")["assignments"]
                     if x["session_id"] == sid)

        def board():
            return call("workflow.get", **p)["board"]

        def change(kind, error=None, **fields):
            return call("workflow.change", error, **p, revision=board()["revision"],
                        command=dict(kind=kind, **fields))

        stage = dict(name="Research", objective="Study", acceptance="Report",
                     actions=["submit_stage", "complete_task", "request_information"],
                     review=True, steps=4)
        change("stage", department=dept, stage=stage)
        change("publish", department=dept, name="study", title=title, stages=["Research"])
        spec = dict(template="study", session=sid, priority=2, goal="Inspect")
        change("assign", id="one", needs=[], **spec)
        change("stage", department=dept, stage=dict(stage, actions=stage["actions"]+["tool_call"]))
        change("publish", department=dept, name="study", title=title, stages=["Research"])
        change("assign", id="two", needs=["one"], **spec)
        change("replan", "invalid_dependency", id="one", session=sid, priority=1, needs=["two"])
        call("limits.set", period=datetime.now(timezone.utc).strftime("%Y-%m"),
             limit_usd_micro=0, max_active=1)
        call("system.resume", reason="workflow test")
        change("set_cap", scope="task/one", limit_usd_micro=0)
        change("set_cap", "workflow_denied", scope="task/unknown", limit_usd_micro=1)
        question = change("message", id="one", recipient=lead["session_id"],
                          action="request_information", priority=1, body="Scope?")
        assert board()["tasks"]["one"]["state"] == "waiting"
        change("resume", "workflow_denied", id="one")
        change("reply", revision=question["revision"], body="Local only")
        change("reply", "workflow_denied", revision=question["revision"], body="Replay")
        args = dict(**p, task="one", revision=board()["revision"], max_output_tokens=1024)
        call("workflow.start", "workflow_stale", **dict(args, task="two"))
        call("workflow.preview", "tool_denied", **args, agent=dict(
            grant_id="unknown", max_steps=2, allow_quote_result=True,
            max_total_tokens=200, max_cost_usd_micro=1, timeout_seconds=10))
        call("workflow.preview", **args)
        receipt = call("workflow.start", key="first", **args)
        assert receipt == call("workflow.start", key="first", **args)
        run = dict(**p, run_id=receipt["run_id"])
        for _ in range(500):
            if call("run.get", **run)["state"] == "completed":
                break
            time.sleep(.1)
        else:
            raise TimeoutError("employee run")
        call("workflow.submit", **run, revision=board()["revision"], task="one")
        assert not board()["tasks"]["one"]["progress"]["checkpoints"]
        change("review", id="one", accept=True, reason="checked")
        change("complete_task", id="one")
        cli("--stop").check_returncode()
        child.wait(timeout=20)
        child = start()
        task = board()["tasks"]["one"]
        assert task["state"] == "completed"
        assert task["progress"]["checkpoints"][0]["run"] == run["run_id"]
        call("workflow.preview", **dict(args, task="two", revision=board()["revision"]))
        grant = call("tool.grant", **p, session_id=sid, capability="cost.quote",
                     version="1.0.0", ttl_seconds=300)
        batch = dict(**p, revision=board()["revision"], task="two", grant_id=grant["grant_id"],
                     calls=[dict(input_tokens=n, output_tokens=0, input_micro_per_million=1000000,
                                 output_micro_per_million=0) for n in (5, 1, 9)])
        call("workflow.quotes", "tool_denied", **dict(batch, grant_id="missing"))
        assert call("workflow.quotes", **batch)["quoted_usd_micro"] == [5, 1, 9]
        directive = change("direct", id="two", priority=0, instruction="Check again")
        assert set(directive["notify"]) == {staff["agent_id"], lead["agent_id"], call("org.snapshot")["gm"]}
        change("direct", "workflow_denied", id="one", priority=0, instruction="Too late")
        change("cancel", id="two")
        assert board()["tasks"]["two"]["state"] == "cancelled"
        change("stage", department=dept, stage=dict(stage, name="Prepare", review=False))
        change("publish", department=dept, name="auto", title=title, stages=["Prepare","Research"])
        change("assign", id="auto", needs=["one"], **dict(spec, template="auto"))
        change("automate", id="auto", enabled=True)
        # No Studio, no workflow.start/submit. Wait for the second stage to stop for review.
        for _ in range(600):
            state = board()["tasks"]["auto"]
            if state["state"] == "reviewing":
                break
            time.sleep(.1)
        assert state["state"] == "reviewing", state
        assert len(state["progress"]["checkpoints"]) == 1
        change("review", id="auto", accept=True, reason="Verified")
        assert board()["tasks"]["auto"]["state"] == "ready"
        change("complete_task", id="auto")
        assert "auto" not in board()["automatic"]
        change("launch", id="starter", goal="Check delivery", session=sid, template=None)
        for attempt in (1, 2):
            for _ in range(600):
                state = board()["tasks"]["starter"]
                if state["state"] == "reviewing":
                    break
                time.sleep(.1)
            assert state["state"] == "reviewing", state
            assert state["progress"]["attempts"] == attempt
            assert len(state["progress"]["checkpoints"]) == 1
            change("review", id="starter", accept=attempt == 2,
                   reason="Verified" if attempt == 2 else "Add validation")
        change("complete_task", id="starter")
        assert len(board()["tasks"]["starter"]["progress"]["checkpoints"]) == 2
        print("Employee workflow OK")
    finally:
        if child.poll() is None:
            cli("--stop")
            child.wait(timeout=20)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as home:
        scenario(home)
