"""Build portable desktop ZIPs from native release binaries on fresh hosted runners."""
import hashlib
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
RELEASE = ROOT / "target/release"


def stage(folder, mac):
    app = folder / "Arch Studio.app"
    binary = app / "Contents/MacOS" if mac else folder / "Arch Studio"
    binary.mkdir(parents=True)
    for name in ("arch-core", "arch-desktop"):
        shutil.copy2(RELEASE / (name if mac else name + ".exe"), binary)
    if mac:
        info = dict(CFBundleName="Arch Studio", CFBundleDisplayName="Arch Studio",
                    CFBundleIdentifier="dev.arch.studio", CFBundleExecutable="arch-desktop",
                    CFBundlePackageType="APPL", CFBundleVersion="2", CFBundleShortVersionString="0.1.0",
                    NSHighResolutionCapable=True, LSMinimumSystemVersion="13.0")
        (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        subprocess.run(["codesign", "--force", "--sign", "-", str(binary / "arch-core")], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
        subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    shutil.copyfile(ROOT / "docs/NATIVE.md", folder / "START.md")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    (folder / "BUILD.txt").write_text(revision + "\n", encoding="ascii")
    return binary


def smoke(binary, mac):
    # Windows known folders ignore HOME. Never run against an existing account.
    from linux import arch
    home = Path.home()
    data = home / "Library/Application Support" if mac else Path(os.environ["LOCALAPPDATA"])
    if (data / "Arch").exists() or (home / ".arch-ipc").exists():
        raise SystemExit("Refusing to use existing Arch data")
    arch.ROOT = ROOT / "examples/orders"
    arch.CORE = binary / ("arch-core" if mac else "arch-core.exe")
    arch.smoke(home)


def main():
    if sys.platform not in ("darwin", "win32") or os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("ARCH_RUNNER") != "github-hosted":
        raise SystemExit("Requires a fresh GitHub-hosted Windows or macOS runner")
    mac = sys.platform == "darwin"
    machine = platform.machine().lower()
    arch = {"arm64": "arm64", "amd64": "x86_64", "x86_64": "x86_64"}[machine]
    name = f"Arch-{'macOS' if mac else 'Windows'}-{arch}"
    dist = ROOT / "target/native"
    dist.mkdir(exist_ok=True)
    archive = dist / (name + ".zip")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / name
        binary = stage(folder, mac)
        smoke(binary, mac)
        with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as out:
            for path in sorted(folder.rglob("*")):
                if path.is_file():
                    out.write(path, path.relative_to(folder.parent))
    with archive.open("rb") as src:
        digest = hashlib.file_digest(src, "sha256").hexdigest()
    archive.with_suffix(".zip.sha256").write_text(f"{digest}  {archive.name}\n", encoding="ascii")


if __name__ == "__main__":
    main()
