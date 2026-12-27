"""Run against a local production build with Playwright and Chromium."""
import functools
import http.server
import os
from pathlib import Path
import shutil
import threading

from playwright.sync_api import expect, sync_playwright

DIST = Path(__file__).resolve().parents[1] / "apps/studio/dist"


def exercise(page):
    draft = page.get_by_label("傳送訊息給總經理")
    page.locator(".map").wait_for()
    draft.fill("只給 Orbit 的草稿")
    page.get_by_text("使用者訪談大綱", exact=True).click()
    expect(draft).to_have_value("")
    draft.fill("另一個對話")
    page.get_by_text("Pulse Analytics", exact=True).click()
    expect(draft).to_have_value("")
    page.locator(".folder").first.click()
    expect(draft).to_have_value("只給 Orbit 的草稿")
    page.get_by_title("重新連線").click()
    expect(draft).to_have_value("只給 Orbit 的草稿")
    page.get_by_title("放大架構圖").click()
    expect(page.get_by_role("dialog")).to_be_visible()
    page.keyboard.press("Escape")
    page.get_by_title("新增專案").click()
    page.locator("dialog input").fill("測試專案")
    page.get_by_text("建立專案", exact=True).click()
    expect(page.locator(".crumb")).to_contain_text("測試專案")
    draft.fill("組字中 IME")
    draft.dispatch_event("compositionstart")
    draft.press("Control+Enter")
    expect(draft).to_have_value("組字中 IME")
    expect(page.get_by_title("停止任務")).to_have_count(0)
    draft.dispatch_event("compositionend")
    draft.fill("繁體中文 🍵")
    draft.press("Control+Enter")
    expect(page.get_by_title("停止任務")).to_be_visible()
    expect(page.locator(".status.completed")).to_be_visible()
    expect(page.locator(".response p")).to_have_text("Mock · 繁體中文 🍵")
    page.get_by_text("輸入快照", exact=True).first.click()
    expect(page.locator(".snap")).to_contain_text("繁體中文 🍵")
    draft.fill("停止測試" * 120)
    page.get_by_title("送出訊息").click()
    page.get_by_title("停止任務").click()
    expect(page.locator(".sender .cancelled")).to_be_visible()
    page.get_by_text("事件", exact=True).first.click()
    expect(page.locator(".timeline")).to_contain_text("run.cancelled")
    page.get_by_title("淺色主題").click()
    page.set_viewport_size({"width": 720, "height": 650})
    expect(page.locator(".sidebar")).to_have_count(0)
    expect(page.locator(".inspector")).to_have_count(0)
    for _ in range(3):
        page.get_by_title("顯示執行檢視").click()
        page.get_by_title("收合執行檢視").click()
    assert page.locator(".app").evaluate("el=>el.scrollWidth===el.clientWidth")
    page.keyboard.press("Control+k")
    page.locator("dialog input").fill("訪談")
    page.locator(".results button").first.click()
    expect(draft).to_have_value("另一個對話")


def tool_demo(page):
    panel = page.locator(".tc")
    page.locator(".bottom").get_by_text("工具管理中心").click()
    panel.get_by_text("授權給總經理").click()
    expect(panel.locator(".tcRow")).to_have_count(1)
    panel.get_by_text("測試試算", exact=True).click()
    expect(panel.get_by_role("status")).to_contain_text("$0.000070")
    page.keyboard.press("Escape")
    page.get_by_text("使用者訪談大綱", exact=True).click()
    page.locator(".bottom").get_by_text("工具管理中心").click()
    expect(panel).to_contain_text("尚無有效授權")
    panel.get_by_text("使用紀錄", exact=True).click()
    expect(panel).to_contain_text("尚無使用紀錄")


def resources(page):
    dashboard = page.locator(".bottom").get_by_role("button", name="經費與資源")
    dashboard.click()
    expect(page.locator(".hardware")).to_contain_text("無法量測")
    page.locator("[name=budget]").fill("10")
    page.locator("[name=gpu_percent]").fill("80")
    save = page.get_by_text("儲存上限", exact=True)
    save.click()
    expect(page.locator(".dispatch")).to_contain_text("無法量測 GPU")
    page.keyboard.press("Escape")
    page.get_by_label("模擬模式").select_option("mock-metered")
    page.get_by_label("傳送訊息給總經理").fill("模擬對帳" * 180)
    send = page.get_by_title("送出訊息")
    expect(page.locator(".quote")).to_contain_text(["無法量測 GPU", "預算不足"])
    expect(send).to_be_disabled()
    dashboard.click()
    page.locator("[name=budget]").fill("5000")
    save.click()
    expect(page.locator(".balances")).to_contain_text("$0.005000")
    page.keyboard.press("Escape")
    send.click()
    expect(page.locator(".quote")).to_contain_text("排隊 1")
    dashboard.click()
    page.locator("[name=gpu_percent]").fill("")
    save.click()
    expect(page.locator(".dispatch")).to_contain_text("執行 1 / 1")
    page.keyboard.press("Escape")
    page.get_by_title("停止任務").click()
    dashboard.click()
    expect(page.locator(".dispatch")).to_contain_text("待對帳 1")
    page.locator("[name=actual]").fill("50")
    page.locator("[name=ref]").fill("demo-01")
    page.get_by_text("確認入帳").click()
    expect(page.locator(".dispatch")).to_contain_text("待對帳 0")
    expect(page.locator(".balances")).to_contain_text("$0.004950")
    page.keyboard.press("Escape")
    page.get_by_text("事件", exact=True).first.click()
    expect(page.locator(".timeline")).to_contain_text("usage.resolved")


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
    run(exercise)
    run(resources)
    run(tool_demo)
    print("Studio drafts, synthetic IME, navigation, mock streaming, cancel, inspector, narrow layout, budget and reconciliation OK")
