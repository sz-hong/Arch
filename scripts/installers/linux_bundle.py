"""Build a Debian package and a type-2 AppImage from the same staged files."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile
import os

from runtime import fetch, build, run

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
RUNTIME = "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64"
DIGEST = "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46"


def stage(folder, binaries, tools):
    dest = folder / "usr/lib/arch-studio"
    dest.mkdir(parents=True)
    for name in ("arch-core", "arch-desktop"):
        shutil.copy2(binaries / name, dest)
    shutil.copytree(tools, dest / "runtime", symlinks=True)
    icon = folder / "usr/share/icons/hicolor/512x512/apps/arch-studio.png"
    icon.parent.mkdir(parents=True)
    shutil.copy2(ROOT / "apps/desktop/icons/icon.png", icon)
    desktop = folder / "usr/share/applications/arch-studio.desktop"
    desktop.parent.mkdir(parents=True)
    desktop.write_text("""[Desktop Entry]
Name=Arch Studio
Type=Application
Exec=/usr/lib/arch-studio/arch-desktop
Icon=arch-studio
Terminal=false
Categories=Development;
""")
    for f in folder.rglob("*"):
        if not f.is_symlink():
            f.chmod(0o755 if f.is_dir() or f.stat().st_mode & 0o111 else 0o644)
    with (dest / "manifest").open("w") as out:
        for f in sorted(dest.rglob("*")):
            if f.is_file() and f.name != "manifest":
                with f.open("rb") as stream:
                    print(hashlib.file_digest(stream, "sha256").hexdigest(), " " + str(f.relative_to(dest)), file=out)
    (dest / "manifest").chmod(0o644)
    return dest


def package(folder, dist, runtime):
    deb = dist / "arch-studio_0.1.0~alpha3_amd64.deb"
    app = dist / "Arch-Linux-x86_64.AppImage"
    meta = folder / "DEBIAN"
    meta.mkdir(mode=0o755)
    meta.chmod(0o755)
    (meta / "control").write_text("""Package: arch-studio
Version: 0.1.0~alpha3
Architecture: amd64
Maintainer: Arch Studio <noreply@github.com>
Depends: libc6 (>= 2.39), libwebkit2gtk-4.1-0, libgtk-3-0t64, libssl3t64, libdbus-1-3, zlib1g
Recommends: gnome-keyring
Description: Arch Studio desktop and local Agent service with PostgreSQL and Git
""")
    run("dpkg-deb", "--root-owner-group", "-Zgzip", "-z4", "--build", folder, deb)
    run("dpkg-deb", "--info", deb)
    meta.rename(folder.parent / "deb-metadata")
    shutil.copy2(HERE / "AppRun", folder)
    (folder / "AppRun").chmod(0o755)
    (folder / "arch-studio.desktop").write_text((folder / "usr/share/applications/arch-studio.desktop")
        .read_text().replace("/usr/lib/arch-studio/arch-desktop", "AppRun"))
    shutil.copy2(folder / "usr/share/icons/hicolor/512x512/apps/arch-studio.png", folder)
    with runtime.open("rb") as src:
        if hashlib.file_digest(src, "sha256").hexdigest() != DIGEST:
            raise ValueError("AppImage runtime mismatch")
    run("mksquashfs", folder, app, "-offset", str(runtime.stat().st_size), "-noappend",
        "-all-root", "-no-progress", "-processors", "2", "-comp", "gzip")
    with app.open("r+b") as out, runtime.open("rb") as header:
        shutil.copyfileobj(header, out)
    app.chmod(0o755)
    return [deb, app]


def check(deb, app, smoke):
    with tempfile.TemporaryDirectory() as tmp:
        run("dpkg-deb", "-x", deb, tmp)
        smoke(Path(tmp) / "usr/lib/arch-studio")
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, HOME=tmp, XDG_DATA_HOME=tmp)
        subprocess.run([app, "--appimage-extract-and-run", "--probe"], env=env, check=True)
        installed, = (Path(tmp) / "arch-studio/versions").iterdir()
        smoke(installed)


def linux(temp):
    from linux import arch
    tools = temp / "runtime"
    build(tools)
    appdir = temp / "AppDir"
    stage(appdir, ROOT / "target/release", tools)
    files = package(appdir, ROOT / "target/installers", fetch(RUNTIME, temp / "image-runtime", DIGEST))

    def smoke(installed):
        arch.CORE = installed / "arch-core"
        arch.ROOT = ROOT / "examples/orders"
        with tempfile.TemporaryDirectory() as home:
            arch.smoke(Path(home))

    check(*files, smoke)
    return files
