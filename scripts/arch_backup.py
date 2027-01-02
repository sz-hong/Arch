"""Offline Arch company snapshots for Linux. Uses the age CLI, no plaintext archive."""
import argparse
import ctypes
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import uuid

VERSION = "arch-cold-v1"
INVENTORY = "backup-inventory.json"
MAX_HEADER = 64 * 1024 * 1024
CHUNK = 1024 * 1024
REQUIRED = {"managed-v1", "database.key", INVENTORY, "postgres/PG_VERSION",
            "postgres/global/pg_control", "postgres/postgresql.conf", "postgres/pg_hba.conf"}


def require(test, reason):
    if not test:
        raise ValueError(reason)


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def private(path):
    info = path.lstat()
    require(info.st_uid == os.getuid() and not info.st_mode & 0o077 and not path.is_symlink(),
            "expected an owner-only path")
    return info


def pg_control(root, info):
    pg = root / "postgres"
    require(not (pg / "postmaster.pid").exists(), "PostgreSQL is active or recovery is required")
    major = (pg / "PG_VERSION").read_text().strip()
    require(major.isdigit() and int(major) == int(info["postgres"]) // 10000, "PG_VERSION mismatch")
    binary = Path(os.environ.get("ARCH_PG_BIN", "")) / "pg_controldata"

    def read(*args):
        return subprocess.check_output([binary, *args], text=True, env={**os.environ, "LC_ALL": "C"}, timeout=20)

    require(read("--version").split()[2].split(".")[0] == major, "use matching PostgreSQL tools")
    require(re.search(r"^Database cluster state:\s+shut down$", read(pg), re.M),
            "PostgreSQL did not shut down cleanly")
    require(re.fullmatch(b"[0-9a-fA-F]{64}", (root / "database.key").read_bytes()), "invalid database.key")
    marker = (root / "managed-v1").read_bytes()
    require(not marker or re.fullmatch(b"restore-v1:[a-fA-F0-9]{32}", marker), "invalid managed marker")
    require(json.loads((root / INVENTORY).read_bytes()) == info, "inventory mismatch")


def validate(header):
    require(header["format"] == VERSION and header["machine"] == platform.machine(), "incompatible snapshot")
    info = header["inventory"]
    require(info["schema"] in (29, 30, 31, 32, 33) and uuid.UUID(info["company"]), "unsupported Arch schema")
    paths = set()
    dirs = {""}
    for name, size, checksum in header["entries"]:
        path = PurePosixPath(name)
        require(name and name == str(path) and not path.is_absolute() and ".." not in path.parts
                and not any(ord(c) < 32 for c in name) and name not in paths, "unsafe or duplicate path")
        require(path.parent.as_posix() in dirs or len(path.parts) == 1, "invalid parent")
        require(path.parts[0] in {"postgres", "studio", "database.key", "managed-v1", INVENTORY},
                "unexpected archive member")
        paths.add(name)
        if size is None:
            require(checksum is None, "invalid directory")
            dirs.add(name)
        else:
            require(type(size) is int and size >= 0 and re.fullmatch("[0-9a-f]{64}", checksum),
                    "invalid file entry")
    require(REQUIRED <= paths - dirs and "postgres/postmaster.pid" not in paths, "incomplete snapshot")
    for directory in info["projects"].values():
        require(directory and str(uuid.UUID(directory)) == directory, "missing project")
        base = f"studio/{directory}/repo.git"
        require({base + "/HEAD", base + "/config"} <= paths - dirs and base + "/objects" in dirs,
                "missing project Git repository")


def summary(header):
    return {key: header[key] for key in ("format", "machine", "created", "snapshot", "inventory")} | {
        "files": sum(size is not None for _, size, _ in header["entries"]),
        "bytes": sum(size or 0 for _, size, _ in header["entries"])}


def inventory(root):
    private(root)
    require((root / INVENTORY).is_file(), "pause the company and shut down Core cleanly first")
    entries = []

    def walk(folder):
        for item in sorted(folder.iterdir()):
            if folder == root and item.name == "postgres.log":
                continue
            meta = item.lstat()
            name = item.relative_to(root).as_posix()
            require(meta.st_uid == os.getuid(), "unexpected file owner")
            if stat.S_ISDIR(meta.st_mode):
                entries.append([name, None, None])
                walk(item)
            else:
                require(stat.S_ISREG(meta.st_mode) and meta.st_nlink == 1, "links and special files prohibited")
                entries.append([name, meta.st_size, digest(item)])

    walk(root)
    info = json.loads((root / INVENTORY).read_bytes())
    header = dict(format=VERSION, machine=platform.machine(), inventory=info, entries=entries,
                  created=datetime.now(timezone.utc).isoformat(), snapshot=str(uuid.uuid4()))
    validate(header)
    pg_control(root, info)
    for directory in info["projects"].values():
        repo = root / "studio" / directory / "repo.git"
        subprocess.run(["/usr/bin/git", "--git-dir", repo, "fsck", "--full", "--no-dangling"],
                       env={"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null"},
                       check=True, stdout=subprocess.DEVNULL, timeout=300)
    return header


def sync_dir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def export(args):
    home = Path.home()
    data = os.environ.get("XDG_DATA_HOME") or home / ".local/share"
    require(Path(data).is_absolute(), "use an absolute XDG_DATA_HOME")
    root = Path(data) / "Arch"
    ipc = home / ".arch-ipc"
    private(ipc)
    lock = ipc / "core.lock"
    require(stat.S_ISREG(private(lock).st_mode), "invalid Core lock")
    with lock.open("rb") as lease:
        try:
            fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise ValueError("stop Arch Core before backup") from None
        header = inventory(root)
        if args.action == "preview":
            return summary(header)
        dest = args.archive
        require(not dest.exists() and not dest.resolve().is_relative_to(root.resolve()), "choose a new external file")
        require(re.fullmatch(r"age1[a-z0-9]{58}", args.recipient), "expected an age X25519 recipient")
        encoded = json.dumps(header, separators=(",", ":")).encode() + b"\n"
        require(len(encoded) <= MAX_HEADER, "snapshot manifest too large")
        with tempfile.NamedTemporaryFile(dir=dest.parent) as output:
            with subprocess.Popen(["age", "-r", args.recipient], stdin=subprocess.PIPE, stdout=output) as age:
                with age.stdin as stream:
                    stream.write(encoded)
                    for name, size, expected in header["entries"]:
                        if size is None:
                            continue
                        with (root / name).open("rb") as source:
                            checksum = hashlib.sha256()
                            while chunk := source.read(CHUNK):
                                stream.write(chunk)
                                checksum.update(chunk)
                            require(source.tell() == size and checksum.hexdigest() == expected, "source changed")
                require(age.wait() == 0, "encryption failed")
            pg_control(root, header["inventory"])
            os.fsync(output.fileno())
            result = summary(header) | {"sha256": digest(Path(output.name))}
            os.link(output.name, dest)
            sync_dir(dest.parent)
            return result


def unpack(stream, root):
    line = stream.readline(MAX_HEADER + 1)
    require(len(line) <= MAX_HEADER and line.endswith(b"\n"), "invalid snapshot manifest")
    header = json.loads(line)
    validate(header)
    result = summary(header)
    if root:
        require(result["bytes"] < shutil.disk_usage(root).free, "insufficient free space")
    for name, size, expected in header["entries"]:
        path = root / name if root else None
        if size is None:
            if path:
                path.mkdir(mode=0o700)
            continue
        checksum = hashlib.sha256()
        with (path.open("xb") if path else open(os.devnull, "wb")) as output:
            while size:
                chunk = stream.read(min(CHUNK, size))
                require(chunk, "truncated snapshot")
                checksum.update(chunk)
                output.write(chunk)
                size -= len(chunk)
            require(checksum.hexdigest() == expected, "file digest mismatch")
            if path:
                output.flush()
                os.fsync(output.fileno())
    require(not stream.read(1), "trailing data")
    return result


def decrypt(args, root=None):
    key = args.identity.resolve(strict=True)
    require(stat.S_ISREG(private(key).st_mode), "invalid identity")
    with args.archive.open("rb") as source:
        actual = hashlib.file_digest(source, "sha256").hexdigest()
        require(actual == args.sha256, "archive digest mismatch")
        source.seek(0)
        with subprocess.Popen(["age", "-d", "-i", key], stdin=source, stdout=subprocess.PIPE) as age:
            with age.stdout:
                result = unpack(age.stdout, root)
            require(age.wait() == 0, "decryption failed")
    return result | {"sha256": actual}


def restore(args):
    dest = args.destination.absolute()
    require(dest.name == "Arch" and not dest.exists(), "restore into a new Arch directory only")
    private(dest.parent)
    with tempfile.TemporaryDirectory(dir=dest.parent, prefix=".restore-") as temp:
        root = Path(temp) / "Arch"
        root.mkdir(mode=0o700)
        result = decrypt(args, root)
        pg_control(root, result["inventory"])
        # Never resolve archived references in the source OS keyring service.
        # Each restore, including a second restore of the same file, gets a new scope.
        with (root / "managed-v1").open("wb") as marker:
            marker.write(b"restore-v1:" + uuid.uuid4().hex.encode())
            marker.flush()
            os.fsync(marker.fileno())
        for folder, _, _ in os.walk(root, topdown=False):
            sync_dir(folder)
        # Linux RENAME_NOREPLACE also rejects an empty directory created in a race.
        rename = ctypes.CDLL(None, use_errno=True).renameat2
        if rename(-100, os.fsencode(root), -100, os.fsencode(dest), 1):
            raise OSError(ctypes.get_errno(), "cannot publish restore")
        sync_dir(dest.parent)
        return result


def main():
    if sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Run as the Linux account owning Arch")
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("preview").set_defaults(run=export)
    backup = actions.add_parser("export")
    backup.add_argument("archive", type=Path)
    backup.add_argument("--recipient", required=True)
    backup.set_defaults(run=export)
    for action, operation in [("verify", decrypt), ("restore", restore)]:
        sub = actions.add_parser(action)
        sub.add_argument("archive", type=Path)
        sub.add_argument("--identity", required=True, type=Path)
        sub.add_argument("--sha256", required=True, help="trusted digest from export")
        if action == "restore":
            sub.add_argument("destination", type=Path)
        sub.set_defaults(run=operation)
    args = parser.parse_args()
    try:
        print(json.dumps(args.run(args), indent=2))
    except (OSError, ValueError, TypeError, KeyError, AttributeError, subprocess.SubprocessError) as exc:
        raise SystemExit(f"Snapshot rejected: {exc}") from None


if __name__ == "__main__":
    main()
