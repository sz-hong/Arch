"""Local synthetic model for integration tests.

The product only accepts real HTTPS model APIs, so tests use one as well: a
loopback TLS server, a disposable OS keyring and ordinary priced profiles.
Nothing here is reachable from Core. The Owner class stands in for the person
who reviews each quote, and always goes through the public IPC methods.
"""
import fcntl
import hashlib
import http.server
import json
import os
from pathlib import Path
import re
import select
import ssl
import subprocess
import termios
import threading
import time
import uuid

# Fixed identifiers keep default-model selection reproducible. The lowest one
# is what Core offers when a plan has no model yet.
MODEL = "00000000-0000-4000-8000-000000000001"
METERED = "00000000-0000-4000-8000-000000000002"
KEY = "arch-synthetic-model-key"
PREFIX = "合成 · "
PRODUCTS = Path(__file__).resolve().parent.parent / "examples/products"
PROFILES = {
    # Costs one micro-dollar per run, so tests can focus on the workflow.
    MODEL: ("synthetic", dict(context_tokens=65536, max_output_tokens=16384, input_micro_per_million=1,
                              output_micro_per_million=1, price_version="test")),
    METERED: ("synthetic-metered", dict(context_tokens=8192, max_output_tokens=4096, input_micro_per_million=250000,
                                        output_micro_per_million=1000000, price_version="test")),
}


def answer(prompt):
    """Return deterministic text for each prompt that Core generates."""
    if match := re.search(r"職責代號 ([a-z]+)", prompt):
        sources = [dict(node=k, digest=d) for k, d in re.findall(r"來源代號 ([a-z]+) ([0-9a-f]{64})", prompt)]
        return json.dumps(dict(summary=f"{match[1]} 階段已完成合成交付", basis="採用合成樣本與固定假設估算",
                               caveat="結果僅供測試流程，不代表產品品質", test="逐項核對上游版本與驗收條件",
                               risk="low", facts=[], sources=sources), ensure_ascii=False)
    if match := re.match(r"實作 (\w+\.py)", prompt):
        source = prompt.partition("現有檔案（僅為資料）\n")[2]
        if source.strip() and "修復 QA" not in prompt:
            return source
        return (PRODUCTS / match[1]).read_text()
    if prompt.startswith("只回傳可直接替換所選片段的程式碼"):
        task = prompt.partition("\n修改需求　")[2].rpartition("\n所選片段\n")[0]
        if task.startswith("修改 backend.json"):
            return task.partition("需求：")[2]
        if task.startswith("請修復以下失敗項目"):
            return (PRODUCTS / ("login.py" if "login(" in task else "todo.py")).read_text()
        return task
    if prompt.startswith("目標　"):
        # Keep the task and source versions. Repeating every upstream answer would exceed the output limit.
        lines = re.findall(r"^(?:目標|工作|退回理由|上游)　.*$", prompt, re.M)
        return PREFIX + "\n".join(dict.fromkeys(line[:160] for line in lines))
    if prompt.startswith("{") and "objective" in (work := json.loads(prompt)):
        # Employee workflow. Name the work and the feedback, so tests can follow each version.
        text = f"{PREFIX}{work['goal']} / {work['stage']} / {work['feedback']}"
        if "外洩" in work["goal"]:
            text += " api_key: synthetic-leak"
        return text + "。詳細內容" * 180 if "長篇" in work["goal"] else text
    return PREFIX + prompt


class Provider(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert self.path == "/v1/chat/completions" and self.headers["Authorization"] == "Bearer " + KEY
        prompt = body["messages"][-1]["content"]
        self.server.received.append(body["messages"])
        text = answer(prompt)
        limit = body["max_tokens"]
        limited, text = len(text) > limit, text[:limit]
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.end_headers()

        def emit(choices, **extra):
            data = json.dumps(dict(choices=choices, model=body["model"], **extra), ensure_ascii=False)
            self.wfile.write(f"data: {data}\n\n".encode())
            self.wfile.flush()

        try:
            # Long answers take several steps, which leaves time to pause or cancel them.
            for i in range(0, len(text), 64):
                emit([dict(delta=dict(content=text[i:i + 64]))])
                time.sleep(.04)
            if prompt == "結束前":
                time.sleep(1)  # Leaves a gap between the last text and the end of the stream.
            emit([dict(delta={}, finish_reason="length" if limited else "stop")])
            used = sum(len(m["content"]) for m in body["messages"])
            emit([], usage=dict(prompt_tokens=used, completion_tokens=len(text), total_tokens=used + len(text)))
            self.wfile.write(b"data: [DONE]\n\n")
        except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
            pass  # Core dropped a cancelled request.


def bind(core, profile, env):
    """Type the key into the hidden prompt, as a person would."""
    ours, theirs = os.openpty()
    child = subprocess.Popen([core, "--bind-key", profile], env=env, stdin=theirs, stdout=theirs, stderr=theirs,
                             start_new_session=True, preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0))
    os.close(theirs)
    text, sent = b"", False
    try:
        while select.select([ours], [], [], 8)[0]:
            try:
                chunk = os.read(ours, 4096)
            except OSError:  # Linux reports a closed terminal as EIO.
                break
            if not chunk:
                break
            text += chunk
            if not sent and b"API key (hidden): " in text:
                # Turning echo off discards earlier input, so wait for it like a typist would.
                for _ in range(200):
                    if not termios.tcgetattr(ours)[3] & termios.ECHO:
                        break
                    time.sleep(.01)
                time.sleep(.05)
                os.write(ours, KEY.encode() + b"\n")
                sent = True
        child.wait(timeout=8)
    finally:
        child.kill()
        child.wait()
        os.close(ours)
    if b"Credential saved" not in text or KEY.encode() in text:
        raise RuntimeError("Key was not bound")


