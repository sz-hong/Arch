"""Stage 21. Edit, dispatch and merge against a local Core and real Git."""
import os
from pathlib import Path
import sys
import tempfile

from check_gateway import connect_studio
from check_storage import check
from check_studio import expect, run
from check_workspace import PATH, SOURCE, dispatch, edit, team, wait


def scenario(request, cli, restart):
    project, lead, staff = team(request)

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(6500)
        panel = page.locator(".cw")
        editor = panel.get_by_label("程式碼編輯器")

        def launch():
            page.locator(".bottom").get_by_text("開發工作區", exact=True).click()

        def button(name):
            return panel.get_by_role("button", name=name, exact=True)

        def shot(name):
            if folder := os.getenv("ARCH_CODE_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def save():
            button("儲存版本").click()
            expect(panel.locator(".cwMain")).to_contain_text("已儲存")

        launch()
        panel.get_by_label("匯入文字檔").set_input_files(
            dict(name="login.ts", mimeType="text/plain", buffer=SOURCE.replace("\n","\r\n").encode()))
        path = panel.get_by_label("檔案路徑")
        expect(path).to_have_value("login.ts")
        path.fill(PATH)
        button("建立草稿").click()
        expect(editor).to_have_value(SOURCE)
        page.keyboard.press("Escape")
        launch()
        expect(editor).to_have_value(SOURCE)
        save()
        panel.get_by_title("新增檔案").click()
        path.fill("draft.txt")
        button("建立草稿").click()
        editor.fill("切換檔案保留這一段")
        panel.get_by_title(PATH, exact=True).click()
        expect(editor).to_have_value(SOURCE)
        panel.get_by_title("draft.txt").click()
        expect(editor).to_have_value("切換檔案保留這一段")
        button("捨棄草稿").click()
        button("確認捨棄").click()
        expect(editor).to_have_value(SOURCE)
        panel.get_by_label("指定員工").select_option(lead)
        editor.evaluate("""el => {
            el.focus()
            const start = el.value.indexOf("登入失敗")
            el.setSelectionRange(start, start+3)
        }""")
        editor.press("Shift+ArrowRight")
        expect(panel).to_contain_text("已選 12 bytes")
        message = "請輸入有效的電子郵件"
        panel.get_by_label("Mock 模擬替換文字").fill(message)
        button("預覽派送").click()
        expect(panel.locator(".cwForm")).to_contain_text("登入失敗")
        button("核准並派送").click()
        expect(button("建立分支")).to_be_enabled(timeout=15000)
        owner = SOURCE.replace("ok: true", "ok: true, valid: true")
        editor.fill(owner)
        button("建立分支").click()
        expect(panel.locator(".cwDiff")).to_contain_text(message)
        button("檢查整合結果").click()
        expect(button("整合至 Owner")).to_be_disabled()
        button("返回編輯").click()
        expect(editor).to_have_value(owner)
        save()
        button("查看差異").click()
        expect(panel.locator(".cwDiff")).to_contain_text(message)
        shot("diff")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=720))
            for selector in ("dialog", ".cwMain", ".cwGrid"):
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth"), selector
        page.set_viewport_size(dict(width=1440, height=950))
        button("檢查整合結果").click()
        result = owner.replace("登入失敗", message)
        expect(panel.locator("textarea[aria-label=整合結果]")).to_have_value(result)
        button("整合至 Owner").click()
        button("確認整合").click()
        expect(editor).to_have_value(result)
        page.keyboard.press("Escape")
        page.get_by_title("淺色主題").click()
        launch()
        expect(editor).to_have_value(result)
        shot("editor")
        panel.locator(".cwLog button").last.click()
        expect(panel.get_by_label("歷史版本")).to_have_value(SOURCE)
        page.keyboard.press("Escape")
        base = request("versions", "workspace.status", project_id=project)["head"]
        conflict = dispatch(request, "conflict", edit(project, staff, base, message, result, "請檢查帳號"))
        request("parallel", "workspace.save", project_id=project, head=base, path=PATH,
                content=result.replace(message, "請確認電子郵件地址"))
        wait(request, conflict)
        launch()
        button("建立分支").click()
        button("檢查整合結果").click()
        merge = panel.locator("textarea[aria-label=整合結果]")
        expect(button("整合至 Owner")).to_be_disabled()
        assert "<<<<<<< Owner" in merge.input_value() and "請檢查帳號" in merge.input_value()
        manual = result.replace(message, "請檢查帳號與郵件地址")
        merge.fill(manual)
        button("整合至 Owner").click()
        button("確認整合").click()
        expect(editor).to_have_value(manual)

    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch21-ui-") as root:
        check(Path(root), scenario)
    print("Studio import, draft, UTF-8 selection, review, merge, history and narrow layout OK")
