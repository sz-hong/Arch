"""Stage 40. Disposable cluster, generated project databases and synthetic records."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile

import psycopg
from check_orders import setup, api
from check_web import closed
from check_deployment import configure
from check_storage import check

DESIGN = "client name email?\nticket title client_id priority:int done:bool?"


def scenario(r, cli, restart, home):
    p = setup(r)
    other = r("other", "project.create", name="Desk 2")["project_id"]
    deployment = configure(r, other)

    def dbname(project):
        return "arch_backend_" + hashlib.sha256(project.encode()).hexdigest()[:32]

    def connect(name):
        return psycopg.connect(
            host=str(home / ".arch-ipc"),
            port=5432,
            user="arch_admin",
            password=(home / "data/Arch/database.key").read_text(),
            dbname=name,
        )

    def save(project, schema, head=""):
        return r(
            "save" + project[:8] + head[:8],
            "workspace.save",
            project_id=project,
            path="backend.json",
            head=head,
            content=json.dumps(schema),
        )["oid"]

    def plan(project, head, error=None):
        return r("plan", "backend.plan", error, project_id=project, head=head)

    def start(project, head, preview, error=None):
        return r("go", "backend.start", error, project_id=project, head=head, approval=preview["approval"])

    def token(project, service, role="editor"):
        return r("token", "backend.token", project_id=project, session_id=service["session_id"], role=role)[
            "token"
        ]

    def stop(project, service):
        r("stop", "backend.stop", project_id=project, session_id=service["session_id"])
        closed(service)

    r("bad", "backend.design", "invalid_relation", project_id=p, input="ticket title client_id")
    proposed = r("d", "backend.design", project_id=p, input=DESIGN)
    assert len(proposed["repairs"]) == 2
    schema = proposed["schema"]
    h = save(p, schema)
    preview = plan(p, h)
    assert preview["next"] == 1 and len(preview["sql"]) == 2
    start(p, h, {"approval": "0" * 64}, "backend_stale")
    with connect("postgres") as db:
        assert not db.execute("SELECT FROM pg_database WHERE datname=%s", (dbname(p),)).fetchone()
    a = start(p, h, preview)
    assert a["schema"] == 1 and a["roles"] == ["editor", "viewer"]
    scope = dict(project_id=p, session_id=a["session_id"])
    r("bad", "backend.token", "backend_forbidden", **scope, role="admin")
    edit = token(p, a)
    view = token(p, a, "viewer")
    assert api(a, "schema", view)["role"] == "viewer"
    api(a, "client", want=401)
    api(a, "client", view, {"name": "deny"}, 403)
    api(a, "client", edit, {"name": "deny"}, 404, Origin="https://example.invalid")
    api(a, "client", edit, {"name": "one", "id": 1}, 422)
    api(a, "client", edit, {"name": "a" * 513}, 422)
    client = api(a, "client", edit, {"name": "Acorn"})
    assert client == dict(id=1, name="Acorn", email=None, revision=1), client
    assert api(a, "client/1", view) == client
    r(
        "deny",
        "backend.call",
        "backend_forbidden",
        **scope,
        path="client",
        token=view,
        body={"name": "denied"},
    )
    ticket = dict(title="demo", client_id=1, priority=2, done=False)
    api(a, "ticket", edit, {**ticket, "priority": True}, 422)
    api(a, "ticket", edit, {**ticket, "client_id": 12}, 409)
    row = r("new", "backend.call", **scope, path="ticket", body=ticket, token=edit)
    path = "ticket/" + str(row["id"])
    assert api(a, path, view) == row
    api(a, "client/1/delete", edit, {"revision": 1}, 409)
    assert api(a, path, edit, {**ticket, "revision": 1, "done": True})["revision"] == 2
    api(a, path, edit, {**ticket, "revision": 1}, 409)
    api(a, path + "/delete", edit, {"revision": 1}, 409)
    h2 = save(other, schema)
    start(other, h2, preview, "backend_stale")
    b = start(other, h2, plan(other, h2))
    api(b, "client", edit, want=401)
    assert not api(b, "client", token(other, b))["rows"]
    with connect(dbname(p)) as db:
        assert (
            db.execute(
                """SELECT has_database_privilege(%s,%s,'CONNECT'),has_database_privilege(%s,'postgres','CONNECT'),
           has_table_privilege(%s,'arch_manifest','UPDATE'),has_schema_privilege(%s,'public','CREATE')""",
                (dbname(p), dbname(other), dbname(p), dbname(p), dbname(p)),
            ).fetchone()
            == (False,) * 4
        )
        assert db.execute("SELECT count(*) FROM m_ticket").fetchone() == (1,)
    stop(other, b)
    # Changing only the cloud target invalidates the approval, even at the same Git source head.
    previous = plan(other, h2)
    b = start(other, h2, previous)
    configure(r, other, h2, deployment["oid"], backend="Google Cloud Run")
    closed(b)
    start(other, h2, previous, "backend_stale")
    assert api(a, "client/1", view) == client
    schema["models"][0]["fields"].append(dict(name="note", kind="text", required=False))
    schema["grants"] = [g for g in schema["grants"] if not (g["role"] == "viewer" and g["model"] == "ticket")]
    schema["grants"].append(dict(role="clerk", model="client", access="write"))
    h = save(p, schema, h)
    closed(a)
    start(p, h, preview, "backend_stale")
    upgrade = plan(p, h)
    assert (upgrade["version"], upgrade["next"]) == (1, 2) and len(upgrade["sql"]) == 1
    # A constraint rejecting the synthetic row must roll back all new columns and metadata.
    with connect(dbname(p)) as db:
        db.execute("ALTER TABLE m_client ADD CONSTRAINT no_sample CHECK(id>0)")
    start(p, h, upgrade, "backend_check")
    with connect(dbname(p)) as db:
        assert db.execute("SELECT max(version) FROM arch_manifest").fetchone() == (1,)
        assert not db.execute(
            "SELECT 1 FROM information_schema.columns WHERE table_name='m_client' AND column_name='note'"
        ).fetchone()
        db.execute("ALTER TABLE m_client DROP CONSTRAINT no_sample")
    a = start(p, h, upgrade)
    api(a, "client", edit, want=401)
    viewer = token(p, a, "viewer")
    assert len(api(a, "schema", viewer)["models"]) == 1
    api(a, "ticket", viewer, want=403)
    clerk = token(p, a, "clerk")
    api(a, "client/1/delete", clerk, {"revision": 1}, 403)
    assert api(a, "client/1", clerk) == dict(client, note=None)
    stop(p, a)
    restart(clean=True)
    fresh = plan(p, h)
    assert fresh["version"] == fresh["next"] == 2 and not fresh["sql"]
    a = start(p, h, fresh)
    edit = token(p, a)
    assert api(a, path, edit)["done"] is True
    api(a, path + "/delete", edit, {"revision": 2})
    api(a, path, edit, want=404)
    api(a, "client/1/delete", edit, {"revision": 1})
    audit = r("audit", "oversight.list", scope="build", project_id=p)["items"]
    assert {"build.backend_started", "build.backend_stopped", "build.backend_token"} <= {
        e["kind"] for e in audit
    }
    assert all(s not in str(audit) for s in [edit, viewer, "Acorn", a["url"]])
    r("pause", "system.pause", reason="test")
    closed(a)
    plan(p, h, "paused")
    r("resume", "system.resume", reason="test")
    schema["models"][0]["fields"].pop()
    h = save(p, schema, h)
    plan(p, h, "backend_destructive")
    print("Stage 40 schema, authorization, isolation, CRUD, migration rollback, persistence and audit OK")


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect
    import subprocess

    from check_workspace import team

    project, lead, _ = team(r)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_BACKEND_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def fill(name, value):
            panel.get_by_label(name, exact=True).fill(value)

        click("建置與預覽")
        click("通用後端")
        click("產生模型")
        expect(panel.locator(".beModels")).to_contain_text("→ client")
        panel.get_by_label("editor client").select_option("write")
        click("儲存並預覽遷移")
        expect(panel.locator(".be pre").last).to_contain_text("REFERENCES m_client")
        shot("backend-plan")
        click("取消預覽")
        click("預覽遷移")
        click("核准並啟動")
        click("editor")
        click("新增資料")
        fill("name", "青禾設計")
        fill("email", "demo@example.test")
        click("儲存資料")
        expect(panel.locator("tbody")).to_contain_text("青禾設計")
        expect(panel.get_by_label("刪除 #1")).to_have_count(0)
        click("ticket")
        for title, number in [("校對產品包裝", "1"), ("確認品牌配色", "2")]:
            click("新增資料")
            fill("title", title)
            fill("priority", number)
            fill("client_id", "1")
            panel.get_by_label("done", exact=True).select_option("false")
            click("儲存資料")
            expect(panel.locator("tbody")).to_contain_text(title)
        click("編輯 #1")
        panel.get_by_label("done", exact=True).select_option("true")
        click("儲存資料")
        expect(panel.locator("tbody")).to_contain_text("v2")
        click("編輯 #2")
        shot("backend")
        for width in (710, 390):
            page.set_viewport_size({"width": width, "height": 820})
            assert panel.locator(".be").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
            assert panel.locator(".beConsole section").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
        page.set_viewport_size({"width": 1440, "height": 950})
        click("取消")
        click("viewer")
        expect(panel.locator(".beConsole h2")).to_have_text("client")
        expect(panel.get_by_text("新增資料", exact=True)).to_have_count(0)
        click("ticket")
        expect(panel.locator("tbody")).to_contain_text("確認品牌配色")
        with page.expect_download() as dl:
            click("匯出型別")
        with tempfile.TemporaryDirectory() as folder:
            f = Path(folder) / "models.ts"
            dl.value.save_as(f)
            assert "client_id: number" in f.read_text() and "確認品牌" not in f.read_text()
            studio_root = Path(__file__).resolve().parents[1] / "apps/studio"
            subprocess.run(
                ["node_modules/.bin/tsc", "--strict", "--noEmit", "--skipLibCheck", f],
                cwd=studio_root,
                check=True,
                timeout=60,
            )
        click("editor")
        expect(panel.locator(".beConsole h2")).to_have_text("client")
        click("ticket")
        click("刪除 #2")
        click("確認刪除")
        expect(panel.locator("tbody tr")).to_have_count(1)
        click("停止服務")
        expect(panel.get_by_text("預覽遷移", exact=True)).to_be_visible()
        current = r("ws", "workspace.status", project_id=project)
        spec = json.loads(
            r("read", "workspace.read", project_id=project, path="backend.json", head=current["head"])[
                "content"
            ]
        )
        spec["models"][1]["fields"].append(dict(name="hours", kind="integer", required=False))
        panel.get_by_label("模型負責人").select_option(lead)
        fill("模型變更需求", json.dumps(spec))
        click("預覽派送")
        expect(panel.locator(".cwForm")).to_contain_text("hours")
        click("核准並派送")
        click("建立分支")
        click("檢查整合結果")
        click("整合至 Owner")
        click("確認整合")
        expect(panel.get_by_label("程式碼編輯器")).to_have_value(json.dumps(spec))
        click("建置與預覽")
        click("通用後端")
        click("預覽遷移")
        expect(panel.locator(".be pre")).to_contain_text("ALTER TABLE m_ticket")
        click("核准並啟動")
        click("editor")
        click("ticket")
        expect(panel.locator("thead")).to_contain_text("hours")
        expect(panel.locator("tbody")).to_contain_text("校對產品包裝")
        click("停止服務")

    run(exercise)
    print("Stage 40 Studio model design, approval, forms, role switch, TypeScript export and mobile OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch40-") as home:
        check(Path(home), lambda *args: scenario(*args, Path(home)))
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch40-ui-") as home:
            check(Path(home), studio)
