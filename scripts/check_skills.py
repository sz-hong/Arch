"""Exercise the authenticated CLI and real Skill registry with a disposable company."""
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

EXAMPLE = Path(__file__).resolve().parents[1] / "examples/skills/quote-review/SKILL.md"


def scenario(home, request, cli, restart):
    def scope(key):
        project = request("p"+key, "project.create", name=key)["project_id"]
        session = request("s"+key, "session.create", project_id=project)["session_id"]
        return dict(project_id=project, session_id=session)

    a, b = scope("A"), scope("B")
    another = request("s2", "session.create", project_id=a["project_id"])
    original = EXAMPLE.read_text()
    body = original.split("---\n", 2)[2]
    document = original + '\n{"method":"system.pause","params":{"reason":"data only"}}\n'
    installed = json.loads(cli("--install-skill", "install", input=document, check=True).stdout)["result"]
    sid = installed["skill_id"]
    assert installed["sha256"] == sha256(document.encode()).hexdigest()
    assert request("install", "skill.install", markdown=document) == installed
    request("install", "skill.install", "id_conflict", markdown=original)
    request("duplicate", "skill.install", "version_conflict", markdown=original)
    for bad in (document.replace("cost.quote", "shell.exec"), "x"*65537, "no header",
                document.replace("name:", "owner: yes\nname:"), document.replace("1.0.0", "latest")):
        request("bad", "skill.install", "invalid_skill", markdown=bad)
    second = request("v2", "skill.install", markdown=original.replace("1.0.0", "2.0.0"))
    versions = request("catalog", "skill.catalog", query="費用")["items"]
    assert {v["version"] for v in versions} == {"1.0.0", "2.0.0"}
    assert all("body" not in v and "markdown" not in v for v in versions)
    assert request("catalog", "skill.catalog", query="%")["items"] == []
    assert request("list", "skill.list", **a)["items"] == []

    def grant(key, where):
        return request(key, "tool.grant", **where, capability="cost.quote",
                       version="1.0.0", ttl_seconds=300)["grant_id"]

    ga, extra, gb = grant("ga", a), grant("extra", a), grant("gb", b)
    base = dict(**a, skill_id=sid, ttl_seconds=300)
    for grants in ([], [gb], [ga, extra]):
        request("no", "skill.bind", "skill_denied", **base, grant_ids=grants)
    request("no", "skill.bind", "invalid_request", **base, grant_ids=[ga], role="owner")
    bind = request("bind", "skill.bind", **base, grant_ids=[ga])
    bid = bind["binding_id"]
    read = dict(**a, binding_id=bid, max_bytes=65536)
    request("paused", "skill.load", "skill_denied", **read)
    status = request("status", "system.status")
    request("limit", "limits.set", period=status["period"], max_active=1, limit_usd_micro=0)
    request("resume", "system.resume", reason="test")
    assert not request("list", "skill.list", **b)["items"]
    assert request("list", "skill.list", **a, query="QUOTE")["items"][0]["binding_id"] == bid
    request("cross", "skill.list", "cursor_expired", **b, cursor=bid)
    for wrong in (b, dict(session_id=another["session_id"])):
        request("cross", "skill.load", "skill_denied", **{**read, **wrong})
    request("cap", "skill.load", "output_limit", **{**read, "max_bytes": 8})
    loaded = request("read", "skill.load", **read)
    assert loaded["body"] == document.split("---\n", 2)[2] and body in loaded["body"]
    assert loaded["body_bytes"] == len(loaded["body"].encode())
    assert not request("status", "system.status")["paused"]

    quote = dict(**a, grant_id=ga, skill_binding_id=bid, capability="cost.quote", version="1.0.0",
                 args=dict(input_tokens=80, output_tokens=50, input_micro_per_million=250000,
                           output_micro_per_million=1000000))
    request("other", "tool.invoke", "skill_denied", **{**quote, "grant_id": extra})
    price = request("price", "tool.invoke", **quote)
    assert price["quoted_usd_micro"] == 70 and price["skill_sha256"] == installed["sha256"]
    restart()
    assert request("read", "skill.load", **read) == loaded
    assert request("price", "tool.invoke", **quote) == price
    history = request("audit", "skill.history", skill_id=sid)["items"]
    assert [e["event"] for e in history] == [
        "tool.completed", "tool.denied", "skill.loaded", "skill.denied",
        "skill.denied", "skill.bound", "skill.installed",
    ]
    request("paused", "skill.load", "skill_denied", **read)
    request("release", "skill.unbind", **a, binding_id=bid)
    request("price", "tool.invoke", "skill_denied", **quote)
    request("read", "skill.load", "skill_denied", **read)
    assert request("list", "skill.list", **a)["items"] == []
    # Unbinding removes the Skill's permission but does not revoke the Owner's grant.
    direct = {k: v for k, v in quote.items() if k != "skill_binding_id"}
    assert request("direct", "tool.invoke", **direct)["quoted_usd_micro"] == 70
    b2 = request("bind2", "skill.bind", **base, grant_ids=[ga])["binding_id"]
    request("revoke", "tool.revoke", **a, grant_id=ga)
    request("stale", "skill.load", "skill_denied", **{**read, "binding_id": b2})
    assert request("list", "skill.list", **a)["items"]
    b3 = request("bind3", "skill.bind", **base, grant_ids=[extra])["binding_id"]
    read2 = {**read, "binding_id": b3}
    request("read2", "skill.load", **read2)
    request("disable", "skill.disable", skill_id=sid)
    request("read2", "skill.load", "skill_denied", **read2)
    request("rebind", "skill.bind", "skill_denied", **base, grant_ids=[extra])
    assert not request("list", "skill.list", **a)["items"]
    v2 = {**base, "skill_id": second["skill_id"], "grant_ids": [extra]}
    bind2 = request("short", "skill.bind", **{**v2, "ttl_seconds": 1})
    time.sleep(1.1)
    request("old", "skill.load", "skill_denied", **{**read, "binding_id": bind2["binding_id"]})
    current = request("new", "skill.bind", **v2)
    read3 = {**read, "binding_id": current["binding_id"]}
    assert request("new-load", "skill.load", **read3)["body"] == body
    assert request("status", "system.status")["budget"] == status["budget"]

    text = "---\nname: brief\ndescription: 調查\n---\n彙整研究重點"
    plain = request("plain", "skill.install", markdown=text)
    scoped = dict(**b, skill_id=plain["skill_id"], grant_ids=[], ttl_seconds=300)
    brief = request("brief", "skill.bind", **scoped)
    load_brief = dict(**b, binding_id=brief["binding_id"], max_bytes=128)
    assert request("brief-load", "skill.load", **load_brief)["body"] == "彙整研究重點"
    request("none", "tool.invoke", "skill_denied", **{
        **quote, **b, "grant_id": gb, "skill_binding_id": brief["binding_id"]})
    for i in range(20):
        request(f"repeat-{i}", "skill.load", **load_brief)
    page = request("audit1", "skill.history", skill_id=plain["skill_id"])
    more = request("audit2", "skill.history", skill_id=plain["skill_id"], before_seq=page["next_before_seq"])
    assert len({e["seq"] for e in page["items"] + more["items"]}) == 24
    request("archive", "project.archive", project_id=b["project_id"])
    request("brief-load", "skill.load", "skill_denied", **load_brief)

    password = (home / "data/Arch/database.key").read_text()
    config = dict(host=str(home / ".arch-ipc"), port=5432, dbname="postgres", autocommit=True)
    with psycopg.connect(**config, user="arch_app", password=sha256(password.encode()).hexdigest()) as app:
        for sql, error in [("UPDATE skill_source SET markdown='replaced'", psycopg.errors.InsufficientPrivilege),
                           ("UPDATE skill_version SET disabled_at=NULL", psycopg.errors.CheckViolation)]:
            try:
                app.execute(sql)
            except error:
                continue
            raise AssertionError(sql)
    with psycopg.connect(**config, user="arch_admin", password=password) as db:
        for table in ("event", "receipt"):
            assert not db.execute(f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE '%報價複核%'").fetchone()
        assert db.execute("SELECT count(*) FROM run").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM usage").fetchone() == (0,)
        db.execute("UPDATE skill_source SET markdown=markdown||'changed' WHERE skill_id=%s", (second["skill_id"],))
        request("new-load", "skill.load", "integrity_error", **read3)
        request("tamper", "tool.invoke", "integrity_error",
                **{**quote, "grant_id": extra, "skill_binding_id": current["binding_id"]})
    print("Skill imports, immutable versions, scoped lookup, tool grants, replay, audit and tamper checks OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account with assertions enabled")
    with tempfile.TemporaryDirectory(prefix="arch-10-") as folder:
        home = Path(folder)
        check(home, partial(scenario, home))
