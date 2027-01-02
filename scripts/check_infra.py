"""Stage 43. Disposable company, synthetic provider responses, no live requests."""

from functools import partial
import json
import os
import time
from pathlib import Path
import sys
import tempfile
from check_deployment import TARGETS, ROADMAP
from check_release import save, COSTS
from check_storage import check
from key_window import Display
from navigation import visit
from synthetic import MODEL

IMAGE = "docker.io/orbit/api@sha256:" + "a" * 64


def check_contract(plan):
    """Check POST bodies against locally supplied official OpenAPI documents."""
    directory = os.getenv("ARCH_OPENAPI_DIR")
    req = plan["request"]
    if not directory or not req["body"]:
        return
    from jsonschema import Draft7Validator
    from urllib.parse import urlsplit
    from copy import deepcopy

    url = urlsplit(req["url"])
    filename = {"api.render.com": "render", "api.cloudflare.com": "cf", "api.vercel.com": "vercel"}[
        url.hostname
    ]
    spec = json.loads((Path(directory) / (filename + ".json")).read_text())
    path = url.path
    if filename == "render":
        path = path.removeprefix("/v1")
        if path.endswith("/deploys"):
            path = "/services/{serviceId}/deploys"
    if filename == "cf":
        path = "/accounts/{account_id}/pages/projects"
    schema = deepcopy(spec["paths"][path]["post"]["requestBody"]["content"]["application/json"]["schema"])
    if path == "/services":
        # Render's other oneOf branches allow unknown fields. Select the concrete runtime.
        schema = deepcopy(spec["components"]["schemas"]["servicePOST"])
        schema["properties"]["serviceDetails"] = {"$ref": "#/components/schemas/webServiceDetailsPOST"}
    Draft7Validator({**spec, **schema}).validate(req["body"])


def setup(r):
    p = r("project", "project.create", name="Orbit Cloud")["project_id"]
    r("gm", "session.create", project_id=p)
    r("on", "system.resume", reason="test")
    r(
        "env",
        "deployment.confirm",
        project_id=p,
        head="",
        previous="",
        targets=TARGETS,
        roadmap=ROADMAP,
        budget=dict(costs=COSTS, limit=2000),
    )
    head = save(r, p, "", "Infra")
    return p, head


def scenario(r, cli, restart):
    p, head = setup(r)

    def read():
        return r("read", "infra.status", project_id=p)

    d = read()["deployment"]

    def request(service, action="create", image="", **kw):
        item = next(i for i in read()["items"] if i["service"] == service)
        return dict(
            dict(
                project_id=p,
                head=head,
                deployment=d,
                service=service,
                mode="simulate",
                account="",
                action=action,
                revision=item["simulate"]["revision"],
                image=image,
            ),
            **kw,
        )

    def preview(req, err=None):
        return r("preview", "infra.preview", err, **req)

    def apply(key, req):
        plan = preview(req)
        check_contract(plan)
        args = dict(request=req, approval=plan["approval"], confirmation="")
        result = r(key, "infra.apply", **args)
        assert not result["pending"] and result == r(key, "infra.apply", **args)
        r("new-" + key, "infra.apply", "cloud_stale", **args)
        return result

    assert len(read()["items"]) == 3
    preview(request("database", token="fake"), "invalid_request")
    preview(request("database", mode="live", account="tea-foo/other"), "invalid_infra")
    preview(request("backend", image=IMAGE, mode="live", account="tea-demo"), "cloud_dependency")
    live = request("database", mode="live", account="tea-example")
    plan = preview(live)
    assert plan["confirmation"].startswith("CREATE staging arch-")
    assert plan["request"]["body"]["ipAllowList"] == []
    r("missing", "infra.apply", "cloud_stale", request=live, approval=plan["approval"], confirmation="")
    preview(request("backend", image="docker.io/orbit/api:latest"), "invalid_infra")
    assert apply("db", request("database"))["phase"] == "ready"
    preview(request("database", "watch"), "infra_staff")
    r(
        "ops",
        "org.change",
        revision=r("org", "org.snapshot")["revision"],
        plan=dict(action="establish", template="devops", name="DevOps",
                  placement=dict(project_id=p, profile_id=MODEL)),
    )
    assert apply("watch", request("database", "watch"))["devops"]["department"] == "devops"
    assert apply("web", request("backend", image=IMAGE))["healthy"] == IMAGE
    preview(request("backend", "deploy", IMAGE.replace("orbit", "other")), "invalid_infra")
    assert apply("new", request("backend", "deploy", IMAGE[:-1] + "b"))["previous"] == IMAGE
    assert apply("undo", request("backend", "rollback"))["healthy"] == IMAGE
    assert apply("vercel", request("frontend"))["phase"] == "empty"
    assert apply("cost", request("frontend", "billing"))["bill"]["spent"] == 325
    assert r("inv", "cloud.status", project_id=p)["spent"] == 0
    assert all(i["live"]["revision"] == 0 for i in read()["items"])
    old = request("database", "check")
    restart(True)
    assert len(read()["history"]) == 7
    r(
        "cf",
        "deployment.confirm",
        project_id=p,
        head=head,
        previous=d,
        targets=dict(TARGETS, frontend="Cloudflare Pages"),
        budget=dict(costs=COSTS, limit=2000),
    )
    preview(old, "cloud_stale")
    d = read()["deployment"]
    assert request("database", "check")["revision"] > 0
    pages = request("frontend")
    assert pages["revision"] == 0 and preview(pages)["request"]["body"]["production_branch"] == "main"
    assert apply("pages", pages)["phase"] == "empty"
    preview(request("frontend", "billing"), "invalid_infra")
    preview(request("frontend", "rollback"), "invalid_infra")
    # No keyring is reachable and the account and project are synthetic.
    live = request("database", mode="live", account="tea-example", revision=0)
    plan = preview(live)
    args = dict(request=live, approval=plan["approval"], confirmation=plan["confirmation"])
    pending = r("denied", "infra.apply", **args)
    assert pending["pending"]
    for _ in range(80):
        result = read()["items"][0]["live"]
        if not result["pending"]:
            break
        time.sleep(0.1)
    assert result["phase"] == "failed" and result["error"] in (
        "credential_missing",
        "vault_unavailable",
    ), result
    assert r("denied", "infra.apply", **args) == pending
    alerts = r("alerts", "oversight.list", project_id=p, scope="alerts")["items"]
    assert alerts[0]["kind"] == "build.infra_finished" and alerts[0]["risk"] == "build"
    detail = r("audit", "oversight.get", seq=alerts[0]["seq"])["infra"]
    assert detail["phase"] == "failed" and detail["head"] == head and detail["approval"] == plan["approval"]
    assert "account" not in detail
    print("Infrastructure isolation, preflight, idempotence, image recovery, provider scope and restart OK")


