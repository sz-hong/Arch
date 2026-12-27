"""Stage 36. Disposable database and in-memory Python projects with synthetic inputs."""

import json
import os
from pathlib import Path
import sys
import tempfile

import check_workspace as ws
from check_deployment import configure
from check_storage import check
from check_product import setup
from check_oversight import act

ROOT = Path(__file__).resolve().parents[1] / "examples/quote"
SAMPLE = {p.relative_to(ROOT).as_posix(): p.read_text() for p in ROOT.rglob("*") if p.is_file()}


def sample(**extra):
    return [dict(path=k, content=v, original=None) for k, v in {**SAMPLE, **extra}.items()]


def scenario(r, cli, restart):
    ref, plan = setup(r, "建立購物車報價與滿千免運試算")
    p = ref["project_id"]
    scope = dict(project_id=p)

    def status():
        return r("state", "workspace.status", **scope)

    def build(key, head, changes, error=None, **more):
        return r(key, "build.project", error, **scope, head=head, changes=changes, **more)

    def run(report, error=None, **more):
        return r(
            "test",
            "build.run",
            error,
            **{
                **scope,
                "head": report["oid"],
                "report_id": report["report_id"],
                "input": json.dumps({"items": [{"price": 160, "quantity": 2}]}),
                **more,
            },
        )

    link = dict(plan_id=ref["plan_id"], revision=plan["revision"])
    build("path", "", sample(**{"../out.py": "bad"}), "workspace_path")
    build("secret", "", sample(**{"a.py": "api_key: secret"}), "sensitive_input")
    build("vendor", "", sample(**{"vendor/shipping.py": "# changed"}), "dependency_mismatch")
    build("missing", "", [c for c in sample() if c["path"] != "src/main.py"], "missing_module")
    build(
        "shell",
        "",
        sample(**{"arch.json": SAMPLE["arch.json"].replace("python-json-v1", "shell")}),
        "invalid_manifest",
    )
    for i, (text, code) in enumerate(
        [
            ("def f(:", "compile"),
            ("import os", "runtime"),
            ("def run(order): return open('/etc/hosts').read()", "runtime"),
            ("while True: pass", "worker_failed"),
        ]
    ):
        result = build("bad" + str(i), "", sample(**{"src/main.py": text}))
        assert not result["passed"] and result["error"] in (code, "worker_timeout"), result
        if i < 3:
            assert result["module"] == 0 and result["line"] > 0, result
    assert not status()["head"] and not status()["products"]["project_report"]
    initial = sample(**{"old.txt": "prior"})
    a = build("good", "", initial, plan=link)
    assert a == build("good", "", initial, plan=link)
    assert a["passed"] and a["applied"] and len(a["tests"]) == 3, a
    head = a["oid"]
    assert run(a)["value"] == dict(subtotal=320, shipping=60, total=380)
    assert status()["stacks"] == ["Python"] and len(status()["versions"]) == 1
    other = r("elsewhere", "project.create", name="Other")["project_id"]
    configure(r, other)
    run(a, "workspace_stale", project_id=other)
    run(a, "invalid_request", input="not-json")
    run(a, "sensitive_input", input='"api_key: sample"')
    build("replay", "", initial, "workspace_stale")
    build("old", head, [dict(path="old.txt", content="new", original="different")], "workspace_stale")
    path = "src/pricing.py"
    src = SAMPLE[path]
    bad = dict(path=path, original=src, content="def subtotal(items): return 0")
    failed = build("wrong", head, [bad, dict(path="other.py", content="")])
    assert not failed["passed"] and failed["tests"][0]["passed"] and not failed["tests"][1]["passed"]
    assert not failed["applied"] and status()["head"] == head and run(a)["value"]["total"] == 380

    assignments = {
        a["session_id"]: a for a in r("org", "org.snapshot")["assignments"] if a["project_id"] == p
    }
    engineer = assignments[plan["nodes"][3]["session_id"]]
    peer = next(
        a
        for a in assignments.values()
        if a["department_id"] == engineer["department_id"] and a["agent_id"] != engineer["agent_id"]
    )
    qa = assignments[plan["nodes"][4]["session_id"]]
    act(r, "freeze", agent_id=qa["agent_id"])
    build(
        "frozen", head, [], "plan_stale", plan={**link, "revision": r("get", "plan.get", **ref)["revision"]}
    )
    act(r, "restore", agent_id=qa["agent_id"])
    edits = []
    for i, (path, old, new) in enumerate(
        [("src/main.py", "subtotal", "calculate"), ("src/pricing.py", "subtotal", "calculate")]
    ):
        src = SAMPLE[path]
        replacement = src.replace(old + "(", new + "(").replace("import subtotal", "import calculate")
        args = ws.edit(p, [engineer, peer][i]["session_id"], head, src, src, replacement)
        task = ws.dispatch(r, "agent" + str(i), {**args, "path": path})
        ws.wait(r, task)
        r("stage" + str(i), "workspace.stage", **task)
        review = r("review", "workspace.review", **task)
        edits.append(
            dict(
                path=path,
                original=src,
                content=review["merged"],
                proposal=dict(task_id=task["task_id"], review_hash=review["review_hash"]),
            )
        )
    assert not build("broken", head, edits[:1])["passed"]
    build("clash", head, [{**edits[0], "content": "<<<<<<< Owner"}], "merge_conflict")
    build(
        "forged",
        head,
        [{**edits[0], "proposal": {**edits[0]["proposal"], "review_hash": "f" * 64}}],
        "workspace_stale",
    )
    b = build(
        "both",
        head,
        edits
        + [
            dict(path="old.txt", original="prior", content="", remove=True),
            dict(path="web/index.ts", content="export const result = 1"),
        ],
    )
    assert b["passed"] and b["applied"], b
    now = status()
    assert (
        len(now["versions"]) == 4
        and now["stacks"] == ["Python", "TypeScript"]
        and "old.txt" not in now["files"]
    )
    assert len(now["tasks"]) == 2 and all(t["integrated"] == b["oid"] for t in now["tasks"])
    r("again", "workspace.review", "workspace_denied", **task)
    run(a, "workspace_stale")
    assert run(b)["value"]["total"] == 380
    view = r("get", "plan.get", **ref)
    assert not view["checks"][0]["current"]
    r("early", "plan.decide", "build_required", **ref, revision=view["revision"], action=dict(kind="accept"))
    compare = dict(**scope, head=b["oid"], target=head)
    r("branch", "workspace.compare", "workspace_denied", **{**compare, "target": review["proposal"]})
    info = r("compare", "workspace.compare", **compare)
    assert info["changes"] == {
        "old.txt": "add",
        "web/index.ts": "remove",
        "src/main.py": "modify",
        "src/pricing.py": "modify",
    }
    r("wrong-hash", "workspace.restore", "approval_required", request=compare, approval="0" * 64)
    back = r("back", "workspace.restore", request=compare, approval=info["approval"])
    assert back["oid"] not in [head, b["oid"]] and len(status()["versions"]) == 5
    run(a, "build_required", head=back["oid"])
    r("expired", "workspace.restore", "workspace_stale", request=compare, approval=info["approval"])
    restart(clean=True)
    final = build("after", back["oid"], [], plan={**link, "revision": view["revision"]})
    assert final["passed"] and run(final)["value"]["total"] == 380
    view = r("get", "plan.get", **ref)
    assert view["checks"][0]["current"]
    r("accept", "plan.decide", **ref, revision=view["revision"], action=dict(kind="accept"))
    audit = r("audit", "oversight.list", scope="build", **scope)["items"]
    assert "workspace.restored" in {e["kind"] for e in audit} and "shipping" not in str(audit)
    print(
        "Stage 36 project QA, import isolation, atomic employee branches, rollback, restart and acceptance OK"
    )


