"""Real Core with local Chromium test bridge. Never contacts a provider."""
import os
from pathlib import Path
import sys
import tempfile

from check_gateway import connect_studio
from check_research import setup, job, until
from check_storage import check
from check_studio import expect, run
from navigation import leave, visit


def scenario(request, cli, restart):
    scope, _ = setup(request)
    pid = scope["project_id"]
    for i in range(3):
        job(request, scope, "sum"+str(i), f"批次加總 20 {12+i} 900")
        job(request, scope, "stock"+str(i), f"庫存檢查 {i} 5")
        job(request, scope, "quote"+str(i), f"報價月均 TWD {1200+i} 年繳")
    until(request, pid, "verified")

    def exercise(page):
        connect_studio(page, cli)
        panel = page.locator(".panel:not([hidden]) .rd")
        body = panel.locator(".rdBody")

        def open_panel():
            visit(page, "研發與能力資產")
            expect(body).to_contain_text("固定報價月均換算")
            expect(panel.locator(".rdRows button")).to_have_count(3)

        def click(text):
            panel.get_by_role("button", name=text, exact=True).click()

        def decide(name):
            click(name)
            expect(panel.get_by_role("button", name="確認"+name)).to_be_disabled()
            panel.locator("textarea").fill("合成案例全數通過，限原派任試用")
            click("確認"+name)
            expect(panel.locator("textarea")).to_have_count(0)
            expect(panel.get_by_title("重新整理研究")).to_be_enabled()
            expect(panel.get_by_role("alert")).to_have_count(0)

        def shot(name):
            if folder := os.getenv("ARCH_RESEARCH_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        open_panel()
        expect(body).to_contain_text("通過 5 / 5")
        shot("trial")
        panel.locator(".rdForecast summary").click()
        panel.get_by_label("可替代比例 %").fill("80")
        panel.get_by_label("額外總成本 USD").fill("2")
        expect(panel.locator(".rdForecast")).to_contain_text("預估增加")
        decide("採用此版本")
        panel.get_by_label("能力輸入").fill("報價月均 TWD 120 優惠")
        click("執行能力")
        expect(panel.get_by_role("alert")).to_contain_text("沒有呼叫模型")
        leave(page)
        page.get_by_title("淺色主題").click()
        open_panel()
        panel.get_by_label("能力輸入").fill("報價月均 TWD 2400 年繳")
        click("執行能力")
        expect(panel.locator("output")).to_have_text("TWD 200.00 / 月（年繳）")
        shot("asset")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=740))
            for sel in (".page", ".panel:not([hidden]) .rd", ".panel:not([hidden]) .rdBody", ".panel:not([hidden]) .rdRows"):
                assert page.locator(sel).evaluate("el=>el.scrollWidth<=el.clientWidth"), sel
        page.set_viewport_size(dict(width=1440, height=950))
        decide("停用能力")
        expect(panel.locator("output")).to_have_count(0)
        decide("重新驗證")
        assert until(request, pid, "verified")["uses"] == 1
        panel.get_by_title("重新整理研究").click()
        expect(body).to_contain_text("待核准")
        decide("擱置研究")
        assert until(request, pid, "dismiss")["history"][0]["reason"].startswith("合成案例")
    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch24-ui-") as home:
        check(Path(home), scenario)
    print("Studio R&D evidence, estimation, gated release, use, retirement and narrow layouts OK")
