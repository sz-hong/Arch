"""Stage 39. Isolated disposable cluster, trusted synthetic store only."""

import hashlib
import http.client
import psycopg
import json
import os
from pathlib import Path
import sys
import tempfile
from urllib.parse import urlsplit
from check_deployment import configure
from check_storage import check
from check_web import closed

ROOT = Path(__file__).resolve().parents[1] / "examples/orders"
CATALOG = (ROOT / "shop.json").read_text()


def api(info, path, token="", body=None, want=200, **headers):
    url = urlsplit(info["url"])
    assert url.hostname == "127.0.0.1"
    if token:
        headers["Authorization"] = "Bearer " + token
    if body is not None:
        headers.setdefault("Content-Type", "application/json")
        headers.setdefault("Origin", "http://" + url.netloc)
    conn = http.client.HTTPConnection(url.hostname, url.port, timeout=6)
    try:
        conn.request(
            "GET" if body is None else "POST",
            url.path + "api/" + path,
            None if body is None else json.dumps(body),
            headers,
        )
        reply = conn.getresponse()
        assert reply.getheader("Cache-Control") == "no-store"
        data = json.loads(reply.read())
        assert reply.status == want, (path, want, reply.status, data.get("error"))
        return data
    finally:
        conn.close()


def setup(r):
    project = r("p", "project.create", name="Mori Studio")["project_id"]
    configure(r, project)
    r("s", "session.create", project_id=project)
    r("go", "system.resume", reason="test")
    r(
        "cap",
        "limits.set",
        max_active=1,
        limit_usd_micro=100000,
        period=r("status", "system.status")["period"],
    )
    return project


def inspect_databases(home, project, other):
    def dbname(key):
        return "arch_orders_" + hashlib.sha256(key.encode()).hexdigest()[:32]

    first, second = dbname(project), dbname(other)
    args = dict(
        host=str(home / ".arch-ipc"),
        port=5432,
        user="arch_admin",
        password=(home / "data/Arch/database.key").read_text(),
    )
    with psycopg.connect(**args, dbname=first) as db:
        assert db.execute("SELECT version,scope FROM shop_schema").fetchone() == (2, project)
        assert db.execute("SELECT revision,state FROM shop_history ORDER BY revision").fetchall() == list(
            enumerate(["pending", "preparing", "ready", "completed"], 1)
        )
        for role, peer in [(first, second), (second, first)]:
            for database in [peer, "postgres"]:
                assert db.execute(
                    "SELECT has_database_privilege(%s,%s,'CONNECT')", (role, database)
                ).fetchone() == (False,)
        assert (
            db.execute(
                """SELECT has_schema_privilege(%s,'public','CREATE'),
            has_table_privilege(%s,'shop_order','DELETE'),
            has_column_privilege(%s,'shop_order','total','UPDATE'),
            has_table_privilege(%s,'shop_history','UPDATE'),
            has_column_privilege(%s,'shop_order','state','UPDATE')""",
                (first,) * 5,
            ).fetchone()
            == (False, False, False, False, True)
        )
    # Recreate a v1 fixture with a real order in the second disposable database.
    with psycopg.connect(**args, dbname=second) as db:
        db.execute(
            "DROP TABLE shop_history; ALTER TABLE shop_order DROP COLUMN revision; UPDATE shop_schema SET version=1"
        )


