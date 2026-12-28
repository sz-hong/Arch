"""Stage verified, relocatable tools. No database or user profile is copied."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile

PG = "https://ftp.postgresql.org/pub/source/v16.16/postgresql-16.16.tar.bz2"
GIT = "https://cdn.kernel.org/pub/software/scm/git/git-2.56.1.tar.xz"
MINGIT = "https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip"
PGWIN = "https://registry.npmjs.org/@embedded-postgres/windows-x64/-/windows-x64-16.16.0-beta.19.tgz"


def fetch(url, target, digest):
    with urllib.request.urlopen(url, timeout=120) as response, target.open("xb") as out:
        shutil.copyfileobj(response, out)
    with target.open("rb") as src:
        if hashlib.file_digest(src, "sha256").hexdigest() != digest:
            raise ValueError("Unexpected download: " + url)
    return target


def run(*args, cwd=None):
    subprocess.run(args, cwd=cwd, check=True)


def unix(tmp, root):
    git = fetch(GIT, tmp / "git.tar.xz", "f0b0bf89264b9bd2e1c640363e7529643989da76281600473c50745cd34a607f")
    pg = fetch(PG, tmp / "pg.tar.bz2", "9d5cd8633043b75740d5d59749c6b7365e6aeb53c47098b1a5e80bb18f87881a")
    for archive in (git, pg):
        with tarfile.open(archive) as tar:
            tar.extractall(tmp, filter="data")
    src = tmp / "git-2.56.1"
    run("make", "-s", "-j3", "git", "NO_RUST=YesPlease", "NO_GETTEXT=YesPlease", "NO_OPENSSL=YesPlease",
        "NO_CURL=YesPlease", "NO_TCLTK=YesPlease", "NO_EXPAT=YesPlease", "NO_ICONV=YesPlease",
        "CFLAGS=-Os -g0", cwd=src)
    (root / "git/bin").mkdir(parents=True)
    shutil.copy2(src / "git", root / "git/bin")
    shutil.copy2(src / "COPYING", root / "git")
    shutil.copy2(git, root / "git")
    src = tmp / "postgresql-16.16"
    # Use a private build prefix without spaces. Relocate before running the smoke test.
    dest = tmp / "pgsql"
    run("./configure", f"--prefix={dest}", "--without-icu", "--without-readline",
        "--without-zlib", "CFLAGS=-Os -g0", cwd=src)
    run("make", "-s", "-j4", cwd=src)
    run("make", "-s", "install", cwd=src)
    shutil.copy2(src / "COPYRIGHT", dest)
    shutil.move(dest, root / "postgres")
    if sys.platform == "darwin":
        for file in root.rglob("*"):
            if file.is_symlink() or not file.is_file():
                continue
            with file.open("rb") as stream:
                if stream.read(4) != bytes.fromhex("cffaedfe"):
                    continue
            libs = subprocess.check_output(["otool", "-L", file], text=True)
            for lib in libs.splitlines()[1:]:
                old = lib.strip().split(" (")[0]
                if old.startswith(str(dest) + "/lib/"):
                    new = "@loader_path/../lib/" + Path(old).name
                    if Path(old).resolve().name == file.name:
                        continue
                    run("install_name_tool", "-change", old, new, file)
            run("codesign", "--force", "--sign", "-", file)


def windows(tmp, root):
    pg = fetch(PGWIN, tmp / "pg.tgz", "77dd8768251d210428309a57c5619be138fbb9c8b59f8ba2358e9e13394fd94a")
    with tarfile.open(pg) as archive:
        archive.extractall(tmp, filter="data")
    shutil.move(tmp / "package/native", root / "postgres")
    shutil.copy2(tmp / "package/LICENSE.md", root / "postgres")
    shutil.copy2(Path(__file__).with_name("PostgreSQL-COPYRIGHT"), root / "postgres")
    git = fetch(MINGIT, tmp / "git.zip", "e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28")
    with zipfile.ZipFile(git) as archive:
        archive.extractall(root / "git")
    (root / "SOURCES.txt").write_text(
        "Git for Windows sources and license information\n"
        "https://github.com/git-for-windows/git/releases/tag/v2.56.1.windows.2\n"
        "https://github.com/git-for-windows/git/tree/v2.56.1.windows.2\n"
        "PostgreSQL 16.16 https://www.postgresql.org/about/licence/\n" + PG + "\n" + PGWIN,
        encoding="utf-8")


def build(root):
    root.mkdir(parents=True)
    with tempfile.TemporaryDirectory() as tmp:
        (windows if sys.platform == "win32" else unix)(Path(tmp), root)
