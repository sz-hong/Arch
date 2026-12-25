//! A trusted bootstrap opens one pinned file descriptor, then drops all other
//! access before processing its first byte. No shell or user-supplied program.
use super::{ADDRESS_MIB, CPU_SECONDS, Path, WALL_MS, watch};
use arch_runtime::tools::{MAX_BYTES, relative_path};
use std::{
    ffi::CString,
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

const UNAVAILABLE: &str = "sandbox_unavailable";
const SETUP: i32 = 70;
const DENIED: i32 = 71;
const LIMIT: i32 = 72;

fn project_id(project: &str) -> bool {
    project.len() == 36 && project.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}

pub async fn read(
    root: &Path,
    project: &str,
    path: &str,
    max: usize,
    stop: watch::Receiver<()>,
    expires: tokio::time::Instant,
) -> Result<String, &'static str> {
    if !relative_path(path)
        || !project_id(project)
        || expires <= tokio::time::Instant::now()
        || !(1..=MAX_BYTES).contains(&max)
    {
        return Err("tool_denied");
    }
    let deadline = tokio::time::Instant::now() + Duration::from_millis(WALL_MS);
    let child = Command::new("/proc/self/exe")
        .arg("--sandbox-read")
        .arg(std::process::id().to_string())
        .env_clear()
        .current_dir(root)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    let control = format!("{max}\nworkspaces/{project}/{path}");
    supervise(child, &control, max, stop, deadline, expires).await
}

async fn supervise(
    mut child: Child,
    control: &str,
    max: usize,
    mut stop: watch::Receiver<()>,
    deadline: tokio::time::Instant,
    expires: tokio::time::Instant,
) -> Result<String, &'static str> {
    let mut input = child.stdin.take().expect("piped stdin");
    let mut output = child
        .stdout
        .take()
        .expect("piped stdout")
        .take(max as u64 + 1);
    let exchange = async {
        input
            .write_all(control.as_bytes())
            .await
            .map_err(|_| UNAVAILABLE)?;
        drop(input);
        let mut bytes = Vec::new();
        output
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| "worker_failed")?;
        if bytes.len() > max {
            return Err("output_limit");
        }
        let status = child.wait().await.map_err(|_| "worker_failed")?;
        match status.code() {
            Some(0) if !bytes.contains(&0) => String::from_utf8(bytes).map_err(|_| "invalid_text"),
            Some(0) => Err("invalid_text"),
            Some(SETUP) => Err(UNAVAILABLE),
            Some(DENIED) => Err("tool_denied"),
            Some(LIMIT) => Err("output_limit"),
            _ => Err("worker_failed"),
        }
    };
    let result = tokio::select! {
        biased;
        _ = stop.changed() => Err("worker_interrupted"),
        _ = tokio::time::sleep_until(expires) => Err("tool_denied"),
        _ = tokio::time::sleep_until(deadline) => Err("worker_timeout"),
        result = exchange => result,
    };
    if result.is_err() {
        // An already exited child may have been reaped by wait above.
        let _ = child.start_kill();
        child.wait().await.map_err(|_| "worker_failed")?;
    }
    result
}

fn pin(path: &str) -> Result<File, i32> {
    let name = CString::new(path).map_err(|_| DENIED)?;
    // SAFETY: open_how is a zero-initializable Linux ABI structure. O_PATH
    // inspects the inode without opening devices or blocking on FIFOs.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_CLOEXEC) as u64;
    how.resolve = libc::RESOLVE_BENEATH
        | libc::RESOLVE_NO_SYMLINKS
        | libc::RESOLVE_NO_MAGICLINKS
        | libc::RESOLVE_NO_XDEV;
    // SAFETY: both pointers are valid through this syscall, success gives an owned fd.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            libc::AT_FDCWD,
            name.as_ptr(),
            &how,
            std::mem::size_of_val(&how),
        )
    };
    if fd < 0 {
        return Err(match io::Error::last_os_error().raw_os_error() {
            Some(libc::ENOSYS | libc::EINVAL | libc::EPERM) => SETUP,
            _ => DENIED,
        });
    }
    // SAFETY: sole owner of a newly opened O_PATH descriptor.
    let pinned = unsafe { File::from_raw_fd(fd as i32) };
    let meta = pinned.metadata().map_err(|_| DENIED)?;
    // SAFETY: geteuid has no arguments.
    if !meta.is_file() || meta.nlink() != 1 || meta.uid() != unsafe { libc::geteuid() } {
        return Err(DENIED);
    }
    let file = File::open(format!("/proc/self/fd/{fd}")).map_err(|_| DENIED)?;
    let opened = file.metadata().map_err(|_| DENIED)?;
    if (meta.dev(), meta.ino()) != (opened.dev(), opened.ino()) || opened.nlink() != 1 {
        return Err(DENIED);
    }
    Ok(file)
}

