"""Private, offline CPU worker. Launched from embedded source by Core, with -I."""

import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import sys


def offline():
    # Apply before importing native inference libraries. No inherited sockets.
    lib = c.CDLL("libseccomp.so.2")
    lib.seccomp_init.restype = c.c_void_p
    ctx = c.c_void_p(lib.seccomp_init(0x7FFF0000))  # SCMP_ACT_ALLOW
    if not ctx:
        raise RuntimeError
    for name in (b"socket", b"connect", b"socketpair", b"io_uring_setup"):
        number = lib.seccomp_syscall_resolve_name(name)
        if number < 0 or lib.seccomp_rule_add(ctx, 0x50001, number, 0):
            raise RuntimeError
    if lib.seccomp_load(ctx):
        raise RuntimeError
    lib.seccomp_release(ctx)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def main():
    offline()
    import numpy as np
    import onnxruntime as ort
    from tokenizers import Tokenizer

    ort.disable_telemetry_events()
    folder = Path(sys.argv[1])
    model, tokenizer = folder / "model.onnx", folder / "tokenizer.json"
    recipe = "arch-bge-m3-cls-l2-v1:" + digest(model) + ":" + digest(tokenizer)
    fingerprint = hashlib.sha256(recipe.encode()).hexdigest()
    if fingerprint != sys.argv[2]:
        raise ValueError
    tokens = Tokenizer.from_file(str(tokenizer))
    tokens.no_truncation()
    tokens.no_padding()
    pad = tokens.token_to_id("<pad>")
    if pad is None:
        raise ValueError
    options = ort.SessionOptions()
    options.intra_op_num_threads = 1
    options.inter_op_num_threads = 1
    options.enable_cpu_mem_arena = False
    session = ort.InferenceSession(str(model), options, providers=["CPUExecutionProvider"])
    names = {i.name for i in session.get_inputs()}
    if names not in ({"input_ids", "attention_mask"}, {"input_ids", "attention_mask", "token_type_ids"}):
        raise ValueError
    print(fingerprint, flush=True)
    for line in sys.stdin:
        request = json.loads(line)
        batch = tokens.encode_batch(request["texts"], add_special_tokens=True)
        length = max(len(row.ids) for row in batch)
        if not 1 <= len(batch) <= 8 or not 1 <= length <= 1024:
            raise ValueError
        ids = np.full((len(batch), length), pad, dtype=np.int64)
        mask = np.zeros_like(ids)
        for i, row in enumerate(batch):
            if not row.ids:
                raise ValueError
            ids[i, : len(row.ids)] = row.ids
            mask[i, : len(row.ids)] = row.attention_mask
        feed = {"input_ids": ids, "attention_mask": mask}
        if "token_type_ids" in names:
            feed["token_type_ids"] = np.zeros_like(ids)
        hidden = session.run(["last_hidden_state"], feed)[0]
        if hidden.shape != (len(batch), length, 1024):
            raise ValueError
        vectors = hidden[:, 0, :].astype(np.float32)
        norms = np.linalg.norm(vectors, axis=1, keepdims=True)
        if not np.isfinite(norms).all() or (norms <= 0).any():
            raise ValueError
        print(
            json.dumps(
                {"batch": request["batch"], "vectors": (vectors / norms).tolist()},
                allow_nan=False,
                separators=(",", ":"),
            ),
            flush=True,
        )


if __name__ == "__main__":
    try:
        main()
    except Exception:
        os._exit(1)
