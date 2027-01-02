"""Production Studio build against an isolated Core, with Playwright and Chromium."""
import functools
import http.server
import os
from pathlib import Path
import shutil
import sys
import tempfile
import threading

from playwright.sync_api import expect, sync_playwright

from navigation import SECTIONS, leave, visit
from synthetic import METERED, MODEL, PREFIX

DIST = Path(__file__).resolve().parents[1] / "apps/studio/dist"


def scenario(request, cli, restart):
    from check_gateway import connect_studio

    first = request("first", "project.create", name="Orbit Commerce")["project_id"]
    second = request("second", "project.create", name="Pulse Analytics")["project_id"]
    for key, pid in [("a", first), ("b", second)]:
        request(key, "session.create", project_id=pid)
    request("go", "system.resume", reason="合成測試")

    def exercise(page):
        connect_studio(page, cli)
        draft = page.get_by_label("傳送訊息給總經理")
        send = page.get_by_title("送出訊息")

        def folder(name):
            page.locator(".folder").filter(has_text=name).click()

        def approve():
            page.get_by_text("確認外送", exact=True).click()

        def limits(**values):
            visit(page, "經費與資源")
            for name, value in values.items():
                page.locator(f"[name={name}]").fill(value)
            page.get_by_text("儲存上限", exact=True).click()
            expect(page.locator(".resources")).to_contain_text("已儲存上限")
            leave(page)

        # Drafts stay with their own project.
        folder("Orbit Commerce")
        draft.fill("只給 Orbit 的草稿")
        folder("Pulse Analytics")
        expect(draft).to_have_value("")
        draft.fill("另一個對話")
        folder("Orbit Commerce")
        expect(draft).to_have_value("只給 Orbit 的草稿")
        page.get_by_title("重新連線").click()
        expect(draft).to_have_value("只給 Orbit 的草稿")
        page.get_by_title("新增專案").click()
        page.locator("dialog input").fill("測試專案")
        page.get_by_text("建立專案", exact=True).click()
        expect(page.locator(".crumb")).to_contain_text("測試專案")

        # Nothing can be sent before the Owner picks a model and grants a budget.
        model = page.get_by_role("combobox", name="模型設定")
        draft.fill("組字中 IME")
        expect(send).to_be_disabled()
        model.select_option(MODEL)
        expect(page.locator(".quote")).to_contain_text(["預算不足"])
        expect(send).to_be_disabled()
        limits(budget="100", max_active="1")
        expect(send).to_be_enabled()
        draft.dispatch_event("compositionstart")
        draft.press("Control+Enter")
        expect(draft).to_have_value("組字中 IME")
        expect(page.locator("dialog")).to_have_count(0)
        draft.dispatch_event("compositionend")
        draft.fill("繁體中文 🍵")
        expect(send).to_be_enabled()
        draft.press("Control+Enter")
        expect(page.locator("dialog")).to_contain_text("預留 $0.000001")
        approve()
        expect(page.locator(".status.completed")).to_be_visible()
        expect(page.locator(".response p")).to_have_text(PREFIX + "繁體中文 🍵")
        page.get_by_text("輸入快照", exact=True).first.click()
        expect(page.locator(".snap").last).to_contain_text("繁體中文 🍵")
        draft.fill("停止測試" * 800)
        send.click()
        approve()
        page.get_by_title("停止任務").click()
        expect(page.locator(".sender .cancelled")).to_be_visible()
        page.get_by_text("事件", exact=True).first.click()
        expect(page.locator(".timeline")).to_contain_text("run.cancelled")

        # A stopped request may still be billed, so it waits for reconciliation.
        visit(page, "經費與資源")
        expect(page.locator(".dispatch")).to_contain_text("待對帳 1")
        page.locator("[name=actual]").fill("1")
        page.locator("[name=ref]").fill("demo-01")
        page.get_by_text("確認入帳").click()
        expect(page.locator(".dispatch")).to_contain_text("待對帳 0")
        expect(page.locator(".balances")).to_contain_text("$0.000098")
        leave(page)
        expect(page.locator(".timeline")).to_contain_text("usage.resolved")

        # A GPU ceiling cannot be measured here, so dispatch waits for the Owner.
        expect(page.get_by_role("combobox", name="模型設定")).to_be_enabled()
        page.get_by_role("combobox", name="模型設定").select_option(METERED)
        draft.fill("排隊測試")
        expect(page.locator(".quote")).to_contain_text(["預算不足"])
        limits(budget="20000", gpu_percent="80")
        expect(page.locator(".quote")).to_contain_text(["無法量測 GPU"])
        send.click()
        approve()
        expect(page.locator(".quote")).to_contain_text(["排隊 1"])
        limits(gpu_percent="")
        expect(page.locator(".response p").last).to_have_text(PREFIX + "排隊測試")

        # Moving between pages neither covers nor loses work in progress.
        page.set_viewport_size({"width": 1440, "height": 900})
        draft.fill("切換功能時保留")
        shown = lambda selector: page.locator(".panel:not([hidden]) " + selector)
        visit(page, "任務規劃")
        goal = shown(".planning textarea").first
        goal.fill("還沒送出的公司目標")
        for title in [title for titles in SECTIONS.values() for title in titles]:
            visit(page, title)
            expect(page.locator("dialog")).to_have_count(0)
            expect(page.locator(".top strong")).to_have_text(title)
            expect(page.locator(".panel:not([hidden])")).to_have_count(1)
            projects = page.locator(".sidebar nav").bounding_box()
            assert projects["height"] >= 400, projects
            entries = page.locator(".bottom").bounding_box()
            assert projects["y"] + projects["height"] <= entries["y"] + 1
            assert entries["y"] + entries["height"] <= 900
            assert page.locator(".page").evaluate("el=>el.scrollWidth<=el.clientWidth"), title
            if folder := os.getenv("ARCH_PAGE_SHOTS"):
                page.wait_for_timeout(500)
                page.screenshot(path=str(Path(folder) / f"{title}.png"))
        visit(page, "任務規劃")
        expect(goal).to_have_value("還沒送出的公司目標")
        leave(page)
        expect(draft).to_have_value("切換功能時保留")
        page.keyboard.press("Control+k")
        page.locator("dialog input").fill("監察")
        page.locator("dialog .results button").first.click()
        expect(page.locator(".top strong")).to_have_text("監察與決策")
        leave(page)

        page.get_by_title("淺色主題").click()
        page.set_viewport_size({"width": 720, "height": 650})
        expect(page.locator(".sidebar")).to_have_count(0)
        expect(page.locator(".inspector")).to_have_count(0)
        for _ in range(3):
            page.get_by_title("顯示執行檢視").click()
            page.get_by_title("收合執行檢視").click()
        assert page.locator(".app").evaluate("el=>el.scrollWidth===el.clientWidth")
        page.keyboard.press("Control+k")
        page.locator("dialog input").fill("Pulse")
        page.locator("dialog .results button").first.click()
        expect(draft).to_have_value("另一個對話")

    run(exercise)


def run(test):
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=DIST)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as driver:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        browser = driver.chromium.launch(executable_path=os.getenv("CHROMIUM") or shutil.which("chromium"))
        try:
            page = browser.new_page(viewport={"width": 1440, "height": 950}, locale="zh-TW")
            errors = []
            page.on("pageerror", lambda err: errors.append(str(err)))
            page.goto(f"http://127.0.0.1:{server.server_port}/")
            test(page)
            assert not errors, errors
        finally:
            browser.close()
            server.shutdown()


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    from check_storage import check

    with tempfile.TemporaryDirectory(prefix="arch08-") as root:
        check(Path(root), scenario)
    print("Studio drafts, synthetic IME, navigation, streaming, cancel, inspector, narrow layout, budget and reconciliation OK")
