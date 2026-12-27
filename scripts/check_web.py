"""Stage 37. Local disposable Core, real loopback HTTP, no remote providers."""

import http.client
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import time
from urllib.parse import urlsplit

from check_deployment import configure
from check_storage import check
from check_bundle import sample as python_sample
from check_product import setup

ROOT = Path(__file__).resolve().parents[1] / "examples/web"


def files(**overrides):
    sources = {p: (ROOT / p).read_text() for p in ("arch.json", "src/main.ts", "vendor/delivery.ts")}
    return [dict(path=k, content=v) for k, v in {**sources, **overrides}.items()]


def request(info, path="", body=None, **headers):
    u = urlsplit(info["url"])
    assert u.hostname == "127.0.0.1"
    conn = http.client.HTTPConnection(u.hostname, u.port, timeout=8)
    if body is not None:
        headers.setdefault("Origin", "http://" + u.netloc)
        headers.setdefault("Content-Type", "application/json")
    try:
        conn.request("GET" if body is None else "POST", u.path + path, body=body, headers=headers)
        response = conn.getresponse()
        assert response.getheader("Cache-Control") == "no-store"
        assert "default-src 'none'" in response.getheader("Content-Security-Policy")
        return response.status, response.read().decode()
    finally:
        conn.close()


def closed(info):
    for _ in range(50):
        try:
            request(info)
        except (OSError, http.client.HTTPException):
            return
        time.sleep(0.05)
    raise AssertionError("listener remained open")


