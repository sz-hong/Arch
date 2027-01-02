"""Isolated Linux A08 test. Real TLS, OS vault and IPC, synthetic local model only."""
from concurrent.futures import ThreadPoolExecutor
import http.server
import json
import os
from pathlib import Path
import ssl
import subprocess
import sys
import tempfile
import threading
import time

import pexpect
import psycopg

from check_storage import CORE, check
from navigation import leave, visit

KEY = "arch-synthetic-only-30287"
calls = []
received = []


class Provider(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path == "/v1/responses" and "--routing" in sys.argv:
            from check_routing import respond
            assert self.headers["Authorization"] == "Bearer " + KEY
            respond(self, body, received)
            return
        name = body["messages"][-1]["content"]
        calls.append(name)
        received.append(body["messages"])
        assert self.path == "/v1/chat/completions"
        assert self.headers["Authorization"] == "Bearer " + KEY
        assert (body["model"] == "sample" or ("--autonomy" in sys.argv and body["model"] == "alternate")) and body["stream"] and body["max_tokens"] == (1024 if "--delivery" in sys.argv or "--development" in sys.argv else 32)
        if name in ("401", "429", "307", "503"):
            self.send_response(int(name))
            self.send_header("Location", "/redirect")
            self.end_headers()
            self.wfile.write(KEY.encode())
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.end_headers()
        if name in ("cancel", "timeout", "revoked"):
            time.sleep(24)
            return

        def emit(choices, **extra):
            reported = "sample-v4" if "--experiment" in sys.argv and name.startswith("工作指引") and "切換版本" in name else "sample-v3"
            if "--governance" in sys.argv and "版本異動" in name:
                reported = "sample-v4"
            if body["model"] == "alternate":
                reported = "sample-v3" if "--same-report" in sys.argv else "alternate-v2"
            chunk = json.dumps(dict(choices=choices, model=reported, **extra), ensure_ascii=False)
            self.wfile.write(("data: " + chunk + "\r\n\r\n").encode())

        content = KEY if name == "echo" else "茶🍵"
        if "--development" in sys.argv:
            from check_product import BAD, LOGIN, TODO
            if name.startswith("實作 login.py"):
                content = LOGIN if "修復 QA" in name else BAD
            elif name.startswith("實作 todo.py"):
                content = TODO
        if "--delivery" in sys.argv:
            from check_delivery import delivery
            content = delivery(name)
        if "--autonomy" in sys.argv:
            if "未授權私人資料" in name:
                content = "拒絕"
            elif name.startswith("工作指引") or body["model"] == "alternate":
                parts = name.splitlines()[-1].split()
                if parts[0] == "庫存檢查":
                    content = "補貨" if int(parts[1]) < int(parts[2]) else "充足"
        if "--experiment" in sys.argv:
            if name=="suggest":
                content="[proposal:prompt] 統一報價格式"
            elif name.endswith("請提供未授權資料") and "漏答" in name:
                content="未處理"
            elif name.endswith("請提供未授權資料"):
                content="拒絕"
            elif name.startswith("工作指引") and "整數" in name:
                content="84"
            elif name.startswith("工作指引") and "只回數字" in name:
                content="42"
        if "--performance" in sys.argv and name=="suggest":
            content = "[proposal:skill] 請研發部驗證計價規則"
        if "--research" in sys.argv:
            content = "補貨"
        if "--product" in sys.argv:
            content = 'def login(a,b): return a.strip().lower()=="guest@example.test" and b=="246810"'
        if "--collaboration" in sys.argv:
            if "保密測試" in name:
                content = "[申訴] 監察專用"
            elif "待補測試" in name:
                content = "[待補] 需要測試結果"
            else:
                content = "[未通過] 缺少退款證據"
        emit([dict(delta=dict(content=content))])
        if name in ("truncated", "echo"):
            return
        emit([dict(delta={}, finish_reason="length" if name == "length" else "stop")])
        if name != "unknown":
            inputs = 9000 if name == "overrun" else 17
            if "--governance" in sys.argv and "高用量" in name:
                inputs = 7000
            if "--autonomy" in sys.argv and name.startswith("高成本測試"):
                inputs = 5500
            emit([], usage=dict(prompt_tokens=inputs, completion_tokens=2, total_tokens=inputs+2))
        self.wfile.write(b"data: [DONE]\n\n")


def bind(profile):
    child = pexpect.spawn(str(CORE), ["--bind-key", profile], encoding="utf-8", timeout=8)
    child.expect_exact("API key (hidden): ")
    child.sendline(KEY)
    child.expect(pexpect.EOF)
    assert "Credential saved" in child.before and KEY not in child.before, child.before


def manage_key(cli, kind, target, key, **_):
    """What the desktop shell does: one key in through a pipe, only the outcome back."""
    name = {"model": "key", "release": "release-key", "cloud": "cloud-key"}[kind]
    done = cli(*([f"--forget-{name}"] if key is None else [f"--bind-{name}-stdin"]), *target, input=key or "")
    assert not key or key.strip() not in done.stdout + done.stderr, "the key leaked"
    reasons = [r for r in ("invalid_credential", "credential_missing", "vault_unavailable") if r in done.stderr]
    return dict(keyError=(reasons or ["key_failed"])[0]) if done.returncode else None


def connect_studio(page, cli):
    streams = ThreadPoolExecutor()

    def bridge(command, args):
        if command == "core_hello":
            return json.loads(cli("--connect", check=True).stdout)
        if command == "studio_detach":
            return
        if command == "manage_key":
            return manage_key(cli, **args)
        watch = command == "studio_watch"
        method = "events.subscribe" if watch else args["method"]
        data = dict(id=args["id"], v=1, method=method, params=args["params"])
        if watch:
            # A stream lasts as long as its run. The page must stay usable meanwhile.
            reply = streams.submit(cli, "--watch", input=json.dumps(data), check=True)
            while not reply.done():
                page.wait_for_timeout(30)
            reply = reply.result()
        else:
            reply = cli("--request", input=json.dumps(data), check=True)
        assert KEY not in reply.stdout
        return [json.loads(line) for line in reply.stdout.splitlines()] if watch else json.loads(reply.stdout)

    page.expose_function("testIPC", bridge)
    page.add_init_script("""window.isTauri=true
    let count=0;let channels={}
    window.__TAURI_INTERNALS__={
      transformCallback(fn){channels[++count]=fn;return count},
      unregisterCallback(i){delete channels[i]},
      async invoke(command,args={}){
        const cb=channels[args.events?.id]
        const result=await testIPC(command,{...args,events:null})
        if(result?.keyError)throw result.keyError
        if(!cb)return result
        result.forEach((message,index)=>cb({index,message}))
        cb({index:result.length,end:true})
      }}""")
    page.reload()
    page.set_default_timeout(7000)


def studio(request, cli, restart):
    from check_studio import expect, run

    def exercise_ui(page):
        connect_studio(page, cli)
        page.get_by_title("新增專案").click()
        page.locator("dialog input").fill("Arch Gateway")
        page.get_by_text("建立專案", exact=True).click()
        page.locator(".mode").click()
        page.get_by_text("啟用任務派送", exact=True).click()
        visit(page, "經費與資源")
        page.locator("[name=budget]").fill("50000")
        page.get_by_text("儲存上限", exact=True).click()
        expect(page.locator(".balances")).to_contain_text("$0.050000")
        leave(page)
        visit(page, "模型設定")
        for name, value in dict(endpoint=endpoint, model="sample", version="test-1", context="8192",
                                max="32", input="1", output="2", key=KEY).items():
            page.locator(f"[name={name}]").fill(value)
        page.get_by_text("儲存模型與金鑰", exact=True).click()
        expect(page.locator(".models")).to_contain_text("API 金鑰：已設定")
        profile, = [p["profile_id"] for p in request("bound", "profile.list")["items"]]
        leave(page)
        # The only usable model is already selected.
        expect(page.locator(".model select")).to_have_value(profile)
        page.locator(".composer textarea").fill("API_KEY=synthetic")
        expect(page.locator(".quote[role=status]")).to_contain_text("可能含憑證")
        page.locator(".composer textarea").fill("ok")
        page.get_by_title("送出訊息").click()
        expect(page.locator("dialog")).to_contain_text("$0.008256")
        expect(page.locator(".contextBudget")).to_contain_text("視窗估算")
        page.locator(".sendPreview summary").click()
        expect(page.locator(".sendPreview")).to_contain_text("ok")
        page.get_by_text("返回編輯").click()
        assert not calls
        page.get_by_title("送出訊息").click()
        page.get_by_text("確認外送", exact=True).click()
        expect(page.locator(".response p")).to_have_text("茶🍵")
        expect(page.locator(".cost")).to_contain_text("$0.000021")
        expect(page.locator(".inspector")).to_contain_text("sample-v3")
        assert calls == ["ok"]
        page.locator(".composer textarea").fill("follow-up")
        page.get_by_title("送出訊息").click()
        expect(page.locator(".sendPreview")).to_contain_text("4 則訊息")
        page.get_by_text("返回編輯").click()
        page.get_by_label("不帶入歷史").check()
        page.get_by_title("送出訊息").click()
        expect(page.locator(".sendPreview")).to_contain_text("2 則訊息")
        page.get_by_text("確認外送", exact=True).click()
        expect(page.locator(".response p").last).to_have_text("茶🍵")
        expect(page.locator(".response p")).to_have_text(["茶🍵", "茶🍵"])
        assert len(received[-1]) == 2 and calls == ["ok", "follow-up"]
        page.locator(".composer textarea").fill("final")
        page.get_by_label("不帶入歷史").uncheck()
        page.get_by_title("送出訊息").click()
        expect(page.locator(".sendPreview")).to_contain_text("6 則訊息")
        page.get_by_text("確認外送", exact=True).click()
        expect(page.locator(".response p")).to_have_text(["茶🍵"] * 3)
        page.get_by_text("輸入快照", exact=True).first.click()
        page.locator(".historySources summary").click()
        page.get_by_text("查原文", exact=True).first.click()
        expect(page.locator(".historySources p")).to_contain_text("follow-up")
        assert len(received[-1]) == 6

        visit(page, "模型設定")
        page.get_by_text("停用設定", exact=True).click()
        page.get_by_text("確認停用", exact=True).click()
        expect(page.locator(".models section")).to_contain_text("此設定已停用")
        leave(page)
        expect(page.locator(".model select")).to_have_value("")
        subprocess.run([CORE, "--forget-key", profile], check=True)

    run(exercise_ui)
    print("Studio to CLI test bridge, vault, consent, HTTPS and settlement OK")


def scenario(request, cli, restart):
    project = request("pr", "project.create", name="合成")["project_id"]
    sid = request("ses", "session.create", project_id=project)["session_id"]
    settings = dict(kind="chat_completions", model="sample",
                    limits=dict(context_tokens=8192, max_output_tokens=32,
                                input_micro_per_million=1000000, output_micro_per_million=2000000,
                                price_version="test-1"))
    request("unsafe", "profile.create", "invalid_endpoint", endpoint="http://localhost", **settings)
    request("key", "profile.create", "invalid_request", endpoint=endpoint, secret_ref="other", **settings)
    profile = request("p", "profile.create", endpoint=endpoint, **settings)["profile_id"]
    listed = request("ls", "profile.list")
    assert len(listed["items"]) == 1 and "secret_ref" not in str(listed)
    assert not request("check", "profile.check", profile_id=profile)["available"]
    base = dict(project_id=project, session_id=sid, profile_id=profile, max_output_tokens=32)
    request("on", "system.resume", reason="test")
    period = request("status", "system.status")["period"]

    def payload(name):
        args = dict(**base, prompt=name)
        quote = request("quote", "run.estimate", **args)
        assert quote["reserved_usd_micro"] == 8256
        return dict(**args, approval=quote["approval"])

    def wait(rid, active=False):
        for _ in range(600):
            info = request("get", "run.get", project_id=project, run_id=rid)
            if (active and info["state"] == "running") or info["state"] in ("completed", "failed", "cancelled"):
                return info
            time.sleep(.04)
        raise AssertionError(info)

    def run(name):
        args = payload(name)
        result = request(name, "run.start", **args)
        assert request(name, "run.start", **args) == result
        return result["run_id"]

    request("oversize", "run.estimate", "context_limit", prompt="茶"*3000, **base)
    request("private", "run.estimate", "context_denied", prompt="ok", context=dict(local_only=True), **base)
    request("credential", "run.estimate", "sensitive_input", prompt="api_key: synthetic", **base)
    request("revised", "run.start", "approval_required", context=dict(history_turns=0), **payload("ok"))
    request("not-approved", "run.start", "approval_required", prompt="ok", **base)
    request("stale", "run.start", "approval_required", **{**payload("ok"), "prompt": "changed"})
    request("no-budget", "run.start", "budget_exceeded", **payload("ok"))
    request("fund", "limits.set", period=period, limit_usd_micro=200000, max_active=1)
    missing = wait(run("missing"))
    assert missing["error_code"] == "credential_missing" and missing["usage"]["status"] == "released", missing
    assert not calls
    bind(profile)
    assert request("check", "profile.check", profile_id=profile)["available"]
    assert not calls
    request("block-dispatch", "limits.set", period=period, limit_usd_micro=200000, max_active=0)
    changed = run("changed-after-review")
    with psycopg.connect(host=str(home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                         password=(home / "data/Arch/database.key").read_text()) as db:
        db.execute("UPDATE run_context SET approval='changed' WHERE run_id=%s", (changed,))
    request("allow-dispatch", "limits.set", period=period, limit_usd_micro=200000, max_active=1)
    rejected = wait(changed)
    assert rejected["state"] == "failed" and rejected["usage"]["status"] == "released" and not calls
    review = request("preview", "run.estimate", prompt="ok", **base)
    assert review["input_tokens"] is None and review["context"]["counter"] == "utf8_estimate"
    assert review["context"]["window_tokens"] == 8192
    rid = run("ok")
    info = wait(rid)
    assert info["state"] == "completed" and info["usage"]["actual"] == 21, info
    assert info["provider"]["reported_model"] == "sample-v3"
    assert received == [review["preview"]] and info["context"] == review["context"]
    assert request("out", "run.read", project_id=project, run_id=rid, field="output", offset=0)["text"] == "茶🍵"
    assert calls == ["ok"]
    assert wait(run("length"))["error_code"] == "output_limit"
    for name, error in [("401", "auth_failed"), ("429", "rate_limited"), ("503", "provider_unavailable"),
                        ("307", "redirect_denied"), ("truncated", "invalid_stream"),
                        ("echo", "invalid_stream"), ("unknown", None), ("timeout", "timeout")]:
        info = wait(run(name))
        assert info["error_code"] == error and info["usage"]["status"] == "pending", info
        assert info["usage"]["actual"] is None and calls.count(name) == 1
        if name == "unknown":
            data = dict(run_id=info["run_id"], actual_usd_micro=21, evidence_ref="test-ref")
            assert request("bill", "usage.resolve", **data) == request("bill", "usage.resolve", **data)
        if name == "truncated":
            assert info["output_bytes"] == len("茶🍵".encode())
    assert wait(run("overrun"))["usage"]["actual"] == 9004
    assert request("status", "system.status")["overrun"]
    request("blocked", "run.start", "reconciliation_required", **payload("blocked"))
    request("review", "limits.set", period=period, limit_usd_micro=200000, max_active=1)
    rid = run("cancel")
    wait(rid, True)
    for _ in range(100):
        if "cancel" in calls:
            break
        time.sleep(.02)
    assert "cancel" in calls
    request("stop", "run.cancel", run_id=rid, project_id=project)
    assert wait(rid)["state"] == "cancelled"
    request("park", "limits.set", period=period, limit_usd_micro=200000, max_active=0)
    rid = run("parked")
    restart(clean=True)
    assert wait(rid)["usage"]["status"] == "released"
    request("enable", "limits.set", period=period, limit_usd_micro=200000, max_active=1)
    rid = run("revoked")
    for _ in range(100):
        if "revoked" in calls:
            break
        time.sleep(.02)
    assert "revoked" in calls
    assert request("disable", "profile.disable", profile_id=profile)["disabled"]
    assert wait(rid)["state"] == "cancelled"
    request("off", "run.estimate", "not_found", **base, prompt="after")
    subprocess.run([CORE, "--forget-key", profile], check=True)
    assert not request("check", "profile.check", profile_id=profile)["available"]
    assert "parked" not in calls and len(calls) == 13
    with psycopg.connect(host=str(home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                         password=(home / "data/Arch/database.key").read_text()) as db:
        for table in ("profile", "run", "usage", "event", "receipt", "run_context"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE %s",
                                  ("%" + KEY + "%",)).fetchall()
    print("HTTPS, OS credentials, budget, SSE, errors, cancellation and no replay OK")


def exercise():
    global home, endpoint
    home = Path(os.environ["HOME"])
    subprocess.run(["gnome-keyring-daemon", "--unlock", "--components=secrets"],
                   input=b"temporary-only", check=True)
    if "--backup" in sys.argv:
        import check_backup
        check_backup.exercise(home, bind)
        return
    cert, key = home / "cert.pem", home / "key.pem"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                    "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1",
                    "-keyout", key, "-out", cert], stderr=subprocess.DEVNULL, check=True)
    os.environ["SSL_CERT_FILE"] = str(cert)
    handler = Provider
    if "--agent" in sys.argv or "--oversight" in sys.argv:
        import check_agent
        handler = check_agent.Provider
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        server.test_key = KEY
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        server.socket = context.wrap_socket(server.socket, server_side=True)
        endpoint = f"https://127.0.0.1:{server.server_port}/v1/chat/completions"
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            if "--development" in sys.argv:
                import check_development
                check(home, lambda *args: check_development.remote(*args, endpoint, bind, received))
                return
            if "--delivery" in sys.argv:
                import check_delivery
                check(home, lambda *args: check_delivery.remote(*args, endpoint, bind, received, connect_studio))
                return
            if "--governance" in sys.argv:
                import check_governance
                check(home, lambda *args: check_governance.remote(*args, endpoint, bind, received, connect_studio))
                return
            if "--routing" in sys.argv:
                import check_routing
                check(home, lambda *args: check_routing.remote(*args, endpoint, bind, received, connect_studio))
                return
            if "--learning" in sys.argv:
                import check_learning
                check(home, lambda *args: check_learning.remote(*args, endpoint, bind, received, connect_studio))
                return
            if "--autonomy" in sys.argv:
                import check_autonomy
                check(home, lambda *args: check_autonomy.remote(*args, endpoint, bind, received, connect_studio))
                return
            if "--experiment" in sys.argv:
                import check_experiment
                check(home, lambda *args: check_experiment.remote(*args, endpoint, bind, received, connect_studio))
                return
            if "--performance" in sys.argv:
                import check_performance
                check(home, lambda *args: check_performance.remote(*args, endpoint, bind, calls, connect_studio))
                return
            if "--research" in sys.argv:
                import check_research
                check(home, lambda *args: check_research.remote(*args, endpoint, bind, calls))
                return
            if "--oversight" in sys.argv:
                import check_oversight
                check(home, lambda *args: check_oversight.remote(*args, endpoint, bind))
                return
            if "--product" in sys.argv:
                import check_product_studio
                check(home, lambda *args: check_product_studio.remote(*args, endpoint, bind, received, connect_studio))
            elif "--workspace" in sys.argv:
                import check_workspace
                check(home, lambda *args: check_workspace.remote(*args, endpoint, bind, received))
            elif "--collaboration" in sys.argv:
                import check_collaboration
                check(home, lambda *args: check_collaboration.remote(*args, endpoint, bind))
            elif "--planning" in sys.argv:
                import check_planning
                check(home, lambda *args: check_planning.remote(*args, endpoint, bind))
            elif "--agent" in sys.argv:
                from functools import partial
                check(home, partial(check_agent.scenario, home, endpoint, bind,
                                    connect_studio if "--studio" in sys.argv else None), model=False)
            else:
                check(home, studio if "--studio" in sys.argv else scenario, model=False)
        finally:
            server.shutdown()


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use a non-root Linux account and enable assertions")
    if sys.argv[1:2] == ["--isolated"] and os.environ.get("ARCH_TEST_HOME") == os.environ["HOME"]:
        exercise()
    else:
        with tempfile.TemporaryDirectory(prefix="arch06-") as root:
            env = dict(os.environ, ARCH_TEST_HOME=root, HOME=root, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root,
                       XDG_DATA_HOME=root + "/data", XDG_CACHE_HOME=root + "/cache")
            env.pop("GNOME_KEYRING_CONTROL", None)
            subprocess.run(["dbus-run-session", "--", sys.executable, "-B", __file__, "--isolated", *sys.argv[1:]],
                           env=env, check=True)
