"""Disposable Stage 42 company, synthetic pricing and status. No cloud credentials."""

import json
import os
import sys
import tempfile
from pathlib import Path
from zipfile import ZipFile
from check_storage import check
from check_deployment import ROADMAP, fill_goals
from check_collaboration import collect, wait
from check_release import save, INDEX
from synthetic import MODEL


def scenario(r, cli, restart):
    p = r("new", "project.create", name="Orbit")["project_id"]
    q = r("other", "project.create", name="Other")["project_id"]

    def info():
        return r("read", "cloud.status", project_id=p)

    r("gm", "session.create", project_id=p)
    r("on", "system.resume", reason="test")
    r(
        "cap",
        "limits.set",
        period=r("period", "system.status")["period"],
        max_active=1,
        limit_usd_micro=200000,
    )
    req = dict(
        project_id=p,
        head="",
        previous="",
        workload="mobile_ai",
        environment="staging",
        limit=3000,
        quotes=[[500, 100, 700, 600, 300], None, [500, 200, 1500, 1200, 800], [500, 200, 700, 600, 300]],
    )

    def compare():
        return r("compare", "cloud.compare", **req)

    def choice(i=0):
        return dict(request=req, option=i, approval=compare()["options"][i]["approval"])

    assert info()["deployment"] is None and compare()["recommended"] == 0
    r("invalid", "cloud.compare", "invalid_cloud", **dict(req, workload="unknown"))
    r("invalid", "cloud.compare", "invalid_request", **dict(req, secret="never"))
    r("invalid", "cloud.compare", "invalid_cloud", **dict(req, workload="site"))
    r("staff", "cloud.convene", "cloud_staff", **choice())
    r("missing", "cloud.approve", "release_budget", **choice(1))
    r("over", "cloud.approve", "release_budget", **choice(2))
    r("cross", "cloud.approve", "cloud_stale", **dict(choice(), request=dict(req, project_id=q)))
    old = choice()
    for t in ["engineering", "finance", "devops"]:
        r(
            t,
            "org.change",
            revision=r("org", "org.snapshot")["revision"],
            plan=dict(action="establish", template=t, name="Test " + t,
                      placement=dict(project_id=p, profile_id=MODEL)),
        )
    r("stale", "cloud.approve", "cloud_stale", **old)
    c = choice()
    meet = r("meeting", "cloud.convene", **c)
    assert r("meeting", "cloud.convene", **c) == meet and info()["open"] == req
    r("stale", "cloud.approve", "cloud_stale", **c)
    r("blocked", "cloud.approve", "cloud_review", **choice())
    ref = dict(project_id=p, room_id=meet["room_id"])
    assert len(collect(r, ref)) == 3
    room = wait(r, ref, 3)
    assert all(m["view"] == "unclassified" for m in room["members"])
    r("adopt", "collab.decide", **ref, snapshot=room["snapshot"], outcome="adopt", reason="測試")
    r("need-roadmap", "cloud.approve", "roadmap_required", **choice())
    picked = dict(choice(), roadmap=ROADMAP)
    d = r("accept", "cloud.approve", **picked)
    assert d == r("accept", "cloud.approve", **picked) and d["assessment"]["meeting"]["outcome"] == "adopt"
    assert d["targets"]["model"] == "OpenAI API" and d["budget"]["costs"] == req["quotes"][0]
    r("stale", "cloud.approve", "cloud_stale", **picked)
    h = save(r, p, "", "One")
    base = dict(project_id=p, deployment=d["oid"], head=h)
    manifest = r("pkg", "cloud.export", **base)
    assert [s["service"] for s in manifest["steps"]] == ["database", "model", "backend", "frontend", "mobile"]
    assert manifest["steps"][2]["requires"] == ["database", "model"]
    r("cross", "cloud.export", "cloud_stale", **dict(base, project_id=q, head=""))

    def record(key, service, status, spent, error=None):
        current = info()
        params = dict(
            **base,
            revision=current["revision"],
            period=current["period"],
            service=service,
            status=status,
            spent=spent,
        )
        result = r(key, "cloud.record", error, **params)
        if error is None:
            assert r(key, "cloud.record", **params) == result
            r("stale", "cloud.record", "cloud_stale", **params)
        return result

    record("early", "backend", "ready", 1, "cloud_dependency")
    record("db", "database", "ready", 600)
    record("model", "model", "ready", 300)
    record("api", "backend", "ready", 1000)
    record("web", "frontend", "ready", 500)
    assert info()["alert"] == "warning" and info()["spent"] == 2400
    record("down", "model", "failed", 300)
    record("up", "model", "ready", 300)
    assert not info()["steps"]["frontend"]["effective"]
    release = dict(
        project_id=p,
        head=h,
        source=h,
        files=[INDEX],
        provider="local",
        repository="",
        vercel="",
        costs=req["quotes"][0],
        limit=3000,
    )
    quote = r("plan", "release.plan", **release)
    review = r("snapshot", "release.open", request=release, approval=quote["approval"])
    approved = r(
        "approve", "release.act", project_id=p, revision=review["revision"], action="approve", confirmation=""
    )
    publish = dict(project_id=p, revision=approved["revision"], action="deploy", confirmation="")
    r("blocked", "release.act", "cloud_dependency", **publish)
    assert record("cost", "backend", "ready", 2000)["alert"] == "over"
    r("blocked", "release.act", "release_budget", **publish)
    record("correct", "backend", "ready", 900)
    assert r("deploy", "release.act", **publish)["phase"] == "submitted"
    assert info()["spent"] == 2300 and info()["steps"]["backend"]["effective"]
    restart(clean=True)
    assert info()["spent"] == 2300
    newer = save(r, p, h, "Two")
    assert not info()["steps"]["backend"]["effective"]
    r("stale", "cloud.export", "cloud_stale", **base)
    alerts = r("alerts", "oversight.list", project_id=p, scope="alerts")["items"]
    assert {item["risk"] for item in alerts if item["kind"] == "build.cloud_recorded"} == {"build", "cost"}
    detail = r("detail", "oversight.get", seq=alerts[0]["seq"])["cloud"]
    assert detail["total"] == 3400 and detail["limit"] == 3000
    req.update(head=newer, previous=d["oid"])
    switched = r("change", "cloud.approve", **choice(3))
    assert info()["spent"] == 2300 and info()["steps"]["backend"].get("spent") is None
    req.update(previous=switched["oid"], environment="production")
    r("prod", "cloud.approve", **choice(3))
    assert info()["spent"] == 0 and info()["bills"] == []
    print("Cloud team, meeting, approval, Git, dependency failure, monthly limits and restart OK")


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    p = r("proj", "project.create", name="Orbit Cloud")["project_id"]
    r("session", "session.create", project_id=p)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(16000)
        page.set_viewport_size(dict(width=1440, height=990))
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def btn(name):
            return panel.get_by_role("button", name=name, exact=True)

        def label(name):
            return panel.get_by_label(name, exact=True)

        def choose(n):
            panel.locator(".cloudOption").nth(n).click()

        def narrow():
            page.set_viewport_size(dict(width=390, height=800))
            assert panel.locator(".cloudPanel").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
            page.set_viewport_size(dict(width=1440, height=990))

        btn("雲端規劃").click()
        label("產品需求").select_option("mobile_ai")
        label("月費上限（USD）").fill("40")
        for i, prices in enumerate(
            [[3, 2, 8, 10, 5], [3, 2, 10, 11, 6], [5, 2, 10, 14, 8], [7, 2, 15, 20, 10]]
        ):
            choose(i)
            for service, value in zip(["前端", "行動端", "後端", "資料庫", "模型"], prices):
                label(service + "報價").fill(str(value))
        expect(panel.locator(".cloudOption").last).to_contain_text("超支")
        expect(btn("核對部署決策")).to_be_disabled()
        choose(0)
        expect(btn("召集部署會審")).to_be_disabled()
        expect(panel.locator(".cloudOption").first).to_contain_text("總經理推薦")
        if folder := os.getenv("ARCH_CLOUD_SHOTS"):
            page.screenshot(path=str(Path(folder) / "cloud-plan.png"))
        narrow()
        btn("核對部署決策").click()
        expect(btn("確認方案並記錄至 Git")).to_be_disabled()
        fill_goals(panel)
        btn("確認方案並記錄至 Git").click()
        expect(btn("發布中心")).to_be_enabled()
        save(r, p, "", "Studio")
        panel.get_by_title("重新整理工作區").click()
        expect(panel.locator(".cwTop")).not_to_contain_text("尚無版本")
        btn("雲端規劃").click()
        expect(panel.locator(".cloudOption")).to_have_count(5)
        for i, value in enumerate(["10", "7", "13", "4", "1"]):
            choose(i)
            field = label("本月累計（USD）")
            field.fill(value)
            label("驗收狀態").select_option("ready")
            btn("儲存填報").click()
            expect(panel.locator(".cloudOption").nth(i)).to_contain_text("已驗收")
        expect(panel.locator(".cloudPanel")).to_contain_text("至少 80%")
        with page.expect_download() as result:
            btn("下載部署設定包").click()
        with ZipFile(result.value.path()) as z:
            blueprint = json.loads(z.read("render.yaml"))
            env = blueprint["projects"][0]["environments"][0]
            assert env["name"] == "staging" and env["databases"][0]["ipAllowList"] == []
            assert env["services"][0]["envVars"][0]["fromDatabase"] == dict(
                name=env["databases"][0]["name"], property="connectionString"
            )
            if schema := os.getenv("ARCH_RENDER_SCHEMA"):
                import jsonschema

                jsonschema.validate(blueprint, json.loads(Path(schema).read_text()))
            assert json.loads(z.read("eas.json"))["build"]["staging"]["environment"] == "preview"
            assert json.loads(z.read("arch-plan.json"))["project_id"] == p
        if folder := os.getenv("ARCH_CLOUD_SHOTS"):
            page.screenshot(path=str(Path(folder) / "cloud-cost.png"))
        narrow()
        btn("比較新方案").click()
        expect(panel.locator(".cloudOption").first).to_contain_text("$28.00")
        for i, expected in [
            (1, ["wrangler.jsonc", "render.yaml"]),
            (2, ["cloud-run.json", "firebase.json"]),
            (3, ["amplify.yml", "ecs-service.json"]),
        ]:
            choose(i)
            label("月費上限（USD）").fill("60")
            btn("核對部署決策").click()
            expect(label("優先開發項目")).to_have_value(ROADMAP["priority"])
            btn("確認方案並記錄至 Git").click()
            expect(btn("發布中心")).to_be_enabled()
            btn("雲端規劃").click()
            with page.expect_download() as result:
                btn("下載部署設定包").click()
            with ZipFile(result.value.path()) as z:
                assert all(json.loads(z.read(key)) for key in expected)
                if i == 1 and (schema := os.getenv("ARCH_RENDER_SCHEMA")):
                    jsonschema.validate(
                        json.loads(z.read("render.yaml")), json.loads(Path(schema).read_text())
                    )
            if i != 3:
                btn("比較新方案").click()
        btn("返回").click()
        expect(btn("發布中心")).to_be_visible()

    run(exercise)
    print("Cloud Studio comparison, approvals, accounting, ZIP download and narrow view OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch42-") as home:
        check(Path(home), scenario)
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch42-ui-") as home:
            check(Path(home), studio)
