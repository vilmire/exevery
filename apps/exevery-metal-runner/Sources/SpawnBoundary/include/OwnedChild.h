#ifndef EXEVERY_OWNED_CHILD_H
#define EXEVERY_OWNED_CHILD_H
#include <sys/types.h>
typedef struct exevery_owned_child exevery_owned_child;
typedef struct exevery_owned_script exevery_owned_script;
int exevery_script_spawn(exevery_owned_script **, const char *, char *const[], char *const[]);
int exevery_script_poll(exevery_owned_script *, int *, int *);
int exevery_script_cancel(exevery_owned_script *);
int exevery_script_finish(exevery_owned_script *);
void exevery_script_release(exevery_owned_script *);
/* Only a spawn creates one, never an existing PID. This is the child's only waitpid
 * caller: do not hand the PID to Foundation's Process or another reaper. */
int exevery_owned_spawn(exevery_owned_child **, const char *, char *const[], char *const[]);
pid_t exevery_owned_pid(exevery_owned_child *);
int exevery_owned_poll(exevery_owned_child *, int *done, int *status);
int exevery_owned_signal(exevery_owned_child *, int signal);
int exevery_owned_release(exevery_owned_child *); /* EBUSY while the child is unreaped */
#ifdef EXEVERY_OWNED_TEST
#include <sys/types.h>
extern pid_t (*exevery_owned_test_wait)(pid_t, int *, int);
extern int (*exevery_owned_test_kill)(pid_t, int);
#endif
#endif