def studio(r, cli, restart, display):
    from check_gateway import connect_studio
    from check_studio import run, expect

    setup(r)

    def exercise(page):
        connect_studio(page, cli)
        display.connect(page, cli, [(False, "synthetic-cloud-token"), (True, "Return")])
        page.reload()
        page.set_default_timeout(16000)
        page.set_viewport_size(dict(width=1440, height=980))
        visit(page, "開發工作區")
        panel = page.locator(".cw")

        def btn(name):
            return panel.get_by_role("button", name=name, exact=True)

        btn("雲端規劃").click()
        btn("基礎設施").click()
        panel.get_by_text("官方使用說明", exact=True).click()
        expect(panel.locator(".infraGuides")).to_contain_text(
            "https://api-docs.render.com/reference/create-postgres"
        )
        panel.get_by_text("官方使用說明", exact=True).click()
        btn("預覽請求").click()
        expect(panel.locator(".infraPlan")).to_contain_text("ipAllowList")
        btn("執行演練").click()
        expect(panel.locator(".cloudOption").first).to_contain_text("可用")
        panel.locator(".cloudOption").last.click()
        btn("預覽請求").click()
        btn("執行演練").click()
        panel.get_by_label("維運操作").select_option("billing")
        btn("預覽請求").click()
        btn("執行演練").click()
        expect(panel.locator(".infraBill")).to_contain_text("$3.25")
        if folder := os.getenv("ARCH_INFRA_SHOTS"):
            page.screenshot(path=str(Path(folder) / "infra.png"))
        page.set_viewport_size(dict(width=390, height=800))
        assert panel.locator(".cloudPanel").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
        btn("連線模式").click()
        expect(panel.locator(".infraBill")).to_have_count(0)
        panel.locator(".cloudOption").first.click()
        panel.get_by_label("帳戶 ID").fill("tea-example")
        for action, text in [("綁定或更新金鑰", "已儲存至系統憑證庫"), ("移除金鑰", "已移除"), ("移除金鑰", "沒有已儲存")]:
            btn(action).click()
            if action == "移除金鑰":
                btn("確認移除金鑰").click()
            expect(panel).to_contain_text(text)
        btn("預覽請求").click()
        expect(btn("送出至雲端")).to_be_disabled()
        expect(panel.locator(".infraPlan")).to_contain_text("CREATE staging")
        if folder := os.getenv("ARCH_INFRA_SHOTS"):
            page.screenshot(path=str(Path(folder) / "infra-live.png"))
        assert panel.locator(".cloudPanel").evaluate("e=>e.scrollWidth<=e.clientWidth+1")

    run(exercise)
    print("Infrastructure Studio preview, simulated spend and confirmation gate OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch43-") as home:
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = "unix:path=" + home + "/missing-bus"
        check(Path(home), scenario)
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch43-ui-") as home:
            with Display() as display:
                check(Path(home), partial(studio, display=display))