fn restrict(heap: bool) -> bool {
    use libc::{sock_filter as Filter, sock_fprog};
    let load = |offset| Filter {
        code: (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16,
        jt: 0,
        jf: 0,
        k: offset,
    };
    let eq = |n, jt, jf| Filter {
        code: (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16,
        jt,
        jf,
        k: n,
    };
    let ret = |k| Filter {
        code: (libc::BPF_RET | libc::BPF_K) as u16,
        jt: 0,
        jf: 0,
        k,
    };
    let allow = ret(libc::SECCOMP_RET_ALLOW);
    let deny = ret(libc::SECCOMP_RET_ERRNO | libc::EPERM as u32);
    // seccomp_data offsets: arch=4, nr=0, args[0] low word=16 on x86_64.
    let mut rules = [
        load(4),
        eq(0xc000003e, 1, 0),
        ret(libc::SECCOMP_RET_KILL_PROCESS),
        load(0),
        // Only the MCP parser needs a bounded heap. File reads retain the original filter.
        eq(
            if heap { libc::SYS_brk } else { libc::SYS_exit } as u32,
            0,
            1,
        ),
        allow,
        eq(libc::SYS_exit as u32, 0, 1),
        allow,
        eq(libc::SYS_exit_group as u32, 0, 1),
        allow,
        eq(libc::SYS_read as u32, 0, 4),
        load(16),
        eq(0, 0, 1),
        allow,
        deny,
        eq(libc::SYS_write as u32, 0, 3),
        load(16),
        eq(1, 0, 1),
        allow,
        deny,
    ];
    let program = sock_fprog {
        len: rules.len() as u16,
        filter: rules.as_mut_ptr(),
    };
    // SAFETY: kernel copies the complete filter synchronously. This is the
    // sole thread in a fresh process, before Tokio initialization.
    unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program) == 0
    }
}

fn setup() -> Result<(), i32> {
    let parent = std::env::args()
        .nth(2)
        .and_then(|s| s.parse::<i32>().ok())
        .ok_or(SETUP)?;
    // SAFETY: scalar prctl arguments and valid rlimit pointers. The process
    // is single-threaded, with no application handles to retain above fd 2.
    unsafe {
        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
            || libc::getppid() != parent
            || libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) != 0
        {
            return Err(SETUP);
        }
        for (resource, value) in [
            (libc::RLIMIT_CORE, 0),
            (libc::RLIMIT_CPU, CPU_SECONDS),
            (libc::RLIMIT_AS, ADDRESS_MIB << 20),
            (libc::RLIMIT_NOFILE, 16),
            (libc::RLIMIT_NPROC, 0),
        ] {
            let cap = libc::rlimit {
                rlim_cur: value,
                rlim_max: value,
            };
            if libc::setrlimit(resource, &cap) != 0 {
                return Err(SETUP);
            }
        }
    }
    Ok(())
}

fn bootstrap() -> Result<usize, i32> {
    setup()?;
    let mut control = String::new();
    io::stdin()
        .take(1200)
        .read_to_string(&mut control)
        .map_err(|_| SETUP)?;
    let (limit, path) = control.split_once('\n').ok_or(SETUP)?;
    let max = limit.parse::<usize>().map_err(|_| SETUP)?;
    let (project, relative) = path
        .strip_prefix("workspaces/")
        .and_then(|p| p.split_once('/'))
        .ok_or(DENIED)?;
    if !(1..=MAX_BYTES).contains(&max) || !project_id(project) || !relative_path(relative) {
        return Err(DENIED);
    }
    let file = pin(path)?;
    // SAFETY: duplicate the checked open file onto stdin before closing the original.
    if unsafe { libc::dup2(file.as_raw_fd(), 0) } != 0 {
        return Err(SETUP);
    }
    Ok(max)
}

fn isolate(heap: bool) {
    if !restrict(heap) {
        std::process::exit(SETUP);
    }
    // SAFETY: all probes use fixed arguments and must fail before reading stdin.
    unsafe {
        let denied = |result: libc::c_long| {
            if result != -1 || *libc::__errno_location() != libc::EPERM {
                libc::_exit(SETUP);
            }
        };
        denied(libc::open(c"/".as_ptr(), libc::O_RDONLY).into());
        denied(libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0).into());
        denied(libc::syscall(libc::SYS_getpid));
        // Invalid clone flags ensure the probe itself cannot create a process.
        denied(libc::syscall(
            libc::SYS_clone,
            libc::CLONE_THREAD,
            0,
            0,
            0,
            0,
        ));
        denied(libc::write(0, std::ptr::null(), 0) as libc::c_long);
        denied(libc::read(1, std::ptr::null_mut(), 0) as libc::c_long);
    }
}

pub fn mcp_worker(run: fn() -> bool) -> ! {
    setup().unwrap_or_else(|code| std::process::exit(code));
    isolate(true);
    let code = if run() { 0 } else { DENIED };
    // SAFETY: no cleanup or runtime support is needed in the isolated worker.
    unsafe { libc::_exit(code) }
}

