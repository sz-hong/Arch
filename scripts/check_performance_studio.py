"""Exercise Stage 26 over the local TLS fixture and real Core IPC."""
import os
from pathlib import Path
from check_studio import run, expect
from navigation import visit


def exercise(cli, bridge):
    def test(page):
        bridge(page, cli)
        page.set_default_timeout(7000)
        panel = page.locator(".panel:not([hidden]) .pf")
        body = panel.locator(".rdBody")

        def click(text):
            panel.get_by_role("button", name=text, exact=True).click()

        def shot(name):
            if root := os.getenv("ARCH_PERFORMANCE_SHOTS"):
                page.screenshot(path=str(Path(root)/f"{name}.png"),animations="disabled")

        visit(page, "員工能力與履歷")
        panel.locator(".rdRows button").filter(has_text="Mira").click()
        expect(body).to_contain_text("2 / 4 · 50%")
        expect(body).to_contain_text("HR ·")
        expect(body).to_contain_text("$0.000105")
        shot("profile")
        click("工作履歷")
        rows = body.locator(".pfEvidence")
        expect(rows).to_have_count(5)
        rows.first.locator("summary").first.click()
        expect(body).to_contain_text("尚未轉交")
        body.get_by_label("複核結果").first.select_option("refer")
        expect(body.get_by_role("button",name="確認轉交")).to_be_disabled()
        body.get_by_label("裁決依據").first.fill("覆核跨幣別報價的測試條件")
        shot("proposal")
        click("確認轉交")
        expect(rows.first).not_to_have_attribute("open","")
        rows.first.locator("summary").first.click()
        expect(rows.first).to_contain_text("已轉交研發")
        rows.first.get_by_label("複核結果").select_option("return")
        rows.first.get_by_label("裁決依據").fill("缺少可信來源")
        expect(rows.first.get_by_role("button",name="記錄複核")).to_be_disabled()
        rows.first.get_by_label("知識", exact=True).check()
        rows.first.get_by_role("button",name="記錄複核").click()
        expect(rows.first.locator("summary").first).to_contain_text("退回")
        click("配置與資產")
        expect(body).to_contain_text("sample-v3")
        click("能力關係")
        body.get_by_label("能力關鍵字").fill("Mira sample")
        click("查詢關係")
        expect(body.locator(".pfPath")).to_have_count(2)
        for width in (720,390):
            page.set_viewport_size(dict(width=width,height=740))
            for tab in ("能力總覽","工作履歷","配置與資產","能力關係"):
                click(tab)
                for sel in (".page",".panel:not([hidden]) .pf",".panel:not([hidden]) .rdBody"):
                    assert page.locator(sel).evaluate("el=>el.scrollWidth<=el.clientWidth"), (sel,tab)
        page.set_viewport_size(dict(width=1440,height=950))
        panel.locator(".rdRows button").filter(has_text="Rowan").click()
        expect(body).to_contain_text("研發收件 · Mira")
        expect(body).to_contain_text("覆核跨幣別報價")
        expect(panel.get_by_role("alert")).to_have_count(0)
    run(test)
    print("Studio profile, traceable review, referral, graph and narrow layouts OK")
