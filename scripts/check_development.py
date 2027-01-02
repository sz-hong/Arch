"""Stage 35. Disposable PostgreSQL, isolated Python, managed Git and synthetic models."""

import os
from pathlib import Path
import sys
import tempfile
import time

from check_oversight import act
from check_product import setup, BAD, LOGIN, TODO
from check_deployment import configure
from check_storage import check


def wait_batch(r, p, state):
    for _ in range(240):
        current = r("check", "workspace.status", project_id=p)
        batch = current["products"]["batches"][0]
        if batch["state"] != "running":
            assert batch["state"] == state, batch
            return current, batch
        time.sleep(0.1)
    raise AssertionError(batch)


def scenario(r, cli, restart):
    ref, plan = setup(r)
    p = ref["project_id"]
    scope = dict(project_id=p)
    other = r("other", "project.create", name="Second")["project_id"]
    configure(r, other)

    def save(name, head, path, content):
        return r(name, "workspace.save", **scope, head=head, path=path, content=content)["oid"]

    def revision():
        return r("plan", "plan.get", **ref)["revision"]

    def slots(tag, count):
        r(
            tag,
            "limits.set",
            period=r("s", "system.status")["period"],
            max_active=count,
            limit_usd_micro=100000,
        )

    def propose(head):
        return r("draft", "build.propose", **ref, revision=revision(), head=head)

    def launch(name, q):
        params = dict(request=q["request"], approval=q["approval"])
        result = r(name, "build.launch", **params)
        assert result == r(name, "build.launch", **params)
        return result["batch_id"]

    def accept(error=None):
        return r("accept", "plan.decide", error, **ref, revision=revision(), action=dict(kind="accept"))

    q = propose("")
    assert [j["recipe"] for j in q["jobs"]] == ["login", "todo"]
    assert len({q["qa_session"], *(j["session_id"] for j in q["jobs"])}) == 3
    assert not r("s", "workspace.status", **scope)["products"]["batches"]
    r("extra", "build.propose", "invalid_request", **q["request"], path="x")
    r("scope", "build.propose", "plan_stale", **{**q["request"], "project_id": other})
    r("fake", "build.launch", "approval_required", request=q["request"], approval="0" * 64)
    slots("park", 0)
    batch = launch("launch", q)
    accept("development_active")
    r("foreign", "build.cancel", "workspace_stale", project_id=other, batch_id=batch)
    r("cancel", "build.cancel", **scope, batch_id=batch)
    assert not r("queue", "system.status")["queue_depth"]
    r("stale", "build.launch", "plan_stale", request=q["request"], approval=q["approval"])
    batch = launch("frozen", propose(""))
    qa = next(
        a["agent_id"] for a in r("org", "org.snapshot")["assignments"] if a["session_id"] == q["qa_session"]
    )
    act(r, "freeze", agent_id=qa)
    slots("unpark", 1)
    status, failed = wait_batch(r, p, "failed")
    assert not status["head"] and failed["reason"] == "workspace_stale"
    r("cancel-frozen", "build.cancel", **scope, batch_id=batch)
    act(r, "restore", agent_id=qa)
    slots("park-again", 0)
    first = save("bad", "", "login.py", BAD)
    batch = launch("drift", propose(first))
    current = save("owner", first, "note.txt", "Owner note")
    slots("on", 1)
    status, failed = wait_batch(r, p, "failed")
    assert status["head"] == current and failed["reason"] == "workspace_stale"
    accept("development_active")
    r("abandon", "build.cancel", **scope, batch_id=batch)
    slots("hold", 0)
    batch = launch("lost", propose(current))
    restart(clean=True)
    slots("resume", 1)
    # Queued paid work needs a new review after a restart.
    status, lost = wait_batch(r, p, "failed")
    assert status["head"] == current and {j["reason"] for j in lost["jobs"]} == {"interrupted"}
    r("drop-lost", "build.cancel", **scope, batch_id=batch)
    batch = launch("develop", propose(current))
    status, failed = wait_batch(r, p, "failed")
    assert status["head"] == current and [j["report"]["passed"] for j in failed["jobs"]] == [False, True]
    fix = propose(current)
    assert fix["retry"] == batch and [j["recipe"] for j in fix["jobs"]] == ["login"]
    assert launch("repair", fix) == batch
    status, done = wait_batch(r, p, "integrated")
    assert done["id"] == batch and done["final_oid"] == status["head"]
    jobs = done["jobs"]
    assert [j["report"]["passed"] for j in jobs] == [False, True, True], jobs
    assert len({j["proposal"] for j in jobs}) == 3
    assert not status["tasks"] and len(status["versions"]) == 7

    def read(path):
        return r("read", "workspace.read", **scope, head=status["head"], path=path)["content"]

    assert read("login.py") == LOGIN and read("todo.py") == TODO and read("note.txt") == "Owner note"
    reports = status["products"]["reports"]
    assert len(reports) == 2 and all(x["oid"] == status["head"] and x["passed"] for x in reports)
    for report in reports:
        data = (
            dict(kind="login", account="guest@example.test", code="246810")
            if report["recipe"] == "login"
            else dict(kind="todo", action="add", items=[], value="測試")
        )
        assert r(
            "demo", "build.preview", **scope, head=status["head"], report_id=report["report_id"], input=data
        )["value"]
    audit = r("feed", "oversight.list", scope="build", **scope)["items"]
    assert {"build.tested", "build.failed", "build.integrated"} <= {e["kind"] for e in audit}
    assert "guest@example" not in str(audit)
    assert len(accept()["checks"]) == 2
    assert r("budget", "system.status")["budget"]["held"] == 0
    print(
        "Stage 35 batch approval, cancellation, stale head, isolation, QA repair, restart and acceptance OK"
    )


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import expect, run

    ref, _ = setup(r)
    r("bad", "workspace.save", project_id=ref["project_id"], head="", path="login.py", content=BAD)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(12000)
        page.set_viewport_size(dict(width=1440, height=950))
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_DEVELOPMENT_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def narrow():
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=820))
                for selector in ("dialog", ".dev", ".devDecision", ".devTask"):
                    assert page.locator(selector).evaluate_all(
                        "rows=>rows.length>0&&rows.every(el=>el.scrollWidth<=el.clientWidth+1)"
                    ), selector
            page.set_viewport_size(dict(width=1440, height=950))

        click("建置與預覽")
        click("工程交付")
        click("預覽工程分工")
        expect(panel.locator(".devTask")).to_have_count(2)
        panel.get_by_text("核對完整輸入", exact=True).first.click()
        expect(panel.locator(".devTask").first).to_contain_text("return True")
        shot("dispatch")
        narrow()
        click("核准派送與自動整合")
        expect(panel.locator(".devDecision")).to_contain_text("測試未通過", timeout=45000)
        click("預覽修復分工")
        expect(panel.locator(".devTask")).to_have_count(1)
        expect(panel.locator(".devDecision")).to_contain_text("付費修復須重新核准")
        click("核准派送與自動整合")
        expect(panel.locator(".devDecision")).to_contain_text("已整合", timeout=45000)
        expect(panel.locator(".devTask")).to_have_count(3)
        expect(panel.locator(".devTask").last).to_contain_text("6 / 6")
        expect(panel.locator(".devTask").first).to_contain_text("未通過")
        shot("integrated")
        narrow()
        click("預覽 todo.py")
        panel.get_by_label("新增待辦").fill("核對交付內容")
        click("加入清單")
        expect(panel.locator(".bpDemo")).to_contain_text("核對交付內容")
        click("返回工作區")
        expect(panel.get_by_label("程式碼編輯器")).to_have_value(LOGIN)
        page.keyboard.press("Escape")
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        expect(page.get_by_role("button", name="驗收計畫", exact=True)).to_be_enabled()

    run(exercise)
    print("Stage 35 Studio preview, dispatch, QA feedback, integration, narrow layout and Owner gate OK")


