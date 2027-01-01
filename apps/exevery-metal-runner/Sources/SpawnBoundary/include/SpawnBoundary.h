#ifndef EXEVERY_SPAWN_BOUNDARY_H
#define EXEVERY_SPAWN_BOUNDARY_H
#include <sys/socket.h>
#include <sys/types.h>
#include <spawn.h>
void exevery_spawn_lock(void);
void exevery_spawn_unlock(void);
int exevery_posix_spawn(pid_t *, const char *, const posix_spawn_file_actions_t *, const posix_spawnattr_t *, char *const[], char *const[]);
int exevery_posix_spawnp(pid_t *, const char *, const posix_spawn_file_actions_t *, const posix_spawnattr_t *, char *const[], char *const[]);
int exevery_socket(int domain, int type, int protocol);
int exevery_accept(int fd, struct sockaddr *addr, socklen_t *len);
/* Starts a worker that inherits no descriptor but its control channel on stdin.
 * The caller builds its arguments and environment. */
int exevery_spawn_worker(pid_t *pid, int *control, const char *path,
                        char *const argv[], char *const envp[]);
#endif

#include "OwnedChild.h"
