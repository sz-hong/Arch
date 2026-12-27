"""Provision or verify a pinned single-file BGE-M3 export. Core never downloads files."""

import argparse
import hashlib
from pathlib import Path
import shlex
import sys
import tempfile
import urllib.request

REVISION = "4de13258303883538bd53b696b452bf8099f0858"
BASE = f"https://huggingface.co/Xenova/bge-m3/resolve/{REVISION}"
TOKENIZER = ("tokenizer.json", 17082821, "6710678b12670bc442b99edc952c4d996ae309a7020c1fa0096dd245c2faf790")
MODELS = {
    "int8": (
        "onnx/model_int8.onnx",
        568456694,
        "a206e10e995aa2a833924bcd725ba5dd6c3425cd34bac3cf2b5677cd2a1c51d6",
    ),
    "fp16": (
        "onnx/model_fp16.onnx",
        1133992936,
        "4f1a646a3d4f39985589e9991a717044ede8278617fe55e3d246838bc05055e9",
    ),
}


def verify(folder, variant):
    hashes = []
    for name, (_, size, expected) in (("model.onnx", MODELS[variant]), ("tokenizer.json", TOKENIZER)):
        path = folder / name
        if path.is_symlink() or not path.is_file() or path.stat().st_size != size:
            raise ValueError(f"missing or unexpected {name}")
        with path.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                raise ValueError(f"SHA-256 mismatch for {name}")
        hashes.append(expected)
    return hashlib.sha256(("arch-bge-m3-cls-l2-v1:" + ":".join(hashes)).encode()).hexdigest()


def fetch(folder, variant):
    """Never publish partial files or modify a previously installed model."""
    if folder.is_symlink() or folder.exists():
        raise FileExistsError(f"destination already exists: {folder}")
    folder.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=folder.parent, prefix=".bge-") as directory:
        temp = Path(directory)
        for name, (remote, size, _) in (("model.onnx", MODELS[variant]), ("tokenizer.json", TOKENIZER)):
            with urllib.request.urlopen(f"{BASE}/{remote}", timeout=120) as response, (temp / name).open(
                "xb"
            ) as output:
                if response.status != 200 or not response.url.startswith("https://"):
                    raise ValueError("Expected complete HTTPS response")
                while chunk := response.read(1024 * 1024):
                    if output.tell() + len(chunk) > size:
                        raise ValueError(f"unexpected {name} length")
                    output.write(chunk)
        verify(temp, variant)
        temp.rename(folder)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["fetch", "verify"])
    parser.add_argument("variant", choices=MODELS)
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    folder = args.folder.absolute()
    try:
        if args.action == "fetch":
            fetch(folder, args.variant)
        fingerprint = verify(folder, args.variant)
    except (ValueError, OSError) as exc:
        raise SystemExit(str(exc)) from None
    print("export ARCH_EMBED_PYTHON=" + shlex.quote(sys.executable))
    print("export ARCH_BGE_M3_DIR=" + shlex.quote(str(folder)))
    print("export ARCH_BGE_M3_SHA256=" + fingerprint)
