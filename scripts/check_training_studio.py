"""Production Studio build backed by the test bridge and a real, disposable Core."""
import os
from pathlib import Path
import sys
import tempfile

from check_gateway import connect_studio
from check_storage import check
from check_studio import expect, run
from check_training import org, prepare, roster
from navigation import visit


def scenario(request, cli, restart):
    q, _, office, _ = prepare(request)
    dept = office["department_id"]
    for name in ("Iris", "Sky"):
        org(request, "hire-"+name, "hire", department_id=dept, name=name,
            placement=dict(project_id=q["project_id"]))

    def exercise(page):
        connect_studio(page, cli)
        page.set_default_timeout(6000)
        panel = page.locator(".panel:not([hidden]) .rd")
        tab = panel.locator(".rdTraining")

        def click(text):
            panel.get_by_role("button", name=text, exact=True).click()

        def decide(text):
            click(text)
            expect(panel.get_by_role("button", name="確認"+text)).to_be_disabled()
            panel.locator("textarea").fill("限同行銷專案，依合成案例核定")
            click("確認"+text)
            expect(tab).to_be_visible()
            expect(panel.get_by_title("重新整理培訓")).to_be_enabled()
            expect(panel.get_by_role("alert")).to_have_count(0)

        def shot(name):
            if path := os.getenv("ARCH_TRAINING_SHOTS"):
                page.screenshot(animations="disabled", path=str(Path(path) / f"{name}.png"))

        visit(page, "研發與能力資產")
        click("部門培訓")
        panel.get_by_label("培訓部門").select_option(value=dept)
        decide("發布至部門")
        for name in ("Hazel", "Iris", "Sky"):
            roster(request, q, dept, name, "passed")
        panel.get_by_title("重新整理培訓").click()
        expect(tab).to_contain_text("3 待授權")
        expect(tab).to_contain_text("獨立案例 3 / 3")
        tab.get_by_text("Iris", exact=True).click()
        shot("training")
        decide("核准使用")
        tab.get_by_label("成員能力輸入").fill("報價月均 USD 960 年繳")
        click("以此派任執行")
        expect(tab.locator("output")).to_have_text("USD 80.00 / 月（年繳）")
        expect(tab).to_contain_text("本次授權已執行 1 次")
        shot("handover")
        tab.get_by_text("Sky", exact=True).click()
        expect(tab.locator("output")).to_have_count(0)
        expect(tab.get_by_label("成員能力輸入")).to_have_count(0)
        tab.get_by_text("Iris", exact=True).click()
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=740))
            for sel in (".page", ".panel:not([hidden]) .rd", ".panel:not([hidden]) .rdBody", ".rdTraining", ".rdRoster"):
                assert page.locator(sel).evaluate("el=>el.scrollWidth<=el.clientWidth"), sel
        page.set_viewport_size(dict(width=1440, height=950))
        decide("撤銷授權")
        expect(tab).to_contain_text("重新考核")
        decide("重新考核")
        roster(request, q, dept, "Iris", "passed")
        decide("撤回課程")
        expect(tab.locator(".rdRoster")).to_have_count(0)
        tab.locator("summary").click()
        expect(tab.locator("details")).to_contain_text("已撤回")
    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch25-ui-") as home:
        check(Path(home), scenario)
    print("Studio publication, score, grant, local use, re-test, withdrawal and narrow layouts OK")
