"""Create installers on a clean hosted machine, exercise the installed payload."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from runtime import build, run, fetch

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import package_native as native

DIST = ROOT / "target/installers"


def windows(temp):
    stage = temp / "payload"
    binary = native.stage(stage, False)
    build(binary / "runtime")
    wix = Path(os.environ["WIX"]) / "bin"
    msi = DIST / "Arch-Windows-x86_64.msi"
    setup = DIST / "Arch-Windows-x86_64-Setup.exe"
    run(wix / "heat.exe", "dir", binary, "-ag", "-srd", "-scom", "-sreg", "-sfrag",
        "-cg", "Payload", "-dr", "INSTALLFOLDER", "-var", "var.Source", "-out", "Files.wxs", cwd=DIST)
    run(wix / "candle.exe", "-arch", "x64", f"-dSource={binary}", HERE / "Studio.wxs", "Files.wxs", cwd=DIST)
    run(wix / "light.exe", "-sval", "-out", msi, "Studio.wixobj", "Files.wixobj", cwd=DIST)
    run(wix / "candle.exe", "-ext", "WixBalExtension", HERE / "Setup.wxs", cwd=DIST)
    run(wix / "light.exe", "-ext", "WixBalExtension", "-out", setup, "Setup.wixobj", cwd=DIST)
    install = Path(os.environ["ProgramFiles"]) / "Arch Studio"
    run(setup, "/install", "/quiet", "/norestart")
    try:
        native.smoke(install, False)
    finally:
        run(setup, "/uninstall", "/quiet", "/norestart")
    assert not (install / "arch-core.exe").exists()
    run("msiexec.exe", "/i", msi, "/qn", "/norestart")
    run(install / "arch-core.exe", "--probe")
    run("msiexec.exe", "/x", msi, "/qn", "/norestart")
    assert not (install / "arch-core.exe").exists()
    return [msi, setup]


def mac(temp):
    import platform
    volume = temp / "volume"
    binary = native.stage(volume, True)
    app = binary.parents[1]
    build(app / "Contents/Resources/runtime")
    (volume / "Applications").symlink_to("/Applications")
    (volume / "START.md").unlink()
    shutil.copy2(ROOT / "docs/INSTALL.md", volume)
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--deep", "--strict", app)
    dmg = DIST / f"Arch-macOS-{platform.machine()}.dmg"
    run("hdiutil", "create", "-volname", "Arch Studio", "-srcfolder", volume, "-format", "UDZO", dmg)
    run("hdiutil", "verify", dmg)
    mount = temp / "mount"
    run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, dmg)
    try:
        installed = temp / "installed/Arch Studio.app"
        run("ditto", mount / "Arch Studio.app", installed)
        run("codesign", "--verify", "--deep", "--strict", installed)
        native.smoke(installed / "Contents/MacOS", True)
    finally:
        run("hdiutil", "detach", mount)
    return [dmg]


def main():
    if sys.platform not in ("darwin", "win32", "linux") or os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("ARCH_RUNNER") != "github-hosted":
        raise SystemExit("Requires a fresh hosted runner")
    os.environ["ARCH_PG_BIN"] = "invalid-external-path"
    DIST.mkdir()
    with tempfile.TemporaryDirectory() as folder:
        if sys.platform == "linux":
            from linux_bundle import linux
            files = linux(Path(folder))
        else:
            files = (mac if sys.platform == "darwin" else windows)(Path(folder))
    for file in files:
        with file.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        file.with_suffix(file.suffix + ".sha256").write_bytes(f"{digest}  {file.name}\n".encode())


if __name__ == "__main__":
    main()
