#include "OwnedChild.h"
#include "SpawnBoundary.h"
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

struct exevery_owned_child {
    pthread_mutex_t lock;
    pid_t pid, parent;
    int done, status, unresolved;
};
#ifdef EXEVERY_OWNED_TEST
pid_t (*exevery_owned_test_wait)(pid_t, int *, int);
int (*exevery_owned_test_kill)(pid_t, int);
#endif
static pid_t child_wait(pid_t pid, int *status) {
#ifdef EXEVERY_OWNED_TEST
    if (exevery_owned_test_wait) return exevery_owned_test_wait(pid, status, WNOHANG);
#endif
    return waitpid(pid, status, WNOHANG);
}
static int child_signal(pid_t pid, int sig) {
#ifdef EXEVERY_OWNED_TEST
    if (exevery_owned_test_kill) return exevery_owned_test_kill(pid, sig);
#endif
    return kill(pid, sig);
}
/* The lock is held across the status check and the signal. A dead child stays a zombie
 * until this module reaps it, so its PID cannot be reused in between. */
static int poll_locked(exevery_owned_child *c) {
    if (c->done) return c->unresolved;
    if (getpid() != c->parent) return (c->unresolved = ECHILD);
    pid_t n;
    do n = child_wait(c->pid, &c->status); while (n < 0 && errno == EINTR);
    if (n == c->pid) { c->done = 1; return c->unresolved; }
    if (n == 0) return c->unresolved;
    return (c->unresolved = n < 0 ? errno : ECHILD);
}
int exevery_owned_spawn(exevery_owned_child **out, const char *path,
                       char *const argv[], char *const env[]) {
    *out = NULL;
    struct sigaction action;
    if (sigaction(SIGCHLD, NULL, &action)) return errno;
    /* Another reaper, or SIGCHLD set to ignore, would take the child away unseen. */
    if (action.sa_handler != SIG_DFL || (action.sa_flags & SA_NOCLDWAIT)) return ENOTSUP;
    struct stat st;
    if (stat(path, &st)) return errno;
    if (!S_ISREG(st.st_mode) || (st.st_mode & (S_ISUID | S_ISGID))) return EACCES;
    exevery_owned_child *c = calloc(1, sizeof(*c));
    if (!c) return ENOMEM;
    int rc = pthread_mutex_init(&c->lock, NULL);
    if (rc) { free(c); return rc; }
    c->parent = getpid();
    posix_spawnattr_t attr;
    rc = posix_spawnattr_init(&attr);
    if (!rc) {
        sigset_t defaults; sigemptyset(&defaults);
        sigaddset(&defaults,SIGTERM); sigaddset(&defaults,SIGINT);
        rc = posix_spawnattr_setsigdefault(&attr,&defaults);
        if (!rc) rc = posix_spawnattr_setflags(&attr,POSIX_SPAWN_SETSIGDEF);
        if (!rc) rc = exevery_posix_spawn(&c->pid, path, NULL, &attr, argv, env);
        posix_spawnattr_destroy(&attr);
    }
    if (rc) { pthread_mutex_destroy(&c->lock); free(c); return rc; }
    *out = c;
    return 0;
}
pid_t exevery_owned_pid(exevery_owned_child *c) { return c->pid; }
int exevery_owned_poll(exevery_owned_child *c, int *done, int *status) {
    pthread_mutex_lock(&c->lock);
    int rc = poll_locked(c);
    *done = c->done; *status = c->status;
    pthread_mutex_unlock(&c->lock);
    return rc;
}
int exevery_owned_signal(exevery_owned_child *c, int sig) {
    if (sig != SIGINT && sig != SIGTERM && sig != SIGKILL) return EINVAL;
    pthread_mutex_lock(&c->lock);
    struct sigaction action;
    if (sigaction(SIGCHLD,NULL,&action) || action.sa_handler != SIG_DFL || (action.sa_flags & SA_NOCLDWAIT))
        c->unresolved = ENOTSUP;
    int rc = poll_locked(c); /* reap before signalling: the child may have exited already */
    if (!rc && !c->done && child_signal(c->pid, sig)) {
        rc = errno;
        if (rc == ESRCH) {
            int poll_rc = poll_locked(c);
            rc = poll_rc ? poll_rc : (c->done ? 0 : ESRCH);
        }
        /* Remember a permission or unknown error; do not try another way. */
        if (rc) c->unresolved = rc;
    }
    pthread_mutex_unlock(&c->lock);
    return rc;
}
int exevery_owned_release(exevery_owned_child *c) {
    if (!c) return 0;
    pthread_mutex_lock(&c->lock);
    int rc = poll_locked(c);
    if (!c->done) { pthread_mutex_unlock(&c->lock); return rc ? rc : EBUSY; }
    pthread_mutex_unlock(&c->lock);
    pthread_mutex_destroy(&c->lock); free(c);
    return 0;
}
