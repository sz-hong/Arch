"""Stage 30. Owner policy, assignment and plan navigation via a disposable Core."""

import os
from pathlib import Path

from check_gateway import connect_studio
from check_studio import run, expect
from navigation import visit


def exercise(cli):
    def test(page):
        connect_studio(page, cli)
        page.set_default_timeout(15000)
        panel = page.locator(".panel:not([hidden]) .ops")

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        def widths():
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=720))
                for selector in (".page", ".panel:not([hidden]) .ops", ".panel:not([hidden]) .ops .rdBody"):
                    assert page.locator(selector).evaluate("e=>e.scrollWidth<=e.clientWidth"), (
                        selector,
                        width,
                    )
            page.set_viewport_size(dict(width=1440, height=950))
            panel.locator(".rdBody").evaluate("e=>e.scrollTop=0")

        def shot(name):
            if folder := os.getenv("ARCH_OPERATIONS_SHOTS"):
                page.mouse.move(0, 0)
                page.screenshot(path=str(Path(folder) / f"{name}.png"), animations="disabled")

        visit(page, "公司營運中心")
        panel.locator(".rdRows button").filter(has_text="Orbit Commerce").click()
        expect(panel).to_contain_text("專案暫停派送")
        expect(panel).to_contain_text("等待上游")
        shot("operations")
        click("調度設定")
        panel.get_by_label("專案優先順序").select_option("2")
        panel.get_by_label("計畫累計上限（微美元）").fill("250000")
        panel.get_by_label("暫停計畫派送").uncheck()
        panel.get_by_label("調度理由").fill("確認本期試算器的交付時程與預算")
        widths()
        click("儲存調度設定")
        expect(panel).to_contain_text("已更新專案調度")
        click("改派競品與計價週期")
        expect(panel.locator(".opsCandidate")).to_contain_text("Sky")
        panel.get_by_label("改派理由").fill("由 Sky 接手年度方案研究，平衡市場部工作量。")
        widths()
        shot("transfer")
        click("確認改派")
        expect(panel).to_contain_text("已記錄改派")
        expect(panel.locator(".opsNode").first).to_contain_text("Sky")
        click("查看計畫")
        expect(page.locator(".planning")).to_contain_text("訂閱費用試算器與年度方案")
        expect(page.locator(".planning")).to_contain_text("Sky")

    run(test)
    print("Studio operations, policy, transfer, navigation and narrow layouts OK")
