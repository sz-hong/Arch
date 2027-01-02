"""Stage 29. Built Studio and real Core over the isolated test bridge."""
import os
from pathlib import Path
from check_studio import run, expect
from navigation import visit


def exercise(cli, bridge, project_id):
    def test(page):
        bridge(page, cli)
        page.set_default_timeout(15000)
        panel = page.locator(".panel:not([hidden]) .pf")
        body = panel.locator(".rdBody")
        learn = body.locator(".learn")

        def click(text):
            panel.get_by_role("button", name=text, exact=True).click()

        def shot(name):
            if root := os.getenv("ARCH_LEARNING_SHOTS"):
                page.screenshot(path=str(Path(root)/f"{name}.png"), animations="disabled")

        def layouts():
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=740))
                for sel in (".page", ".panel:not([hidden]) .rdBody", ".learn"):
                    assert page.locator(sel).evaluate("e=>e.scrollWidth<=e.clientWidth"), (sel, width)
            page.set_viewport_size(dict(width=1440, height=950))
            body.evaluate("e=>e.scrollTop=0")

        visit(page, "員工能力與履歷")
        # The isolation fixture has two projects, ordered by random UUID.
        project = panel.get_by_label("履歷專案")
        project.select_option(value=project_id)
        expect(project).to_have_value(project_id)
        panel.locator(".rdRows button").filter(has_text="Mira").click()
        click("長期學習")
        expect(learn).to_contain_text("退化警示")
        expect(learn).to_contain_text("-60 個百分點")
        expect(learn).to_contain_text("建議再培訓")
        expect(learn.locator(".learnBars b")).to_have_text(["100%", "40%"])
        expect(learn).not_to_contain_text("私有案例")
        layouts()
        shot("learning")
        learn.locator(".learnCompare summary").click()
        expect(learn.locator(".learnCompare")).to_contain_text("通過 5 / 5")
        expect(learn.locator(".learnCompare")).to_contain_text("歷史 0 輪")
        expect(learn.locator(".learnCompare")).to_contain_text("歷史 1 輪")
        learn.locator(".learnCompare summary").click()
        learn.get_by_label("追蹤配置").select_option(index=1)
        click("發布至部門記憶")
        expect(learn.get_by_role("button", name="確認分享摘要")).to_be_disabled()
        learn.get_by_label("追蹤配置").select_option(index=0)
        click("啟動再培訓")
        expect(learn.get_by_role("button", name="確認記錄")).to_be_disabled()
        learn.get_by_label("學習決策內容").fill("核對報價出處並複查付款週期")
        click("確認記錄")
        expect(learn).to_contain_text("新工作 0 / 5")
        learn.locator("summary").filter(has_text="建議練習").click()
        receipt=learn.locator(".learnReceipt").first
        receipt.locator("summary").click()
        receipt.get_by_label("使用成效").select_option("pass")
        receipt.get_by_label("使用複核依據").fill("費用試算與獨立核對結果一致")
        layouts()
        receipt.scroll_into_view_if_needed()
        shot("skills")
        receipt.get_by_role("button", name="記錄使用成效").click()
        expect(learn).to_contain_text("近期穩定")
        expect(learn).to_contain_text("Skill 複核歷程 · 最近 7 筆")
        click("停止追蹤")
        learn.get_by_label("學習決策內容").fill("暫停本次培訓")
        click("確認記錄")
        expect(learn).to_contain_text("學習決策紀錄 · 2")
        expect(panel.get_by_role("alert")).to_have_count(0)
    run(test)
    print("Learning comparison, supervised practice, receipt correction and narrow layouts OK")
