"""Exercise a configured live Core. This test sends billable synthetic prompts."""
import argparse
import json
import subprocess
import time
import uuid

parser = argparse.ArgumentParser(description=__doc__)
for name in ("core", "project", "session", "profile", "endpoint", "model"):
    parser.add_argument("--" + name, required=True)
parser.add_argument("--limit-micro", type=int, required=True)
parser.add_argument("--template")
parser.add_argument("--allow-spend", action="store_true")
args = parser.parse_args()
scope = dict(project_id=args.project)


def call(method, **params):
    data = dict(v=1, id=str(uuid.uuid4()), method=method, params=params)
    result = subprocess.run([args.core, "--request"], input=json.dumps(data), text=True,
                            capture_output=True, timeout=20, check=True)
    reply = json.loads(result.stdout)
    if "error" in reply:
        raise RuntimeError(reply["error"]["code"])
    return reply["result"]


def board():
    return call("workflow.get", **scope)["board"]


def change(kind, **fields):
    return call("workflow.change", **scope, revision=board()["revision"],
                command=dict(kind=kind, id=task, **fields))


def wait_for(state):
    for _ in range(180):
        current = board()["tasks"][task]
        if current["state"] == state:
            return current["progress"]
        if current["state"] in ("blocked", "cancelled"):
            raise RuntimeError(current["progress"]["reason"])
        time.sleep(1)
    raise TimeoutError(task)


profile = call("profile.get", profile_id=args.profile)
if (profile["endpoint"], profile["model"], profile["disabled"]) != (args.endpoint, args.model, False):
    parser.error("profile mismatch")
if not 0 < args.limit_micro <= call("system.status")["budget"]["available"]:
    parser.error("insufficient budget")
if args.allow_spend and not call("profile.check", profile_id=args.profile)["available"]:
    parser.error("credential unavailable")
task = str(uuid.uuid4())
print("Task", task, flush=True)
change("launch", session=args.session, template=args.template, goal="用繁中列出兩步訂單去重驗證與預期結果")
try:
    preview = call("workflow.preview", **scope, revision=board()["revision"],
                   task=task, max_output_tokens=1024)
    if preview["profile_id"] != args.profile:
        raise RuntimeError("unexpected profile")
    cost = preview["reserved_usd_micro"]
    if not args.allow_spend and args.limit_micro >= cost:
        raise RuntimeError("pass --allow-spend or choose a limit below one reservation")
    if args.allow_spend and args.limit_micro < 3 * cost:
        raise RuntimeError("budget must cover three reservations")
    change("authorize", profile_id=args.profile, limit_usd_micro=args.limit_micro)
    if not args.allow_spend:
        progress = wait_for("blocked")
        assert progress["reason"] == "budget_exceeded" and progress["attempts"] == 0
        change("cancel")
        print("Budget guard OK")
    else:
        first = wait_for("reviewing")
        assert len(first["checkpoints"]) == 1
        change("review", accept=False, reason="加入訂單 A123 並發兩次，只建一單")
        second = wait_for("reviewing")
        assert second["checkpoints"] == first["checkpoints"] and first["run"] != second["run"]
        text = call("run.read", **scope, run_id=second["run"], field="output", offset=0)["text"]
        if "A123" not in text:
            raise RuntimeError("review feedback missing")
        change("review", accept=True, reason="已驗證回饋標記及執行流程")
        change("complete_task")
        end = board()
        assert end["tasks"][task]["state"] == "completed" and task not in end["spending"]
        print("Live workflow OK")
except BaseException:
    if board()["tasks"][task]["state"] not in ("cancelled", "completed"):
        change("cancel")
    raise