def scenario(r, cli, restart, home):
    p = setup(r)
    other = r("other", "project.create", name="Other")["project_id"]
    configure(r, other)

    def save(project, key, text=CATALOG, head=""):
        return r(key, "workspace.save", project_id=project, head=head, path="shop.json", content=text)["oid"]

    def start(project, head):
        return r("start", "orders.start", project_id=project, head=head)

    def login(project, service, account):
        ticket = r(
            "ticket", "orders.ticket", project_id=project, session_id=service["session_id"], account=account
        )
        data = api(service, "login", body=ticket)
        assert data["account"] == account
        api(service, "login", body=ticket, want=401)
        return data["token"]

    def stop(project, service):
        r("stop", "orders.stop", project_id=project, session_id=service["session_id"])
        closed(service)

    bad = save(p, "invalid", CATALOG.replace("130", "-1"))
    r("invalid-start", "orders.start", "invalid_catalog", project_id=p, head=bad)
    head = save(p, "a", head=bad)
    otherhead = save(other, "b", CATALOG.replace("130", "160"))
    a = start(p, head)
    b = start(other, otherhead)
    assert a["schema"] == 2 and start(p, head)["session_id"] == a["session_id"]
    r(
        "wrong",
        "orders.ticket",
        "orders_stale",
        project_id=other,
        session_id=a["session_id"],
        account="manager",
    )
    api(a, "login", body={"code": "bad"}, want=404, Origin="https://example.invalid")
    api(a, "login", body={"code": "bad", "account": "manager"}, want=422)
    api(a, "orders", want=401)
    buyer = login(p, a, "customer")
    manager = login(p, a, "manager")
    guest = login(p, a, "guest")
    second = login(other, b, "customer")
    api(b, "orders", buyer, want=401)
    assert api(b, "menu", second)["menu"][0]["price"] == 160
    cart = dict(nonce="synthetic-order-01", cart={"latte": 1, "tea": 1})
    api(a, "orders", buyer, {**cart, "total": 1}, 422)
    api(a, "orders", buyer, {**cart, "cart": {"latte": -1}}, 422)
    api(a, "orders", manager, cart, 403)
    order = api(a, "orders", buyer, cart)
    assert order["total"] == 250 and order == api(a, "orders", buyer, cart)
    api(a, "orders", buyer, {**cart, "cart": {"latte": 2}}, 409)
    assert len(api(a, "orders", buyer)["orders"]) == 1
    assert not api(a, "orders", guest)["orders"] and not api(b, "orders", second)["orders"]
    assert api(b, "orders", second, cart)["total"] == 280
    move = dict(id=order["id"], revision=1, state="preparing")
    api(a, "status", buyer, move, 403)
    api(a, "status", manager, {**move, "state": "completed"}, 409)
    for revision, state in enumerate(["preparing", "ready", "completed"], 1):
        req = {**move, "state": state, "revision": revision}
        api(a, "status", manager, req)
        api(a, "status", manager, req, 409)
    api(a, "logout", manager, {})
    api(a, "orders", manager, want=401)
    stop(other, b)
    inspect_databases(home, p, other)
    b = start(other, otherhead)
    second = login(other, b, "customer")
    migrated = api(b, "orders", second)["orders"][0]
    assert migrated["revision"] == 1 and migrated["total"] == 280
    api(b, "status", login(other, b, "manager"), dict(id=migrated["id"], revision=1, state="preparing"))
    stop(other, b)
    restart(clean=True)
    closed(a)
    a = start(p, head)
    api(a, "orders", buyer, want=401)
    manager = login(p, a, "manager")
    row = api(a, "orders", manager)["orders"][0]
    assert row["state"] == "completed" and row["revision"] == 4
    new = save(p, "change", CATALOG.replace("130", "140"), head)
    closed(a)
    r("old", "orders.start", "workspace_stale", project_id=p, head=head)
    a = start(p, new)
    buyer = login(p, a, "customer")
    assert api(a, "orders", buyer)["orders"][0]["total"] == 250
    assert api(a, "orders", buyer, {**cart, "nonce": "synthetic-order-02"})["total"] == 260
    r("pause", "system.pause", reason="test")
    closed(a)
    r("blocked", "orders.start", "paused", project_id=p, head=new)
    audit = r("feed", "oversight.list", scope="build", project_id=p)["items"]
    assert {"build.orders_started", "build.orders_stopped", "build.orders_ticket"} <= {
        item["kind"] for item in audit
    }
    assert all(s not in str(audit) for s in [buyer, manager, a["url"], "latte"])
    print(
        "Stage 39 API authorization, database isolation, server pricing, duplicate requests, lifecycle, persistence and audit OK"
    )


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    setup(r)

    def exercise(page):
        page.set_viewport_size({"width": 1440, "height": 1130})
        connect_studio(page, cli)
        page.set_default_timeout(14000)
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_ORDERS_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        click("建置與預覽")
        click("全端訂單")
        click("儲存範例並啟動")
        frame = page.frame_locator(".os iframe")
        expect(frame.locator("h1")).to_have_text("登入點餐系統", timeout=15000)
        click("顧客 A")

        def act(name):
            frame.get_by_role("button", name=name, exact=True).click()

        act("加入燕麥拿鐵")
        act("加入靜岡抹茶")
        expect(frame.locator("aside footer")).to_contain_text("250")
        shot("orders")
        act("送出訂單")
        expect(frame.locator(".order")).to_contain_text("待接單")
        click("顧客 B")
        expect(frame.locator("nav")).to_contain_text("顧客 B")
        act("我的訂單")
        expect(frame.locator("section")).to_contain_text("還沒有訂單")
        act("菜單")
        act("加入海鹽摩卡")
        act("送出訂單")
        expect(frame.locator(".order")).to_contain_text("145")
        click("門市管理員")
        expect(frame.locator(".order")).to_have_count(2)
        frame.locator(".order").last.get_by_text("開始製作").click()
        expect(frame.locator(".order").last.locator(".status")).to_have_text("製作中")
        frame.locator("section h1").evaluate("e=>window.scrollTo(0,0)")
        shot("order-admin")
        act("標記待取餐")
        act("完成訂單")
        expect(frame.locator(".order").last.locator(".status")).to_have_text("已完成")
        act("取消訂單")
        act("確認取消")
        expect(frame.locator(".order").first.locator(".status")).to_have_text("已取消")
        for width in (710, 390):
            page.set_viewport_size({"width": width, "height": 820})
            assert panel.locator(".os").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
            assert frame.locator("body").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
        page.set_viewport_size({"width": 1440, "height": 950})
        with page.expect_download() as download:
            click("匯出全端 ZIP")
        click("停止服務")
        expect(panel.locator(".os iframe")).to_have_count(0)
        check_export(page, download.value.path())

    run(exercise)
    print("Stage 39 Studio checkout, roles, management, narrow layout and ZIP OK")


