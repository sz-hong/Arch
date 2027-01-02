"""Stage 28. Exercise the built UI over a real Core in a disposable workspace."""
import os
from pathlib import Path
from check_studio import expect, run
from navigation import visit


def exercise(cli, bridge):
    def test(page):
        bridge(page, cli)
        page.set_default_timeout(15000)
        panel = page.locator(".auto")
        body = panel.locator(".rdBody")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_AUTONOMY_SHOTS"):
                page.screenshot(path=str(Path(folder) / (name+".png")), animations="disabled")

        def layouts():
            for width in (720, 390):
                page.set_viewport_size(dict(width=width,height=740))
                for selector in (".page", ".panel:not([hidden]) .rdBody", ".auto"):
                    assert page.locator(selector).evaluate("e=>e.scrollWidth<=e.clientWidth"), (width,selector)
            page.set_viewport_size(dict(width=1440,height=950))
            body.evaluate("e=>e.scrollTop=0")

        visit(page, "自主研發")
        expect(body).to_contain_text("庫存門檻判斷")
        expect(body).to_contain_text("品質缺口")
        expect(body).to_contain_text("3 / 3")
        expect(body).to_contain_text("$0.024768")
        expect(body).to_contain_text("sample → alternate")
        body.locator(".autoSignals summary").click()
        expect(body).to_contain_text("退回 2")
        body.locator(".autoSignals summary").click()
        layouts()
        shot("opportunities")
        click("建立本機流程比較")
        expect(body).to_contain_text("僅基準版會外送")
        for i in range(3):
            click("預覽下一次測試")
            expect(body.locator(".rdLesson")).to_contain_text("$0.008256")
            click("確認送出這一次")
        expect(body).to_contain_text("符合送審條件")
        expect(body).to_contain_text("進度 3 / 3")
        details = body.get_by_text("核對案例、回答與送審條件", exact=True)
        details.click()
        expect(body.get_by_text("研發驗證紀錄 #")).to_be_visible()
        expect(body.get_by_text("本機候選 · 隔離運算 · 通過")).to_have_count(2)
        expect(body.get_by_text("本機候選 · 範圍檢查 · 通過")).to_be_visible()
        details.click()
        body.get_by_label("決策依據").fill("本機流程合格，確認無未授權資料")
        click("送交 Owner 審核")
        expect(panel.get_by_role("button",name="核准並部署")).to_have_count(0)
        expect(panel.get_by_role("button",name="核定改善建議")).to_be_disabled()
        body.get_by_label("決策依據").fill("通過保留題，建議比較更多真實工作再採用")
        layouts()
        shot("workflow")
        click("核定改善建議")
        expect(body).to_contain_text("建議已核定")
        click("返回候選")
        click("查看本機流程比較")
        expect(body).to_contain_text("建議已核定")
        expect(panel.get_by_role("alert")).to_have_count(0)

    run(test)
    print("Studio opportunities, pinned evidence, comparison, endorsement and narrow layouts OK")
