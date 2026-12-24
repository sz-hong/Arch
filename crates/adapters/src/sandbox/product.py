"""Trusted bootstrap for a single isolated product evaluation. Linux x86_64."""
import ctypes as c
import json
import os
import resource
import sys


def restrict():
    if os.geteuid() == 0 or sys.platform != "linux" or os.uname().machine != "x86_64":
        os._exit(70)
    lib = c.CDLL("libseccomp.so.2")
    libc = c.CDLL(None)
    if libc.prctl(1, 9, 0, 0, 0) or os.getppid() != int(sys.argv[1]):
        os._exit(70)
    if libc.prctl(4, 0, 0, 0, 0) or libc.prctl(38, 1, 0, 0, 0):
        os._exit(70)
    for key, limit in ((resource.RLIMIT_CORE, 0), (resource.RLIMIT_FSIZE, 0),
                       (resource.RLIMIT_CPU, 1), (resource.RLIMIT_AS, 96 << 20),
                       (resource.RLIMIT_STACK, 4 << 20)):
        resource.setrlimit(key, (limit, limit))
    if libc.close_range(3, c.c_uint(-1), 0):
        os._exit(70)
    lib.seccomp_init.restype = c.c_void_p
    ctx = c.c_void_p(lib.seccomp_init(c.c_uint(0x80000000)))  # KILL_PROCESS
    if not ctx.value:
        os._exit(70)
    # Only stdin from the parent, stdout to the parent and null stderr remain.
    for name in (b"read", b"write", b"brk", b"mmap", b"munmap", b"mremap",
                 b"futex", b"rt_sigreturn", b"exit", b"exit_group"):
        nr = lib.seccomp_syscall_resolve_name(name)
        if nr < 0 or lib.seccomp_rule_add(ctx, 0x7fff0000, nr, 0):
            os._exit(70)
    # CPython may try to fetch a source line while constructing SyntaxError.
    # Return EPERM without opening anything, so diagnostics retain the line number.
    if lib.seccomp_rule_add(ctx, 0x00050001, lib.seccomp_syscall_resolve_name(b"openat"), 0):
        os._exit(70)
    if lib.seccomp_load(ctx):
        os._exit(70)


def install(modules, entry):
    # Create a fresh in-memory import table after seccomp is active. No sys.path
    # lookup, package installer, persistent cache or file access is needed.
    code = {m["name"]: compile(m["source"], m["name"], "exec", dont_inherit=True)
            for m in modules}
    loaded = {}

    def load(name, globals=None, locals=None, fromlist=(), level=0):
        if level or name not in code:
            raise ImportError()
        if name not in loaded:
            module = type(sys)(name)
            loaded[name] = module
            module.__builtins__ = dict(vars(sys.modules["builtins"]), __import__=load)
            exec(code[name], vars(module))
        return loaded[name]

    return lambda: load(entry).run


def main():
    try:
        restrict()
    except BaseException:
        os._exit(70)
    payload = json.loads(sys.stdin.buffer.read(262145))
    ns = {"__name__": "candidate"}
    stage = "compile"
    try:
        if "modules" in payload:
            start = install(payload["modules"], payload["entry"])
            stage = "runtime"
            fn = start()
        else:
            code = compile(payload["source"], "<candidate>", "exec", dont_inherit=True)
            stage = "runtime"
            exec(code, ns)
            fn = ns[payload["entry"]]
        values = [fn(*args) for args in payload["inputs"]]
        data = json.dumps({"values": values}, allow_nan=False, ensure_ascii=False)
    except BaseException as exc:
        line = getattr(exc, "lineno", 0) if stage == "compile" else 0
        module = getattr(exc, "filename", None) if stage == "compile" else None
        names = {m["name"] for m in payload.get("modules", [])}
        trace = exc.__traceback__
        while trace:
            name = trace.tb_frame.f_code.co_filename
            if name == "<candidate>" or name in names:
                line = trace.tb_lineno
                module = name
            trace = trace.tb_next
        data = json.dumps({"error": stage, "line": line or 0, "module": module})
    sys.stdout.buffer.write(data.encode("utf-8"))
    sys.stdout.buffer.flush()
    os._exit(0)


main()
