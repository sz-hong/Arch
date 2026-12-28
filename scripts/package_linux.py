"""Pack a prebuilt, unprivileged Linux integration trial, never the user's data."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    if subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT):
        raise SystemExit("請先提交變更再建置及打包。")
    files = {name: ROOT / "target/debug" / name for name in ("arch-core", "arch-desktop")}
    files["shop.json"] = ROOT / "examples/orders/shop.json"
    for name in ("arch.py", "README.md"):
        files[name] = ROOT / "scripts/linux" / name
    with tempfile.TemporaryDirectory() as tmp:
        build = Path(tmp) / "BUILD.txt"
        build.write_text(f"Arch integration trial\nLinux x86_64 debug custom-protocol\nGit {revision}\n")
        files["BUILD.txt"] = build
        checks = Path(tmp) / "SHA256SUMS"
        with checks.open("w") as out:
            for name, path in files.items():
                if path.is_symlink() or not path.is_file():
                    raise SystemExit(f"Missing regular file: {name}")
                with path.open("rb") as source:
                    digest = hashlib.file_digest(source, "sha256").hexdigest()
                print(digest, " *" + name, sep="", file=out)
        files["SHA256SUMS"] = checks
        with tarfile.open(args.output, "x:gz") as archive:
            for name, path in files.items():
                info = archive.gettarinfo(str(path), "Arch-Linux/" + name)
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                info.mode = 0o755 if name.startswith("arch-") else 0o644
                with path.open("rb") as src:
                    archive.addfile(info, src)


if __name__ == "__main__":
    main()
