"""Stage 20. Exercise production Studio connected to an isolated real Core."""
import os
from pathlib import Path
import sys
import tempfile

from check_collaboration import setup
from check_gateway import connect_studio
from check_storage import check
from check_studio import expect, run


def scenario(request, cli, restart):
    _, _, _, qa, _, _ = setup(request)

    def exercise(page):
        connect_studio(page, cli)
        page.locator(".folder").filter(has_text="Orbit Commerce").click()
        panel = page.locator(".collab")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_COLLAB_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def member(name):
            panel.locator(".coPeople button").filter(has_text=name).click()

        def send(name, label="預覽派送"):
            turn = panel.locator(".coTurn").filter(has_text=name)
            turn.get_by_role("button", name=label, exact=True).click()
            expect(turn.locator(".coCheck")).to_contain_text("預留 $0.000001")
            turn.get_by_role("button", name="核准並派送", exact=True).click()

        def launch():
            page.locator(".bottom").get_by_text("協作與會議", exact=True).click()

        launch()
        panel.get_by_label("會議議程").fill("退款流程是否符合本週上線條件？請提出測試證據與風險。")
        member("Alex")
        member("Mira")
        member("Evan")
        expect(panel.get_by_text("建立會議", exact=True)).to_be_disabled()
        panel.get_by_label("外案分享摘要").fill("請評估若延後一週，對行銷排程的影響。")
        shot("invite")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=720))
            for selector in ["dialog", ".coBody", ".coPeople"]:
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth"), selector
        page.set_viewport_size(dict(width=1440, height=950))
        click("建立會議")
        for name in ("Alex", "Mira", "Evan"):
            send(name)
        expect(panel.locator(".coMetrics")).to_contain_text("3 / 3",timeout=15000)
        click("記錄決議")
        panel.get_by_label("處理方式").select_option("revise")
        panel.get_by_label("決議依據").fill("上線前還需要確認退款重試與重複扣款的測試結果。")
        panel.get_by_label("追蹤負責人").select_option(qa)
        panel.get_by_label("追蹤事項").fill("補齊退款重試案例，附上測試紀錄。")
        click("確認決議")
        expect(panel).to_contain_text("待追蹤")
        page.keyboard.press("Escape")
        page.get_by_title("淺色主題").click()
        launch()
        panel.locator(".coRail button").filter(has_text="待追蹤").click()
        panel.get_by_label("完成紀錄").fill("已補齊三種失敗案例。")
        click("完成追蹤")
        expect(panel).to_contain_text("已補齊三種失敗案例")
        shot("decision")
        click("新增協作")
        click("跨部門請求")
        member("Alex")
        member("Mira")
        panel.get_by_label("協作主題").fill("請核對退款測試涵蓋率")
        click("建立協作")
        send("Alex")
        click("核對轉交")
        expect(panel.locator(".coCheck")).to_contain_text("同事訊息")
        click("核准並派送")
        expect(panel.locator(".coMetrics")).to_contain_text("2 / 2",timeout=15000)
        click("監察申訴")
        panel.get_by_label("申訴內容").fill("機密範例，請核查總經理的派任依據")
        click("提交監察")
        panel.get_by_label("裁決理由").fill("調閱派任紀錄後確認符合規則")
        click("確認結案")
        expect(panel).to_contain_text("已結案")
        click("協作紀錄")
        expect(panel).not_to_contain_text("機密範例")

    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch20-ui-") as root:
        check(Path(root), scenario)
    print("Studio guest brief, decision, follow-up, handoff, appeal and narrow layout OK")
