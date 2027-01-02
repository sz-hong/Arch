"""Stage 23. Local production bundle, synthetic company and real PostgreSQL."""
import os
from pathlib import Path
import sys
import tempfile

from check_gateway import connect_studio
from check_oversight import setup, feed
from check_storage import check
from check_studio import expect, run
from synthetic import METERED, MODEL


def scenario(request, cli, restart):
    scope, team = setup(request)
    data = dict(max_output_tokens=64, prompt="PRIVATE_INPUT")
    request("small", "limits.set", period=request("s", "system.status")["period"], limit_usd_micro=100, max_active=0)
    request("cost", "run.start", "budget_exceeded", **scope, profile_id=METERED, **data)
    request("job", "run.start", project_id=scope["project_id"], session_id=team["session_id"], profile_id=MODEL, **data)
    request("grant", "tool.grant", **scope, capability="workspace.read", version="1.0.0",
            ttl_seconds=300, snapshot="PRIVATE_TOOL")
    request("bad", "tool.invoke", "tool_denied", **scope, capability="workspace.read",
            version="1.0.0", grant_id="missing", args=dict(max_bytes=100))

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(7000)
        panel = page.locator(".ov")
        pane = panel.locator(".ovPane")

        def launch():
            page.locator(".bottom").get_by_text("監察與決策", exact=True).click()
            expect(pane).to_contain_text("決策證據")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def decide(name, reason):
            click(name)
            button = panel.get_by_role("button", name="確認"+("凍結身分" if name=="凍結總經理" else name), exact=True)
            expect(button).to_be_disabled()
            panel.locator("textarea").fill(reason)
            button.click()
            expect(panel.locator("form")).to_have_count(0)
            expect(panel.get_by_title("重新整理")).to_be_enabled()
            expect(panel.get_by_role("alert")).to_have_count(0)

        def shot(name):
            if folder := os.getenv("ARCH_OVERSIGHT_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        launch()
        expect(pane).to_contain_text("工具存取遭拒")
        expect(panel).not_to_contain_text("PRIVATE_")
        decide("要求改善", "請確認工具授權是否仍有效，並補上核對結果。")
        decide("登錄回覆", "已檢查專案範圍，改用本次派任核發的授權。")
        expect(pane).to_contain_text("已檢查專案範圍")
        shot("review")
        decide("結案", "確認已攔截，複查完成。")
        expect(pane.locator(".ovNote")).to_have_count(3)
        click("經費與用量")
        expect(pane).to_contain_text("預算不足")
        panel.get_by_label("全部人員").select_option(team["agent_id"])
        expect(panel.locator(".ovRows")).to_contain_text("沒有符合")
        click("重設篩選")
        click("執行與排隊")
        decide("暫停排程", "核對需求")
        assert feed(request, scope="active")["items"][0]["held"]
        decide("放行任務", "檢查通過")
        decide("啟用自動凍結", "核准由監察部門在重複越權時介入")
        decide("凍結總經理", "暫停跨專案派送，複查工具授權與預算。")
        assert feed(request)["frozen"][0]["agent_id"] == feed(request)["gm"]
        page.keyboard.press("Escape")
        page.get_by_title("淺色主題").click()
        launch()
        click("介入紀錄")
        expect(panel.locator(".ovHeading b")).to_have_text("介入紀錄")
        expect(pane).to_contain_text("撤銷工具 1")
        shot("freeze")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=720))
            for selector in ("dialog", ".ov", ".ovPane", ".ovRows"):
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth"), selector
        page.set_viewport_size(dict(width=1440, height=950))
        decide("解除凍結", "已結清")
        decide("暫停全公司", "維護")
        decide("恢復全公司", "維護完畢")
        assert not feed(request)["frozen"] and feed(request)["open"] == 1
    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch23-ui-") as root:
        check(Path(root), scenario)
    print("Oversight decisions, scope, history, release, global pause and narrow Studio OK")
