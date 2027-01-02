"""Stage 41. Disposable Git, Core and PostgreSQL. Never supply live credentials."""

from functools import partial
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from check_deployment import configure, TARGETS
from check_storage import check
from key_window import Display
from check_workspace import team, edit, dispatch, wait, PATH, SOURCE
from navigation import visit

INDEX = "public/index.html"
COSTS = [500, 0, 700, 600, 0]


def save(r, p, head, name):
    return r(
        "save-" + name,
        "workspace.save",
        project_id=p,
        head=head,
        path=INDEX,
        content=f"<h1>Orbit · {name}</h1>",
    )["oid"]


def scenario(r, cli, restart, home):
    p, lead, _ = team(r)

    def status():
        return r("status", "release.status", project_id=p)["current"]

    def plan(head, **extra):
        return dict(
            dict(
                project_id=p,
                head=head,
                source=head,
                files=[INDEX],
                provider="local",
                repository="",
                vercel="",
                costs=COSTS,
                limit=2000,
            ),
            **extra,
        )

    def preview(d):
        return r("quote", "release.plan", **d)

    def begin(key, d):
        approval = preview(d)["approval"]
        args = dict(request=d, approval=approval)
        state = r(key, "release.open", **args)
        assert state == r(key, "release.open", **args) == status()
        r("again", "release.open", "release_stale", **args)
        return state

    def act(state, action, error=None, confirm=""):
        rev = state["revision"]
        return r(
            f"{action}-{rev}",
            "release.act",
            error,
            project_id=p,
            action=action,
            confirmation=confirm,
            revision=rev,
        )

    base = r("base", "workspace.save", project_id=p, head="", path=PATH, content=SOURCE)["oid"]
    task = dispatch(r, "job", edit(p, lead, base, "登入失敗", SOURCE, "請輸入有效的電子郵件"))
    wait(r, task)
    agent = r("stage", "workspace.stage", **task)
    draft = plan(base, source=agent["oid"], files=[PATH])
    assert preview(draft)["artifact"]["source_branch"] == agent["branch"]
    external = dict(draft, provider="github", repository="demo/orbit")
    r("missing-roles", "release.plan", "invalid_release", **external)
    handoff = dict(kind="fix", title="更新輸入提示", criteria="顯示完整提示",
                   evidence="人工驗證提示內容", rollback="還原提示", lead="Eng-Lead", manager="GM")
    ready = dict(external, handoff=handoff)
    assert preview(ready)["artifact"]["request"]["handoff"] == handoff
    assert preview(ready)["approval"] != preview(dict(ready, handoff=dict(handoff, manager="other")))["approval"]
    for bad in (dict(manager="eng-lead"), dict(kind="other"), dict(title="title\n## fake"),
                dict(criteria="@team"),dict(evidence="")):
        r("bad-role", "release.plan", "invalid_release", **dict(ready, handoff=dict(handoff, **bad)))
    r("unrelated", "release.plan", "invalid_release", **dict(ready, files=[PATH, INDEX]))
    review = begin("agent", draft)
    approved = act(review, "approve")
    act(approved, "deploy", "release_step")
    act(approved, "reject")
    h = save(r, p, base, "First")
    r("old", "release.plan", "workspace_stale", **draft)
    for bad in [
        dict(files=[INDEX, INDEX]),
        dict(files=["../private"]),
        dict(files=[]),
        dict(source="e" * 40),
        dict(provider="gitlab", repository="bad/../target"),
        dict(provider="other"),
        dict(repository="secret"),
    ]:
        r("bad", "release.plan", "release_stale" if "source" in bad else "invalid_release", **plan(h, **bad))
    for provider in ["github", "gitlab"]:
        valid = plan(h, provider=provider, repository="demo/repo", vercel="prj_demo")
        assert preview(valid)["artifact"]["deployable"]
        r("bad", "release.plan", "release_static", **dict(valid, files=[PATH]))
        r("bad", "release.plan", "invalid_request", **dict(valid, token="forbidden"))
    high = plan(h, limit=1000)
    quote = preview(high)
    assert quote["over"] and quote["artifact"]["total"] == 1800
    r("over", "release.open", "release_budget", request=high, approval=quote["approval"])
    r("tampered", "release.open", "release_stale", request=plan(h), approval=quote["approval"])
    review = begin("a", plan(h))
    assert review["phase"] == "review" and not review["pending"]
    ws = r("ws", "workspace.status", project_id=p)
    root = home / "data/Arch" / ws["directory"] / "repo.git"

    def git(*args):
        return subprocess.check_output(["/usr/bin/git", "--git-dir", root, *args], text=True).strip()

    branch = review["artifact"]["branch"]
    assert branch.startswith("review/") and git("rev-list", "--count", branch) == "1"
    assert git("ls-tree", "-r", "--name-only", branch) == INDEX
    act(review, "deploy", "release_step")
    approved = act(review, "approve")
    act(review, "reject", "release_stale")
    good = act(act(approved, "deploy"), "check")
    assert good["phase"] == "healthy"
    restart(clean=True)
    assert good == status()
    h = save(r, p, h, "Second")
    second = act(act(begin("b", plan(h)), "approve"), "deploy")
    assert second["previous"] == good["artifact"]
    restored = act(act(second, "rollback"), "check")
    assert restored["artifact"] == good["artifact"]
    params = dict(
        project_id=p,
        head=h,
        previous=ws["deployment"]["current"]["oid"],
        targets=dict(TARGETS, environment="production"),
    )
    r("over", "deployment.confirm", "release_budget", **params, budget=dict(costs=COSTS, limit=100))
    r("prod", "deployment.confirm", **params, budget=dict(costs=COSTS, limit=1900))
    assert status()["phase"] == "idle"
    assert preview(plan(h, costs=[2000, 0, 0, 0, 0], limit=9999))["over"]
    act(restored, "check", "release_stale")

    def prod(h, key):
        approved = act(begin(key, plan(h)), "approve")
        act(approved, "deploy", "production_confirmation")
        return act(
            act(approved, "deploy", confirm="PRODUCTION deploy " + approved["artifact"]["snapshot"][:8]),
            "check",
        )

    one = prod(h, "c")
    assert one["previous"] is None
    h = save(r, p, h, "Third")
    two = prod(h, "d")
    act(
        two,
        "rollback",
        "production_confirmation",
        confirm="PRODUCTION deploy " + one["artifact"]["snapshot"][:8],
    )
    previous = act(two, "rollback", confirm="PRODUCTION rollback " + one["artifact"]["snapshot"][:8])
    assert previous["artifact"] == one["artifact"]
    approved = act(begin("e", plan(h)), "approve")
    h = save(r, p, h, "Fourth")
    act(
        approved,
        "deploy",
        "workspace_stale",
        confirm="PRODUCTION deploy " + approved["artifact"]["snapshot"][:8],
    )
    # A random project and a deliberately absent keyring. No provider request can be sent.
    remote = plan(h, provider="github", repository="demo/orbit", vercel="prj_synthetic")
    args = dict(request=remote, approval=preview(remote)["approval"])
    pending = r("remote", "release.open", **args)
    assert pending["pending"]
    for _ in range(60):
        result = status()
        if not result["pending"]:
            break
        time.sleep(0.1)
    assert result["phase"] == "failed" and result["error"] in (
        "vault_unavailable",
        "credential_missing",
    ), result
    assert r("remote", "release.open", **args) == pending and status() == result
    other = r("other", "project.create", name="Other")["project_id"]
    configure(r, other)
    other_head = save(r, other, "", "Other")
    second_plan = dict(remote, project_id=other, head=other_head, source=other_head)
    r(
        "isolation",
        "release.open",
        "release_isolation",
        request=second_plan,
        approval=preview(second_plan)["approval"],
    )
    r("cross", "release.inspect", "release_stale", project_id=other, revision=result["revision"])
    print(
        "Release snapshots, Agent scope, cost, receipts, production approval, health, rollback and isolation OK"
    )