def check_export(page, path):
    import runpy
    import secrets
    import subprocess
    import zipfile
    from check_studio import expect

    cluster = runpy.run_path(str(ROOT.parents[1] / "docs/v0.1.0/check.py"))["temporary_cluster"]
    names = [
        "Cargo.toml",
        "Cargo.lock",
        "README.md",
        "render.yaml",
        "shop.json",
        "functions/api/[[path]].js",
        "public/_headers",
        "public/_routes.json",
        "public/index.html",
        "public/shop.css",
        "public/shop.js",
        "src/api.rs",
        "src/http.rs",
        "src/main.rs",
        "src/migration.sql",
        "src/schema.sql",
    ]
    with tempfile.TemporaryDirectory() as folder, zipfile.ZipFile(path) as source:
        dest = Path(folder)
        assert sorted(source.namelist()) == sorted(names), source.namelist()
        for name in names:
            assert source.read(name) == (ROOT / name).read_bytes(), name
        source.extractall(dest)
        target = ROOT.parents[1] / "target"
        subprocess.run(
            ["cargo", "build", "--locked", "--target-dir", target], cwd=dest, check=True, timeout=240
        )
        with cluster() as (connect, flags, _):
            with connect() as db:
                db.execute("CREATE DATABASE mori")
            env = dict(
                os.environ,
                SHOP_DATABASE_URL=f"host={flags[1]} user=archtest dbname=mori",
                SHOP_PORT="0",
                SHOP_CUSTOMER_KEY=secrets.token_hex(24),
                SHOP_MANAGER_KEY=secrets.token_hex(24),
                SHOP_GUEST_KEY=secrets.token_hex(24),
            )
            for key in ("SHOP_CUSTOMER_KEY", "SHOP_MANAGER_KEY"):
                invalid = subprocess.run(
                    [target / "debug/mori-orders"], cwd=dest, env=dict(env, SHOP_GUEST_KEY=env[key]),
                    capture_output=True, timeout=8,
                )
                assert invalid.returncode != 0 and b"Invalid" in invalid.stderr
            child = subprocess.Popen(
                [target / "debug/mori-orders"], cwd=dest, env=env, stdout=subprocess.PIPE, text=True
            )
            site = page.context.browser.new_page()
            try:
                url = child.stdout.readline().strip()
                assert url.startswith("http://127.0.0.1:")
                site.goto(url)
                site.get_by_label("登入碼").fill(env["SHOP_CUSTOMER_KEY"])
                site.get_by_role("button", name="登入").click()
                site.get_by_label("加入海鹽摩卡").click(timeout=7000)
                site.get_by_text("送出訂單").click()
                expect(site.locator(".order")).to_contain_text("145")
                with connect("mori") as db:
                    assert db.execute("SELECT count(*) FROM shop_order").fetchone() == (1,)
                    assert db.execute("SELECT version FROM shop_schema").fetchone() == (2,)
                    assert db.execute("SELECT state FROM shop_history").fetchone() == ("pending",)
                service = dict(url=url)

                def signin(role):
                    return api(service, "login", body={"code": env["SHOP_" + role + "_KEY"]})["token"]

                buyer, guest, admin = [signin(role) for role in ("CUSTOMER", "GUEST", "MANAGER")]
                assert not api(service, "orders", guest)["orders"]
                cart = {"nonce": "arch-two-customers", "cart": {"latte": 1}}
                first = api(service, "orders", buyer, cart)
                second = api(service, "orders", guest, cart)
                assert first["id"] != second["id"] and second == api(service, "orders", guest, cart)
                assert [v["id"] for v in api(service, "orders", guest)["orders"]] == [second["id"]]
                assert all(v["buyer"] == "customer" for v in api(service, "orders", buyer)["orders"])
                assert len(api(service, "orders", admin)["orders"]) == 3
                move = dict(id=second["id"], revision=1, state="preparing")
                for token in (buyer, guest):
                    api(service, "status", token, move, 403)
                api(service, "status", admin, move)
                assert api(service, "orders", guest)["orders"][0]["state"] == "preparing"
                print("ZIP, PostgreSQL, isolated buyers, retries and manager authorization OK")
            finally:
                site.close()
                child.terminate()
                child.wait(timeout=10)
            check_render(target / "debug/mori-orders", dest, env, connect)


