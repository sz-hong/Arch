"""Optional Linux x86_64 test. Use a tiny synthetic ONNX graph, never production weights."""

import hashlib
import os
import signal
from pathlib import Path
import sys
import tempfile
import time

import numpy as np
from onnx import TensorProto, helper, numpy_helper, save
import psycopg
from tokenizers import Tokenizer, models, pre_tokenizers

from check_storage import check


def fixture(folder, alternate=False):
    # Two terms share a direction, one unrelated term is orthogonal.
    vocab = {"<pad>": 0, "<unk>": 1, "latency": 2, "delay": 3, "other": 4}
    tokens = Tokenizer(models.WordLevel(vocab, unk_token="<unk>"))
    tokens.pre_tokenizer = pre_tokenizers.Whitespace()
    tokens.save(str(folder / "tokenizer.json"))
    table = np.zeros((5, 1024), dtype=np.float32)
    table[1, 1], table[2:4, 2], table[4, 3] = 3, 5, 7
    graph = helper.make_graph(
        [
            helper.make_node("Mul", ["input_ids", "attention_mask"], ["ids"]),
            helper.make_node("Gather", ["table", "ids"], ["last_hidden_state"]),
        ],
        "synthetic",
        [
            helper.make_tensor_value_info(name, TensorProto.INT64, ["batch", "length"])
            for name in ("input_ids", "attention_mask")
        ],
        [helper.make_tensor_value_info("last_hidden_state", TensorProto.FLOAT, ["batch", "length", 1024])],
        [numpy_helper.from_array(table, "table")],
    )
    save(
        helper.make_model(graph, ir_version=9, opset_imports=[helper.make_opsetid("", 17)]),
        folder / "model.onnx",
    )
    if alternate:
        with (folder / "tokenizer.json").open("ab") as f:
            f.write(b" ")
    digests = [
        hashlib.sha256((folder / name).read_bytes()).hexdigest() for name in ("model.onnx", "tokenizer.json")
    ]
    return hashlib.sha256(("arch-bge-m3-cls-l2-v1:" + ":".join(digests)).encode()).hexdigest()