def agent_studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    p, _, employee = team(r)
    base = r("base", "workspace.save", project_id=p, head="", path=PATH, content=SOURCE)["oid"]
    task = dispatch(r, "job", edit(p, employee, base, "登入失敗", SOURCE, "請輸入有效的電子郵件"))
    wait(r, task)
    agent = r("stage", "workspace.stage", **task)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(14000)
        page.set_viewport_size(dict(width=1440, height=960))
        visit(page, "開發工作區")
        panel = page.locator(".cw")
        panel.get_by_role("button",name="發布中心",exact=True).click()
        panel.get_by_label("Git 來源").select_option(agent["oid"])
        expect(panel.get_by_label(PATH, exact=True)).to_be_checked()
        expect(panel.get_by_label(PATH, exact=True)).to_be_disabled()
        panel.get_by_label("送審位置").select_option("github")
        panel.get_by_placeholder("owner/repo").fill("demo/orbit")
        panel.get_by_label("工作類型").select_option("fix")
        for name,value in [("工作項目","更新輸入提示"),("驗收條件","登入提示完整"),("測試證據","人工核對"),
                           ("風險與回復","還原提示"),("部門主管 GitHub 帳號","Lead"),("總經理 GitHub 帳號","GM")]:
            panel.get_by_label(name,exact=True).fill(value)
        for name,value in [("前端","5"),("後端","7"),("資料庫","6"),("上限","20")]:
            panel.get_by_label(name+"月費美元",exact=True).fill(value)
        panel.get_by_role("button",name="預覽送審內容",exact=True).click()
        expect(panel.get_by_text("[fix] 更新輸入提示 · Lead → GM", exact=True)).to_be_visible()
        expect(panel.get_by_role("button",name="確認上傳並送審")).to_be_visible()

    run(exercise)