if __name__ == "__main__":
    if os.getuid() == 0 or sys.platform != "linux" or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch35-") as root:
        check(Path(root), scenario)
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch35-ui-") as root:
            check(Path(root), studio)


def remote(r, cli, restart, endpoint, bind, received):
    from check_planning import wait
    from check_training import org

    p = r("project", "project.create", name="Orbit Delivery")["project_id"]
    configure(r, p)
    scope = dict(project_id=p)
    r("gm", "session.create", **scope)
    m = r(
        "profile",
        "profile.create",
        kind="chat_completions",
        model="sample",
        endpoint=endpoint,
        limits=dict(
            context_tokens=8192,
            max_output_tokens=1024,
            input_micro_per_million=1000000,
            output_micro_per_million=2000000,
            price_version="test",
        ),
    )["profile_id"]
    bind(m)
    org(r, "head", "establish", name="Zoe", template="engineering", placement=dict(**scope, profile_id=m))
    period = r("s", "system.status")["period"]
    r("fund", "limits.set", period=period, max_active=1, limit_usd_micro=500000)
    r("go", "system.resume", reason="合成測試")
    goal = dict(**scope, goal="完成登入與 Todo 互動原型")
    draft = r("preview", "plan.preview", **goal)
    ref = dict(
        **scope, plan_id=r("new", "plan.create", request=goal, preview_hash=draft["preview_hash"])["plan_id"]
    )
    ready = wait(r, ref, lambda x: x["nodes"][3]["state"] == "approval")
    approval = r("estimate", "plan.quote", **ref, node="engineering")["approval"]
    r(
        "eng",
        "plan.decide",
        **ref,
        revision=ready["revision"],
        action=dict(kind="authorize", node="engineering", approval=approval),
    )
    review = wait(r, ref, lambda x: x["nodes"][3]["state"] == "review")
    r(
        "verify",
        "plan.decide",
        **ref,
        revision=review["revision"],
        action=dict(kind="verify", node="engineering"),
    )
    plan = wait(r, ref, lambda x: x["state"] == "review")
    q = r("q", "build.propose", **ref, revision=plan["revision"], head="")
    assert len(received) == 1 and all(j["origin"] for j in q["jobs"])
    assert all("Render Postgres" in str(j["messages"]) for j in q["jobs"])
    total = sum(j["reserved"] for j in q["jobs"])
    params = dict(request=q["request"], approval=q["approval"])

    def limit(name, rev, amount):
        return r(
            name,
            "operations.set",
            **scope,
            revision=rev,
            priority=1,
            suspended=False,
            cap=amount,
            reason="工程預留",
        )["revision"]

    z = limit("low", 0, total)
    r("low-denied", "build.launch", "project_budget", **params)
    board = r("budget", "operations.get", **scope)
    assert board["held"] == 0 and board["spent"] == 21 + 4 and len(received) == 1
    limit("raise", z, 100000)
    batch = r("launch", "build.launch", **params)
    status, failed = wait_batch(r, p, "failed")
    assert status["head"] == "" and not status["files"] and not status["products"]["reports"]
    assert [j["report"]["passed"] for j in failed["jobs"]] == [False, True]
    assert len(received) == 3 and all(len(x) == 2 for x in received)
    assert all("茶🍵" not in str(x) for x in received[1:])
    assert "todo(" not in str(received[1]) and "guest@example.test" not in str(received[2])
    restart(clean=True)
    rev = r("plan", "plan.get", **ref)["revision"]
    r("premature", "plan.decide", "development_active", **ref, revision=rev, action=dict(kind="accept"))
    next_quote = r("fix", "build.propose", **ref, revision=rev, head="")
    assert next_quote["retry"] == batch["batch_id"] and len(next_quote["jobs"]) == 1
    assert "修復 QA" in str(next_quote["jobs"]) and "return True" in str(next_quote["jobs"])
    r("old-token", "build.launch", "approval_required", request=next_quote["request"], approval=q["approval"])
    assert len(received) == 3
    r("fix-yes", "build.launch", request=next_quote["request"], approval=next_quote["approval"])
    status, done = wait_batch(r, p, "integrated")
    assert (
        len(received) == 4
        and len(done["jobs"]) == 3
        and done["jobs"][-1]["proposal"] == failed["jobs"][-1]["proposal"]
    )
    assert all(x["passed"] and x["oid"] == status["head"] for x in status["products"]["reports"])
    assert r("board", "operations.get", **scope)["spent"] == 84 + 4
    assert r("dept", "governance.get", **scope, session_id=plan["nodes"][3]["session_id"])["spent"] == 84
    print("Stage 35 TLS engineering, atomic budget, quarantine and scoped paid repair OK")
