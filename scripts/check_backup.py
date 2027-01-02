"""Restore a disposable, encrypted Arch company with real Git and separate order DB."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from unittest.mock import patch

from arch_backup import digest, validate
from check_orders import setup, CATALOG, api
from check_storage import check


def exercise(base, bind=None):
    src, dst = base / "src", base / "dst"
    src.mkdir(mode=0o700)
    dst.mkdir(mode=0o700)
    (dst / "data").mkdir(mode=0o700)
    archive = base / "company.arch"
    identity = base / "recovery.key"
    subprocess.run(["age-keygen", "-o", identity], check=True, capture_output=True)
    public = subprocess.check_output(["age-keygen", "-y", identity], text=True).strip()
    env = dict(os.environ, HOME=str(src), XDG_DATA_HOME=str(src / "data"))

    def run(*args, reject=None):
        result = subprocess.run([sys.executable, "-B", Path(__file__).with_name("arch_backup.py"), *args],
                                capture_output=True, text=True, env=env, timeout=90)
        if reject:
            assert result.returncode and reject in result.stderr, result.stderr
            return
        assert result.returncode == 0, result.stderr
        return json.loads(result.stdout)

    def shop(r, p, head):
        service = r("start", "orders.start", project_id=p, head=head)
        ticket = r("ticket", "orders.ticket", project_id=p, session_id=service["session_id"], account="customer")
        return service, api(service, "login", body=ticket)["token"]

    def attach(home, profile):
        with patch.dict(os.environ, HOME=str(home), XDG_DATA_HOME=str(home / "data")):
            bind(profile)

    def seed(r, cli, restart):
        p = setup(r)
        r("other", "project.create", name="Second")
        s = r("session", "session.create", project_id=p)
        mem = r("memory", "memory.publish", project_id=p, session_id=s["session_id"], text="Orbit demo")
        head = r("save", "workspace.save", project_id=p, head="", path="shop.json", content=CATALOG)["oid"]
        service, token = shop(r, p, head)
        order = api(service, "orders", token, {"nonce": "synthetic-order-01", "cart": {"latte": 1}})
        r("stop", "orders.stop", project_id=p, session_id=service["session_id"])
        run("preview", reject="stop Arch Core")
        profile = None
        if bind:
            profile = r("profile", "profile.create", kind="chat_completions", model="sample",
                        endpoint="https://127.0.0.1:4444/v1/chat/completions",
                        limits=dict(context_tokens=8192, max_output_tokens=32, input_micro_per_million=1000000,
                                    output_micro_per_million=2000000, price_version="test-1"))["profile_id"]
            attach(src, profile)
            assert r("key", "profile.check", profile_id=profile)["available"]
        return p, s["session_id"], mem["source_id"], head, order, profile

    p, sid, source, head, order, profile = check(src, seed, model=False)
    run("preview", reject="pause the company")
    check(src, lambda r, *_: r("halt", "system.pause", reason="backup"), model=False)
    root = src / "data/Arch"
    marker = root / "managed-v1"
    marker.rename(base / "missing")
    run("preview", reject="incomplete snapshot")
    (base / "missing").rename(marker)
    extra = root / "studio/link"
    extra.symlink_to(identity)
    run("preview", reject="links and special files")
    extra.unlink()
    preview = run("preview")
    assert len(preview["inventory"]["projects"]) == 2
    create = ["export", archive, "--recipient", public]
    result = run(*create)
    assert preview["inventory"] == result["inventory"] and result["bytes"] == preview["bytes"]
    run(*create, reject="choose a new external file")
    common = ["--identity", identity, "--sha256", result["sha256"]]
    assert run("verify", archive, *common) == result
    dest = dst / "data/Arch"
    run("restore", archive, dest, "--identity", identity, "--sha256", "0" * 64, reject="archive digest")
    damaged = base / "damaged.arch"
    with archive.open("rb") as source_file:
        damaged.write_bytes(source_file.read(200))
    run("restore", damaged, dest, "--identity", identity, "--sha256", digest(damaged), reject="Snapshot rejected")
    assert not list(dest.parent.iterdir())
    assert run("restore", archive, dest, *common) == result
    run("restore", archive, dest, *common, reject="new Arch directory")
    assert (root / "database.key").read_bytes() == (dest / "database.key").read_bytes()
    assert not (dest / "postgres.log").exists()
    assert (dest / "managed-v1").read_bytes().startswith(b"restore-v1:")
    assert not (root / "managed-v1").read_bytes()
    for name in ("../escape", "/absolute", "postgres/../other"):
        try:
            validate(dict(result, entries=[[name, None, None]]))
        except ValueError as exc:
            assert "unsafe" in str(exc)
        else:
            raise AssertionError(name)

    def read(r, cli, restart):
        assert r("status", "system.status")["paused"]
        assert r("p", "project.create", name="Mori Studio")["project_id"] == p
        assert r("read", "workspace.read", project_id=p, head=head, path="shop.json")["content"] == CATALOG
        assert r("mem", "memory.get", project_id=p, session_id=sid, source_id=source)["text"] == "Orbit demo"
        if bind:
            assert not r("key", "profile.check", profile_id=profile)["available"]
            attach(dst, profile)
            restart(clean=True)
            assert r("key", "profile.check", profile_id=profile)["available"]
            cli("--forget-key", profile, check=True)
            assert not r("key", "profile.check", profile_id=profile)["available"]
        r("resume-copy", "system.resume", reason="test")
        service, token = shop(r, p, head)
        restored, = api(service, "orders", token)["orders"]
        assert (restored["id"], restored["total"]) == (order["id"], order["total"])
        r("stop-after", "orders.stop", project_id=p, session_id=service["session_id"])

    check(dst, read, model=False)
    if bind:
        assert check(src, lambda r, *_: r("key", "profile.check", profile_id=profile), model=False)["available"]
        print("Restored keyring scope isolated across restart, rebind and deletion OK")
    print("Encrypted company export, integrity, no overwrite, paused restore, receipts, memory, Git and orders OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch46-") as folder:
        exercise(Path(folder))
