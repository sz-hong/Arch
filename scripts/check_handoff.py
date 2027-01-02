"""Employee workflow handoff: accepted stages, upstream tasks and rejected versions reach the next run."""
import json
from pathlib import Path
import tempfile
import time

from check_storage import check
from check_training import org
from synthetic import METERED, MODEL


def scenario(r, cli, restart):
    pid = r("p", "project.create", name="Orbit Commerce")["project_id"]
    r("gm", "session.create", project_id=pid)
    r("go", "system.resume", reason="開始作業")
    r("pace", "limits.set", period=r("s", "system.status")["period"], max_active=1, limit_usd_micro=900000)

    def staff(name, template, profile):
        org(r, name, "establish", template=template, name=name, placement=dict(project_id=pid, profile_id=profile))
        return next(s for s in view()["eligible"] if s not in known and not known.add(s))

    def view():
        return r("view", "workflow.get", project_id=pid)

    def board():
        return view()["board"]

    def task(name):
        return board()["tasks"][name]

    def change(kind, error=None, **command):
        rev = board()["revision"]
        return r(f"{kind}{rev}", "workflow.change", error, project_id=pid, revision=rev,
                 command=dict(kind=kind, **command))

    def preview(name, error=None):
        quote = r("preview", "workflow.preview", error, project_id=pid, revision=board()["revision"],
                  task=name, max_output_tokens=1024)
        if not error:
            return quote, json.loads(json.loads(quote["preview"])[-1]["content"])

    def output(run):
        return r("read", "run.read", project_id=pid, run_id=run, field="output", offset=0)["text"]

    def work(name):
        """Approve one stage and collect it. Return what the employee received and delivered."""
        quote, sent = preview(name)
        rev = board()["revision"]
        run = r(f"start{rev}", "workflow.start", project_id=pid, revision=rev, task=name,
                max_output_tokens=1024, approval=quote["approval"])["run_id"]
        for _ in range(200):
            if r("run", "run.get", project_id=pid, run_id=run)["state"] not in ("queued", "running"):
                break
            time.sleep(.1)
        rev = board()["revision"]
        r(f"submit{rev}", "workflow.submit", project_id=pid, revision=rev, task=name, run_id=run)
        return sent, output(run), run

    def pipeline(session, name, count):
        """Publish stages that pass without review, apart from the last one."""
        member = next(m for m in r("org", "org.snapshot")["assignments"] if m["session_id"] == session)
        for i in range(count):
            change("stage", department=member["department_id"], stage=dict(
                name=f"{name}{i + 1}", objective="整理", acceptance="可核對", steps=4, review=i + 1 == count,
                actions=["submit_stage", "complete_task"]))
        change("publish", department=member["department_id"], name=name, title=member["title"],
               stages=[f"{name}{i + 1}" for i in range(count)])

    known = set()
    writer = staff("engineering", "engineering", MODEL)
    small = staff("qa", "qa", METERED)

    # The next stage receives the accepted result itself, not only a reference to it.
    change("launch", id="spec", session=writer, template=None, goal="訂單規格")
    change("automate", id="spec", enabled=False)  # Collect each result by hand to compare versions.
    first, analysis, run = work("spec")
    assert (first["prior"], first["upstream"], first["previous"]) == ([], [], None)
    assert task("spec")["stage"] == 1
    sent, draft, rejected = work("spec")
    assert [(p["run"], p["output"]) for p in sent["prior"]] == [(run, analysis)] and sent["previous"] is None

    # A returned stage receives its own rejected version together with the reason.
    change("review", id="spec", accept=False, reason="補上退貨情境")
    sent, final, accepted = work("spec")
    assert sent["previous"] == dict(run=rejected, output=draft) and "補上退貨情境" in sent["feedback"]
    assert final != draft and "補上退貨情境" in final
    change("review", id="spec", accept=True, reason="通過")
    change("complete_task", id="spec")

    # Dependent work receives the accepted version only. Unrelated tasks stay out.
    change("launch", id="other", session=writer, template=None, goal="無關工作")
    template = task("spec")["template"]
    change("assign", id="build", goal="訂單實作", parent=None, needs=["spec"], template=template,
           session=writer, priority=0)
    _, sent = preview("build")
    assert [(u["task"], u["goal"], u["run"], u["output"]) for u in sent["upstream"]] == [
        ("spec", "訂單規格", accepted, final)]
    assert draft not in json.dumps(sent, ensure_ascii=False) and "無關工作" not in json.dumps(sent, ensure_ascii=False)

    # Automatic runs use the same input. What was sent is what the Owner can inspect.
    quote, _ = preview("build")
    change("authorize", id="build", profile_id=quote["profile_id"], limit_usd_micro=100000)
    for _ in range(300):
        if task("build")["state"] in ("reviewing", "blocked"):
            break
        time.sleep(.1)
    done = task("build")
    assert done["state"] == "reviewing", done
    sent = json.loads(r("read", "run.read", project_id=pid, run_id=done["progress"]["run"],
                        field="input_snapshot", offset=0)["text"])
    sent = json.loads(sent[-1]["content"])
    assert sent["upstream"][0]["output"] == final
    assert sent["prior"][0]["output"] == output(done["progress"]["checkpoints"][0]["run"])

    # A small context keeps the latest stage and says which older one was left out.
    pipeline(small, "檢查", 5)
    change("assign", id="long", goal="長篇檢查", parent=None, needs=[], template="檢查", session=small, priority=0)
    for _ in range(4):
        sent, text, _ = work("long")
    _, sent = preview("long")
    assert sent["prior"][0]["omitted"] == "context_limit" and "output" not in sent["prior"][0]
    assert sent["prior"][-1]["output"] == text and len(sent["prior"]) == 4

    # Required material that does not fit stops the work instead of being cut.
    for i in range(3):
        change("assign", id=f"source{i}", goal=f"長篇來源{i}", parent=None, needs=[],
               template=template, session=writer, priority=0)
        work(f"source{i}")
        work(f"source{i}")
        change("review", id=f"source{i}", accept=True, reason="通過")
        change("complete_task", id=f"source{i}")
    change("cancel", id="long")
    change("assign", id="sum", goal="彙整", parent=None, needs=[f"source{i}" for i in range(3)], template="檢查",
           session=small, priority=0)
    preview("sum", "context_limit")
    assert task("sum")["state"] == "assigned"

    # A result that looks like it holds a credential is never passed on.
    change("assign", id="leak", goal="外洩測試", parent=None, needs=[], template=template, session=writer, priority=0)
    work("leak")
    preview("leak", "sensitive_input")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="arch-handoff-") as home:
        check(Path(home), scenario)
    print("Employee handoff OK")