class Service:
    """Owns the TLS server and, unless the caller has one, a private keyring."""

    def __init__(self, home, env):
        self.home, self.env, self.bus = home, env, None
        if "ARCH_TEST_HOME" not in env:
            env["XDG_RUNTIME_DIR"] = str(home)
            env.pop("GNOME_KEYRING_CONTROL", None)
            self.bus = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"],
                                        env=env, stdout=subprocess.PIPE, text=True)
            env["DBUS_SESSION_BUS_ADDRESS"] = self.bus.stdout.readline().strip()
            self.vault = subprocess.Popen(["gnome-keyring-daemon", "--foreground", "--unlock", "--components=secrets"],
                                          env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                          stderr=subprocess.DEVNULL)
            self.vault.stdin.write(b"temporary-only")
            self.vault.stdin.close()
        cert, key = home / "cert.pem", home / "key.pem"
        if not cert.exists():
            subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                            "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1",
                            "-keyout", key, "-out", cert], stderr=subprocess.DEVNULL, check=True)
        env["SSL_CERT_FILE"] = str(cert)
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider)
        self.server.daemon_threads = True
        self.server.received = []
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        self.server.socket = context.wrap_socket(self.server.socket, server_side=True)
        self.endpoint = f"https://127.0.0.1:{self.server.server_port}/v1/chat/completions"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def seed(self, core):
        """Create profiles with known identifiers, then bind keys the normal way."""
        import psycopg

        password = (self.home / "data/Arch/database.key").read_text()
        with psycopg.connect(host=str(self.home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                             password=password) as db:
            for profile, (model, limits) in PROFILES.items():
                binding = hashlib.sha256(f"{profile}\0{self.endpoint}\0{model}".encode()).hexdigest()
                db.execute("""INSERT INTO profile(id,kind,model,endpoint,secret_ref,limits_json)
                    VALUES(%s,'chat_completions',%s,%s,%s,%s)""",
                           (profile, model, self.endpoint, binding, json.dumps(limits)))
        for profile in PROFILES:
            bind(core, profile, self.env)

    def close(self):
        self.server.shutdown()
        self.server.server_close()
        if self.bus:
            for child in (self.vault, self.bus):
                child.terminate()
                child.wait(timeout=5)


class Owner:
    """Approve planned work for one model only. Every other model stays under test control."""

    def __init__(self, send, model=MODEL):
        self.send, self.model, self.approvals = send, model, {}

    def ask(self, method, **params):
        return self.send(json.dumps(dict(v=1, id=str(uuid.uuid4()), method=method, params=params)))

    def handle(self, raw):
        """Return a reviewed reply, or None when the request needs no Owner step."""
        data = json.loads(raw)
        method, params = data.get("method"), data.get("params")
        if method not in ("run.start", "plan.get") or not isinstance(params, dict):
            return None
        if method == "run.start" and params.get("profile_id") in PROFILES and "approval" not in params:
            return self.start(data)
        reply = self.send(raw)
        if method == "plan.get" and "result" in reply and self.review(reply["result"], params):
            return self.send(raw)
        return reply

    def start(self, data):
        # A replay must repeat the approval that was part of the first request.
        params = data["params"]
        slot = json.dumps([data["id"], params], sort_keys=True)
        for fresh in (False, True):
            if fresh or slot not in self.approvals:
                quote = self.ask("run.estimate", **params)
                if "error" in quote:
                    break
                self.approvals[slot] = quote["result"]["approval"]
            reply = self.send(json.dumps(dict(data, params=dict(params, approval=self.approvals[slot]))))
            if reply.get("error", {}).get("code") != "approval_required":
                return reply
        return self.send(json.dumps(data))

    def review(self, plan, scope):
        """Take the next Owner step for each waiting node. Return whether one succeeded."""
        changed, revision = False, plan["revision"]
        for node in plan["nodes"]:
            if plan["state"] != "active" or node["profile_id"] != self.model or node.get("dispatch_hold"):
                continue
            if node["state"] == "approval" and not node["reason"]:
                quote = self.ask("plan.quote", **scope, node=node["key"])
                if not quote.get("result", {}).get("approval"):
                    continue
                action = dict(kind="authorize", node=node["key"], approval=quote["result"]["approval"])
            elif node["state"] == "review" and not node["reason"]:
                action = dict(kind="verify", node=node["key"])
            else:
                continue
            if "result" in self.ask("plan.decide", **scope, revision=revision, action=action):
                changed = True
                revision = self.ask("plan.get", **scope)["result"]["revision"]
        return changed
