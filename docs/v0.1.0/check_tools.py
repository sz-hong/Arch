"""Synthetic tool policy and PostgreSQL dispatch examples. No external actions."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass, replace
from hashlib import sha256
import json
from threading import Barrier


@dataclass(frozen=True)
class Intent:
    operation: str = "op1"
    project: str = "p1"
    subject: str = "engineer"
    target: str = "release-A"
    artifact: str = "commit1"
    adapter: str = "mcp"
    schema: str = "schema1"
    capability: str = "release.publish"


@dataclass(frozen=True)
class Grant:
    project: str = "p1"
    subject: str = "engineer"
    active: bool = True
    frozen: bool = False
    isolated: bool = True
    publish: bool = True
    target: str = "release-A"
    expires: int = 20
    publish_hash: str = ""
    local_window: str = ""


def digest(intent):
    return sha256(json.dumps(asdict(intent), sort_keys=True).encode()).hexdigest()


def decide(intent, grant, *, pending=False, now=10, local=None):
    if (now >= grant.expires or not grant.active or grant.frozen or not grant.isolated
            or (intent.project, intent.subject) != (grant.project, grant.subject)):
        return "deny"
    # The fixture maps registered operations to effects, never trusting model labels.
    if intent.target != grant.target or intent.adapter not in {"mcp", "browser", "desktop", "shell"}:
        return "deny"
    if local is not None:
        window, focused, epoch, current_epoch, owner_control = local
        if (intent.adapter != "desktop" or not grant.local_window or window != grant.local_window
                or not focused or epoch != current_epoch or owner_control):
            return "deny"
    if intent.capability == "release.receipt":
        return "allow"
    if intent.capability != "release.publish" or not grant.publish:
        return "deny"
    # pending refers to the same target and artifact across adapters.
    if pending:
        return "reconcile"
    return "allow" if grant.publish_hash == digest(intent) else "deny"


def select_sandbox(workload, allowed, required, verified):
    """Synthetic capabilities of one available instance per backend."""
    preferences = {
        "native": ("os", "container", "vm"),
        "module": ("wasm",),
        "untrusted": ("container", "vm"),
        "desktop": ("os", "vm"),
    }
    for backend in preferences.get(workload, ()):
        if backend in allowed and backend in verified and required <= verified[backend]:
            return backend
    return None


def check_sandbox():
    limits = {"memory", "timeout"}
    verified = {"os": limits, "container": limits | {"mounts"},
                "vm": limits | {"mounts", "guest_kernel"},
                "wasm": limits | {"host_imports"}}
    allowed = set(verified)
    assert select_sandbox("native", allowed, limits, verified) == "os"
    assert select_sandbox("module", allowed, limits | {"host_imports"}, verified) == "wasm"
    assert select_sandbox("native", allowed, limits | {"mounts"}, verified) == "container"
    assert select_sandbox("untrusted", allowed, limits | {"guest_kernel"}, verified) == "vm"
    assert select_sandbox("untrusted", {"container"}, {"guest_kernel"}, verified) is None
    assert select_sandbox("native", allowed, {"guest_kernel", "host_imports"}, verified) is None
    assert select_sandbox("module", allowed - {"wasm"}, limits, verified) is None
    assert select_sandbox("desktop", allowed, {"window_scope"}, verified) is None
    assert select_sandbox("native", allowed, limits, {}) is None
    assert select_sandbox("unknown", allowed, limits, verified) is None
    print("Sandbox selection OK (10 synthetic cases)")


def check_policy():
    op = Intent()
    grant = Grant(publish_hash=digest(op))
    assert decide(op, Grant()) == "deny"
    assert decide(op, grant) == "allow"
    assert decide(op, grant, now=20) == "deny"
    desktop = replace(op, adapter="desktop", capability="release.receipt")
    live = ("window-A", True, 2, 2, False)
    assert decide(desktop, grant, local=live) == "deny"
    shared = replace(grant, local_window="window-A")
    assert decide(desktop, shared, local=live) == "allow"
    for invalid in [("window-B", True, 2, 2, False), ("window-A", False, 2, 2, False),
                    ("window-A", True, 2, 3, False), ("window-A", True, 2, 2, True)]:
        assert decide(desktop, shared, local=invalid) == "deny"
    for change in (dict(active=False), dict(frozen=True), dict(isolated=False),
                   dict(project="p2"), dict(subject="other")):
        assert decide(op, replace(grant, **change)) == "deny"
    for field in ("target", "artifact", "schema", "operation", "adapter", "capability"):
        assert decide(replace(op, **{field: "changed"}), grant) == "deny"
    for adapter in ("mcp", "browser", "desktop", "shell"):
        alternate = replace(op, operation="op2", adapter=adapter)
        receipt = replace(alternate, capability="release.receipt")
        assert decide(receipt, replace(grant, isolated=False)) == "deny"
        assert decide(alternate, replace(grant, publish=False)) == "deny"
        assert decide(alternate, grant, pending=True) == "reconcile"
        assert decide(replace(alternate, capability="release.receipt"), grant, pending=True) == "allow"
    print("Tool examples OK (sandbox, desktop takeover, scope, freeze, expiry, changed intent, pending publication)")


def check_postgres(connect):
    # Test-only schema shared by two connections in the disposable cluster.
    with connect() as db:
        db.execute("""
            CREATE TABLE tool_fixture (
                id text PRIMARY KEY, state text NOT NULL, active boolean NOT NULL,
                consumed boolean NOT NULL DEFAULT false, held bigint NOT NULL DEFAULT 0
            );
            CREATE TABLE dispatch_log (operation text NOT NULL);
            INSERT INTO tool_fixture(id,state,active)
            VALUES ('race','prepared',true), ('revoked','prepared',false),
                   ('lost','unknown',true), ('abort','prepared',true);
        """)
        gate = Barrier(2, timeout=10)

        def claim(key, *, race=False, rollback=False):
            with connect() as conn, conn.transaction(force_rollback=rollback):
                if race:
                    gate.wait()
                row = conn.execute("""
                    UPDATE tool_fixture SET state='dispatching', consumed=true, held=held+70
                    WHERE id=%s AND state='prepared' AND active AND NOT consumed
                    RETURNING id
                """, (key,)).fetchone()
                if row:
                    conn.execute("INSERT INTO dispatch_log VALUES (%s)", row)
            return bool(row) and not rollback

        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [pool.submit(claim, "race", race=True) for _ in range(2)]
            assert sorted(job.result() for job in jobs) == [False, True]
        for key in ("race", "revoked", "lost"):
            assert not claim(key)
        assert not claim("abort", rollback=True)
        assert db.execute("SELECT state,consumed,held FROM tool_fixture WHERE id='abort'").fetchone() == (
            "prepared", False, 0)
        assert db.execute("SELECT operation FROM dispatch_log").fetchall() == [("race",)]
        assert db.execute("SELECT sum(held) FROM tool_fixture").fetchone() == (70,)
    print("PostgreSQL tool claim OK (one winner, one event, one hold, rollback)")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    parser = argparse.ArgumentParser()
    parser.add_argument("--postgres", action="store_true")
    args = parser.parse_args()
    check_sandbox()
    check_policy()
    if args.postgres:
        from check import temporary_cluster
        with temporary_cluster() as (connect, _, _):
            check_postgres(connect)
