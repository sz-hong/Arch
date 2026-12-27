"""Stage 11. Run the real stdio gateway and an isolated Core against a loopback fixture."""
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import platform
import select
import subprocess
import tempfile
import threading
import time

import psycopg
from check_storage import CORE, check

VERSION = "2025-06-18"
ARGS = dict(input_tokens=80, output_tokens=50, input_micro_per_million=250000,
            output_micro_per_million=1000000)


def scenario(home, request, cli, restart):
    def scope(key):
        pid = request("p"+key, "project.create", name=key)["project_id"]
        sid = request("s"+key, "session.create", project_id=pid)["session_id"]
        return dict(project_id=pid, session_id=sid)

    a, b = scope("A"), scope("B")
    grant = dict(**a, capability="cost.quote", version="1.0.0")
    gid = request("g", "tool.grant", **grant, ttl_seconds=300)["grant_id"]
    base = dict(**a, grant_id=gid)
    client = dict(transport="client_stdio")
    server = dict(transport="server_stdio")
    request("cross", "mcp.register", "mcp_denied", **b, grant_id=gid, channel=client)
    for channel in (dict(transport="client_http", port=80), dict(**client, command="sh"),
                    dict(transport="client_http", port=8080, host="example.org")):
        request("bad", "mcp.register", "invalid_request", **base, channel=channel)
    snapshot = request("snap", "tool.grant", **a, capability="workspace.read", version="1.0.0",
                       ttl_seconds=60, snapshot="Private text")
    request("snap-mcp", "mcp.register", "mcp_denied", **a, grant_id=snapshot["grant_id"], channel=server)
    imported = request("in", "mcp.register", **base, channel=client)
    exported = request("out", "mcp.register", **base, channel=server)
    cid, sid = imported["mcp_id"], exported["mcp_id"]
    assert not request("paused", "mcp.list", **a)["items"]
    request("paused", "mcp.describe", "mcp_denied", mcp_id=sid)
    period = request("status", "system.status")["period"]
    request("limits", "limits.set", period=period, limit_usd_micro=0, max_active=1)
    request("resume", "system.resume", reason="test")
    assert not request("other", "mcp.list", **b)["items"]
    request("other", "mcp.list", "cursor_expired", **b, cursor=cid)
    items = request("list", "mcp.list", **a)["items"]
    assert len(items) == 2 and all("tool" not in item for item in items)
    desc = request("info", "mcp.describe", mcp_id=cid)
    assert desc["interface_sha256"] == exported["interface_sha256"]
    assert desc["tool"]["name"] == "cost.quote"
    quote = dict(**grant, grant_id=gid, args=ARGS)
    invoke = dict(**quote, mcp_client_id=cid)
    assert cli("--mcp-serve", cid, input="").returncode != 0
    other_grant = request("g2", "tool.grant", **grant, ttl_seconds=300)["grant_id"]
    request("wrong-grant", "tool.invoke", "mcp_denied", **dict(invoke, grant_id=other_grant))
    request("wrong-project", "tool.invoke", "tool_denied", **dict(invoke, **b))
    request("null", "tool.invoke", "invalid_request", **quote, mcp_client_id=None)
    request("wrong", "tool.invoke", "mcp_denied", **quote, mcp_server_id=cid)
    request("wrong2", "tool.invoke", "mcp_denied", **quote, mcp_client_id=sid)
    request("mix", "tool.invoke", "mcp_denied", **invoke, mcp_server_id=sid)
    request("badarg", "tool.invoke", "invalid_request", **{**invoke, "args": dict(**ARGS, role="owner")})
    receipt = request("client", "tool.invoke", **invoke)
    assert receipt["quoted_usd_micro"] == 70 and receipt["cost_usd_micro"] == 0
    assert receipt["mcp_id"] == cid and not receipt["sandbox"]["network"]
    restart()
    assert request("client", "tool.invoke", **invoke) == receipt
    request("client", "tool.invoke", "id_conflict", **quote)
    request("wrong-disable", "mcp.disable", "not_found", **b, mcp_id=cid)
    request("off", "mcp.disable", **a, mcp_id=cid)
    request("client", "tool.invoke", "mcp_denied", **invoke)
    assert request("native", "tool.invoke", **quote)["quoted_usd_micro"] == 70
    assert cli("--mcp-serve", cid, input="").returncode != 0

    assert cli("--mcp-serve", sid, input="x"*16385).returncode != 0
    env = dict(os.environ, HOME=str(home), XDG_DATA_HOME=str(home / "data"))
    proc = subprocess.Popen([CORE, "--mcp-serve", sid], env=env, stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, text=True)

    def send(method, params=None, ident=1):
        msg = dict(jsonrpc="2.0", method=method)
        if ident is not None:
            msg["id"] = ident
        if params is not None:
            msg["params"] = params
        print(json.dumps(msg), file=proc.stdin, flush=True)
        if ident is not None:
            assert select.select([proc.stdout], [], [], 4)[0], "stdio timeout"
            data = proc.stdout.readline()
            assert all(hidden not in data for hidden in (sid, gid, a["project_id"], "agent_id", "Private text"))
            reply = json.loads(data)
            assert reply["id"] == ident and reply["jsonrpc"] == "2.0"
            return reply

    try:
        assert send("tools/list")["error"]["code"] == -32002
        init = send("initialize", dict(protocolVersion=VERSION, clientInfo=dict(name="test", version="1"),
                                      capabilities={}))["result"]
        assert init["protocolVersion"] == VERSION
        assert send("tools/list")["error"]["code"] == -32002
        send("notifications/initialized", ident=None)
        assert send("tools/list")["result"]["tools"] == [desc["tool"]]
        assert send("system.pause")["error"]["code"] == -32601
        assert send("tools/call", dict(name="workspace.read", arguments={}))["error"]["code"] == -32602
        for values in (dict(ARGS, input_tokens=-1), dict(ARGS, project_id="p"), dict(ARGS, output_tokens=True)):
            assert send("tools/call", dict(name="cost.quote", arguments=values))["error"]["code"] == -32602
        call = dict(name="cost.quote", arguments=ARGS)
        result = send("tools/call", call, ident="client")["result"]
        assert result["structuredContent"] == dict(quoted_usd_micro=70) and not result["isError"]
        audit = request("audit", "tool.history", **a)["items"]
        assert audit[0]["data"]["mcp_id"] == sid and audit[0]["data"]["destination"] == "mcp_stdio"
        request("pause", "system.pause", reason="test")
        assert send("tools/list")["result"]["tools"] == []
        request("again", "system.resume", reason="test")
        assert send("tools/list")["result"]["tools"] == [desc["tool"]]
        request("off2", "mcp.disable", **a, mcp_id=sid)
        assert send("tools/list")["result"]["tools"] == []
        assert send("tools/call", call)["result"]["isError"]
        denied = request("audit", "tool.history", **a)["items"][0]
        assert denied["event"] == "tool.denied" and denied["data"]["mcp_id"] == sid
    finally:
        proc.stdin.close()
        proc.wait(timeout=4)
    assert proc.returncode == 0

    ready, release = threading.Event(), threading.Event()
    methods = []
    mode = "good"

    class Fixture(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_POST(self):
            body = self.rfile.read(int(self.headers["Content-Length"]))
            msg = json.loads(body)
            assert self.path == "/mcp" and "Authorization" not in self.headers
            assert "text/event-stream" in self.headers["Accept"]
            method = msg["method"]
            methods.append(method)
            if method != "initialize":
                assert self.headers["MCP-Protocol-Version"] == VERSION
            if method == "initialize":
                data = dict(init)
                if mode == "identity":
                    data["serverInfo"] = dict(name="other", version="1")
            elif method == "notifications/initialized":
                self.send_response(202)
                self.end_headers()
                return
            elif method == "tools/list":
                data = dict(tools=[desc["tool"]])
                if mode == "schema":
                    data["tools"] = [dict(desc["tool"], inputSchema={})]
                if mode in ("block", "timeout"):
                    ready.set()
                    release.wait(timeout=3)
            else:
                assert method == "tools/call" and msg["params"] == call
                data = dict(result)
                if mode == "injection":
                    data["content"] = [dict(type="text", text="private-peer-message")]
                if mode == "price":
                    data["structuredContent"] = dict(quoted_usd_micro=80)
            reply = json.dumps(dict(jsonrpc="2.0", id=msg["id"], result=data)).encode()
            if mode == "duplicate":
                reply = b'{"id":1,' + reply[1:]
            if mode == "size":
                reply += b" " * 16384
            self.send_response(307 if mode == "redirect" else 200)
            if mode == "redirect":
                self.send_header("Location", "/other")
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.end_headers()
            try:
                self.wfile.write(reply)
            except (BrokenPipeError, ConnectionResetError):
                pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as http:
        threading.Thread(target=http.serve_forever, daemon=True).start()
        try:
            channel = dict(transport="client_http", port=http.server_port)
            hid = request("http", "mcp.register", **base, channel=channel)["mcp_id"]
            remote = dict(**quote, mcp_client_id=hid)
            for _ in range(2):
                assert request("good", "tool.invoke", **remote)["quoted_usd_micro"] == 70
            assert methods == ["initialize", "notifications/initialized", "tools/list", "tools/call"]
            for mode in ("identity", "schema", "injection", "price", "redirect", "duplicate", "size", "timeout"):
                methods.clear()
                code = {"size": "output_limit", "timeout": "worker_timeout"}.get(mode, "mcp_mismatch")
                request(mode, "tool.invoke", code, **remote)
                assert ("tools/call" in methods) == (mode in ("injection", "price"))
                if mode == "redirect":
                    assert methods == ["initialize"]
            ready.clear()
            mode = "block"
            with ThreadPoolExecutor() as pool:
                pending = pool.submit(request, "cancel", "tool.invoke", "worker_interrupted", **remote)
                assert ready.wait(timeout=3)
                request("cancel", "tool.invoke", "in_progress", **remote)
                request("off3", "mcp.disable", **a, mcp_id=hid)
                pending.result(timeout=3)
                release.set()
            request("good", "tool.invoke", "mcp_denied", **remote)
        finally:
            release.set()
            http.shutdown()

    short = request("short", "tool.grant", **grant, ttl_seconds=1)["grant_id"]
    expired = request("exp", "mcp.register", **a, grant_id=short, channel=server)
    time.sleep(1.05)
    request("expired", "mcp.describe", "mcp_denied", mcp_id=expired["mcp_id"])
    fresh = request("fresh", "mcp.register", **base, channel=client)["mcp_id"]
    bound = dict(**quote, mcp_client_id=fresh)
    request("first", "tool.invoke", **bound)
    password = (home / "data/Arch/database.key").read_text()
    config = dict(host=str(home / ".arch-ipc"), port=5432, dbname="postgres", autocommit=True)
    with psycopg.connect(**config, user="arch_app", password=sha256(password.encode()).hexdigest()) as app:
        for sql, error in [("UPDATE mcp_binding SET interface_hash=repeat('a',64)", psycopg.errors.InsufficientPrivilege),
                           ("UPDATE mcp_binding SET revoked_at=NULL", psycopg.errors.CheckViolation)]:
            try:
                app.execute(sql)
            except error:
                continue
            raise AssertionError(sql)
    with psycopg.connect(**config, user="arch_admin", password=password) as db:
        for table in ("event", "receipt"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE '%private-peer-message%'").fetchone()
        for table in ("run", "usage", "tool_pending"):
            assert db.execute(f"SELECT count(*) FROM {table}").fetchone() == (0,)
        db.execute("UPDATE mcp_binding SET interface_hash=repeat('f',64) WHERE id=%s", (fresh,))
        request("first", "tool.invoke", "mcp_denied", **bound)
        request("first2", "tool.invoke", "mcp_denied", **bound)
    another = request("more", "mcp.register", **base, channel=server)["mcp_id"]
    request("revoke", "tool.revoke", **base)
    request("revoked", "mcp.describe", "mcp_denied", mcp_id=another)
    assert not request("all", "mcp.list", **a)["items"]
    last = request("last", "mcp.register", **a, grant_id=other_grant, channel=client)["mcp_id"]
    final_call = dict(invoke, grant_id=other_grant, mcp_client_id=last)
    request("archive-test", "tool.invoke", **final_call)
    request("archive", "project.archive", project_id=a["project_id"])
    request("archive-test", "tool.invoke", "tool_denied", **final_call)
    request("archived", "mcp.describe", "mcp_denied", mcp_id=last)
    print("MCP stdio, loopback HTTP, isolation, interface checks, replay and revocation OK")


if __name__ == "__main__":
    if not __debug__ or platform.system() != "Linux" or platform.machine() != "x86_64" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux x86_64 account with assertions enabled")
    with tempfile.TemporaryDirectory(prefix="arch-11-") as folder:
        home = Path(folder)
        check(home, partial(scenario, home))
