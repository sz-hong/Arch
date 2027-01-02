"""First run on an empty account: reach the first task by following only what Studio shows."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import synthetic
from check_storage import CORE, check
from key_window import Display
from navigation import visit

MODEL, INPUT, OUTPUT = "synthetic-setup", "0.25", "1"


def startup_codes(env, home):
    """Studio tells a missing PostgreSQL from a broken database by these exit codes."""
    def serve(**extra):
        return subprocess.run([CORE, "--serve"], env={**env, **extra}, capture_output=True, text=True, timeout=25)

    empty = home / "no-postgres"
    empty.mkdir()
    missing = serve(ARCH_PG_BIN=str(empty))
    assert missing.returncode == 3, missing
    assert not (home / "data/Arch/postgres").exists()
    with tempfile.TemporaryDirectory(prefix="arch-broken-", dir=home) as broken:
        data = Path(broken, "data/Arch")
        data.mkdir(parents=True, mode=0o700)
        (data / "managed-v1").touch(mode=0o600)  # A company whose database directory is gone.
        failed = serve(HOME=broken, XDG_DATA_HOME=broken + "/data")
        assert failed.returncode == 4, failed
        assert (data / "managed-v1").exists()


def scenario(service, display):
    def run_ui(request, cli, restart):
        from check_gateway import connect_studio
        from check_studio import expect, run

        def exercise(page):
            fault = ["missing_postgres"]
            typed = []

            page.expose_function("testFault", lambda: fault[0])
            connect_studio(page, cli)
            page.add_init_script("""const invoke=window.__TAURI_INTERNALS__.invoke
            window.__TAURI_INTERNALS__.invoke=async(command,args)=>{
              const code=command==='core_hello'&&await testFault()
              if(code)throw code
              if(command==='quit')return testQuit()
              return invoke(command,args)
            }""")
            display.connect(page, cli, typed, shots("window"))
            page.reload()

            # A failed start explains the cause and the remedy, then recovers in place.
            main = page.locator("main.empty")
            expect(main).to_contain_text("sudo apt install git postgresql-16")
            shot(page, "connect")
            fault[0] = "database_failed"
            page.get_by_role("button", name="重新連線").last.click()
            expect(main).to_contain_text("資料庫無法啟動")
            fault[0] = ""
            page.get_by_role("button", name="重新連線").last.click()

            guide = page.get_by_role("region", name="首次設定")
            current = guide.locator("[aria-current=step]")
            expect(current).to_contain_text("設定模型")
            base = service.endpoint.removesuffix("/chat/completions")
            fields = dict(endpoint=base, model=MODEL, context="8192", max="1000", input=INPUT, output=OUTPUT)
            for name, value in fields.items():
                guide.locator(f"[name={name}]").fill(value)
            expect(guide.locator("[name=endpoint]")).to_have_value(service.endpoint)
            shot(page, "model")
            guide.get_by_text("建立模型設定", exact=True).click()

            expect(current).to_contain_text("綁定 API 金鑰")
            guide.get_by_text("檢查本機憑證", exact=True).click()
            expect(guide).to_contain_text("找不到憑證")
            shot(page, "key")
            page.reload()  # Closing Studio midway resumes at the same step.
            expect(current).to_contain_text("綁定 API 金鑰")
            expect(guide).not_to_contain_text("終端機")

            # The key is typed into a system window, and the page only learns the outcome.
            button = guide.get_by_role("button", name="綁定或更新金鑰")
            typed[:] = [(False, "typed-then-cancelled"), (True, "Escape")]
            button.click()
            expect(guide).to_contain_text("已取消")
            typed[:] = [(False, "short"), (True, "Return")]
            button.click()
            expect(guide).to_contain_text("金鑰格式不符")
            guide.get_by_text("檢查本機憑證", exact=True).click()
            expect(guide).to_contain_text("找不到憑證")
            typed[:] = [(False, synthetic.KEY), (True, "Return")]
            button.click()

            expect(current).to_contain_text("設定每月預算")
            save = guide.get_by_text("儲存並啟用任務派送", exact=True)
            guide.locator("input").fill("0.001")
            expect(save).to_be_disabled()  # Less than a single message may cost.
            guide.locator("input").fill("20")
            shot(page, "budget")
            save.click()

            expect(current).to_contain_text("建立第一個專案")
            status = request("funded", "system.status")
            assert status["budget"]["limit_usd_micro"] == 20_000_000 and not status["paused"], status
            assert status["max_active"] == 1
            guide.locator("input").fill("第一個專案")
            shot(page, "project")
            guide.get_by_role("button", name="開始第一個任務").click()

            # The first task is ready to send. Nothing leaves before the Owner confirms.
            expect(guide).to_have_count(0)
            expect(page.locator(".composer textarea")).not_to_have_value("")
            expect(page.locator(".model select option:checked")).to_contain_text(MODEL)
            shot(page, "task")
            page.get_by_title("送出訊息").click()
            expect(page.locator("dialog")).to_contain_text("確認外送")
            assert not service.server.received
            page.get_by_text("確認外送", exact=True).click()
            expect(page.locator(".response p")).to_contain_text(synthetic.PREFIX.strip())
            expect(page.locator(".status.running")).to_have_count(0)
            assert len(service.server.received) == 1
            shot(page, "answer")

            # A finished setup stays out of the way and can be reopened.
            page.reload()
            expect(page.locator(".response p")).to_contain_text(synthetic.PREFIX.strip())
            expect(guide).to_have_count(0)
            visit(page, "工作區設定")
            page.get_by_text("開啟首次設定", exact=True).click()
            expect(guide).to_contain_text("設定已完成")
            guide.get_by_text("關閉", exact=True).click()
            expect(guide).to_have_count(0)

            # A model that is no longer used leaves no key behind.
            visit(page, "模型設定")
            page.get_by_role("button", name="移除金鑰", exact=True).click()
            page.get_by_role("button", name="確認移除金鑰").click()
            expect(page.locator(".models")).to_contain_text("已移除這台電腦上的金鑰")
            profile = request("profiles", "profile.list")["items"][0]["profile_id"]
            assert not request("gone", "profile.check", profile_id=profile)["available"]
            page.get_by_role("button", name="移除金鑰", exact=True).click()
            page.get_by_role("button", name="確認移除金鑰").click()
            expect(page.locator(".models")).to_contain_text("沒有已儲存的金鑰")

            # Ending Arch asks first, then waits for Core to stop.
            quits = []
            page.expose_function("testQuit", lambda: quits.append(1))
            visit(page, "工作區設定")
            page.get_by_role("button", name="結束 Arch").click()
            expect(page.get_by_text("目前沒有進行中的任務")).to_be_visible()
            shot(page, "quit")
            assert not quits
            page.get_by_role("button", name="取消", exact=True).click()
            page.get_by_role("button", name="結束 Arch").click()
            page.get_by_role("button", name="確認結束").click()
            expect(page.get_by_text("正在停止並關閉資料庫")).to_be_visible()
            assert quits == [1]

        run(exercise)
    return run_ui


def shots(name):
    folder = os.environ.get("ARCH_SHOTS")
    return folder and f"{folder}/setup-{name}.png"


def shot(page, name):
    if path := shots(name):
        page.wait_for_timeout(300)
        page.screenshot(path=path)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use a non-root Linux account and enable assertions")
    with tempfile.TemporaryDirectory(prefix="arch-setup-") as root:
        home = Path(root)
        os.environ.update(HOME=root, XDG_DATA_HOME=root + "/data")
        service = synthetic.Service(home, os.environ)
        try:
            startup_codes(dict(os.environ), home)
            # model=False: no profile, key, budget or project exists yet.
            with Display() as display:
                check(home, scenario(service, display), model=False)
        finally:
            service.close()
    print("Fresh install to first task OK")
