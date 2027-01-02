"""Stage 15. Real Core and PostgreSQL, owner-authored synthetic evidence only."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import time

import psycopg
from check_storage import check
from synthetic import MODEL


def scenario(home, request, cli, restart):
    def scope(key, project=None):
        project = project or request("project" + key, "project.create", name=key)["project_id"]
        session = request("session" + key, "session.create", project_id=project)["session_id"]
        return dict(project_id=project, session_id=session)

    a = scope("A")
    sibling = scope("S", a["project_id"])
    b = scope("B")

    def publish(key, text, where=a, **params):
        value = request(key, "memory.publish", **where, text=text, **params)
        assert value["sha256"] == hashlib.sha256(text.encode()).hexdigest()
        assert "text" not in value
        return value["source_id"]

    def search(query, where=a, **params):
        return request("search", "memory.search", **where, query=query, **params)

    def fetch(source, where=a, error=None):
        return request("get", "memory.get", error, **where, source_id=source)

    def ids(result):
        return [item["source_id"] for item in result["items"]]

    def wait(rid, state):
        for _ in range(200):
            result = request("state", "run.get", project_id=a["project_id"], run_id=rid)
            if result["state"] == state:
                return result
            time.sleep(0.03)
        raise AssertionError(result)

    def slots(key, active):
        request(
            key,
            "limits.set",
            period=request("st", "system.status")["period"],
            limit_usd_micro=1000,
            max_active=active,
        )

    request("resume", "system.resume", reason="test")
    private = "慢查詢 E102 改用複合索引"
    old = publish("old", private)
    assert publish("old", private) == old
    request("old", "memory.publish", "id_conflict", **a, text="changed")
    request("bad", "memory.publish", "sensitive_input", **a, text="api_key=synthetic")
    request("bad", "memory.publish", "invalid_request", **a, text="文" * 342)
    request("bad", "memory.publish", "invalid_request", **a, text="data", role="owner")
    request("bad", "memory.publish", "memory_denied", **a, text="private", visibility="company")
    request("bad", "memory.search", "invalid_request", **a, query="abc", hops=3)
    request(
        "bad",
        "memory.search",
        "memory_denied",
        project_id=b["project_id"],
        session_id=a["session_id"],
        query="abc",
    )
    for other in (b, sibling):
        assert not ids(search("慢查詢", other))
        fetch(old, other, "memory_denied")
        request("denied", "memory.revoke", "memory_denied", **other, source_id=old)
        request("denied", "memory.publish", "memory_denied", **other, text="wrong", supersedes=old)
        request(
            "denied",
            "memory.publish",
            "memory_denied",
            **other,
            text="wrong",
            links=[dict(relation="related", target_id=old)],
        )
        request(
            "denied",
            "run.estimate",
            "context_denied",
            **other,
            profile_id=MODEL,
            prompt="試",
            max_output_tokens=128,
            context=dict(memory_ids=[old]),
        )
    assert ids(search("慢查詢")) == [old]
    assert ids(search("查詢效能")) == [old]
    request("bad", "memory.search", "sensitive_input", **a, query="api_key=synthetic")
    request("bad", "memory.get", "invalid_request", **a, source_id="")
    assert not ids(search("audit-test-922"))
    assert ids(search("e102")) == [old]
    assert search("E102")["semantic"] == "unconfigured"
    assert request("status", "memory.index_status", **a) == dict(
        state="unconfigured", total=1, indexed=0, missing=1, model_hash=None
    )
    assert request("status", "memory.index_status", **b)["total"] == 0
    assert not ids(search("%' | !&"))
    project = publish("project-level", "專案內共用", visibility="project")
    company = publish("company", "全公司核准的通用方法", visibility="company", confirm_company_share=True)
    assert ids(search(project, sibling)) == [project] and not ids(search(project, b))
    assert ids(search(company, b)) == [company]
    assert a["project_id"] not in str(search(company, b))
    request(
        "wronglink",
        "memory.publish",
        "memory_denied",
        **a,
        visibility="project",
        text="外洩",
        links=[dict(relation="related", target_id=old)],
    )
    new = publish("version", "E102 改版後移除索引", supersedes=old)
    assert fetch(old)["superseded"] and fetch(new)["version"] == 2
    assert ids(search("E102")) == [new]
    assert not ids(search(old))
    evidence = publish("evidence", "寫入速度提高", links=[dict(relation="supports", target_id=new)])
    challenge = publish(
        "challenge", "測試分支結果相反", links=[dict(relation="contradicts", target_id=evidence)]
    )
    result = search("E102")
    assert ids(result) == [new, evidence, challenge] and result["conflict"] and len(result["edges"]) == 2
    assert [r["depth"] for r in result["items"]] == [0, 1, 2]
    assert ids(search("E102", hops=0)) == [new]
    assert ids(search(challenge, hops=1)) == [challenge, evidence]
    assert not search("E102", b)["edges"]
    assert fetch(challenge)["text"] == "測試分支結果相反"
    for i in range(9):
        publish(
            "child" + str(i),
            "葉節點" + str(i),
            links=[dict(relation="related", target_id=project)],
            visibility="project",
        )
    bounded = search(project)
    assert bounded["partial"] and len(bounded["edges"]) == 8 and len(ids(bounded)) == 9
    assert not search(project, b)["partial"]
    request(
        "expired",
        "run.estimate",
        "context_denied",
        **a,
        profile_id=MODEL,
        prompt="試",
        max_output_tokens=128,
        context=dict(memory_ids=[old]),
    )
    request(
        "dup",
        "run.estimate",
        "invalid_request",
        **a,
        profile_id=MODEL,
        prompt="試",
        max_output_tokens=128,
        context=dict(memory_ids=[new, new]),
    )
    profile = request(
        "profile",
        "profile.create",
        kind="chat_completions",
        endpoint="https://example.invalid/v1/chat/completions",
        model="sample",
        limits=dict(
            context_tokens=8192,
            max_output_tokens=128,
            input_micro_per_million=1,
            output_micro_per_million=1,
            price_version="test",
        ),
    )["profile_id"]
    request(
        "remote",
        "run.estimate",
        "context_denied",
        **a,
        profile_id=profile,
        prompt="試",
        max_output_tokens=128,
        context=dict(memory_ids=[new]),
    )
    slots("go", 1)
    later = request("next", "run.estimate", **a, profile_id=profile, prompt="later", max_output_tokens=128)
    assert "寫入速度提高" not in str(later["preview"])
    clean = request("run", "run.start", **a, profile_id=MODEL, max_output_tokens=128, prompt="基準")[
        "run_id"
    ]
    wait(clean, "completed")
    ref = publish("verified", "已驗收的歷史工作", run_id=clean)
    assert fetch(ref)["run_id"] == clean
    request("wrong", "memory.publish", "memory_denied", **b, text="wrong", run_id=clean)
    # Runs from earlier versions can still carry a memory reference.
    read = dict(project_id=a["project_id"], run_id=clean, field="input_snapshot", offset=0)
    assert "基準" in request("read", "run.read", **read)["text"]
    content = fetch(evidence)
    attachment = dict(kind="memory", source_id=evidence, version=content["version"], sha256=content["sha256"])
    with psycopg.connect(host=str(home / ".arch-ipc"), dbname="postgres", user="arch_admin",
                         password=(home / "data/Arch/database.key").read_text()) as db:
        db.execute("""UPDATE run_context SET policy=jsonb_set(policy,'{memory_ids}',%s),
            manifest=manifest||jsonb_build_object('local_only',true,'attachments',%s::jsonb) WHERE run_id=%s""",
                   (json.dumps([evidence]), json.dumps([attachment]), clean))
    assert "基準" in request("read", "run.read", **read)["text"]
    request("launder", "memory.publish", "memory_denied", **a, text="denied", run_id=clean)
    request("revoke", "memory.revoke", **a, source_id=evidence)
    request("read", "run.read", "memory_denied", **read)
    assert ids(search("E102")) == [new] and not search("E102")["edges"]
    request("revoke-new", "memory.revoke", **a, source_id=new)
    assert not ids(search("E102"))
    for i in range(22):
        publish("page" + str(i), "分頁資料" + str(i))
    first = request("first", "memory.list", **a, visibility="session")
    assert len(first["items"]) == 20 and first["next_cursor"]
    second = request("second", "memory.list", **a, visibility="session", cursor=first["next_cursor"])
    assert second["items"] and not set(ids(first)).intersection(ids(second))
    assert not ids(request("cross", "memory.list", **b, cursor=first["next_cursor"]))
    visible = request("visible", "memory.list", **b)
    assert (
        ids(visible) == [company]
        and not visible["items"][0]["can_manage"]
        and not visible["items"][0]["can_link"]
    )
    assert not ids(search("全公司", visibility="session"))
    assert ids(search("全公司", visibility="company")) == [company]
    restart(clean=True)
    assert fetch(old)["superseded"] and not ids(search("E102"))
    assert ids(search(company, b)) == [company]
    request("archive", "project.archive", project_id=a["project_id"])
    assert not ids(search(company, b))
    fetch(company, b, "memory_denied")
    request("denied", "memory.search", "memory_denied", **a, query="E102")
    request("archive-revoke", "memory.revoke", **a, source_id=company)
    with psycopg.connect(
        host=str(home / ".arch-ipc"),
        dbname="postgres",
        user="arch_admin",
        password=(home / "data/Arch/database.key").read_text(),
    ) as db:
        kinds = {row[0] for row in db.execute("SELECT DISTINCT kind FROM event WHERE kind LIKE 'memory.%'")}
        assert kinds == {
            "memory.listed",
            "memory.published",
            "memory.read",
            "memory.searched",
            "memory.revoked",
        }
        assert not db.execute("SELECT FROM event WHERE payload_json::text LIKE '%audit-test-922%'").fetchone()
        for table in ("event", "receipt"):
            assert not db.execute(
                f"SELECT 1 FROM {table} t WHERE to_jsonb(t)::text LIKE %s", ("%" + private + "%",)
            ).fetchone()
    print("Memory scope, graph, conflicts, versions, revocation, local-only context and restart OK")


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use a non-root Linux account with assertions")
    os.environ.pop("ARCH_BGE_M3_DIR", None)
    with tempfile.TemporaryDirectory(prefix="arch15-") as root:
        home = Path(root)
        check(home, lambda *args: scenario(home, *args))