def check_render(binary, dest, env, connect):
    import secrets
    import subprocess

    host = "mori-test.onrender.com"
    proxy = secrets.token_hex(24)
    render = dict(env, SHOP_MODE="render", RENDER_EXTERNAL_HOSTNAME=host, PORT="0", SHOP_PROXY_KEY=proxy)
    for change in [
        dict(SHOP_MODE="unknown"),
        dict(SHOP_PROXY_KEY=""),
        dict(SHOP_PROXY_KEY=env["SHOP_MANAGER_KEY"]),
        dict(RENDER_EXTERNAL_HOSTNAME=host + ".invalid"),
        dict(SHOP_DATABASE_URL="postgresql://dpg-service.external.invalid/test"),
    ]:
        invalid = subprocess.run(
            [binary], cwd=dest, env={**render, **change}, capture_output=True, timeout=8
        )
        assert invalid.returncode != 0 and b"Invalid" in invalid.stderr

    child = subprocess.Popen([binary], cwd=dest, env=render, stdout=subprocess.PIPE, text=True)
    try:
        url = child.stdout.readline().strip()
        assert url.startswith("http://127.0.0.1:")
        service = dict(url=url)

        def probe(path, status):
            conn = http.client.HTTPConnection("127.0.0.1", urlsplit(url).port, timeout=5)
            try:
                conn.request("GET", path, headers={"Host": host})
                reply = conn.getresponse()
                assert reply.status == status
                return json.loads(reply.read())
            finally:
                conn.close()

        assert probe("/healthz", 200) == {"ready": True}
        probe("/", 404)
        probe("/shop.js", 404)
        headers = {"Host": host, "Origin": "https://" + host, "X-Shop-Proxy": proxy}
        body = {"code": env["SHOP_CUSTOMER_KEY"]}
        for changes in ({"X-Shop-Proxy": ""}, {"Origin": "http://" + host}, {"Host": "other.onrender.com"}):
            api(service, "login", body=body, want=404, **{**headers, **changes})
        api(service, "login", body=body, want=404, Host=host, Origin="https://" + host)
        token = api(service, "login", body=body, **headers)["token"]
        assert len(api(service, "orders", token, **headers)["orders"]) == 2
        subprocess.run(
            [os.environ.get("ARCH_NODE_BIN", "node"), Path(__file__).with_name("check_orders_pages.mjs").resolve(),
             str(urlsplit(url).port)],
            cwd=dest, env=render, check=True, timeout=15,
        )
        # Kill only the disposable service connection and verify readiness fails.
        with connect() as db:
            assert db.execute(
                "SELECT pg_terminate_backend(pid, 2000) FROM pg_stat_activity WHERE datname='mori'"
            ).fetchall() == [(True,)]
        probe("/healthz", 503)
        print("Render mode, proxy isolation and database health OK (local)")
    finally:
        child.terminate()
        child.wait(timeout=10)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    for test in ([scenario, studio] if "--studio" in sys.argv else [scenario]):
        with tempfile.TemporaryDirectory(prefix="arch39-") as home:
            check(Path(home), studio if test is studio else lambda *args: scenario(*args, Path(home)))
