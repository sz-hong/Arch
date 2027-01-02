"""Production Studio via the test-only Chromium bridge to an isolated Core."""
from pathlib import Path
import os
import sys
import tempfile

from check_gateway import connect_studio
from check_studio import run, expect
from check_storage import check


def scenario(request, cli, restart):
    pid = request("project", "project.create", name="Orbit Commerce")["project_id"]
    request("session", "session.create", project_id=pid)
    request("go", "system.resume", reason="test")
    request("limit", "limits.set", period=request("s", "system.status")["period"],
            limit_usd_micro=1000, max_active=1)

    def exercise(page):
        connect_studio(page, cli)
        panel = page.locator(".planning")

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_PLAN_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def launch():
            page.locator(".bottom").get_by_text("任務規劃", exact=True).click()

        launch()
        panel.get_by_label("專案目標").fill("設計小型電商訂閱費用試算器，支援月繳與年繳方案")
        click("預覽分工")
        expect(panel).to_contain_text("新增 10 名員工")
        expect(panel.locator(".planLayer button")).to_have_count(5)
        panel.locator(".planLayer button").filter(has_text="定價與方案限制").click()
        expect(panel.locator(".planDetail")).to_contain_text("成本估算")
        shot("preview")
        for w in [720, 390]:
            page.set_viewport_size(dict(width=w, height=720))
            for selector in ["dialog", ".planGraph", ".planDetail", ".planNav"]:
                assert page.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth")
        page.set_viewport_size(dict(width=1440, height=950))
        click("確認分工並啟動")
        expect(panel.locator(".planTitle b")).to_have_text("待驗收", timeout=15000)
        click("退回重做")
        panel.get_by_label("退回理由").fill("保留年繳折扣的適用條件")
        panel.get_by_role("checkbox").check()
        click("確認退回")
        expect(panel.locator(".planStats")).to_contain_text("返工 1 / 2")
        expect(panel.locator(".planTitle b")).to_have_text("待驗收", timeout=15000)
        expect(panel.locator(".planDetail details")).to_have_count(2)
        expect(panel.locator(".planDetail")).to_contain_text("保留年繳折扣")
        page.keyboard.press("Escape")
        page.get_by_title("淺色主題").click()
        launch()
        expect(panel.locator(".planTitle b")).to_have_text("待驗收")
        panel.locator(".planLayer button").filter(has_text="定價與方案限制").click()
        shot("review")
        click("驗收計畫")
        click("確認驗收")
        expect(panel.locator(".planTitle b")).to_have_text("已驗收")
        expect(panel.get_by_text("退回重做")).to_have_count(0)
        click("新增計畫")
        panel.get_by_label("專案目標").fill("設計產品上市推廣實驗")
        click("預覽分工")
        expect(panel).to_contain_text("行銷實驗設計")
        expect(panel).to_contain_text("新增 2 名員工")

    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch19-ui-") as root:
        check(Path(root), scenario)
    print("Studio preview, DAG, scoped rework, acceptance, history and narrow layout OK")
