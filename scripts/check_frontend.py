"""Stage 38. React TSX in seccomp, disposable Postgres and Chromium, synthetic orders only."""

import functools
import http.server
import json
import subprocess
import threading
import zipfile
import os
from pathlib import Path
import shutil
import sys
import tempfile

from check_product import setup
from check_storage import check

ROOT = Path(__file__).resolve().parents[1] / "examples/frontend"
SOURCES = {p.relative_to(ROOT).as_posix(): p.read_text() for p in ROOT.rglob("*") if p.is_file()}


def check_export(page, archive):
    # Only build the checked-in synthetic fixture. No network installation.
    with tempfile.TemporaryDirectory() as folder, zipfile.ZipFile(archive) as bundle:
        dest = Path(folder)
        assert set(bundle.namelist()) == set(SOURCES) | {
            "main.tsx",
            "index.html",
            "tsconfig.json",
            "package.json",
            "README.md",
        }
        for path, content in SOURCES.items():
            assert bundle.read(path).decode() == content
        package = json.loads(bundle.read("package.json"))
        assert package["scripts"] == {"dev": "vite --host 127.0.0.1", "build": "vite build"}
        assert package["dependencies"] == {"react": "19.3.1", "react-dom": "19.3.1", "clsx": "2.1.1"}
        bundle.extractall(dest)
        modules = ROOT.parents[1] / "apps/studio/node_modules"
        (dest / "node_modules").symlink_to(modules, target_is_directory=True)
        for cmd in (["tsc", "--noEmit"], ["vite", "build"]):
            subprocess.run([modules / ".bin" / cmd[0], *cmd[1:]], cwd=dest, check=True, timeout=60)
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=dest / "dist")
        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            site = page.context.browser.new_page()
            try:
                site.goto(f"http://127.0.0.1:{server.server_port}/")
                site.get_by_role("button", name="加入海鹽摩卡").click(timeout=6000)
                site.get_by_role("button", name="購物袋 · 1").click(timeout=6000)
                assert "145" in site.locator("footer").inner_text()
            finally:
                site.close()
                server.shutdown()


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import expect, run

    ref, _ = setup(r, "開發咖啡店點餐網站")

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_FRONTEND_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        click("建置與預覽")
        click("多檔案專案")
        click("載入 React 範例草稿")
        click("開啟前端工作台")
        assert panel.get_by_text("匯出 Vite ZIP").count() == 0
        frame = page.frame_locator(".fe iframe")
        expect(frame.locator("h1")).to_have_text("今日特選", timeout=12000)
        expect(panel.locator(".fe iframe")).to_have_attribute("sandbox", "allow-same-origin")
        frame.get_by_role("button", name="加入燕麥拿鐵").click()
        expect(frame.locator("footer")).to_contain_text("130")
        frame.get_by_role("button", name="加入靜岡抹茶").click()
        expect(frame.locator("footer")).to_contain_text("250")
        frame.get_by_role("button", name="購物袋 · 2").click()
        expect(frame.locator("h1")).to_have_text("我的購物袋")
        click("即時編輯")
        editor = panel.get_by_label("前端原始碼")
        before = editor.input_value()
        assert "今日特選" in before
        editor.fill(before.replace("今日特選", "新品推薦"))
        expect(frame.locator("h1")).to_have_text("新品推薦")
        editor.fill(before)
        expect(frame.locator("h1")).to_have_text("今日特選")
        click("返回專案")
        panel.get_by_label("連結工程計畫").select_option(ref["plan_id"])
        click("測試並提交整批變更")
        expect(panel.locator(".pbReport")).to_contain_text("3 / 3", timeout=12000)
        click("開啟前端工作台")
        click("執行 3 個案例")
        expect(panel.locator(".feShot")).to_have_count(3, timeout=20000)
        expect(panel.locator(".feShot[data-ok=true]")).to_have_count(3)
        expect(panel.locator(".feBar")).to_contain_text("已同步")
        assert panel.locator(".feShot img").evaluate_all(
            """imgs=>imgs.every(i=>i.src.startsWith("data:image/png;base64,")&&i.src.length>12000)"""
        )
        shot("frontend")
        with page.expect_download() as download:
            click("匯出 Vite ZIP")
        check_export(page, download.value.path())
        panel.get_by_title("手機寬度").click()
        click("即時編輯")
        expect(frame.locator("body")).to_contain_text("今日特選")
        shot("frontend-mobile")
        click("截圖")
        expect(panel.locator(".feShot")).to_have_count(1)
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=820))
            for selector in ("dialog", ".fe", ".feStage", ".fe aside"):
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), selector
            assert frame.locator("body").evaluate("el=>el.scrollWidth<=el.clientWidth+1")

    run(exercise)
    print("Stage 38 Studio draft reload, committed QA, real clicks, PNG and responsive layout OK")


