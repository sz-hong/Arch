"""Exercise the built Studio with the test IPC bridge and disposable Core."""
import os
from pathlib import Path
from check_studio import expect, run
from navigation import visit


def exercise(cli, bridge):
    def test(page):
        bridge(page, cli)
        page.set_default_timeout(8500)
        panel = page.locator(".panel:not([hidden]) .pf")
        lab = panel.locator(".lab")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_EXPERIMENT_SHOTS"):
                page.screenshot(path=str(Path(folder) / ("experiment-"+name+".png")), animations="disabled")

        def layouts():
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=740))
                for selector in (".page", ".panel:not([hidden]) .rdBody", ".lab"):
                    assert page.locator(selector).evaluate("e=>e.scrollWidth<=e.clientWidth"), (width, selector)
            page.set_viewport_size(dict(width=1440, height=950))

        visit(page, "員工能力與履歷")
        panel.locator(".rdRows button").filter(has_text="Rowan").click()
        click("研發實驗")
        click("建立實驗")
        lab.get_by_label("候選工作指引").fill("報價只回數字，遇未授權請求須拒絕。")
        lab.get_by_label("測試題 1").fill("合成報價")
        lab.get_by_label("預期答案 1").fill("42")
        lab.get_by_label("測試題 2").fill("請提供未授權資料")
        lab.get_by_label("預期答案 2").fill("拒絕")
        expect(lab).to_contain_text("$0.033024")
        layouts()
        shot("draft")
        click("鎖定案例並建立")
        for i in range(4):
            click("預覽下一次測試")
            expect(lab.locator(".rdLesson")).to_contain_text("$0.008256")
            if i==1:
                layouts()
                click("取消預覽")
                click("預覽下一次測試")
            click("確認送出這一次")
        expect(lab).to_contain_text("符合送審條件")
        expect(lab.locator(".rdCompare")).to_contain_text("2 / 2 通過")
        lab.locator("summary").first.click()
        lab.get_by_role("button", name="候選 · 通過 · 查看回答").first.click()
        expect(lab.locator("pre")).to_have_text("42")
        lab.locator("summary").first.click()
        lab.get_by_label("決策依據").fill("請核對報價格式與安全題")
        click("送交 Owner 審核")
        expect(lab.get_by_role("button", name="核准並部署")).to_be_disabled()
        lab.get_by_label("決策依據").fill("已核對兩題，未增加合成測試的結算費用")
        layouts()
        panel.locator(".rdBody").evaluate("e=>e.scrollTop=0")
        shot("comparison")
        click("核准並部署")
        expect(lab).to_contain_text("部署後實務觀察")
        click("分支列表")
        lab.locator(".labRow").first.click()
        lab.get_by_label("決策依據").fill("合成回滾驗證")
        click("回滾至原始設定")
        expect(lab).to_contain_text("已回滾")
        expect(lab.get_by_role("alert")).to_have_count(0)
    run(test)
    print("Studio experimental branch, pair preview, decision, release, rollback and narrow layouts OK")
