"""Stage 22 production Studio, real Core and Linux worker, synthetic data."""
import os
from pathlib import Path
import sys
import tempfile

from check_gateway import connect_studio
from check_product import setup, BAD, LOGIN, TODO
from check_storage import check
from check_studio import expect, run
from check_workspace import team


def scenario(request, cli, restart):
    ref, plan = setup(request)
    request("bad", "workspace.save", project_id=ref["project_id"], head="", path="login.py", content=BAD)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(8000)
        panel = page.locator(".cw")
        editor = panel.get_by_label("程式碼編輯器")

        def click(name):
            panel.get_by_role("button", name=name, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_PRODUCT_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def check_link():
            panel.get_by_label("連結五角色計畫").select_option(ref["plan_id"])
            click("建置並測試")
            expect(panel.locator(".bpResult")).to_contain_text("計畫 "+ref["plan_id"][:8])

        def launch():
            page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
            expect(editor).to_be_visible()
            click("建置與預覽")

        launch()
        check_link()
        expect(panel.locator(".bpResult")).to_contain_text("未通過")
        expect(panel.get_by_label("修復負責人")).to_have_value(plan["nodes"][3]["session_id"])
        expect(panel.locator(".bpDemo")).to_have_count(0)
        shot("repair")
        click("預覽修復提案")
        expect(panel.locator(".cwForm")).to_contain_text("return True")
        expect(panel.locator(".cwForm")).to_contain_text("246810")
        click("核准並派送")
        click("建立分支")
        click("檢查整合結果")
        click("整合至 Owner")
        click("確認整合")
        expect(editor).to_have_value(LOGIN)
        click("建置與預覽")
        check_link()
        expect(panel.locator(".bpResult")).to_contain_text("全部通過")
        code = panel.get_by_label("六位數驗證碼")
        code.fill("000000")
        click("登入")
        expect(panel.locator(".bpDemo")).to_contain_text("帳號或驗證碼錯誤")
        code.fill("246810")
        click("登入")
        expect(panel.locator(".bpDemo")).to_contain_text("登入成功")
        shot("login")
        panel.locator(".bpTarget").last.click()
        click("建立範例草稿")
        expect(editor).to_have_value(TODO)
        click("建置與預覽")
        expect(panel.get_by_role("button", name="建置並測試")).to_be_disabled()
        click("返回工作區")
        click("儲存版本")
        expect(panel.locator(".cwMain")).to_contain_text("已儲存")
        page.keyboard.press("Escape")
        page.get_by_title("淺色主題").click()
        launch()
        panel.locator(".bpTarget").last.click()
        check_link()
        for text in ("確認登入流程", "核對錯誤訊息", "邀請團隊試用"):
            panel.get_by_label("新增待辦").fill(text)
            click("加入清單")
            expect(panel.locator(".bpDemo")).to_contain_text(text)
        checkbox = panel.get_by_role("checkbox", name="確認登入流程")
        checkbox.click()
        expect(checkbox).to_be_checked()
        expect(panel.locator(".bpDemo")).to_contain_text("已完成 1 / 3")
        shot("todo")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=720))
            for selector in ("dialog", ".bp", ".bpDemo"):
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth"), selector
        page.set_viewport_size(dict(width=1440, height=950))
        click("刪除 核對錯誤訊息")
        expect(panel.locator(".bpDemo")).to_contain_text("已完成 1 / 2")
        page.keyboard.press("Escape")
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        expect(page.locator(".planFoot")).to_contain_text("須重測")
        expect(page.get_by_role("button", name="驗收計畫", exact=True)).to_be_disabled()
        page.keyboard.press("Escape")
        launch()
        panel.locator(".bpTarget").first.click()
        check_link()
        expect(panel.locator(".bpDemo")).to_be_visible()
        page.keyboard.press("Escape")
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        expect(page.get_by_role("button", name="驗收計畫", exact=True)).to_be_enabled()

    run(exercise)


def remote(request, cli, restart, endpoint, bind, received, connect):
    profile = request("provider", "profile.create", kind="chat_completions", model="sample", endpoint=endpoint,
                      limits=dict(context_tokens=8192, max_output_tokens=32, input_micro_per_million=1000000,
                                  output_micro_per_million=2000000, price_version="test"))["profile_id"]
    bind(profile)
    pid, _, _ = team(request, profile)
    saved = request("other", "workspace.save", project_id=pid, head="", path="other.txt", content="DO_NOT_SEND")
    request("bad", "workspace.save", project_id=pid, head=saved["oid"], path="login.py", content=BAD)

    def exercise(page):
        connect(page, cli)
        page.locator(".bottom").get_by_text("開發工作區", exact=True).click()
        panel = page.locator(".cw")

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        click("建置與預覽")
        click("建置並測試")
        click("預覽修復提案")
        expect(panel.locator(".cwForm")).to_contain_text("拒絕錯誤驗證碼")
        expect(panel.locator(".cwForm")).to_contain_text(BAD.strip())
        assert not received
        click("核准並派送")
        click("建立分支")
        assert len(received) == 1 and len(received[0]) == 2 and "DO_NOT_SEND" not in str(received)
        prompt = received[0][-1]["content"]
        assert BAD in prompt and "拒絕錯誤驗證碼" in prompt
        click("檢查整合結果")
        click("整合至 Owner")
        click("確認整合")
        expect(panel.locator(".cwNotice")).to_contain_text("已整合")
        click("建置與預覽")
        click("建置並測試")
        expect(panel.locator(".bpDemo")).to_be_visible()
        assert len(received) == 1
    run(exercise)
    assert request("after", "system.status")["budget"]["spent"] == 21
    print("Studio repair via local TLS, explicit approval, prompt scope, metering and retest OK")


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch22-ui-") as root:
        check(Path(root), scenario)
    print("Studio build failures, engineering repair, login and Todo interaction, narrow layout and plan gate OK")