def scenario(r, cli, restart):
    ref, plan = setup(r, "咖啡店點餐")
    scope = dict(project_id=ref["project_id"])

    def candidate(**updates):
        changes = [dict(path=k, content=v) for k, v in {**SOURCES, **updates}.items()]
        return dict(**scope, head="", changes=changes)

    def preview(actions, *args, build=None):
        return r("preview", "frontend.preview", *args, actions=actions, build=build or candidate())

    def bad(key, path, content, error=None):
        return r(key, "build.project", error, **candidate(**{path: content}))

    def flatten(tree):
        return "".join(n if isinstance(n, str) else flatten(n["children"]) for n in tree)

    css = "src/theme.css"
    app = "src/App.tsx"
    manifest = SOURCES["arch.json"]
    bad("version", "arch.json", manifest.replace("19.3.1", "latest"), "invalid_manifest")
    bad("dep", "arch.json", manifest.replace("clsx", "unknown"), "invalid_manifest")
    bad("import", css, "@import 'https://example.invalid/';", "frontend_style")
    bad("resource", css, "body{background:url(local.png)}", "frontend_style")
    preview(["latte"] * 33, "invalid_request")
    preview(["bad/route"], "invalid_request")
    preview(["absent"], "preview_failed")
    for i, source in enumerate(
        [
            "export default function App(){return <div>",
            "export default function App(){return <script>text</script>}",
            'export default function App(){return <div>{require("node:fs")}</div>}',
            "export default function App(){return <div>{process.env}</div>}",
        ]
    ):
        result = bad("blocked" + str(i), app, source)
        assert not result["passed"] and not result["applied"], result
    fix = bad("repair", app, SOURCES[app].replace("export default function App(", "export function App("))
    assert fix.get("repair", {}).get("verified") and not fix["applied"], fix
    miss = bad("mismatch", "arch.json", manifest.replace("NT$ 250", "NT$ 999"))
    assert not miss["tests"][1]["passed"] and not miss["applied"]
    assert "NT$ 250" in flatten(preview(["latte", "tea", "bag"])["tree"])
    assert "還沒有選擇飲品" in flatten(preview(["bag"])["tree"])
    assert not r("status", "workspace.status", **scope)["head"]
    r("pause", "system.pause", reason="test")
    preview([], "paused")
    r("resume", "system.resume", reason="test")
    build = dict(**candidate(), plan=dict(plan_id=ref["plan_id"], revision=plan["revision"]))
    report = r("ok", "build.project", **build)
    assert report == r("ok", "build.project", **build)
    assert report["applied"] and report["suite"] == "react-vite-v1"
    assert r("get", "plan.get", **ref)["checks"][0]["current"]
    preview([], "workspace_stale")
    approved = dict(**scope, head=report["oid"])
    r("wrong", "web.start", "invalid_request", **approved, report_id=report["report_id"])
    restart(clean=True)
    assert preview([], build=dict(**approved, changes=[]))["sha256"] == report["sha256"]
    events = r("feed", "oversight.list", scope="build", **scope)["items"]
    assert "燕麥" not in str(events) and "latte" not in str(events)
    print("Stage 38 isolation, npm pins, interaction, repair, stale drafts, acceptance and restart OK")


if __name__ == "__main__":
    if os.getuid() == 0 or sys.platform != "linux" or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    os.environ.setdefault("ARCH_NODE_BIN", shutil.which("node") or "/usr/bin/node")
    for test in ([scenario, studio] if "--studio" in sys.argv else [scenario]):
        with tempfile.TemporaryDirectory(prefix="arch38-") as home:
            check(Path(home), test)
