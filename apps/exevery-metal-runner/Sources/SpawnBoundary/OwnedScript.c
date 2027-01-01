#include "SpawnBoundary.h"
#include "OwnedChild.h"
#include <errno.h>
#include <libproc.h>
#include <signal.h>
#include <stdlib.h>
#include <sys/proc.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

/* A script has helpers of its own, so it runs as a process group. The exited leader is
 * left unreaped (WNOWAIT) until the group is quiet, which keeps its PGID from being
 * reused. Wine's server is not part of the group; OwnedWineServer holds it. */
struct exevery_owned_script { pid_t pid, parent; int exited, status, error, reaped; };
int exevery_script_spawn(exevery_owned_script **out, const char *path, char *const argv[], char *const env[]) {
    *out = NULL;
    struct sigaction sa;
    if (sigaction(SIGCHLD, NULL, &sa)) return errno;
    if (sa.sa_handler != SIG_DFL || (sa.sa_flags & SA_NOCLDWAIT)) return ENOTSUP;
    struct stat st;
    if (stat(path, &st)) return errno;
    if (!S_ISREG(st.st_mode) || (st.st_mode & (S_ISUID | S_ISGID))) return EACCES;
    exevery_owned_script *c = calloc(1, sizeof(*c));
    if (!c) return ENOMEM;
    c->parent = getpid();
    posix_spawnattr_t attr;
    int rc = posix_spawnattr_init(&attr);
    if (!rc) {
        sigset_t defaults, mask;
        sigemptyset(&defaults); sigemptyset(&mask);
        sigaddset(&defaults, SIGTERM); sigaddset(&defaults, SIGINT);
        rc = posix_spawnattr_setsigdefault(&attr, &defaults);
        if (!rc) rc = posix_spawnattr_setsigmask(&attr, &mask);
        if (!rc) rc = posix_spawnattr_setpgroup(&attr, 0);
        if (!rc) rc = posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
        if (!rc) rc = exevery_posix_spawn(&c->pid, path, NULL, &attr, argv, env);
        posix_spawnattr_destroy(&attr);
    }
    if (rc) { free(c); return rc; }
    *out = c; return 0;
}
int exevery_script_poll(exevery_owned_script *c, int *done, int *status) {
    if (getpid() != c->parent) c->error = ECHILD;
    if (!c->error && !c->reaped) {
        siginfo_t info = {0};
        int rc;
        do rc = waitid(P_PID, c->pid, &info, WEXITED | WNOHANG | WNOWAIT); while (rc && errno == EINTR);
        if (rc) c->error = errno;
        else if (info.si_pid == c->pid) {
            c->exited = 1;
            c->status = info.si_code == CLD_EXITED ? info.si_status : 128 + info.si_status;
        }
    }
    *done = c->exited; *status = c->status; return c->error;
}
int exevery_script_cancel(exevery_owned_script *c) {
    int done, status;
    int rc = exevery_script_poll(c, &done, &status);
    if (rc || c->reaped) return rc ? rc : ECHILD;
    // macOS can answer EPERM for a group of zombies only. First see whether the group
    // is quiet and reap it; never signal a group once its leader is reaped, and never
    // take EPERM for success.
    rc = exevery_script_finish(c);
    if (!rc) return 0;
    if (rc != EBUSY) return rc;
    /* No SIGKILL: a helper that does not stop leaves the result unresolved. */
    if (kill(-c->pid, SIGTERM)) {
        int signal_error = errno;
        // The group may have exited just after the check. Only looking again and
        // reaping it settles that.
        if ((signal_error == ESRCH || signal_error == EPERM) && !exevery_script_finish(c)) return 0;
        c->error = signal_error;
    }
    return c->error;
}
int exevery_script_finish(exevery_owned_script *c) {
    int done, status;
    int rc = exevery_script_poll(c, &done, &status);
    if (rc || c->reaped) return rc;
    int bytes = proc_listpids(PROC_PGRP_ONLY, (uint32_t)c->pid, NULL, 0);
    if (bytes <= 0) return c->error = EIO;
    int capacity = bytes + 64 * (int)sizeof(pid_t);
    pid_t *pids = calloc(1, capacity);
    if (!pids) return ENOMEM;
    bytes = proc_listpids(PROC_PGRP_ONLY, (uint32_t)c->pid, pids, capacity);
    if (bytes <= 0 || bytes >= capacity) { free(pids); return EAGAIN; }
    int count = bytes / (int)sizeof(pid_t);
    struct proc_bsdinfo *observed = calloc(count, sizeof(*observed));
    if (!observed) { free(pids); return ENOMEM; }
    int live = !done;
    for (int i = 0; i < count; ++i) {
        if (!pids[i]) continue;
        struct proc_bsdinfo b;
        errno = 0;
        int n = proc_pidinfo(pids[i], PROC_PIDTBSDINFO, 0, &b, sizeof(b));
        if (n != sizeof(b)) { if (errno != ESRCH) { free(observed); free(pids); return c->error = EIO; } continue; }
        observed[i] = b;
        if (b.pbi_pgid == c->pid && b.pbi_status != SZOMB) live = 1;
    }
    if (live) { free(observed); free(pids); return EBUSY; }
    // A process may fork while the list is taken, so every member of a second
    // list must be the same finished process as before.
    pid_t *again = calloc(1, capacity);
    if (!again) { free(observed); free(pids); return ENOMEM; }
    int fresh = proc_listpids(PROC_PGRP_ONLY, (uint32_t)c->pid, again, capacity);
    if (fresh <= 0 || fresh >= capacity) live = 1;
    for (int i = 0; !live && i < fresh / (int)sizeof(pid_t); ++i) {
        if (!again[i]) continue;
        struct proc_bsdinfo b;
        errno = 0;
        int n = proc_pidinfo(again[i], PROC_PIDTBSDINFO, 0, &b, sizeof(b));
        if (n != sizeof(b)) { if (errno != ESRCH) live = 1; continue; }
        int matched = 0;
        for (int j = 0; j < count; ++j) {
            if (again[i] == pids[j] && observed[j].pbi_status == SZOMB && b.pbi_status == SZOMB &&
                b.pbi_pgid == c->pid && b.pbi_start_tvsec == observed[j].pbi_start_tvsec &&
                b.pbi_start_tvusec == observed[j].pbi_start_tvusec) matched = 1;
        }
        if (!matched) live = 1;
    }
    free(again); free(observed); free(pids);
    if (live) return EBUSY;
    pid_t reaped;
    do reaped = waitpid(c->pid, &status, WNOHANG); while (reaped < 0 && errno == EINTR);
    if (reaped != c->pid) return c->error = ECHILD;
    c->reaped = 1; return 0;
}
void exevery_script_release(exevery_owned_script *c) {
    if (c && c->reaped) free(c); /* an unreaped script keeps its record */
}
