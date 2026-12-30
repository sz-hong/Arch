"""Pack a prebuilt, unprivileged Linux integration trial, never the user's data."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def write_launcher(archive, output):
    """Bind the exact compressed payload and installed file manifest to the launcher."""
    with archive.open("rb") as payload:
        digest = hashlib.file_digest(payload, "sha256").hexdigest()
        payload.seek(0)
        with tarfile.open(fileobj=payload, mode="r:gz") as package:
            manifest = package.extractfile("Arch-Linux/SHA256SUMS")
            if manifest is None:
                raise ValueError("Missing SHA256SUMS")
            with manifest:
                checks = hashlib.file_digest(manifest, "sha256").hexdigest()
        size = payload.seek(0, 2)
        payload.seek(0)
        template = (ROOT / "scripts/linux/launcher.sh").read_text(encoding="utf-8")
        header = template.replace("@SIZE@", str(size)).replace("@SHA@", digest).replace("@MANIFEST@", checks)
        with output.open("xb") as executable:
            executable.write(header.encode("utf-8"))
            shutil.copyfileobj(payload, executable)
    output.chmod(0o755)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument("--launcher", type=Path, help="另產生可直接執行的 Linux .run 單檔")
    args = parser.parse_args()
    if args.launcher and (args.launcher.exists() or args.launcher.resolve() == args.output.resolve()):
        parser.error("請為單檔啟動器指定獨立且尚未使用的路徑。")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    if subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT):
        raise SystemExit("請先提交變更再建置及打包。")
    files = {name: ROOT / "target/debug" / name for name in ("arch-core", "arch-desktop")}
    files["shop.json"] = ROOT / "examples/orders/shop.json"
    for name in ("arch.py", "README.md"):
        files[name] = ROOT / "scripts/linux" / name
    files["synthetic.py"] = ROOT / "scripts/synthetic.py"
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
    if args.launcher:
        write_launcher(args.output, args.launcher)


if __name__ == "__main__":
    main()