def scenario(home, folder, pid, request, cli, restart):
    def workers():
        children = set()
        for path in Path("/proc").glob("[0-9]*/status"):
            try:
                if f"PPid:\t{pid}" in path.read_text().splitlines() and (
                    b"arch-bge-m3-cls-l2-v1:" in (path.parent / "cmdline").read_bytes()
                ):
                    children.add(path.parent.name)
            except (FileNotFoundError, PermissionError, ProcessLookupError):
                pass
        return children

    def scope(name):
        p = request("p" + name, "project.create", name=name)["project_id"]
        s = request("s" + name, "session.create", project_id=p)["session_id"]
        return dict(project_id=p, session_id=s)

    a, b = scope("A"), scope("B")

    def search(query="delay", **options):
        return request("q", "memory.search", **a, query=query, **options)

    def ready():
        until = time.monotonic() + 12
        while time.monotonic() < until:
            result = search()
            if result["semantic"] == "ready":
                return result["items"]
            time.sleep(0.1)
        raise AssertionError(result)

    request("resume", "system.resume", reason="test")
    period = request("status", "system.status")["period"]
    request("hold", "limits.set", period=period, limit_usd_micro=0, max_active=0)
    source = request("first", "memory.publish", **a, text="latency")["source_id"]
    request("more", "memory.publish", **a, text="other document")
    request("secret", "memory.publish", **b, text="latency confidential")
    assert search()["semantic"] == "busy" and not workers()
    fingerprint = os.environ["ARCH_BGE_M3_SHA256"]

    def status():
        return request("index", "memory.index_status", **a)

    before = status()
    assert before.pop("worker")["state"] == "stopped"
    assert before == dict(total=2, indexed=0, missing=2, model_hash=fingerprint, state="busy")
    request("held", "memory.reindex", "busy", **a, model_hash=fingerprint)
    request(
        "foreign",
        "memory.index_status",
        "memory_denied",
        project_id=b["project_id"],
        session_id=a["session_id"],
    )
    request("go", "limits.set", period=period, limit_usd_micro=0, max_active=1)
    local = search(semantic=False)
    assert local["semantic"] == "disabled" and not local["items"] and not workers()
    request("stale", "memory.reindex", "model_mismatch", **a, model_hash="0" * 64)
    assert status()["state"] == "pending" and not workers()
    queued = request("queue", "memory.reindex", **a, model_hash=fingerprint)
    assert queued["queued"]
    for _ in range(150):
        if status()["state"] == "current":
            break
        time.sleep(0.05)
    assert status()["indexed"] == 2
    assert request("queue", "memory.reindex", **a, model_hash=fingerprint) == queued
    assert not request("done", "memory.reindex", **a, model_hash=fingerprint)["queued"]
    items = ready()
    assert [(i["source_id"], i["reasons"]) for i in items] == [(source, ["semantic"])]
    first = workers()
    assert len(first) == 1
    info = status()["worker"]
    assert info["state"] == "idle" and info["peak_kib"] >= info["rss_kib"] > 0
    assert not search(visibility="project")["items"]
    assert search("latency")["items"][0]["reasons"] == ["lexical", "semantic"]
    with psycopg.connect(
        host=str(home / ".arch-ipc"),
        dbname="postgres",
        user="arch_admin",
        password=(home / "data/Arch/database.key").read_text(),
    ) as db:
        assert (
            db.execute(
                """SELECT count(*),bool_and(vector_dims(embedding)=1024 AND
            abs((embedding <#> embedding)+1)<0.0001 AND m.project_id=%s AND model_hash=%s)
            FROM memory_embedding e JOIN memory_source m ON m.id=e.source_id""",
                (a["project_id"], os.environ["ARCH_BGE_M3_SHA256"]),
            ).fetchone()
            == (2, True)
        )
        # Simulate an older model with the same dimension. It maps even the
        # unrelated passage to "delay". Neither ranking nor indexing may reuse it.
        db.execute(
            """UPDATE memory_embedding SET model_hash=repeat('f',64),
                   embedding=(SELECT embedding FROM memory_embedding WHERE source_id=%s)""",
            (source,),
        )
    assert [item["source_id"] for item in ready()] == [source]
    time.sleep(2)
    assert not workers()
    assert ready() and workers().isdisjoint(first)
    request("remove", "memory.revoke", **a, source_id=source)
    assert status()["total"] == status()["indexed"] == 1
    assert not ready()

    def configure(key, model, confirm=True, error=None):
        return request(
            key, "memory.configure", error, **a, model_hash=model, idle_seconds=2, confirm_company=confirm
        )

    configure("refuse", "off", False, "memory_denied")
    configure("unknown", "0" * 64, True, "model_mismatch")
    # Pause only the synthetic child, queue background work, then switch off
    # during inference. Re-enabling the same hash must not replay old jobs.
    (child,) = workers()
    os.kill(int(child), signal.SIGSTOP)
    try:
        pending = request("during", "memory.publish", **a, text="other in flight")["source_id"]
        for _ in range(100):
            if status()["worker"]["state"] == "computing":
                break
            time.sleep(0.01)
        assert status()["worker"]["state"] == "computing"
        assert request("waiting", "memory.reindex", **a, model_hash=fingerprint)["queued"]
        configure("off", "off")
        assert status()["state"] == "disabled" and search()["semantic"] == "disabled"
        for _ in range(120):
            if status()["worker"]["state"] == "disabled" and not workers():
                break
            time.sleep(0.025)
        assert not workers()
    finally:
        if child in workers():
            os.kill(int(child), signal.SIGCONT)
    configure("again", fingerprint)
    time.sleep(0.2)
    assert not workers() and status()["missing"] == 1
    request("remove-pending", "memory.revoke", **a, source_id=pending)
    alternate = os.environ["ARCH_BGE_M3_ALT_SHA256"]
    configure("alt", alternate)
    assert status()["missing"] == 1 and not ready()
    assert status()["model_hash"] == alternate and status()["worker"]["idle_seconds"] == 2
    configure("back", fingerprint)
    assert status()["state"] == "current"
    with (folder / "tokenizer.json").open("ab") as f:
        f.write(b" ")
    restart(clean=True)
    result = search("other")
    assert (
        result["semantic"] == "worker_unavailable" and result["items"][0]["text"] == "other document"
    ), result
    # A pre-existing incompatible index must not block the primary store.
    with psycopg.connect(
        host=str(home / ".arch-ipc"),
        dbname="postgres",
        user="arch_admin",
        password=(home / "data/Arch/database.key").read_text(),
    ) as db:
        assert db.execute("SELECT count(*),count(DISTINCT model_hash) FROM memory_embedding").fetchone() == (
            5,
            3,
        )
        db.execute("ALTER TABLE memory_embedding RENAME TO memory_embedding_legacy")
        db.execute("CREATE TABLE memory_embedding(embedding vector(3))")
    restart(clean=True)
    result = search("other")
    assert status()["state"] == "vector_unavailable"
    assert result["semantic"] == "vector_unavailable" and result["items"][0]["text"] == "other document"
    print("Synthetic ONNX, pgvector, isolation, gating, idle exit, revocation and fallback OK")


if __name__ == "__main__":
    if sys.platform != "linux" or os.uname().machine != "x86_64" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use a non-root Linux x86_64 account with assertions")
    with tempfile.TemporaryDirectory(prefix="arch15e-") as root:
        home = Path(root)
        folder = home / "fixture"
        folder.mkdir()
        alt = home / "alt"
        alt.mkdir()
        alt_hash = fixture(alt, alternate=True)
        os.environ.update(
            ARCH_BGE_M3_ALT_DIR=str(alt),
            ARCH_BGE_M3_ALT_SHA256=alt_hash,
            ARCH_EMBED_PYTHON=sys.executable,
            ARCH_BGE_M3_DIR=str(folder),
            ARCH_BGE_M3_SHA256=fixture(folder),
            ARCH_EMBED_IDLE_SECONDS="1",
        )
        pids = []
        check(
            home,
            lambda *args: scenario(home, folder, pids[0], *args),
            started=lambda pid, pg: pids.append(pid),
        )
