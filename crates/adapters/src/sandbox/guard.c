// Trusted Node-API initializer. Filter every thread before Node sees project data.
// Only the stable libseccomp.so.2 ABI is required. No Node headers are needed.
#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <fcntl.h>
#include <unistd.h>

extern void *seccomp_init(uint32_t);
extern int seccomp_attr_set(void *, int, uint32_t);
extern int seccomp_syscall_resolve_name(const char *);
extern int seccomp_rule_add(void *, uint32_t, int, unsigned int, ...);
extern int seccomp_load(void *);
#define CTL_TSYNC 4
#define ALLOW 0x7fff0000U
#define DENY (0x00050000U | EPERM)

static void cap(int resource, rlim_t value) {
    struct rlimit limit = { value, value };
    if (setrlimit(resource, &limit)) _exit(70);
}

extern int napi_create_function(void *, const char *, size_t,
    void *(*)(void *, void *), void *, void **);

static void *finish(void *env, void *info) { _exit(0); }

void *napi_register_module_v1(void *env, void *exports) {
    if (geteuid() == 0 || prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0) ||
        prctl(PR_SET_DUMPABLE,0,0,0,0)) _exit(70);
    cap(RLIMIT_CORE, 0);
    cap(RLIMIT_FSIZE, 0);
    cap(RLIMIT_CPU, 1);
    cap(RLIMIT_AS, 2048UL << 20);
    cap(RLIMIT_NPROC, 0);
    void *ctx = seccomp_init(DENY);
    if (!ctx || seccomp_attr_set(ctx, CTL_TSYNC, 1)) _exit(70);
    const char *calls[] = {
        "read","write","writev","close","fstat","brk","mmap","munmap","mremap","mprotect",
        "madvise","futex","clock_gettime","getpid","gettid","getrandom","sched_yield",
        "rt_sigreturn","rt_sigprocmask","exit","exit_group",NULL
    };
    for (int i = 0; calls[i]; i++) {
        int nr = seccomp_syscall_resolve_name(calls[i]);
        if (nr < 0 || seccomp_rule_add(ctx, ALLOW, nr, 0)) _exit(70);
    }
    if (seccomp_load(ctx) ||
        open("/",O_RDONLY) != -1 || errno != EPERM ||
        socket(AF_INET,SOCK_STREAM,0) != -1 || errno != EPERM) _exit(70);
    void *stop = NULL;
    if (napi_create_function(env,"finish",6,finish,NULL,&stop)) _exit(70);
    return stop;
}
