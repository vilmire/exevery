#include "SpawnBoundary.h"
#include <errno.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <pthread.h>
#include <spawn.h>
#include <unistd.h>

/* macOS cannot create a socket or pipe close-on-exec in one step. Creation plus F_SETFD
 * is serialized against every fork, also those outside this module. */
static int (*worker_spawn)(pid_t *, const char *, const posix_spawn_file_actions_t *,
                           const posix_spawnattr_t *, char *const[], char *const[]);
static int (*application_spawnp)(pid_t *, const char *, const posix_spawn_file_actions_t *, const posix_spawnattr_t *, char *const[], char *const[]);
static pthread_mutex_t fd_lock = PTHREAD_MUTEX_INITIALIZER;
static void prepare(void) { pthread_mutex_lock(&fd_lock); }
static void release(void) { pthread_mutex_unlock(&fd_lock); }
__attribute__((constructor)) static void initialize(void) {
    pthread_atfork(prepare, release, release);
    void *libsystem = dlopen("/usr/lib/libSystem.B.dylib", RTLD_NOW);
    if (libsystem) { worker_spawn = dlsym(libsystem, "posix_spawn"); application_spawnp = dlsym(libsystem, "posix_spawnp"); }
}
static int cloexec(int fd) {
    if (fd < 0) return fd;
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) == 0) return fd;
    int error = errno;
    close(fd);
    errno = error;
    return -1;
}
static int socket_flags(int fd) {
    fd = cloexec(fd);
    if (fd < 0) return fd;
    int enabled = 1;
    if (!setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &enabled, sizeof(enabled))) return fd;
    int error = errno;
    close(fd);
    errno = error;
    return -1;
}
int exevery_socket(int domain, int type, int protocol) {
    prepare();
    int fd = socket(domain, type, protocol);
    fd = socket_flags(fd);
    int error = errno;
    release();
    errno = error;
    return fd;
}
int exevery_accept(int fd, struct sockaddr *addr, socklen_t *len) {
    /* The listener is nonblocking: never hold the fork lock across a blocking accept. */
    prepare();
    int client = socket_flags(accept(fd, addr, len));
    int error = errno;
    release();
    errno = error;
    return client;
}
int exevery_spawn_worker(pid_t *pid, int *control, const char *path,
                        char *const argv[], char *const envp[]) {
    if (!worker_spawn) return ENOSYS;
    int fds[2];
    prepare();
    if (pipe(fds)) { int e = errno; release(); return e; }
    int rc = 0;
    if (cloexec(fds[0]) < 0) { rc = errno; close(fds[1]); }
    else if (cloexec(fds[1]) < 0) { rc = errno; close(fds[0]); }
    release();
    if (rc) return rc;
    posix_spawn_file_actions_t actions;
    posix_spawnattr_t attr;
    rc = posix_spawn_file_actions_init(&actions);
    if (rc) goto done;
    rc = posix_spawnattr_init(&attr);
    if (rc) { posix_spawn_file_actions_destroy(&actions); goto done; }
    /* CLOEXEC_DEFAULT closes every other descriptor in this worker, also ones without
     * close-on-exec. The application child keeps the ones it was started with. */
    if (!(rc = posix_spawnattr_setflags(&attr, POSIX_SPAWN_CLOEXEC_DEFAULT)) &&
        !(rc = posix_spawn_file_actions_adddup2(&actions, fds[0], 0)) &&
        !(rc = posix_spawn_file_actions_addopen(&actions, 1, "/dev/null", O_WRONLY, 0)) &&
        !(rc = posix_spawn_file_actions_addopen(&actions, 2, "/dev/null", O_WRONLY, 0)))
        rc = worker_spawn(pid, path, &actions, &attr, argv, envp);
    posix_spawnattr_destroy(&attr);
    posix_spawn_file_actions_destroy(&actions);
done:
    close(fds[0]);
    if (rc) close(fds[1]); else *control = fds[1];
    return rc;
}

int exevery_posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *actions,
 const posix_spawnattr_t *attr, char *const argv[], char *const envp[]) {
    if (!worker_spawn) return ENOSYS;
    prepare();
    int rc = worker_spawn(pid, path, actions, attr, argv, envp);
    release();
    return rc;
}

int exevery_posix_spawnp(pid_t *pid, const char *path, const posix_spawn_file_actions_t *actions,
 const posix_spawnattr_t *attr, char *const argv[], char *const envp[]) {
    if (!application_spawnp) return ENOSYS;
    prepare();
    int rc = application_spawnp(pid, path, actions, attr, argv, envp);
    release();
    return rc;
}


void exevery_spawn_lock(void) { prepare(); }
void exevery_spawn_unlock(void) { release(); }
