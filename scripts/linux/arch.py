#!/usr/bin/env python3
"""Launcher for the unpacked Linux trial. No Python packages required."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent
CORE = ROOT / "arch-core"


def check_environment():
    if sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("請以一般使用者在 Linux 執行。")
    if not os.access("/usr/bin/git", os.X_OK):
        raise SystemExit("找不到 /usr/bin/git，請先安裝 Git。")
    pg = Path(os.environ.get("ARCH_PG_BIN", "/usr/lib/postgresql/16/bin"))
    if not pg.is_absolute() or not all(os.access(pg / tool, os.X_OK) for tool in ("initdb", "pg_ctl", "postgres")):
        raise SystemExit("請將 ARCH_PG_BIN 指向 PostgreSQL 16 的 bin 絕對路徑。")
    version = subprocess.check_output([pg / "postgres", "--version"], text=True)
    if not version.startswith("postgres (PostgreSQL) 16."):
        raise SystemExit("此測試包需使用 PostgreSQL 16。")
    os.environ["ARCH_PG_BIN"] = str(pg)


def smoke(home):
    if sys.platform != "linux":
        # The synthetic model needs a disposable Linux keyring. Elsewhere, check what the installer bundles.
        trial(home, dict(os.environ, HOME=str(home), XDG_DATA_HOME=str(home / "data")))
        return
    missing = [name for name in ("dbus-daemon", "gnome-keyring-daemon", "openssl") if not shutil.which(name)]
    if missing:
        raise SystemExit("自測需要 " + "、".join(missing) + "，請先安裝。開啟 Studio 不受影響。")
    import synthetic

    env = {k: v for k, v in os.environ.items() if k not in ("XDG_RUNTIME_DIR", "ARCH_TEST_HOME")}
    env.update(HOME=str(home), XDG_DATA_HOME=str(home / "data"))
    service = synthetic.Service(home, env)
    try:
        trial(home, env, service, synthetic)
    finally:
        service.close()


def trial(home, env, service=None, synthetic=None):

    def cli(mode, payload=None):
        return subprocess.run([CORE, mode], env=env, input=payload, text=True,
                              capture_output=True, timeout=15)

    def send(raw):
        result = cli("--request", raw)
        result.check_returncode()
        return json.loads(result.stdout)

    owner = None

    def request(method, **params):
        key = str(time.monotonic_ns())
        raw = json.dumps(dict(v=1, id=key, method=method, params=params))
        reply = (owner and owner.handle(raw)) or send(raw)
        if reply.get("id") != key or "result" not in reply:
            raise RuntimeError(method + " " + reply.get("error", {}).get("code", "invalid_reply"))
        return reply["result"]

    child = subprocess.Popen([CORE, "--serve"], env=env, stdin=subprocess.DEVNULL)
    connected = False
    try:
        for _ in range(300):
            if child.poll() is not None:
                raise RuntimeError("Core 啟動失敗")
            if cli("--connect").returncode == 0:
                connected = True
                break
            time.sleep(0.1)
        if not connected:
            raise TimeoutError("Core 啟動逾時")
        if service:
            model, limits = synthetic.PROFILES[synthetic.MODEL]
            profile = request("profile.create", kind="chat_completions", endpoint=service.endpoint,
                              model=model, limits=limits)["profile_id"]
            synthetic.bind(CORE, profile, env)
            owner = synthetic.Owner(send, profile)
        project = request("project.create", name="Arch Trial")["project_id"]
        request("deployment.confirm", project_id=project, head="", previous="",
                targets=dict(environment="staging", frontend="Cloudflare Pages", mobile="none",
                             backend="Render Web Service", database="Render Postgres", model="none"),
                roadmap=dict(major=1, priority="訂單管理", acceptance="下單與權限隔離", next_goal="擴充通路"))
        request("session.create", project_id=project)
        shop = (ROOT / "shop.json").read_text(encoding="utf-8")
        if not service:
            head = request("workspace.save", project_id=project, head="", path="shop.json", content=shop)["oid"]
            if request("workspace.status", project_id=project)["head"] != head:
                raise RuntimeError("專案版本與儲存結果不符")
            print("Core、PostgreSQL 與專案 Git 通過。此平台的自測不含模型、金鑰與任務流程。")
            return
        request("system.resume", reason="合成環境自測")
        request("limits.set", period=request("system.status")["period"], max_active=1, limit_usd_micro=100000)
        goal = dict(project_id=project, goal="建立訂單管理系統", deliverable="orders")
        draft = request("plan.preview", **goal)
        plan = request("plan.create", request=goal, preview_hash=draft["preview_hash"])
        ref = dict(project_id=project, plan_id=plan["plan_id"])
        for _ in range(200):
            team = request("plan.get", **ref)
            if team["state"] == "review":
                break
            time.sleep(0.1)
        if team["state"] != "review" or len(team["nodes"]) != 5 or any(
                node["state"] != "verified" for node in team["nodes"]):
            raise RuntimeError("五個團隊節點尚未全部完成")
        head = request("workspace.save", project_id=project, head="", path="shop.json",
                       content=shop)["oid"]
        report = request("orders.check", **ref, revision=team["revision"], head=head)
        proof = request("plan.get", **ref)["delivery"]
        if (report["passed"] is not True or len(report["tests"]) != 9 or not proof.get("approval")
                or proof["head"] != head or proof["checks"][0]["report_id"] != report["report_id"]):
            raise RuntimeError("訂單驗收證據不完整")
        print("Core、Git、PostgreSQL、五個合成模型節點及九項訂單測試通過。")
        print("僅限本機合成端點與資料，未呼叫付費 API、未代替 Owner 驗收或執行雲端部署。")
    finally:
        if connected and child.poll() is None:
            cli("--stop").check_returncode()
        child.wait(timeout=25)
        if child.returncode:
            raise RuntimeError("Core 結束異常")


def main():
    parser = argparse.ArgumentParser(description="Arch Linux 整合測試版")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--self-test", action="store_true", help="在暫存目錄建立獨立測試公司")
    mode.add_argument("--studio", action="store_true", help="開啟桌面版，將使用本帳號的 Arch 資料")
    mode.add_argument("--stop", action="store_true", help="停止本帳號的 Core")
    args = parser.parse_args()
    if args.stop:
        os.execv(CORE, [str(CORE), "--stop"])
    check_environment()
    if args.self_test:
        with tempfile.TemporaryDirectory(prefix="arch-") as folder:
            smoke(Path(folder))
    else:
        if not (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")):
            raise SystemExit("Studio 需要 Linux 桌面環境。可在終端執行 --self-test。")
        binary = ROOT / "arch-desktop"
        os.execv(binary, [str(binary)])


if __name__ == "__main__":
    main()
