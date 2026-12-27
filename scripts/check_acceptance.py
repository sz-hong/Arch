"""Stage 45. Cross-module acceptance on disposable, local-only Arch projects."""
import os
from pathlib import Path
import sys
import tempfile

from check_deployment import configure
from check_oversight import act, feed
from check_planning import wait
from check_product import LOGIN, setup
from check_release import COSTS, INDEX
from check_storage import check

PAGE = "<!doctype html><html><head><title>Orbit</title></head><body>活動首頁</body></html>"


def accept(r, key, ref, error=None, **extra):
    revision = r("view", "plan.get", **ref)["revision"]
    return r(key, "plan.decide", error, **ref, revision=revision, action=dict(kind="accept", **extra))


def unsupported(r, cli, restart):
    ref, plan = setup(r, "建立圖片庫與標籤篩選功能")
    assert plan["delivery"]["required"] == ["project"]
    assert plan["delivery"]["blocker"] == "code"
    accept(r, "empty", ref, "build_required")
    p = ref["project_id"]
    head = r("save", "workspace.save", project_id=p, head="", path="login.py", content=LOGIN)["oid"]
    r("irrelevant", "build.check", project_id=p, head=head, recipe="login",
      plan=dict(plan_id=ref["plan_id"], revision=plan["revision"]))
    assert r("view", "plan.get", **ref)["delivery"]["blocker"] == "missing"
    accept(r, "missing", ref, "build_required")


def environment(r, cli, restart):
    ref, plan = setup(r, "完成登入互動原型")
    p = ref["project_id"]
    head = r("save", "workspace.save", project_id=p, head="", path="login.py", content=LOGIN)["oid"]

    def build(key):
        revision = r("view", "plan.get", **ref)["revision"]
        report = r(key, "build.check", project_id=p, head=head, recipe="login",
                   plan=dict(plan_id=ref["plan_id"], revision=revision))
        assert report["passed"]
        return r("view", "plan.get", **ref)["delivery"]

    before = build("first")
    new = configure(r, p, head, before["deployment"], environment="production")
    stale = r("view", "plan.get", **ref)["delivery"]
    assert stale["blocker"] == "environment" and stale["checks"][0]["current"]
    accept(r, "old", ref, "build_required")
    after = build("retest")
    assert after["deployment"] == new["oid"] and after["approval"] != before["approval"]
    accept(r, "wrong", ref, "delivery_stale", approval=before["approval"])
    assert accept(r, "valid", ref, approval=after["approval"])["delivery"] == after
    restart(clean=True)
    assert r("view", "plan.get", **ref)["delivery"]["accepted"]["evidence"] == after


def project(r):
    p = r("new", "project.create", name="Orbit")["project_id"]
    configure(r, p)
    r("s", "session.create", project_id=p)
    r("on", "system.resume", reason="test")
    r("cap", "limits.set", max_active=1, limit_usd_micro=100000, period=r("status", "system.status")["period"])
    return p


