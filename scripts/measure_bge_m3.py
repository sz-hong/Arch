"""Offline Stage 16 evaluation against the real Core. Only synthetic Traditional Chinese data."""

import argparse
import json
import os
from pathlib import Path
import platform
import select
import statistics
import subprocess
import sys
import tempfile
import time

import numpy as np
import onnxruntime as ort
import psycopg
from tokenizers import Tokenizer

from bge_m3 import MODELS, REVISION, verify
from check_storage import check

# Each question has exactly one target and one linked piece of supporting evidence.
CASES = [
    (
        "網頁等很久才顯示，該從何處著手？",
        "慢查詢可透過複合索引降低資料庫回應延遲。",
        "壓測記錄顯示 P95 從八百降至六十毫秒。",
    ),
    (
        "客人為什麼不願意繼續付錢？",
        "分析訂閱用戶的流失原因，優先訪談取消續約者。",
        "訪談逐字稿中有七人提到價格調漲。",
    ),
    (
        "程式改壞了，能回到昨天的版本嗎？",
        "部署失敗時可回滾至上一個穩定的發行版。",
        "演練記錄顯示映像檔可在三分鐘內重新上線。",
    ),
    ("如何避免同一張訂單扣兩次款？", "付款服務以冪等鍵阻止重複收費。", "模擬斷線重送後帳本只有一筆交易。"),
    (
        "新創團隊怎麼找到第一批買家？",
        "早期獲客可透過目標社群邀請潛在客戶參加試用。",
        "首週邀請函帶來三十位註冊者。",
    ),
    (
        "同事離職後還能登入嗎？",
        "員工離開公司時須立即停用帳號並撤銷存取權。",
        "稽核記錄確認既有憑證均被拒絕。",
    ),
    ("硬碟壞掉以後要怎麼救回文件？", "異地備份可在儲存設備故障時還原資料。", "上次災難演習的檔案雜湊一致。"),
    (
        "推論時記憶體快用完了怎麼辦？",
        "降低批次大小與量化權重可以減少模型的 RAM 需求。",
        "實驗報告比較了八位元和半精度的資源消耗。",
    ),
    (
        "這個月還可以花多少？",
        "可用預算等於每月上限扣除已結算支出與預留額度。",
        "財務部於月底核對帳單與保留款。",
    ),
    ("手機收不到驗證碼怎麼處理？", "簡訊傳送失敗時可改用電子郵件進行身分確認。", "備援通道測試已通過。"),
]


# Positive lexical controls, in the same order as CASES.
KEYWORDS = [
    "複合索引",
    "流失原因",
    "部署失敗",
    "冪等鍵",
    "早期獲客",
    "停用帳號",
    "異地備份",
    "量化權重",
    "可用預算",
    "簡訊傳送",
]


def millis(start):
    return round((time.monotonic() - start) * 1000, 1)


def memory(pid, field):
    status = Path(f"/proc/{pid}/status").read_text().splitlines()
    return round(int(next(line for line in status if line.startswith(field + ":")).split()[1]) / 1024, 1)


def worker_pid(parent):
    for path in Path("/proc").glob("[0-9]*/status"):
        try:
            if f"PPid:\t{parent}" in path.read_text().splitlines() and (
                b"arch-bge-m3-cls-l2-v1:" in (path.parent / "cmdline").read_bytes()
            ):
                return int(path.parent.name)
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
    raise RuntimeError("Could not locate embedding worker")