def studio(r, cli, restart):
    from check_studio import expect, run
    from check_gateway import connect_studio

    ref, _ = setup(r, "建立購物車報價與滿千免運試算")
    old = r(
        "start-version",
        "workspace.save",
        project_id=ref["project_id"],
        head="",
        path="README.md",
        content="Orbit 報價",
    )["oid"]

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        page.set_viewport_size(dict(width=1440, height=950))
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_BUNDLE_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def narrow():
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=800))
                for selector in ("dialog", ".projectBuild", ".projectBuild section", ".projectBuild aside"):
                    assert page.locator(selector).evaluate_all(
                        "rows=>rows.length>0&&rows.every(el=>el.scrollWidth<=el.clientWidth+1)"
                    ), selector
            page.set_viewport_size(dict(width=1440, height=950))

        click("建置與預覽")
        click("多檔案專案")
        click("載入報價範例草稿")
        panel.get_by_label("連結工程計畫").select_option(ref["plan_id"])
        expect(panel.locator(".pbChanges")).to_contain_text("4 個檔案")
        expect(panel.get_by_role("button", name="執行 run")).to_be_disabled()
        narrow()
        click("測試並提交整批變更")
        expect(panel.locator(".pbReport")).to_contain_text("滿千免運", timeout=18000)
        expect(panel.locator(".pbReport")).to_contain_text("3 / 3")
        click("執行 run")
        expect(panel.locator(".pbOutput")).to_contain_text('"total": 300')
        shot("project")
        narrow()
        panel.get_by_label("專案輸入").fill('{"items":[{"price":580,"quantity":2}]}')
        click("執行 run")
        expect(panel.locator(".pbOutput")).to_contain_text('"shipping": 0')
        panel.get_by_label("還原目標").select_option(old)
        click("比較還原內容")
        expect(panel.locator(".pbReview")).to_contain_text("移除 · src/pricing.py")
        shot("restore")
        click("確認還原整個專案")
        expect(panel.locator(".projectBuild")).to_contain_text("已還原為")
        expect(panel.get_by_role("button", name="執行 run")).to_be_disabled()
        click("返回建置")
        click("返回工作區")
        expect(panel.get_by_label("程式碼編輯器")).to_have_value("Orbit 報價")
        page.keyboard.press("Escape")
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        expect(page.locator(".planFoot")).to_contain_text("須重測")
        expect(page.get_by_role("button", name="驗收計畫", exact=True)).to_be_disabled()

    run(exercise)
    print("Stage 36 Studio project drafts, linked build, preview, narrow layout and rollback gate OK")


if __name__ == "__main__":
    if os.getuid() == 0 or sys.platform != "linux" or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch36-") as home:
        check(Path(home), scenario)
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch36-ui-") as home:
            check(Path(home), studio)
