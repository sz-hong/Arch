"""Stage 31. Studio against the isolated Core using the test-only bridge."""

import os
from pathlib import Path

from check_gateway import connect_studio
from check_studio import expect, run
from navigation import visit


def exercise(cli):
    def test(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        panel = page.locator(".panel:not([hidden]) .ops")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def check_layout(name):
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=720))
                for selector in (".page", ".panel:not([hidden]) .ops", ".panel:not([hidden]) .ops .rdBody", ".gmReport"):
                    el = page.locator(selector)
                    assert el.evaluate("e=>e.scrollWidth<=e.clientWidth"), (selector, width)
            page.set_viewport_size(dict(width=1440, height=950))
            panel.locator(".rdBody").evaluate("e=>e.scrollTop=0")
            page.mouse.move(0, 0)
            if folder := os.getenv("ARCH_MANAGEMENT_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"), animations="disabled")

        visit(page, "公司營運中心")
        panel.locator(".rdRows button").filter(has_text="Atlas Research").click()
        expect(panel.locator("h2").first).to_have_text("Atlas Research")
        click("總經理報告")
        expect(panel).to_contain_text("預估超過公司本月可用額度")
        expect(panel.get_by_role("button", name="核准暫停")).to_be_disabled()
        panel.get_by_label("裁決理由").fill("等本月預算確認後再啟動上市計畫。")
        check_layout("review")
        click("核准暫停")
        expect(panel).to_contain_text("Owner 已核准")
        expect(panel).to_contain_text("專案暫停派送")
        panel.locator(".rdRows button").filter(has_text="Orbit Commerce").click()
        expect(panel).to_contain_text("此專案尚未授權巡檢")
        click("設定專案策略")
        panel.get_by_label("專案策略", exact=True).fill("優先完成訂閱定價與年繳方案")
        panel.get_by_label("巡檢頻率").select_option("6")
        panel.get_by_label("授權自動改派").check()
        panel.get_by_label("設定理由").fill("每六小時檢視市場研究與研發團隊的工作量。")
        check_layout("strategy")
        click("儲存專案策略")
        expect(panel).to_contain_text("每 6 小時")
        click("立即巡檢")
        expect(panel.locator(".gmResult")).to_contain_text("Sky")
        check_layout("report")
        panel.get_by_label("裁決理由").fill("由 Sky 接手市場研究。")
        click("核准改派")
        expect(panel).to_contain_text("Owner 已核准")
        click("返回調度")
        expect(panel.locator(".opsNode").filter(has_text="Sky")).to_have_count(1)
        click("總經理報告")
        click("設定公司目標")
        panel.get_by_label("公司目標", exact=True).fill("擴充企業方案")
        panel.get_by_label("設定理由").fill("調整下季產品方向")
        click("儲存公司目標")
        expect(panel).to_contain_text("公司目標已更新")
        expect(panel.get_by_role("button", name="立即巡檢")).to_be_disabled()

    run(test)
    print("Studio management strategy, budget decision, transfer, goal change and narrow layouts OK")