def site(r, cli, restart):
    p = project(r)
    req = dict(project_id=p, goal="建立活動首頁", deliverable="site")
    r("no-title", "plan.preview", "invalid_request", **req)
    req["site_title"] = "Orbit"
    draft = r("preview", "plan.preview", **req)
    r("changed", "plan.create", "plan_stale", request={**req, "site_title": "Other"}, preview_hash=draft["preview_hash"])
    plan = r("create", "plan.create", request=req, preview_hash=draft["preview_hash"])
    ref = dict(project_id=p, plan_id=plan["plan_id"])
    team = wait(r, ref, lambda x: x["state"] == "review")

    def view():
        return r("view", "plan.get", **ref)["delivery"]

    head = r("bad", "workspace.save", project_id=p, head="", path=INDEX, content=PAGE.replace("Orbit", "Sky"))["oid"]
    assert view()["blocker"] == "site"
    accept(r, "bad-site", ref, "build_required")
    head = r("good", "workspace.save", project_id=p, head=head, path=INDEX, content=PAGE)["oid"]
    old = view()["approval"]
    head = r("css", "workspace.save", project_id=p, head=head, path="public/style.css", content="body{color:blue}")["oid"]
    proof = view()
    accept(r, "changed-head", ref, "delivery_stale", approval=old)
    accept(r, "no-proof", ref, "delivery_stale")
    request = dict(**ref, head=head, source=head, files=proof["site"]["files"], provider="local",
                   repository="", vercel="", costs=COSTS, limit=2000)
    r("early", "release.plan", "delivery_stale", **request)
    assert accept(r, "accept", ref, approval=proof["approval"])["delivery"] == proof
    assert view()["same_version"]
    r("subset", "release.plan", "delivery_stale", **{**request, "files": [INDEX]})
    r("reorder", "release.plan", "delivery_stale", **{**request, "files": request["files"][::-1]})
    quote = r("preview", "release.plan", **request)
    assert quote["artifact"]["acceptance"]["approval"] == proof["approval"]
    state = r("open", "release.open", request=request, approval=quote["approval"])
    qa = next(a["agent_id"] for a in r("org", "org.snapshot")["assignments"]
              if a["session_id"] == team["nodes"][4]["session_id"])
    act(r, "freeze", agent_id=qa)
    r("blocked", "release.act", "delivery_stale", project_id=p, action="approve", revision=state["revision"],
      confirmation="")
    act(r, "restore", agent_id=qa)
    for action in ["approve", "deploy", "check"]:
        state = r(action, "release.act", project_id=p, action=action, revision=state["revision"], confirmation="")
    restart(clean=True)
    events = feed(r, project_id=p)["items"]
    for kind in ("plan.decided", "build.release_action"):
        item = next(item for item in events if item["kind"] == kind)
        detail = r("detail", "oversight.get", seq=item["seq"])
        assert detail["delivery"]["approval"] == proof["approval"]
        assert detail["delivery"]["artifact"] == proof["site"]["hash"]
    result = view()
    assert result["release"]["phase"] == "healthy" and result["release"]["hash"] == proof["site"]["hash"]
    assert result["accepted"]["evidence"] == proof
    r("next", "workspace.save", project_id=p, head=head, path=INDEX, content=PAGE+"\n")
    assert not view()["same_version"] and view()["accepted"] == result["accepted"]
    assert not r("list", "release.status", project_id=p)["accepted"]


def order_project(r):
    p = project(r)
    original = r("ws", "workspace.status", project_id=p)["deployment"]["current"]
    deployment = configure(r, p, previous=original["oid"], frontend="Cloudflare Pages")
    catalog = (Path(__file__).resolve().parents[1] / "examples/orders/shop.json").read_text()
    head = r("catalog", "workspace.save", project_id=p, head="", path="shop.json", content=catalog)["oid"]
    return p, deployment["oid"], head


def orders(r, cli, restart):
    p, deployment, head = order_project(r)
    req = dict(project_id=p, goal="建立訂單管理系統", deliverable="orders")
    preview = r("preview", "plan.preview", **req)
    plan = r("create", "plan.create", request=req, preview_hash=preview["preview_hash"])
    ref = dict(project_id=p, plan_id=plan["plan_id"])
    team = wait(r, ref, lambda x: x["state"] == "review")
    assert team["delivery"]["required"] == ["orders"]
    accept(r, "no-qa", ref, "build_required")
    params = dict(**ref, revision=team["revision"], head=head)
    r("bad-head", "orders.check", "workspace_stale", **{**params, "head":"f"*40})
    report = r("qa", "orders.check", **params)
    assert report == r("qa", "orders.check", **params)
    assert report["passed"] and report["local"] and len(report["tests"]) == 9, report
    assert report["deployment"] == deployment and report["oid"] == head
    r("again", "orders.check", "plan_stale", **params)
    initial = r("inspect", "plan.get", **ref)["delivery"]
    assert initial["checks"][0]["report_id"] == report["report_id"]
    accept(r, "no-hash", ref, "delivery_stale")
    wrong = configure(r, p, head, deployment)
    assert r("inspect", "plan.get", **ref)["delivery"]["blocker"] == "order_targets"
    configure(r, p, head, wrong["oid"], frontend="Cloudflare Pages", environment="development")
    new = r("inspect", "plan.get", **ref)
    assert new["delivery"]["blocker"] == "environment"
    r("retest", "orders.check", **{**params,"revision":new["revision"]})
    proof = r("inspect", "plan.get", **ref)["delivery"]
    accept(r, "stale", ref, "delivery_stale", approval=initial["approval"])
    assert accept(r, "valid", ref, approval=proof["approval"])["delivery"] == proof
    restart(clean=True)
    assert r("inspect", "plan.get", **ref)["delivery"]["same_version"]
    r("new-head", "workspace.save", project_id=p, head=head, path="note.txt", content="changed")
    assert not r("inspect", "plan.get", **ref)["delivery"]["same_version"]


