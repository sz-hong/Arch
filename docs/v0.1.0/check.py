"""Validate documentation examples without contacting any provider."""
import json
import re
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Barrier

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def check_docs():
    pages = [*ROOT.glob("*.md"), *(ROOT / "docs").rglob("*.md")]
    for page in pages:
        body = page.read_text(encoding="utf-8")
        assert body.count("```") % 2 == 0, page
        for target in re.findall(r"\]\(([^)]+)\)", body):
            if not target.startswith(("https://", "http://", "#")):
                assert (page.parent / target.split("#")[0]).is_file(), (page, target)
    print(f"Local links and code fences OK ({len(pages)} pages)")


def check_protocol():
    api = (HERE / "API.md").read_text(encoding="utf-8")
    examples = re.findall(r"```jsonl?\n(.*?)\n```", api, re.S)
    frames = [json.loads(line) for block in examples for line in block.splitlines()]
    assert all(frame["v"] == 1 for frame in frames)
    seen = {}
    for frame in frames:
        if "method" in frame:
            seen[frame["id"]] = frame["method"]
        if "result" in frame:
            assert frame["id"] in seen and "error" not in frame
    events = [frame for frame in frames if "event" in frame]
    assert [e["event"] for e in events] == [
        "run.queued", "run.running", "run.delta", "run.completed"
    ]
    assert all(a["seq"] < b["seq"] for a, b in zip(events, events[1:]))
    result = next(f["result"] for f in frames if f.get("id") == "q4" and "result" in f)
    assert len(result["text"].encode()) == result["next_offset"] == events[2]["data"]["end_offset"]
    print(f"JSON frames, event ordering and UTF-8 offsets OK ({len(frames)} frames)")


def check_storage():
    db = sqlite3.connect(":memory:")
    db.executescript((HERE / "schema.sql").read_text(encoding="utf-8"))
    db.executescript("""
        INSERT INTO company VALUES(1,'Arch',0);
        INSERT INTO agent VALUES('gm',1,'gm');
        INSERT INTO project VALUES('p1',1,'電商',NULL),('p2',1,'研發',NULL);
        INSERT INTO session VALUES('s1','p1','gm','2026-12-18T01:00:00Z'),
                                  ('s2','p2','gm','2026-12-18T01:00:00Z');
        INSERT INTO profile VALUES('mock','mock',NULL,'demo',NULL,'{}',NULL);
        INSERT INTO budget VALUES('2026-12',100,0,0);
    """)
    insert = """INSERT INTO run(id,request_id,request_hash,project_id,session_id,
        profile_id,period,state,max_output_tokens,prompt,created_at)
        VALUES(?,?,'hash',?,?,'mock','2026-12',?,128,'退款','2026-12-18T01:00:00Z')"""
    db.execute(insert, ("r1", "q2", "p1", "s1", "queued"))

    def reject(sql, args=()):
        try:
            db.execute(sql, args)
        except sqlite3.IntegrityError:
            return
        raise AssertionError((sql, args))

    reject(insert, ("r2", "q3", "p1", "s2", "queued"))
    reject(insert, ("r2", "q2", "p2", "s2", "queued"))
    reject(insert, ("r2", "q3", "p1", "s1", "running"))
    reject(insert, ("r2", "q3", "p2", "s2", "invalid"))
    db.execute("INSERT INTO event(run_id,kind,actor,payload_json,at) VALUES"
               "('r1','run.queued','gm','{}','2026-12-18T01:00:00Z')")
    reject("UPDATE event SET kind='changed'")
    reject("DELETE FROM event")
    doc = (HERE / "DATABASE.md").read_text(encoding="utf-8")
    sql = re.search(r"```sql\n(.*?)\n```", doc, re.S)[1]
    params = {"period": "2026-12", "reserve": 70}
    assert [db.execute(sql, params).rowcount for _ in range(2)] == [1, 0]
    db.execute("INSERT INTO usage(run_id,reserved,status) VALUES('r1',70,'held')")
    for _ in range(2):
        if db.execute("UPDATE usage SET actual=50,status='settled' "
                      "WHERE run_id='r1' AND status IN ('held','pending')").rowcount:
            db.execute("UPDATE budget SET held=held-70, spent=spent+50")
    assert db.execute("SELECT spent,held FROM budget").fetchone() == (50, 0)
    assert not db.execute("PRAGMA foreign_key_check").fetchall()
    assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
    db.commit()
    snapshot = sqlite3.connect(":memory:")
    db.backup(snapshot)
    db.execute("UPDATE budget SET limit_usd_micro=200")
    restored = sqlite3.connect(":memory:")
    snapshot.backup(restored)
    assert restored.execute("SELECT * FROM budget").fetchone() == ("2026-12", 100, 50, 0)
    assert restored.execute("SELECT prompt FROM run").fetchone() == ("退款",)
    assert restored.execute("SELECT seq,kind FROM event").fetchall() == [(1, "run.queued")]
    assert restored.execute("PRAGMA integrity_check").fetchone() == ("ok",)
    assert not restored.execute("PRAGMA foreign_key_check").fetchall()
    restored.close()
    snapshot.close()
    print("SQLite snapshot and restore OK")
    db.close()
    print("SQLite constraints, audit triggers, sequential reservations and settlement OK")


def check_concurrent_reservations():
    doc = (HERE / "DATABASE.md").read_text(encoding="utf-8")
    sql = re.search(r"```sql\n(.*?)\n```", doc, re.S)[1]
    with TemporaryDirectory() as folder:
        path = Path(folder) / "budget.sqlite"
        admin = sqlite3.connect(path)
        admin.executescript((HERE / "schema.sql").read_text(encoding="utf-8"))
        admin.execute("INSERT INTO budget VALUES('2026-12',100,0,0)")
        admin.commit()
        gate = Barrier(2, timeout=10)

        def reserve():
            conn = sqlite3.connect(path, timeout=10)
            try:
                gate.wait()
                with conn:
                    conn.execute("BEGIN IMMEDIATE")
                    return conn.execute(sql, {"period": "2026-12", "reserve": 70}).rowcount
            finally:
                conn.close()

        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [pool.submit(reserve) for _ in range(2)]
            assert sorted(job.result() for job in jobs) == [0, 1]
        assert admin.execute("SELECT held FROM budget").fetchone() == (70,)
        admin.close()
    print("Concurrent SQLite reservations OK (two connections, one accepted)")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    check_docs()
    check_protocol()
    check_storage()
    check_concurrent_reservations()
