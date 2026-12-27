"""Stage 25. Synthetic departmental onboarding with disposable PostgreSQL."""
import os
from pathlib import Path
import sys
import tempfile
import time

import psycopg

from check_oversight import act
from check_research import decide, job, setup, team, until
from check_storage import check


def org(r, key, action, **fields):
    return r(key, "org.change", revision=r("org", "org.snapshot")["revision"],
             plan=dict(action=action, **fields))


def prepare(r):
    scope, source = setup(r)
    pid = scope["project_id"]
    for i in range(3):
        job(r, scope, f"annual{i}", f"報價月均 USD {940+i} 年繳")
    study = until(r, pid, "verified")
    decide(r, "adopt", study)
    study = until(r, pid, "adopt")
    office = team(r, pid, "marketing", "Hazel")
    return dict(project_id=pid, study_id=study["id"]), study, office, source


def roster(r, q, dept, name=None, state=None):
    for _ in range(100):
        data = r("training", "training.list", **q)
        row = next(x for x in data["departments"] if x["department_id"] == dept)
        if not name:
            return row
        for m in row["members"]:
            if m["name"] == name and (not state or m["state"] == state):
                return m
        time.sleep(.07)
    raise AssertionError(row)


def scenario(r, cli, restart, home):
    q, study, office, source = prepare(r)
    pid, dept = q["project_id"], office["department_id"]
    rev = study["revision"]
    scope = dict(**q, revision=rev, department_id=dept)
    get = lambda *args: roster(r, q, dept, *args)
    other = r("other", "project.create", name="Other")["project_id"]
    # A denied request must not wait for locks on another project's course details.
    with psycopg.connect(host=str(home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                         password=(home / "data/Arch/database.key").read_text()) as db:
        db.execute("LOCK TABLE training_use IN ACCESS EXCLUSIVE MODE")
        r("wrong", "training.list", "training_denied", project_id=other, study_id=q["study_id"])
        r("missing", "training.list", "training_denied", project_id=pid,
          study_id="00000000-0000-4000-8000-000000000000")
    assert not get()["published"]
    assert r("training", "training.list", **q)["example_output"] == "TWD 100.00 / 月（年繳）"
    cost = r("budget", "system.status")["budget"]["spent"]

    def change(action, member=None, error=None, **extra):
        p = dict(**scope, action=action, course=get()["course"], reason="合成考核")
        if member:
            p.update(session_id=member["session_id"], progress=member["progress"])
        p.update(extra)
        key = f'{action}-{p["revision"]}-{p["course"]}-{p.get("progress", 0)}'
        result = r(key, "training.change", error, **p)
        if not error:
            assert r(key, "training.change", **p) == result
        return result

    r("pause", "system.pause", reason="測試暫停")
    change("publish", error="invalid_request", score=3)
    change("publish", error="training_denied", department_id="absent")
    change("publish", error="training_stale", revision=rev-1)
    change("publish", error="sensitive_input", reason="api_key: synthetic")
    change("publish")
    queued = get("Hazel", "queued")
    change("grant", queued, "training_denied")
    qa = next(e for e in r("org", "org.snapshot")["employees"] if e["name"] == "Quinn")
    act(r, "freeze", agent_id=qa["agent_id"])
    r("go", "system.resume", reason="考核")
    assert not r("training", "training.list", **q)["qa_available"]
    assert get("Hazel")["state"] == "queued"
    act(r, "restore", agent_id=qa["agent_id"])
    passed = get("Hazel", "passed")
    proof = passed["report"]
    assert proof["score"] == 3 and proof["practice"] and all(proof["tests"])
    assert proof["qa"] == "Quinn" and proof["sha256"] == study["report"]["sha256"]
    assert "940 年繳" not in str(get())
    change("grant", queued, "training_stale")
    task = dict(**q, revision=rev, session_id=office["session_id"], input="報價月均 TWD 2400 年繳")
    r("no", "training.use", "training_denied", grant=passed["progress"], task=task)
    r("old", "research.use", "research_denied", **task)
    release = change("grant", passed)
    use = dict(task=task, grant=release["progress"])
    restart(clean=True)
    result = r("calc", "training.use", **use)
    assert result["tokens"] == 0 and result["output"] == "TWD 200.00 / 月（年繳）"
    assert r("calc", "training.use", **use) == result and get("Hazel")["uses"] == 1
    for field, value in [("session_id", study["session_id"]), ("project_id", other),
                         ("revision", rev+1), ("input", "批次加總 12 15")]:
        r("cross", "training.use", "training_denied", task={**task, field: value}, grant=use["grant"])
    r("bad", "training.use", "outside_contract", task={**task, "input": "報價月均 USD 1 促銷"}, grant=use["grant"])
    recruit = org(r, "new", "hire", department_id=dept, name="Sky", placement=dict(project_id=pid))
    sky = get("Sky", "passed")
    assert sky["progress"] != passed["progress"]
    assert not r("tools", "tool.list", project_id=pid, session_id=sky["session_id"])["items"]
    change("grant", sky)
    act(r, "freeze", agent_id=office["agent_id"])
    act(r, "restore", agent_id=office["agent_id"])
    r("calc", "training.use", "training_denied", **use)
    change("retry", get("Hazel", "revoke"))
    change("grant", get("Hazel", "passed"))
    r("calc", "training.use", "training_denied", **use)
    change("revoke", get("Hazel", "grant"))
    assert get("Sky")["state"] == "grant"
    org(r, "leave", "release", session_id=sky["session_id"])
    org(r, "back", "assign", agent_id=recruit["agent_id"], placement=dict(project_id=pid))
    assert get("Sky", "passed")["session_id"] != sky["session_id"]
    first = get()["course"]
    change("withdraw")
    assert not get()["members"]
    change("publish")
    assert get()["course"] != first
    new = get("Hazel", "passed")
    change("grant", new, "training_stale", course=first)
    new_grant = change("grant", new)
    assert r("budget", "system.status")["budget"]["spent"] == cost
    decide(r, "retire", study)
    r("stopped", "training.use", "training_denied", task=task, grant=new_grant["progress"])
    data = r("training", "training.list", **q)
    assert any(h["score"] == 3 and h["qa"] == "Quinn" for h in data["history"])
    assert data["history"][0]["reason"] == "來源停用"
    assert not any(d["published"] for d in data["departments"])
    decide(r, "retry", until(r, pid, "retire"))
    decide(r, "adopt", until(r, pid, "verified"))
    scope["revision"] = until(r, pid, "adopt")["revision"]
    assert get()["course"] == 0
    change("publish", reason="新版教學")
    fresh = change("grant", get("Hazel", "passed"))
    current = dict(task={**task, "revision": scope["revision"]}, grant=fresh["progress"])
    get("Sky", "passed")
    assert r("new-use", "training.use", **current)["tokens"] == 0
    act(r, "freeze", agent_id=source)
    act(r, "restore", agent_id=source)
    r("new-use", "training.use", "training_denied", **current)
    events = r("feed", "oversight.list", project_id=pid)["items"]
    assert any(e["kind"] == "training.revoked" and e["study_id"] == q["study_id"] for e in events)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch25-") as home:
        check(Path(home), lambda *args: scenario(*args, Path(home)))
    print("Department training, QA, onboarding, grants, replay, revocation and isolation OK")