def scenario(r, cli, restart):
    ref, plan = setup(r, "訂單試算網站")
    p = ref["project_id"]
    scope = dict(project_id=p)

    def build(key, changes, error=None):
        return r(key, "build.project", error, **scope, head="", changes=changes)

    def status():
        return r("status", "web.status", **scope)

    def start(report, project=p):
        return r(
            "start-web", "web.start", project_id=project, head=report["oid"], report_id=report["report_id"]
        )

    def independent(tag, changes):
        x = r("p" + tag, "project.create", name=tag)["project_id"]
        configure(r, x)
        rep = r(tag, "build.project", project_id=x, head="", changes=changes)
        assert rep["passed"], rep
        return x, start(rep, x)

    assert not status()["running"]
    build("bad-lock", files(**{"vendor/delivery.ts": "bad"}), "dependency_mismatch")
    original = (ROOT / "src/main.ts").read_text()
    for i, text in enumerate(
        [
            "exports.run = () => {",
            "exports.run = () => require('node:fs')",
            "exports.run=()=>process.env",
            "exports.run=()=>require('node:net')",
            "exports.run=()=>{while(true){}}",
        ]
    ):
        bad = build("bad" + str(i), files(**{"src/main.ts": text}))
        assert not bad["passed"] and not bad["applied"], bad
        assert bad["error"] in ("compile", "runtime", "worker_failed", "worker_timeout"), bad
    broken = build("rename", files(**{"src/main.ts": original.replace("exports.run", "exports.Run")}))
    assert broken.get("repair") == {
        "index": 0,
        "from": "exports.Run",
        "to": "exports.run",
        "verified": True,
    }, broken
    assert not broken["passed"] and not r("state", "workspace.status", **scope)["head"]
    b = r(
        "build",
        "build.project",
        **scope,
        changes=files(),
        head="",
        plan=dict(plan_id=ref["plan_id"], revision=plan["revision"]),
    )
    assert b["passed"] and b["suite"] == "typescript-json-v1"
    assert r("get", "plan.get", **ref)["checks"][0]["current"]
    r("foreign", "web.start", "build_required", **scope, head=b["oid"], report_id=p)
    s = start(b)
    assert s["running"] and s["dependencies"] == 1 and start(b)["url"] == s["url"]
    assert request(s)[0] == 200 and request(s, "app.js")[0] == 200
    assert "訂單試算" in request(s, "config")[1]
    body = '{"price":360,"quantity":2}'
    for path, h in [
        ("run", {"Origin": "https://invalid.test"}),
        ("run", {"Host": "localhost"}),
        ("run", {"Content-Type": "text/plain"}),
        ("../arch.json", {}),
    ]:
        assert request(s, path, body, **h)[0] == 404
    assert request(s, "run", '{"api_key":"hidden"}')[0] == 422
    code, result = request(s, "run", body)
    assert code == 200 and json.loads(result)["value"]["應付金額"] == 780, (code, result)
    assert status()["logs"][-1]["status"] == "200 OK" and body not in str(status()["logs"])
    js_spec = dict(
        runtime="node-json-v1",
        entry="main",
        modules=["main.js"],
        dependencies=[],
        tests=[dict(name="square", input={"n": 3}, expected=9)],
    )
    js, other = independent(
        "square",
        [
            dict(path="arch.json", content=json.dumps(js_spec)),
            dict(path="main.js", content="let calls = 0; exports.run = ({n}) => n*n*(++calls)" + " " * 20000),
        ],
    )
    assert json.loads(request(other, "run", '{"n":7}')[1]) == {"value": 49}
    assert json.loads(request(other, "run", '{"n":7}')[1]) == {"value": 49}
    assert json.loads(request(other, "config")[1])["web"] is None
    assert s["url"] != other["url"]
    r("mismatch", "web.stop", "web_stale", **scope, session_id=other["session_id"])
    r("stop", "web.stop", project_id=js, session_id=other["session_id"])
    closed(other)
    assert request(s)[0] == 200
    replacement = r("retest", "build.project", project_id=js, head=other["head"], changes=[])
    newer = start(replacement, js)
    r("expired-stop", "web.stop", "web_stale", project_id=js, session_id=other["session_id"])
    assert request(newer)[0] == 200
    r("supersede", "build.project", project_id=js, head=other["head"], changes=[])
    closed(newer)
    py, quote = independent("python", python_sample())
    assert json.loads(request(quote, "run", '{"items":[]}')[1])["value"]["total"] == 0
    r("pause", "system.pause", reason="test")
    closed(quote)
    closed(s)
    r("paused", "web.start", "paused", **scope, head=b["oid"], report_id=b["report_id"])
    r("resume", "system.resume", reason="test")
    live = start(b)
    assert live["url"] != s["url"]
    restart(clean=True)
    closed(live)
    assert not status()["running"]
    live = start(b)
    r("new-head", "workspace.save", **scope, path="note.txt", head=b["oid"], content="new")
    closed(live)
    assert not status()["running"]
    r("old", "web.start", "workspace_stale", **scope, head=b["oid"], report_id=b["report_id"])
    audit = r("feed", "oversight.list", scope="build", **scope)["items"]
    assert {"build.web_started", "build.web_stopped"} <= {e["kind"] for e in audit}
    assert s["url"] not in str(audit) and "quantity" not in str(audit)
    print(
        "Stage 37 isolated JS/TS/Python, diagnostics, live HTTP, cache, session boundaries, restart and invalidation OK"
    )


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import expect, run

    ref, _ = setup(r, "訂單試算網站")

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_WEB_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        click("建置與預覽")
        click("多檔案專案")
        click("載入 Web 範例草稿")
        panel.get_by_title("src/main.ts", exact=True).click()
        editor = panel.get_by_label("程式碼編輯器")
        editor.fill(editor.input_value().replace("exports.run", "exports.Run"))
        click("建置與預覽")
        click("多檔案專案")
        click("測試並提交整批變更")
        expect(panel.locator(".pbReport")).to_contain_text("本機試修已通過", timeout=10000)
        click("套用已驗證修復")
        panel.get_by_label("連結工程計畫").select_option(ref["plan_id"])
        click("測試並提交整批變更")
        expect(panel.locator(".pbReport")).to_contain_text("3 / 3")
        click("開啟 Web 預覽")
        click("啟動服務")
        frame = page.frame_locator(".wp iframe")
        frame.get_by_role("button", name="計算訂單").click()
        expect(frame.locator("output .highlight")).to_contain_text("700")
        expect(panel.locator(".wp aside")).to_contain_text("200 OK")
        shot("web")
        frame.get_by_label("購買件數").fill("4")
        frame.get_by_role("button", name="計算訂單").click()
        expect(frame.locator("output .highlight")).to_contain_text("1280")
        panel.get_by_title("手機寬度").click()
        command = panel.get_by_label("預覽指令")
        command.fill("logs")
        command.press("Enter")
        expect(panel.locator(".wp pre")).to_contain_text("200 OK")
        shot("terminal")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=820))
            for selector in ("dialog", ".wp", ".wpBrowser", ".wp aside"):
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), selector
            assert frame.locator("body").evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        command.fill("other")
        command.press("Enter")
        expect(panel.locator(".wp pre")).to_contain_text("僅接受")
        command.fill("stop")
        command.press("Enter")
        expect(panel.locator(".wp iframe")).to_have_count(0)
        expect(panel.locator(".wp header")).to_contain_text("已停止")

    run(exercise)
    print("Studio Web live preview, verified repair, runtime log, mobile and terminal stop OK")


if __name__ == "__main__":
    if os.getuid() == 0 or sys.platform != "linux" or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    os.environ.setdefault("ARCH_NODE_BIN", shutil.which("node") or "/usr/bin/node")
    with tempfile.TemporaryDirectory(prefix="arch37-") as home:
        check(Path(home), scenario)
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch37-ui-") as home:
            check(Path(home), studio)
