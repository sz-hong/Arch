"""Stage 17. Chromium to Core through the test-only CLI bridge, disposable synthetic data."""

import os
from pathlib import Path
import sys
import tempfile

from check_embeddings import fixture
from check_gateway import connect_studio
from check_storage import check
from check_studio import expect, run


def scenario(request, cli, restart):
    def project(key, title):
        p = request("project" + key, "project.create", name=title)["project_id"]
        s = request("session" + key, "session.create", project_id=p)["session_id"]
        return dict(project_id=p, session_id=s)

    project("b", "Orbit")
    a = project("a", "Pulse Analytics")
    remote = request(
        "remote",
        "profile.create",
        kind="chat_completions",
        endpoint="https://example.invalid/v1/chat/completions",
        model="synthetic",
        limits=dict(
            context_tokens=8192,
            max_output_tokens=2048,
            input_micro_per_million=1,
            output_micro_per_million=1,
            price_version="test",
        ),
    )["profile_id"]
    request("go", "system.resume", reason="test")
    request(
        "limit",
        "limits.set",
        period=request("status", "system.status")["period"],
        limit_usd_micro=0,
        max_active=1,
    )

    def publish(key, text, **kwargs):
        return request(key, "memory.publish", **a, text=text, **kwargs)["source_id"]

    publish(
        "plan", "驗收流程需記錄版本、資料量與測試時間。", visibility="company", confirm_company_share=True
    )
    publish("log", "上線前需完成儀表板與查詢紀錄的交叉比對。", visibility="project")
    fact = "查詢延遲主要來自訂單列表。建議保留複合索引，優先改善尖峰時段的讀取速度。"
    main = publish("fact", fact)
    publish(
        "proof", "壓測顯示，讀取延遲從 820 ms 降至 96 ms。", links=[dict(target_id=main, relation="supports")]
    )
    publish("note", "行動版的訂單頁面使用相同的查詢條件。", links=[dict(target_id=main, relation="related")])

    def exercise(page):
        connect_studio(page, cli)
        panel = page.locator(".mc")

        def button(label):
            return panel.get_by_role("button", name=label, exact=True)

        def open_center():
            page.locator(".bottom").get_by_text("知識與記憶", exact=True).click()

        def close():
            page.get_by_role("button", name="關閉", exact=True).click()

        def choose(text):
            panel.locator(".mcEntry").filter(has_text=text).click()
            expect(panel.locator(".mcText")).to_contain_text(text)

        def shot(name):
            if out := os.getenv("ARCH_MEMORY_SHOTS"):
                page.screenshot(path=str(Path(out) / f"{name}.png"))

        page.locator(".folder").filter(has_text="Pulse Analytics").click()
        open_center()
        choose("查詢延遲")
        button("新增關聯").click()
        panel.get_by_label("新記憶與上方來源的關係").select_option("contradicts")
        panel.get_by_label("記憶內容").fill("寫入測試變慢 18%，需重新評估索引成本。")
        button("發布記憶").click()
        expect(panel.locator(".mcText")).to_contain_text("寫入測試")
        panel.locator(".mcBranch button").click()
        expect(panel.locator(".mcText")).to_have_text(fact)
        expect(panel.locator(".mcBranch")).to_have_count(3)
        expect(panel).to_contain_text("證據衝突")
        shot("knowledge")
        for width in (720, 390):
            page.set_viewport_size({"width": width, "height": 720})
            for el in ["dialog", ".mcDetail", ".mcCanvas"]:
                assert page.locator(el).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), el
            shot("knowledge-" + str(width))
        page.set_viewport_size({"width": 1440, "height": 950})
        panel.get_by_text("來源與完整性", exact=True).click()
        expect(panel.locator("dd").first).to_have_text(main)
        panel.get_by_label("篩選範圍").select_option("project")
        expect(panel.locator(".mcEntry")).to_have_count(1)
        panel.get_by_label("篩選範圍").select_option("")
        panel.get_by_label("語意搜尋").uncheck()
        field = panel.get_by_label("搜尋記憶")
        field.fill("查詢延遲")
        field.press("Enter")
        expect(panel.locator(".mcCaption")).to_contain_text("文字搜尋")
        choose("查詢延遲")
        button("編輯").click()
        changed = "查詢延遲改善後，尖峰寫入仍需追蹤。"
        panel.get_by_label("記憶內容").fill(changed)
        button("發布新版").click()
        expect(panel.locator(".mcText")).to_have_text(changed)
        button("查看舊版").click()
        expect(panel.locator(".mcText")).to_have_text(fact)
        button("回到現行版本").click()
        button("引用到對話").click()
        close()
        expect(page.locator(".memoryChips button")).to_have_count(1)
        page.locator(".model select").select_option(remote)
        expect(page.locator(".memoryChips")).to_have_count(0)
        open_center()
        choose(changed)
        expect(button("引用到對話")).to_be_disabled()
        close()
        page.locator(".model select").select_option("mock")
        open_center()
        choose(changed)
        button("引用到對話").click()
        close()
        page.locator(".composer textarea").fill("依照現行經驗排查")
        page.get_by_title("送出訊息").click()
        expect(page.locator(".status.completed")).to_be_visible()
        expect(page.locator(".memoryChips")).to_have_count(0)
        page.get_by_text("輸入快照", exact=True).first.click()
        expect(page.locator(".snap")).to_contain_text(changed)
        open_center()
        choose(changed)
        button("撤銷").click()
        button("確認撤銷").click()
        expect(panel.locator(".mcEntry").filter(has_text=changed)).to_have_count(0)
        close()
        expect(page.locator(".snap")).to_contain_text("快照無法讀取")
        expect(page.locator(".snap")).not_to_contain_text(changed)
        page.get_by_title("淺色主題").click()
        open_center()
        button("新增記憶").click()
        panel.get_by_label("可見範圍").select_option("company")
        panel.get_by_label("記憶內容").fill("每次變更都需記錄驗收結果。")
        expect(button("發布記憶")).to_be_disabled()
        panel.get_by_label("我已去識別", exact=False).check()
        button("發布記憶").click()
        expect(panel.locator(".mcText")).to_contain_text("每次變更")
        button("模型與索引").click()
        model = panel.get_by_label("Embedding 模型")
        model.select_option("off")
        expect(button("套用設定")).to_be_disabled()
        panel.get_by_label("確認變更全公司設定").check()
        button("套用設定").click()
        expect(panel.locator(".mcStats section").first).to_contain_text("已停用")
        model.select_option(os.environ["ARCH_BGE_M3_ALT_SHA256"])
        panel.get_by_label("閒置退出秒數").fill("60")
        panel.get_by_label("確認變更全公司設定").check()
        button("套用設定").click()
        button("補建缺少的向量").click()
        expect(panel).to_contain_text("索引已齊全", timeout=15000)
        expect(panel).to_contain_text("MiB")
        shot("index")
        close()
        page.locator(".folder").filter(has_text="Orbit").click()
        open_center()
        expect(panel.locator(".mcEntry")).to_have_count(2)
        expect(panel).not_to_contain_text("寫入測試")
        choose("每次變更")
        expect(button("編輯")).to_have_count(0)
        expect(button("撤銷")).to_have_count(0)
        expect(button("新增關聯")).to_have_count(0)

    run(exercise)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch17-") as root:
        home = Path(root)
        os.environ["ARCH_EMBED_PYTHON"] = sys.executable
        for prefix in ["ARCH_BGE_M3", "ARCH_BGE_M3_ALT"]:
            folder = home / prefix
            folder.mkdir()
            os.environ[prefix + "_DIR"] = str(folder)
            os.environ[prefix + "_SHA256"] = fixture(folder, alternate=prefix.endswith("_ALT"))
        check(home, scenario)
    print("Studio memory graph, history, local attachment, revocation, sharing and model switch OK")
