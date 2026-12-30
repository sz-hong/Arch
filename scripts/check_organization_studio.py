"""Stage 18. Production Studio build through the test-only Chromium IPC bridge."""
from pathlib import Path
import os
import sys
import tempfile

from check_gateway import connect_studio
from check_storage import check
from check_studio import expect, run
from synthetic import MODEL, PREFIX


def scenario(request, cli, restart):
    pid = request("project", "project.create", name="Orbit Studio")["project_id"]
    request("session", "session.create", project_id=pid)
    request("go", "system.resume", reason="test")
    request("limit", "limits.set", period=request("status", "system.status")["period"],
            limit_usd_micro=1000, max_active=1)
    for key, name in [("engineering", "林思遠"), ("market", "沈予安"), ("marketing", "周晴")]:
        request(key, "org.change", revision=request("snapshot", "org.snapshot")["revision"],
                plan=dict(action="establish", placement=dict(project_id=pid, profile_id=MODEL), template=key, name=name))

    def exercise(page):
        connect_studio(page, cli)
        panel = page.locator(".org")

        def shot(name):
            if folder := os.getenv("ARCH_ORG_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        def open_org():
            page.locator(".bottom").get_by_text("組織與員工").click()

        open_org()
        click("建立部門")
        panel.get_by_label("部門模板").select_option("research")
        panel.get_by_label("主管姓名").fill("許知行")
        panel.get_by_label("模型配置").select_option(MODEL)
        click("確認建立部門")
        expect(panel.locator("h2")).to_have_text("技術研發部")
        click("新增員工")
        panel.get_by_label("員工姓名").fill("陳映竹")
        panel.get_by_label("模型配置").select_option(MODEL)
        click("確認新增員工")
        person = panel.locator("section").filter(has_text="陳映竹")
        expect(person).to_contain_text("研發工程師")
        shot("organization")
        for width in [720, 390]:
            page.set_viewport_size(dict(width=width, height=720))
            for selector in ["dialog", ".orgBody", ".orgJob"]:
                assert page.locator(selector).first.evaluate("e=>e.scrollWidth<=e.clientWidth")
        page.set_viewport_size(dict(width=1440, height=950))
        person.get_by_text("直接對話").click()
        draft = page.get_by_label("傳送訊息給陳映竹")
        expect(draft).to_be_visible()
        expect(page.get_by_role("combobox", name="模型設定")).to_be_disabled()
        draft.fill("請整理實驗基準")
        expect(page.locator(".quote[role=status]")).to_contain_text("預留 $0.000001")
        draft.press("Control+Enter")
        page.get_by_text("確認外送", exact=True).click()
        expect(page.locator(".response p")).to_have_text(PREFIX + "請整理實驗基準")
        expect(page.locator(".sender")).to_contain_text("陳映竹")
        page.locator(".bottom").get_by_text("工具管理中心").click()
        expect(page.locator(".tc")).to_contain_text("授權給陳映竹")
        page.keyboard.press("Escape")
        page.locator(".bottom").get_by_text("知識與記憶").click()
        page.locator(".mc").get_by_text("新增記憶", exact=True).click()
        page.locator(".mc select").last.select_option("department")
        page.get_by_label("記憶內容").fill("初始延遲為 120 毫秒")
        page.locator(".mc").get_by_text("發布記憶", exact=True).click()
        expect(page.locator(".mcText")).to_contain_text("120 毫秒")
        page.keyboard.press("Escape")
        open_org()
        person.get_by_text("調職").click()
        panel.get_by_label("調往部門").select_option(label="工程部")
        panel.get_by_label("模型配置").select_option(MODEL)
        panel.get_by_role("checkbox").check()
        click("確認調職")
        expect(person).to_contain_text("軟體工程師")
        page.keyboard.press("Escape")
        expect(draft).to_be_disabled()
        page.get_by_title("淺色主題").click()
        open_org()
        panel.locator(".orgTree").get_by_text("獨立監察").click()
        event = panel.locator("details").filter(has_text="調職").first
        event.locator("summary").click()
        expect(event).to_contain_text("已結束 1 項派任")
        expect(panel).not_to_contain_text("初始延遲")
        shot("oversight")
        panel.locator(".orgTree").get_by_text("總經理").click()
        person.get_by_text("封存員工").click()
        panel.get_by_label("交接紀錄或無待辦說明").fill("已交接實驗紀錄")
        panel.get_by_role("checkbox").check()
        click("確認封存員工")
        expect(panel.locator("form")).to_have_count(0)
        expect(person).to_have_count(0)
    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch18-ui-") as root:
        check(Path(root), scenario)
    print("Studio organization, direct chat, department memory, transfer, audit and archive OK")