def studio(r, cli, restart, display):
    from check_gateway import connect_studio
    from check_studio import run, expect

    p = r("studio", "project.create", name="Orbit Cloud")["project_id"]
    r("session", "session.create", project_id=p)
    configure(r, p)
    save(r, p, "", "Studio")

    def exercise(page):
        connect_studio(page, cli)
        typed = [(False, "synthetic-release-token"), (True, "Return")]
        display.connect(page, cli, typed)
        page.reload()
        page.set_default_timeout(14000)
        page.set_viewport_size(dict(width=1440, height=960))
        visit(page, "開發工作區")
        panel = page.locator(".cw")

        def btn(name):
            return panel.get_by_role("button", name=name, exact=True)

        btn("部署環境 · v1").click()
        panel.get_by_role("checkbox").check()

        def cost(label, value):
            panel.get_by_label(label + "月費美元", exact=True).fill(value)

        cost("前端", "5")
        cost("後端", "7")
        cost("資料庫", "6")
        expect(btn("確認並記錄至 Git")).to_be_disabled()
        cost("上限", "20")
        btn("確認並記錄至 Git").click()
        btn("發布中心").click()
        panel.get_by_label(INDEX, exact=True).check()
        expect(panel.get_by_label("上限月費美元")).to_be_disabled()
        panel.get_by_label("送審位置").select_option("github")
        panel.get_by_placeholder("owner/repo").fill("demo/orbit")
        panel.get_by_placeholder("prj_…　留空只送審").fill("prj_demo")
        # The repository and the site keep separate keys.
        btn("綁定或更新金鑰").first.click()
        expect(panel.get_by_text("已儲存至系統憑證庫")).to_have_count(1)
        typed[:] = [(True, "Escape")]
        btn("綁定或更新金鑰").last.click()
        expect(panel.get_by_text("已取消")).to_have_count(1)
        if folder := os.getenv("ARCH_RELEASE_SHOTS"):
            page.screenshot(path=str(Path(folder) / "release-keys.png"))
        for button, text in [(btn("移除金鑰").last, "沒有已儲存的金鑰"), (btn("移除金鑰").first, "已移除這台電腦上的金鑰")]:
            button.click()
            btn("確認移除金鑰").click()
            expect(panel.get_by_text(text)).to_have_count(1)
        btn("預覽送審內容").click()
        expect(btn("確認上傳並送審")).to_be_visible()
        btn("修改").click()
        panel.get_by_label("送審位置").select_option("local")
        btn("預覽送審內容").click()
        expect(panel.locator(".rel pre")).to_contain_text("Orbit · Studio")
        if folder := os.getenv("ARCH_RELEASE_SHOTS"):
            page.screenshot(path=str(Path(folder) / "release.png"))
        page.set_viewport_size(dict(width=390, height=800))
        assert panel.locator(".rel").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
        page.set_viewport_size(dict(width=1440, height=960))
        btn("建立演練快照").click()
        btn("核對快照內容").click()
        expect(panel.locator(".rel pre")).to_contain_text("Orbit · Studio")
        btn("核准快照").click()
        btn("模擬發布").click()
        btn("驗證快照").click()
        expect(panel.locator(".rel h3").first).to_contain_text("檢查通過")
        expect(panel.locator(".relRow")).to_have_count(4)
        if folder := os.getenv("ARCH_RELEASE_SHOTS"):
            page.screenshot(path=str(Path(folder) / "release-history.png"))
        btn("返回工作區").click()
        expect(btn("發布中心")).to_be_visible()

    run(exercise)
    print("Studio budget, remote preview only, local release, history and narrow screen OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch41-") as home:
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = "unix:path=" + home + "/missing-bus"
        check(Path(home), lambda *args: scenario(*args, Path(home)))
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch41-ui-") as home:
            with Display() as display:
                check(Path(home), partial(studio, display=display))
        with tempfile.TemporaryDirectory(prefix="arch41-agent-") as home:
            check(Path(home), agent_studio)
