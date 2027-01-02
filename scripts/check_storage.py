"""Exercise the real Core with synthetic data in a disposable Linux account directory."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import psycopg

import synthetic

BUILD = os.environ.get("ARCH_TEST_BUILD", "debug")
if BUILD not in ("debug", "release"):
    raise SystemExit("ARCH_TEST_BUILD must be debug or release")
CORE = Path(__file__).resolve().parents[1] / "target" / BUILD / "arch-core"


def check(home, scenario=None, *, started=None, model=True):
    """Run a scenario against a disposable Core. `model` adds the local synthetic models."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("PG")}
    env.update(HOME=str(home), XDG_DATA_HOME=str(home / "data"))
    root = home / "data/Arch"
    data = root / "postgres"
    binary = Path(env.get("ARCH_PG_BIN", ""))

    service = synthetic.Service(home, env) if scenario and model else None

    def run(option, *args, **kwargs):
        return subprocess.run([CORE, option, *args], env=env, capture_output=True,
                              text=True, timeout=25, **kwargs)

    owner = synthetic.Owner(
        lambda raw: json.loads(run("--request", input=raw, check=True).stdout)) if service else None

    def cli(option, *args, **kwargs):
        if owner and option == "--request" and (reply := owner.handle(kwargs["input"])):
            return subprocess.CompletedProcess([CORE, option], 0, json.dumps(reply, ensure_ascii=False), "")
        return run(option, *args, **kwargs)

    def start():
        child = subprocess.Popen([CORE, "--serve"], env=env)
        for _ in range(400):
            assert child.poll() is None, "Core exited before handshake"
            if cli("--connect").returncode == 0:
                return child
            time.sleep(0.05)
        child.kill()
        child.wait()
        raise TimeoutError("Core startup")

    def request(key, /, method, error=None, **params):
        payload = dict(v=1, id=key, method=method, params=params)
        reply = json.loads(cli("--request", input=json.dumps(payload), check=True).stdout)
        assert reply["id"] == key and reply["v"] == 1
        if error:
            assert reply["error"]["code"] == error, reply
        else:
            assert "result" in reply, (method, reply.get("error", {}).get("code"))
            return reply["result"]

    child = None
    try:
        child = start()
        if service:
            service.seed(CORE)
        if started:
            started(child.pid, int((data / "postmaster.pid").read_text().splitlines()[0]))
        if scenario:
            def restart(clean=False):
                nonlocal child
                if clean:
                    cli("--stop", check=True)
                else:
                    child.kill()
                child.wait(timeout=20)
                child = start()

            return scenario(request, cli, restart)
        assert cli("--serve").returncode != 0
        a = request("a", "project.create", name="秘密甲")
        b = request("b", "project.create", name="乙")
        assert request("a", "project.create", name="秘密甲") == a
        request("a", "project.create", "id_conflict", name="乙")
        request("bad", "project.create", "invalid_request", name="   ")
        request("bad", "project.list", "invalid_request", extra=1)
        page = request("p", "project.list", limit=1)
        last = request("q", "project.list", cursor=page["next_cursor"])
        assert len(last["items"]) == 1 and last["next_cursor"] is None
        first, second = a["project_id"], b["project_id"]
        session = request("s", "session.create", project_id=first)
        sid = session["session_id"]
        request("x", "session.get", "not_found", project_id=second, session_id=sid)
        request("y", "session.list", "cursor_expired", project_id=second, cursor=sid)
        assert not request("z", "session.list", project_id=second)["items"]
        request("ar", "project.archive", project_id=first)
        request("new", "session.create", "not_found", project_id=first)
        child.kill()
        child.wait()
        child = start()
        assert request("s", "session.create", project_id=first) == session
        assert request("read", "session.get", project_id=first, session_id=sid) == session
        password = (root / "database.key").read_text()
        args = dict(host=str(home / ".arch-ipc"), port=5432, dbname="postgres",
                    user="arch_admin", password=password, autocommit=True)
        app = {**args, "user": "arch_app", "password": hashlib.sha256(password.encode()).hexdigest()}
        with psycopg.connect(**app) as db:
            for sql in ["CREATE TABLE forbidden(i int)", "UPDATE event_counter SET last_seq=0",
                        "SELECT next_event_seq()", "DELETE FROM event", "SELECT * FROM budget",
                        "DELETE FROM rd_history", "DELETE FROM rd_sample", "DELETE FROM rd_use",
                        "DELETE FROM oversight_action", "UPDATE oversight_action SET reason='x'",
                        "UPDATE usage SET status='released'"]:
                try:
                    db.execute(sql)
                except psycopg.errors.InsufficientPrivilege:
                    continue
                raise AssertionError(sql)
        with psycopg.connect(**args) as db:
            assert db.execute("SHOW listen_addresses").fetchone()[0] == ""
            assert db.execute("SELECT count(*) FROM event").fetchone()[0] == 4
            assert db.execute("SELECT count(*) FROM agent WHERE role='gm'").fetchone()[0] == 1
            assert db.execute("SELECT id,kind FROM profile ORDER BY id").fetchall() == []
            assert db.execute("SELECT limit_usd_micro,held FROM budget").fetchall() == [(0, 0)]
            db.execute("REVOKE EXECUTE ON FUNCTION append_event(text,jsonb) FROM arch_app")
            request("rollback", "project.create", "storage_error", name="回滾")
            db.execute("GRANT EXECUTE ON FUNCTION append_event(text,jsonb) TO arch_app")
            assert db.execute("SELECT count(*) FROM project").fetchone()[0] == 2
            assert db.execute("SELECT count(*) FROM receipt").fetchone()[0] == 4
            uuid = db.execute("SELECT company_uuid FROM company").fetchone()[0]
            db.execute("UPDATE budget SET limit_usd_micro=100,held=7")
            db.execute("""INSERT INTO profile(id,kind,model,endpoint,secret_ref,limits_json)
                VALUES('fixture','chat_completions','sample','https://example.invalid/v1/chat/completions','fixture',
                '{"context_tokens":8192,"max_output_tokens":32,"input_micro_per_million":1,
                  "output_micro_per_million":1,"price_version":"test"}')""")
            db.execute("""INSERT INTO run(id,request_id,request_hash,project_id,session_id,
                profile_id,period,state,max_output_tokens,prompt,created_at)
                SELECT 'r','rid','hash',%s,%s,'fixture',period,'interrupted',10,'測試',now() FROM budget""",
                       (first, sid))
            db.execute("INSERT INTO usage(run_id,reserved,status) VALUES ('r',7,'pending')")
            pg = dict(env, PGUSER=args["user"], PGHOST=args["host"], PGPORT="5432", PGPASSWORD=password)
            dump = home / "snapshot.dump"
            subprocess.run([binary / "pg_dump", "-Fc", "-f", dump, "postgres"], env=pg, check=True)
            # A truncated snapshot must not leave a partially usable destination.
            damaged = home / "truncated.dump"
            content = dump.read_bytes()
            damaged.write_bytes(content[:len(content) // 2])
            db.execute("CREATE DATABASE rejected TEMPLATE template0")
            restore = [binary / "pg_restore", "--no-owner", "--no-privileges", "--exit-on-error", "-1"]
            bad = subprocess.run([*restore, "-d", "rejected", damaged], env=pg, capture_output=True)
            assert bad.returncode != 0
            with psycopg.connect(**{**args, "dbname": "rejected"}) as rejected:
                assert rejected.execute("SELECT to_regclass('public.company')").fetchone() == (None,)
            assert db.execute("SELECT company_uuid FROM company").fetchone() == (uuid,)
            db.execute("CREATE DATABASE restored TEMPLATE template0")
            subprocess.run([*restore, "-d", "restored", dump], env=pg, check=True)
            with psycopg.connect(**{**args, "dbname": "restored"}) as restored:
                assert restored.execute("SELECT company_uuid FROM company").fetchone()[0] == uuid
                assert restored.execute("SELECT count(*) FROM receipt").fetchone()[0] == 4
                assert restored.execute("SELECT paused FROM company").fetchone() == (1,)
                assert restored.execute("SELECT last_seq FROM event_counter").fetchone() == (4,)
                assert restored.execute("SELECT max(seq) FROM event").fetchone() == (4,)
                assert restored.execute("SELECT count(*) FROM project").fetchone() == (2,)
                assert restored.execute("SELECT prompt FROM run WHERE id='r'").fetchone() == ("測試",)
                assert restored.execute("""SELECT held,sum(reserved) FROM budget JOIN run USING(period)
                    JOIN usage ON usage.run_id=run.id WHERE status='pending' GROUP BY held""").fetchone() == (7, 7)
                assert restored.execute("SELECT name FROM project WHERE archived_at IS NOT NULL").fetchone()[0] == "秘密甲"
        cli("--stop", check=True)
        assert child.wait(timeout=20) == 0
        child = start()
        with psycopg.connect(**args) as db:
            assert db.execute("SELECT company_uuid FROM company").fetchone()[0] == uuid
            assert db.execute("SELECT limit_usd_micro,held FROM budget").fetchall() == [(100, 7)]
            assert not request("ledger", "system.status")["ledger_mismatch"]
            db.execute("UPDATE budget SET held=8")
        cli("--stop", check=True)
        assert child.wait(timeout=20) == 0
        child = start()
        assert request("mismatch", "system.status")["ledger_mismatch"]
        request("blocked", "run.start", "reconciliation_required", project_id=first, session_id=sid,
                profile_id="fixture", max_output_tokens=1, prompt="test")
        with psycopg.connect(**args) as db:
            db.execute("INSERT INTO schema_migration VALUES (99)")
        cli("--stop", check=True)
        assert child.wait(timeout=20) == 0
        assert not (data / "postmaster.pid").exists()
        failure = cli("--serve")
        assert failure.returncode != 0 and "unsupported Arch schema" in failure.stderr
        assert not (data / "postmaster.pid").exists()
    finally:
        if child and child.poll() is None:
            cli("--stop")
            child.wait(timeout=25)
        if (data / "postmaster.pid").exists():
            subprocess.run([binary / "pg_ctl", "-D", data, "-m", "fast", "-w", "stop"], env=env, check=True)
        if service:
            service.close()


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use a non-root Linux account")
    with tempfile.TemporaryDirectory(prefix="arch-02-") as directory:
        check(Path(directory))
    print("Managed PostgreSQL, scope, receipts, archive, recovery and version guard OK")
