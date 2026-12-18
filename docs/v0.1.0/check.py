"""Validate documentation examples without contacting any provider."""
import json
import re
import subprocess
import sys
from contextlib import contextmanager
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


@contextmanager
def temporary_cluster():
    """Use only a private Unix socket in a fresh local data directory."""
    import psycopg

    with TemporaryDirectory() as folder:
        root = Path(folder).resolve()
        data = root / "cluster"
        subprocess.run(["initdb", "-D", data, "-U", "archtest", "--no-locale",
                        "-E", "UTF8", "--auth-local=trust", "--auth-host=reject"],
                       check=True, stdout=subprocess.DEVNULL)
        with (data / "postgresql.conf").open("a") as config:
            config.write("\nlisten_addresses = ''\nunix_socket_directories = '.'\n")
        ctl = ["pg_ctl", "-D", data, "-w"]
        subprocess.run([*ctl, "-l", root / "postgres.log", "start"], check=True)
        try:
            def connect(name="postgres"):
                return psycopg.connect(host=str(data), user="archtest", dbname=name,
                                       autocommit=True)
            yield connect, ["-h", data, "-U", "archtest"], root
        finally:
            subprocess.run([*ctl, "-m", "fast", "stop"], check=True)


def check_storage(connect, flags, root):
    import psycopg

    db = connect()
    db.execute((HERE / "schema.sql").read_text(encoding="utf-8"))
    db.execute("""
        INSERT INTO company(id,name,paused) VALUES(1,'Arch',0);
        INSERT INTO agent VALUES('gm',1,'gm');
        INSERT INTO project VALUES('p1',1,'電商',NULL),('p2',1,'研發',NULL);
        INSERT INTO session VALUES('s1','p1','gm','2026-12-18T01:00:00Z'),
                                  ('s2','p2','gm','2026-12-18T01:00:00Z');
        INSERT INTO profile VALUES('mock','mock',NULL,'demo',NULL,'{}',NULL);
        INSERT INTO budget VALUES('2026-12',100,0,0);
    """)
    insert = """INSERT INTO run(id,request_id,request_hash,project_id,session_id,
        profile_id,period,state,max_output_tokens,prompt,created_at)
        VALUES(%s,%s,'hash',%s,%s,'mock','2026-12',%s,128,'退款','2026-12-18T01:00:00Z')"""
    db.execute(insert, ("r1", "q2", "p1", "s1", "queued"))

    def reject(sql, args=()):
        try:
            db.execute(sql, args)
        except psycopg.IntegrityError:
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
    sql = sql.replace(":reserve", "%(reserve)s").replace(":period", "%(period)s")
    params = {"period": "2026-12", "reserve": 70}
    assert [db.execute(sql, params).rowcount for _ in range(2)] == [1, 0]
    db.execute("INSERT INTO usage(run_id,reserved,status) VALUES('r1',70,'held')")
    for _ in range(2):
        if db.execute("UPDATE usage SET actual=50,status='settled' "
                      "WHERE run_id='r1' AND status IN ('held','pending')").rowcount:
            db.execute("UPDATE budget SET held=held-70, spent=spent+50")
    assert db.execute("SELECT spent,held FROM budget").fetchone() == (50, 0)
    with db.transaction(force_rollback=True):
        db.execute("INSERT INTO event(kind,actor,payload_json,at) VALUES ('test','gm','{}',now())")
    assert db.execute("SELECT last_seq FROM event_counter").fetchone() == (1,)
    dump = root / "snapshot.dump"
    subprocess.run(["pg_dump", *flags, "-Fc", "-f", dump, "postgres"], check=True)
    db.execute("UPDATE budget SET limit_usd_micro=200")
    db.execute("CREATE DATABASE restored")
    subprocess.run(["pg_restore", *flags, "--exit-on-error", "--no-owner", "--no-privileges", "-d", "restored", dump], check=True)
    restored = connect("restored")
    assert restored.execute("SELECT * FROM budget").fetchone() == ("2026-12", 100, 50, 0)
    assert restored.execute("SELECT prompt FROM run").fetchone() == ("退款",)
    assert restored.execute("SELECT seq,kind FROM event").fetchall() == [(1, "run.queued")]
    assert restored.execute("SELECT last_seq FROM event_counter").fetchone() == (1,)
    assert (restored.execute("SELECT company_uuid FROM company").fetchone()
            == db.execute("SELECT company_uuid FROM company").fetchone())
    assert restored.execute("INSERT INTO event(kind,actor,payload_json,at) "
                            "VALUES ('resumed','gm','{}',now()) RETURNING seq").fetchone() == (2,)
    restored.close()
    print("PostgreSQL constraints, audit, rollback, settlement and restore OK")
    db.execute("INSERT INTO budget VALUES('2027-01',100,0,0)")
    gate = Barrier(2, timeout=10)

    def reserve():
        with connect() as conn:
            gate.wait()
            return conn.execute(sql, {"period": "2027-01", "reserve": 70}).rowcount

    with ThreadPoolExecutor(max_workers=2) as pool:
        jobs = [pool.submit(reserve) for _ in range(2)]
        assert sorted(job.result() for job in jobs) == [0, 1]
    assert db.execute("SELECT held FROM budget WHERE period='2027-01'").fetchone() == (70,)
    db.close()
    print("Concurrent PostgreSQL reservations OK (two connections, one accepted)")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    check_docs()
    check_protocol()
    if sys.argv[1:] == ["--postgres"]:
        with temporary_cluster() as args:
            check_storage(*args)
    elif sys.argv[1:]:
        raise SystemExit("Usage: check.py [--postgres]")
    else:
        print("PostgreSQL checks skipped (use --postgres)")