def order_studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    order_project(r)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        page.set_viewport_size(dict(width=1440, height=960))
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        panel = page.locator(".planning")

        def button(name):
            return panel.get_by_role("button", name=name, exact=True)

        panel.get_by_label("專案目標").fill("建立訂單管理系統")
        panel.get_by_label("交付類型").select_option("orders")
        button("預覽分工").click()
        button("確認分工並啟動").click()
        expect(button("執行訂單驗收測試")).to_be_enabled(timeout=20000)
        expect(button("驗收計畫")).to_be_disabled()
        button("執行訂單驗收測試").click()
        expect(panel.get_by_text("✓ 跨帳號變更遭拒", exact=True)).to_be_visible()
        button("驗收計畫").click()
        button("確認驗收").click()
        expect(panel.locator(".planDelivery").first).to_contain_text("已驗收")
        page.set_viewport_size(dict(width=390, height=800))
        assert panel.evaluate("e=>e.scrollWidth<=e.clientWidth+1")

    run(exercise)


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    p = project(r)
    r("save", "workspace.save", project_id=p, head="", path=INDEX, content=PAGE)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        page.set_viewport_size(dict(width=1440, height=960))
        panel = page.locator(".planning")

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        def launch(label):
            page.locator(".bottom").get_by_text(label, exact=True).click()

        launch("任務規劃")
        panel.get_by_label("專案目標").fill("建立活動首頁")
        panel.get_by_label("交付類型").select_option("site")
        panel.get_by_label("驗收網頁標題").fill("Orbit")
        click("預覽分工")
        expect(panel.locator(".planDelivery")).to_contain_text("Orbit")
        click("確認分工並啟動")
        expect(panel.locator(".planTitle b")).to_have_text("待驗收", timeout=20000)
        click("驗收計畫")
        click("確認驗收")
        expect(panel.locator(".planDelivery")).to_contain_text("尚未關聯發布")
        page.keyboard.press("Escape")
        launch("開發工作區")
        panel = page.locator(".cw")
        click("發布中心")
        panel.get_by_label("關聯產品驗收").select_option(index=1)
        expect(panel.get_by_label(INDEX, exact=True)).to_be_checked()
        expect(panel.get_by_label(INDEX, exact=True)).to_be_disabled()
        for name, cost in zip(("前端", "後端", "資料庫", "上限"), ("5", "7", "6", "20")):
            panel.get_by_label(name + "月費美元", exact=True).fill(cost)
        click("預覽送審內容")
        expect(panel.locator(".rel")).to_contain_text("驗收摘要")
        for name in ("建立演練快照", "核准快照", "模擬發布", "驗證快照"):
            click(name)
        expect(panel.locator(".rel h3").first).to_contain_text("檢查通過")
        page.keyboard.press("Escape")
        launch("任務規劃")
        panel = page.locator(".planning")
        expect(panel.locator(".planDelivery")).to_contain_text("本機模擬 · healthy")
        if folder := os.getenv("ARCH_ACCEPTANCE_SHOTS"):
            page.screenshot(path=str(Path(folder) / "acceptance.png"))
        page.set_viewport_size(dict(width=390, height=800))
        assert panel.evaluate("e=>e.scrollWidth<=e.clientWidth+1")

    run(exercise)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    for scenario in [unsupported, environment, site, orders] + ([studio, order_studio] if "--studio" in sys.argv else []):
        with tempfile.TemporaryDirectory(prefix="arch45-") as home:
            check(Path(home), scenario)
            print(scenario.__name__, "OK", flush=True)