def cold_start(folder, fingerprint):
    # Same embedded source, clean process and private pipe as the Core launcher.
    source = Path(__file__).resolve().parents[1] / "crates/adapters/src/postgres/embedding.py"
    start = time.monotonic()
    with subprocess.Popen(
        [sys.executable, "-I", "-B", "-u", "-c", source.read_text(), str(folder), fingerprint],
        env={"TOKENIZERS_PARALLELISM": "false", "OPENBLAS_NUM_THREADS": "1"},
        cwd=folder,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as child:
        try:

            if (
                not select.select([child.stdout], [], [], 90)[0]
                or child.stdout.readline().strip() != fingerprint
            ):
                raise RuntimeError("Worker handshake failed")
            elapsed = millis(start)
            child.stdin.close()
            child.wait(timeout=5)
            return elapsed
        finally:
            if child.poll() is None:
                child.kill()


def single_reference(folder, vectors):
    # Independently tokenize each string without padding and use an all-ones mask.
    # This tests batching and pooling against the same export, not PyTorch parity.
    tokens = Tokenizer.from_file(str(folder / "tokenizer.json"))
    tokens.no_padding()
    tokens.no_truncation()
    options = ort.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    options.enable_cpu_mem_arena = False
    ort.disable_telemetry_events()
    session = ort.InferenceSession(str(folder / "model.onnx"), options, providers=["CPUExecutionProvider"])
    scores = []
    for text, vector in vectors.items():
        ids = np.array([tokens.encode(text).ids], dtype=np.int64)
        assert ids[0, 0] == tokens.token_to_id("<s>") and ids[0, -1] == tokens.token_to_id("</s>")
        output = session.run(["last_hidden_state"], {"input_ids": ids, "attention_mask": np.ones_like(ids)})[
            0
        ]
        cls = output[0, 0].astype(np.float64)
        scores.append(float(np.dot(vector, cls / np.linalg.norm(cls))))
    return round(min(scores), 6)


def seed(request):
    def scope(key):
        p = request("project-" + key, "project.create", name=key)["project_id"]
        s = request("session-" + key, "session.create", project_id=p)["session_id"]
        return dict(project_id=p, session_id=s)

    scope_a, scope_b = scope("A"), scope("B")

    def publish(key, text, scope=scope_a, **params):
        return request(key, "memory.publish", **scope, text=text, **params)["source_id"]

    private = publish("private", CASES[0][0], scope_b)
    obsolete = publish("obsolete", CASES[0][0])
    revoked = publish("revoked", CASES[1][0])
    request("remove", "memory.revoke", **scope_a, source_id=revoked)
    pairs = []
    for i, (_, fact, proof) in enumerate(CASES):
        target = publish(f"fact-{i}", fact, **({"supersedes": obsolete} if not i else {}))
        evidence = publish(f"proof-{i}", proof, links=[dict(target_id=target, relation="supports")])
        pairs.append((target, evidence))
    return scope_a, pairs, {private, obsolete, revoked}


def evaluate(request, scope, pairs, forbidden, queries):
    metrics = {}
    valid = {source for pair in pairs for source in pair}
    for name, semantic, hops in [("lexical", False, 0), ("hybrid", True, 0), ("graph", True, 2)]:
        top1 = top3 = evidence = 0
        times = []
        missed = []
        for n, (query, (target, proof)) in enumerate(zip(queries, pairs, strict=True), 1):
            start = time.monotonic()
            result = request(
                "search", "memory.search", **scope, query=query, semantic=semantic, hops=hops, limit=3
            )
            times.append(millis(start))
            assert result["semantic"] == ("ready" if semantic else "disabled"), result["semantic"]
            ids = [i["source_id"] for i in result["items"]]
            assert not forbidden.intersection(ids) and set(ids) <= valid
            assert all(e["source_id"] in ids and e["target_id"] in ids for e in result["edges"])
            seeds = [i["source_id"] for i in result["items"] if i["depth"] == 0]
            top1 += seeds[:1] == [target]
            top3 += target in seeds
            if target not in seeds:
                missed.append(n)
            evidence += target in ids and proof in ids
            if hops and target in seeds:
                assert any(
                    e == dict(source_id=proof, target_id=target, relation="supports") for e in result["edges"]
                )
        metrics[name] = dict(
            hit_at_1=top1,
            hit_at_3=top3,
            complete_pairs=evidence,
            missed_at_3=missed,
            median_ms=round(statistics.median(times), 1),
        )
    return metrics


def measure(home, variant, folder, dataset, previous):
    fingerprint = verify(folder, variant)
    os.environ.update(
        ARCH_EMBED_PYTHON=sys.executable,
        ARCH_BGE_M3_DIR=str(folder),
        ARCH_BGE_M3_SHA256=fingerprint,
        ARCH_EMBED_IDLE_SECONDS="3",
    )
    metrics = dict(model_hash=fingerprint, cold_ms=cold_start(folder, fingerprint))
    pids = []
    vectors = {}

    def scenario(request, cli, restart):
        if not dataset:
            request(
                "hold",
                "limits.set",
                period=request("status", "system.status")["period"],
                limit_usd_micro=0,
                max_active=0,
            )
            dataset.extend(seed(request))
        scope, pairs, forbidden = dataset
        request("resume-" + variant, "system.resume", reason="benchmark")
        request(
            "go-" + variant,
            "limits.set",
            period=request("status", "system.status")["period"],
            limit_usd_micro=0,
            max_active=1,
        )

        def status():
            return request("coverage", "memory.index_status", **scope)

        before = status()
        assert (
            before["total"] == before["missing"] == len(CASES) * 2 and before["model_hash"] == fingerprint
        ), before
        if previous:
            request("stale", "memory.reindex", "model_mismatch", **scope, model_hash=previous)
        start = time.monotonic()
        assert request("fill-" + variant, "memory.reindex", **scope, model_hash=fingerprint)["queued"]
        while status()["state"] != "current":
            if millis(start) > 135000:
                raise TimeoutError(status())
            time.sleep(0.1)
        metrics["index_ms"] = millis(start)
        worker = worker_pid(pids[0])
        metrics["paraphrase"] = evaluate(request, scope, pairs, forbidden, [row[0] for row in CASES])
        metrics["keyword"] = evaluate(request, scope, pairs, forbidden, KEYWORDS)
        assert metrics["keyword"]["lexical"]["hit_at_1"] == len(KEYWORDS)
        metrics["worker_peak_mib"] = memory(worker, "VmHWM")
        metrics["worker_rss_mib"] = memory(worker, "VmRSS")
        assert worker_pid(pids[0]) == worker
        start = time.monotonic()
        while Path(f"/proc/{worker}").exists():
            if millis(start) > 8000:
                raise TimeoutError("Worker did not exit")
            time.sleep(0.1)
        metrics["core_after_idle_mib"] = memory(pids[0], "VmRSS")
        with psycopg.connect(
            host=str(home / ".arch-ipc"),
            dbname="postgres",
            user="arch_admin",
            password=(home / "data/Arch/database.key").read_text(),
        ) as db:
            rows = db.execute(
                """SELECT m.body,e.embedding::text FROM memory_embedding e
                JOIN memory_source m ON e.source_id=m.id WHERE model_hash=%s""",
                (fingerprint,),
            ).fetchall()
            assert len(rows) == len(CASES) * 2
            for body, raw in rows:
                vec = np.asarray(json.loads(raw))
                assert vec.shape == (1024,) and abs(np.linalg.norm(vec) - 1) < 1e-5
                vectors[body] = vec

    check(home, scenario, started=lambda pid, pg: pids.append(pid))
    metrics["min_single_batch_cosine"] = single_reference(folder, vectors)
    return metrics, vectors


if __name__ == "__main__":
    if not __debug__ or platform.system() != "Linux" or platform.machine() != "x86_64" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux x86_64 with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--int8", type=Path, required=True)
    parser.add_argument("--fp16", type=Path)
    args = parser.parse_args()
    report = dict(revision=REVISION, questions_per_set=len(CASES), onnxruntime=ort.__version__, models={})
    with tempfile.TemporaryDirectory(prefix="arch16-") as directory:
        dataset = []
        previous = None
        for variant in MODELS:
            folder = getattr(args, variant)
            if not folder:
                continue
            result, vectors = measure(Path(directory), variant, folder.resolve(), dataset, previous)
            report["models"][variant] = result
            print(variant, result, file=sys.stderr, flush=True)
            if previous:
                assert set(first) == set(vectors)
                report["min_cross_model_cosine"] = round(
                    min(float(first[k] @ vectors[k]) for k in vectors), 6
                )
            first = vectors
            previous = result["model_hash"]
        if args.fp16:
            # Roll back without loading weights. A matching index must be immediately reusable.
            os.environ.update(
                ARCH_BGE_M3_DIR=str(args.int8.resolve()),
                ARCH_BGE_M3_SHA256=report["models"]["int8"]["model_hash"],
            )

            def rollback(request, cli, restart):
                state = request("status", "memory.index_status", **dataset[0])
                assert state["state"] == "current" and state["indexed"] == len(CASES) * 2
                assert not request("back", "memory.reindex", **dataset[0], model_hash=state["model_hash"])[
                    "queued"
                ]

            check(Path(directory), rollback)
            report["rollback_reused_index"] = True
    print(json.dumps(report, indent=2))
