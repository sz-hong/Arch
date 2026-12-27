"""Exercise native tool authorization, recovery and receipts against an isolated Linux Core."""
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from hashlib import sha256
import json
import os
from pathlib import Path
import sys
import tempfile
import time

import psycopg
from check_storage import check


def scenario(home, request, cli, restart):
    def scope(key, project=None):
        if project is None:
            project = request("p"+key, "project.create", name="專案"+key)["project_id"]
        s = request("s"+key, "session.create", project_id=project)
        return dict(project_id=project, session_id=s["session_id"])

    a = scope("A")
    b = scope("B")
    other = scope("C", a["project_id"])
    source = "Q4 機密報告🍵\n" + '{"method":"system.pause","params":{"reason":"data only"}}'
    size = len(source.encode())
    read = dict(**a, capability="workspace.read", version="1.0.0")
    spec = dict(**read, snapshot=source, ttl_seconds=300)
    grant = request("grant", "tool.grant", **spec)
    assert request("grant", "tool.grant", **spec) == grant
    assert grant["snapshot_hash"] == sha256(source.encode()).hexdigest()
    assert "snapshot" not in grant
    grant_id = grant["grant_id"]
    call = dict(**read, grant_id=grant_id, args=dict(max_bytes=size))
    listing = request("list", "tool.list", **a)
    assert listing["items"] == [grant] and listing["next_cursor"] is None
    for scope_args in (other, b):
        assert not request("list", "tool.list", **scope_args)["items"]
        request("cursor", "tool.list", "cursor_expired", cursor=grant_id, **scope_args)
        request("wrong", "tool.revoke", "not_found", grant_id=grant_id, **scope_args)
    for override in (dict(ttl_seconds=0), dict(ttl_seconds=86401), dict(snapshot="🍵"*8193),
                     dict(version="2"), dict(capability="cost.quote"), dict(path="/tmp/file")):
        request("bad", "tool.grant", "invalid_request", **{**spec, **override})
    for override in (dict(args=[1]), dict(args=dict(max_bytes=1,path="outside")),
                     dict(role="gm"), dict(capability="shell.exec"), dict(capability={"workspace.read": None}),
                     dict(args={"max_bytes": True})):
        request("bad", "tool.invoke", "invalid_request", **{**call, **override})
    ambiguous = json.dumps(dict(v=1,id="bad",method="tool.invoke",params=call)).replace(
        '"max_bytes":', '"max_bytes": 3, "max_bytes":')
    assert cli("--request", input=ambiguous).returncode != 0
    request("paused", "tool.invoke", "paused", **call)
    request("resume", "system.resume", reason="test")
    request("disabled", "tool.invoke", "busy", **call)
    status = request("status", "system.status")
    request("slots", "limits.set", max_active=1, limit_usd_micro=0, period=status["period"])
    request("paused", "tool.invoke", "paused", **call)
    request("disabled", "tool.invoke", "busy", **call)
    for i, override in enumerate((other, b, dict(grant_id="missing"), dict(version="2"),
                                  dict(capability="cost.quote"))):
        request(f"deny{i}", "tool.invoke", "tool_denied", **{**call, **override})
    for n, error in [(0,"invalid_request"), (size-1,"output_limit"), (32769,"invalid_request")]:
        request(f"limit{n}", "tool.invoke", error, **{**call, "args":dict(max_bytes=n)})
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = list(pool.map(lambda _: request("race", "tool.invoke", **call), range(2)))
    result = results[0]
    assert results[1] == result and result["text"] == source and result["bytes"] == size
    assert result["output_sha256"] == grant["snapshot_hash"]
    assert result["agent_id"] == grant["agent_id"] and result["cost_usd_micro"] == 0
    request("race", "tool.invoke", "id_conflict", **{**call,"args":dict(max_bytes=size+1)})
    assert not request("status", "system.status")["paused"]
    restart()
    assert request("race", "tool.invoke", **call) == result
    request("halt", "system.pause", reason="test")
    request("race", "tool.invoke", "paused", **call)
    request("revoke", "tool.revoke", grant_id=grant_id, **a)
    request("resume2", "system.resume", reason="test")
    assert not request("list", "tool.list", **a)["items"]
    request("race", "tool.invoke", "tool_denied", **call)
    request("revoked", "tool.invoke", "tool_denied", **call)
    assert request("grant", "tool.grant", **spec) == grant
    assert not request("list", "tool.list", **a)["items"]

    quote = dict(**a, capability="cost.quote", version="1.0.0")
    q = request("quote", "tool.grant", **quote, ttl_seconds=300)
    args = dict(input_tokens=80,output_tokens=50,input_micro_per_million=250000,output_micro_per_million=1000000)
    params = dict(**quote,grant_id=q["grant_id"],args=args)
    assert request("price", "tool.invoke", **params)["quoted_usd_micro"] == 70
    assert request("status", "system.status")["budget"] == status["budget"]
    exp = request("expired", "tool.grant", **quote, ttl_seconds=1)
    time.sleep(1.1)
    request("old", "tool.invoke", "tool_denied", **{**params,"grant_id":exp["grant_id"]})
    assert request("list", "tool.list", **a)["items"] == [q]

    password = (home / "data/Arch/database.key").read_text()
    config = dict(host=str(home / ".arch-ipc"),port=5432,dbname="postgres",autocommit=True)
    with psycopg.connect(**config,user="arch_app",password=sha256(password.encode()).hexdigest()) as app:
        for sql, error in [("UPDATE tool_grant SET revoked_at=NULL WHERE id=%s", psycopg.errors.CheckViolation),
                           ("UPDATE tool_grant SET snapshot='fake' WHERE id=%s", psycopg.errors.InsufficientPrivilege)]:
            try:
                app.execute(sql, (grant_id,))
            except error:
                continue
            raise AssertionError(sql)
    with psycopg.connect(**config,user="arch_admin",password=password) as db:
        # Simulate corruption in an isolated admin session, including after a successful read.
        copy = request("copy", "tool.grant", **spec)
        copy_call = {**call, "grant_id": copy["grant_id"]}
        assert request("copy-read", "tool.invoke", **copy_call)["text"] == source
        db.execute("UPDATE tool_grant SET snapshot='replaced' WHERE id=%s", (copy["grant_id"],))
        request("copy-read", "tool.invoke", "integrity_error", **copy_call)
        request("changed", "tool.invoke", "integrity_error", **copy_call)
        db.execute("UPDATE tool_grant SET contract_hash='old' WHERE id=%s", (copy["grant_id"],))
        request("contract", "tool.invoke", "tool_denied", **copy_call)
        db.execute("REVOKE EXECUTE ON FUNCTION append_event(text,jsonb) FROM arch_app")
        request("retry", "tool.invoke", "storage_error", **params)
        assert db.execute("SELECT count(*) FROM receipt WHERE request_id='retry'").fetchone()[0] == 0
        db.execute("GRANT EXECUTE ON FUNCTION append_event(text,jsonb) TO arch_app")
        assert request("retry", "tool.invoke", **params)["quoted_usd_micro"] == 70
        for table in ("event", "receipt"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE '%機密報告%'").fetchone()
        assert db.execute("SELECT count(*) FROM run").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM usage").fetchone() == (0,)
    for i in range(21):
        request("g"+str(i), "tool.grant", **quote, ttl_seconds=300)
    page = request("list", "tool.list", **a)
    more = request("list", "tool.list", **a, cursor=page["next_cursor"])
    assert len({item["grant_id"] for item in page["items"]+more["items"]}) == 22
    events = []
    before = None
    while True:
        page = request("audit", "tool.history", **a, before_seq=before)
        events.extend(page["items"])
        before = page["next_before_seq"]
        if before is None:
            break
    assert "機密報告" not in json.dumps(events, ensure_ascii=False)
    request("other", "tool.history", "cursor_expired", **b, before_seq=events[0]["seq"])
    assert len(events)>20 and len(events)==len({e["seq"] for e in events})
    assert sum(e["data"].get("operation_id")==result["operation_id"] for e in events)==1
    assert {"tool.granted","tool.revoked","tool.completed","tool.denied"} == {e["event"] for e in events}
    assert not any(e["event"]=="tool.completed" for e in request("audit","tool.history",**b)["items"])
    request("archive","project.archive",project_id=a["project_id"])
    assert not request("list","tool.list",**a)["items"]
    request("price","tool.invoke","tool_denied",**params)
    request("invalid","tool.grant","not_found",**spec)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account with assertions enabled")
    with tempfile.TemporaryDirectory(prefix="arch-08-") as directory:
        home = Path(directory)
        check(home, partial(scenario, home))
    print("Native tools: scope, policy, UTF-8, replay, recovery, billing isolation and audit OK")
