"""Stage 40. Synthetic deployment decisions in a disposable Git / PostgreSQL project."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from check_storage import check
from navigation import visit

TARGETS = dict(
    environment="staging",
    frontend="Vercel",
    mobile="none",
    backend="Render Web Service",
    database="Render Postgres",
    model="none",
)


ROADMAP = dict(major=1, priority="訂單管理", acceptance="顧客可下單但不可變更狀態", next_goal="擴充通路")


def fill_goals(panel):
    for label, key in [("優先開發項目", "priority"), ("驗收條件", "acceptance"), ("下一版目標", "next_goal")]:
        panel.get_by_label(label, exact=True).fill(ROADMAP[key])


def configure(r, project, head="", previous="", **updates):
    return r(
        "deploy-" + project[:12] + previous[:8],
        "deployment.confirm",
        project_id=project,
        head=head,
        previous=previous,
        targets={**TARGETS, **updates},
        roadmap=ROADMAP,
    )


def scenario(r, cli, restart, home):
    p = r("project", "project.create", name="Orbit Cloud")["project_id"]
    q = r("other", "project.create", name="Other")["project_id"]

    def status(project=p):
        return r("state", "workspace.status", project_id=project)

    initial = status()
    assert initial["deployment"]["current"] is None
    root = home / "data/Arch" / initial["directory"] / "repo.git"
    assert root.is_dir() and initial["directory"] != status(q)["directory"]

    def git(*args):
        return subprocess.check_output(["/usr/bin/git", "--git-dir", root, *args], text=True).strip()

    assert git("rev-parse", "--is-bare-repository") == "true"
    save = dict(project_id=p, head="", path="test.txt", content="test")
    r("denied", "workspace.save", "deployment_required", **save)
    r("before", "backend.design", "deployment_required", project_id=p, input="client name")
    for bad in [
        {},
        dict.fromkeys(TARGETS, "none"),
        dict(TARGETS, backend="arbitrary"),
        dict(TARGETS, credential="not accepted"),
        {k: "none" if k != "environment" else "staging" for k in TARGETS},
    ]:
        r(
            "invalid",
            "deployment.confirm",
            "invalid_deployment",
            project_id=p,
            head="",
            previous="",
            targets=bad,
        )
    request = dict(project_id=p, head="", previous="", targets=TARGETS)
    r("absent", "deployment.confirm", "roadmap_required", **request)
    for index, bad in enumerate([dict(ROADMAP, major=0), dict(ROADMAP, acceptance=" "),
                                 dict(ROADMAP, next_goal=""), dict(ROADMAP, priority="api_key=example")]):
        r(f"bad-goals-{index}", "deployment.confirm", "invalid_roadmap", **request, roadmap=bad)
    assert not status()["deployment"]["current"]
    a = configure(r, p, database="Cloudflare D1")
    assert configure(r, p, database="Cloudflare D1") == a
    assert json.loads(git("show", a["branch"] + ":deployment.json"))["targets"]["database"] == "Cloudflare D1"
    r("denied", "backend.design", "deployment_postgres", project_id=p, input="client name")
    r("missing", "workspace.save", "deployment_required", **dict(save, project_id=q))
    h = r("saved", "workspace.save", **save)["oid"]
    for head, prev, err in [("", a["oid"], "workspace_stale"), (h, "", "deployment_stale")]:
        r("old", "deployment.confirm", err, project_id=p, head=head, previous=prev, targets=TARGETS)
    b = configure(r, p, h, a["oid"], mobile="Expo EAS", model="AWS Bedrock")
    assert json.loads(git("show", a["branch"] + ":deployment.json"))["roadmap"] == ROADMAP
    assert git("rev-parse", b["oid"] + "^") == a["oid"]
    assert b["revision"] == 2
    latest = r("new", "workspace.save", **dict(save, head=h, content="two"))["oid"]
    restart(clean=True)
    snapshot = status()
    assert snapshot["deployment"]["current"]["oid"] == b["oid"]
    assert snapshot["head"] == latest and snapshot["files"] == ["test.txt"]
    assert [v["deployment_oid"] for v in snapshot["versions"]] == [b["oid"], a["oid"]]
    req = dict(request, head=latest, previous=b["oid"])
    r("jump", "deployment.confirm", "invalid_roadmap", **req, roadmap=dict(ROADMAP, major=3))
    goals = dict(ROADMAP, major=2, priority=ROADMAP["next_goal"], next_goal="跨市場驗證")
    second = r("second", "deployment.confirm", **req, roadmap=goals)
    assert second["major"] == 2 and status()["deployment"]["current"]["roadmap"] == goals
    r("rewind", "deployment.confirm", "invalid_roadmap", **dict(req, previous=second["oid"]), roadmap=ROADMAP)
    r("reuse", "deployment.confirm", **dict(req, previous=second["oid"]))
    assert status()["deployment"]["current"]["roadmap"] == goals
    print(
        "Mandatory Git, project isolation, environment gate, immutable deployment history and upgrade guards OK"
    )


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    project = r("p", "project.create", name="Orbit Cloud")["project_id"]
    r("s", "session.create", project_id=project)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(16000)
        visit(page, "開發工作區")
        panel = page.locator(".cw")

        def button(name):
            return panel.get_by_role("button", name=name, exact=True)

        expect(button("建置與預覽")).to_have_count(0)
        confirm = button("確認並記錄至 Git")
        expect(confirm).to_be_disabled()

        def choose(label, value):
            panel.get_by_label(label, exact=True).select_option(value)

        choose("部署階段", "staging")
        choose("前端", "Cloudflare Pages")
        choose("行動端", "Expo EAS")
        choose("後端", "Google Cloud Run")
        choose("資料庫", "Render Postgres")
        expect(confirm).to_be_disabled()
        choose("模型服務", "AWS Bedrock")
        expect(confirm).to_be_disabled()
        fill_goals(panel)
        expect(confirm).to_be_enabled()
        budget = panel.get_by_role("checkbox", name="設定每月部署預算（USD，手動估算）")
        box, row = budget.bounding_box(), budget.locator("..").bounding_box()
        assert box["width"] <= 20 and abs(box["x"] - row["x"]) <= 1, (box, row)
        if folder := os.getenv("ARCH_BACKEND_SHOTS"):
            page.screenshot(path=str(Path(folder) / "deployment.png"))
        page.set_viewport_size(dict(width=390, height=800))
        assert panel.locator(".deploy").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
        page.set_viewport_size(dict(width=1440, height=950))
        confirm.click()
        expect(button("建置與預覽")).to_be_enabled()
        button("部署環境 · v1").click()
        expect(confirm).to_be_disabled()
        choose("當前版本", "2")
        expect(panel.get_by_label("優先開發項目", exact=True)).to_have_value(ROADMAP["next_goal"])
        expect(panel.get_by_label("驗收條件", exact=True)).to_have_value("")
        expect(confirm).to_be_disabled()
        choose("當前版本", "1")
        choose("前端", "Vercel")
        confirm.click()
        expect(button("部署環境 · v2")).to_be_visible()
        assert (
            r("ws", "workspace.status", project_id=project)["deployment"]["current"]["targets"]["frontend"]
            == "Vercel"
        )

    run(exercise)
    print("Studio mandatory deployment, responsive layout and new Git decision OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch40-d-") as home:
        check(Path(home), lambda *args: scenario(*args, Path(home)))
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch40-di-") as home:
            check(Path(home), studio)