pub fn worker() -> ! {
    let limit = bootstrap().unwrap_or_else(|code| std::process::exit(code));
    isolate(false);
    // SAFETY: read/write slices stay in bounds, output is capped and _exit
    // is used on every path. No allocator, runtime or destructors.
    unsafe {
        let mut buf = [0u8; MAX_BYTES + 1];
        let mut size = 0;
        loop {
            let n = libc::read(0, buf.as_mut_ptr().add(size).cast(), limit + 1 - size);
            if n < 0 {
                libc::_exit(DENIED);
            }
            if n == 0 {
                break;
            }
            size += n as usize;
            if size > limit {
                libc::_exit(LIMIT);
            }
        }
        let mut offset = 0;
        while offset < size {
            let n = libc::write(1, buf.as_ptr().add(offset).cast(), size - offset);
            if n <= 0 {
                libc::_exit(SETUP);
            }
            offset += n as usize;
        }
        libc::_exit(0)
    }
}

pub(crate) async fn product(
    input: &str,
    stop: watch::Receiver<()>,
) -> Result<String, &'static str> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(WALL_MS);
    let child = Command::new("/usr/bin/python3")
        .args(["-ISB", "-c", include_str!("product.py")])
        .arg(std::process::id().to_string())
        .env_clear()
        .current_dir("/")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    supervise(
        child,
        input,
        16384,
        stop,
        deadline,
        deadline + Duration::from_secs(1),
    )
    .await
}

// The trusted addon is embedded in Core, never loaded from a project, PATH or
// a writable plugin directory. Pass a sealed, anonymous fd only to this child.
fn node_guard() -> Result<File, &'static str> {
    use std::io::Write;
    // SAFETY: constant C string, checked return value, sole owner of new fd.
    let fd = unsafe {
        libc::memfd_create(
            c"arch-guard".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(UNAVAILABLE);
    }
    // SAFETY: memfd_create succeeded and ownership has not been transferred.
    let mut guard = unsafe { File::from_raw_fd(fd) };
    guard
        .write_all(include_bytes!(concat!(env!("OUT_DIR"), "/guard.node")))
        .map_err(|_| UNAVAILABLE)?;
    let seals = libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_WRITE | libc::F_SEAL_SEAL;
    // SAFETY: fd is live, seals are scalar flags.
    if unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, seals) } != 0 {
        return Err(UNAVAILABLE);
    }
    Ok(guard)
}

pub(crate) async fn node(
    input: &str,
    engine: &str,
    stop: watch::Receiver<()>,
) -> Result<String, &'static str> {
    let path = std::env::var_os("ARCH_NODE_BIN")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/usr/bin/node".into());
    if !path.is_absolute() || !path.is_file() {
        return Err("node_unavailable");
    }
    let guard = node_guard()?;
    let fd = guard.as_raw_fd();
    let parent = std::process::id() as i32;
    let mut cmd = Command::new(&path);
    cmd.env_clear()
        .env("MALLOC_ARENA_MAX", "2")
        .current_dir("/")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args([
            "--disable-wasm-trap-handler",
            "--wasm-max-mem-pages=1024",
            "--single-threaded",
            "--max-old-space-size=48",
            "--no-warnings",
            "-e",
            include_str!("node.cjs"),
        ])
        .arg(format!("/proc/self/fd/{fd}"))
        .arg(engine);
    if engine == "react" {
        let runtime = std::env::var_os("ARCH_FRONTEND_RUNTIME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let exe = std::env::current_exe().ok()?;
                let dir = exe.parent()?;
                let root = if cfg!(debug_assertions) && dir.ends_with("debug") {
                    dir.parent()?
                } else {
                    dir
                };
                Some(root.join("arch-frontend/renderer.js"))
            })
            .filter(|p| {
                p.is_absolute() && p.is_file() && p.metadata().is_ok_and(|m| m.len() <= 1048576)
            })
            .ok_or("frontend_unavailable")?;
        cmd.arg(runtime);
    }
    // SAFETY: only scalar syscalls after fork. Close all inherited non-stdio
    // descriptors on exec, except the sealed guard. Recheck the original parent.
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() != parent
                || libc::syscall(
                    libc::SYS_close_range,
                    3u32,
                    u32::MAX,
                    libc::CLOSE_RANGE_CLOEXEC,
                ) != 0
                || libc::fcntl(fd, libc::F_SETFD, 0) != 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn().map_err(|_| UNAVAILABLE)?;
    drop(guard);
    let pid = child.id().ok_or(UNAVAILABLE)?;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(WALL_MS);
    let memory = async {
        loop {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let Ok(stat) = fs_status(pid) else { continue };
            if stat > 128 * 1024 {
                return Err("memory_limit");
            }
        }
    };
    tokio::select! {
        result=supervise(child,input,if engine=="react" {131072} else {16384},stop,deadline,deadline+Duration::from_secs(1))=>result,
        result=memory=>result,
    }
}
fn fs_status(pid: u32) -> io::Result<usize> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status"))?;
    Ok(status
        .lines()
        .find_map(|s| {
            s.strip_prefix("VmRSS:")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or_default())
}
