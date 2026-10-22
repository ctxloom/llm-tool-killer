/* LD_PRELOAD tripwire for the canary test (no strace on this host): any
 * process creation, exec, or file creation/truncation by the parsing bash
 * aborts it loudly. Armed only after `enable -f` by LTK_TRIPWIRE=1 being
 * present at load (bash's own startup does none of these for -c with
 * builtins only, so it can be armed from the start). */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <spawn.h>
#include <sys/stat.h>

static void trip(const char *what, const char *arg) {
  char m[512];
  int n = snprintf(m, sizeof m, "TRIPWIRE: %s %s\n", what, arg ? arg : "");
  if (write(2, m, n) < 0) {}
  _exit(99);
}
pid_t fork(void) { trip("fork", 0); return -1; }
pid_t vfork(void) { trip("vfork", 0); return -1; }
int execve(const char *p, char *const a[], char *const e[]) { (void)a; (void)e; trip("execve", p); return -1; }
int execv(const char *p, char *const a[]) { (void)a; trip("execv", p); return -1; }
int execvp(const char *p, char *const a[]) { (void)a; trip("execvp", p); return -1; }
int posix_spawn(pid_t *pid, const char *p, const posix_spawn_file_actions_t *f, const posix_spawnattr_t *at, char *const a[], char *const e[]) {
  (void)pid; (void)f; (void)at; (void)a; (void)e; trip("posix_spawn", p); return -1; }
int system(const char *c) { trip("system", c); return -1; }
FILE *popen(const char *c, const char *m) { (void)m; trip("popen", c); return 0; }
int mkfifo(const char *p, mode_t m) { (void)m; trip("mkfifo", p); return -1; }
int mkstemp(char *t) { trip("mkstemp", t); return -1; }
/* bash opens /dev/tty O_RDWR at startup; device nodes may be opened for
 * writing, nothing may be created or truncated, and no other path written. */
static int creates_p(const char *p, int flags) {
  if (flags & (O_CREAT | O_TRUNC)) return 1;
  return (flags & (O_WRONLY | O_RDWR | O_APPEND)) && strncmp(p, "/dev/", 5) != 0;
}
#define creates(f) creates_p(p, f)
int open(const char *p, int flags, ...) {
  mode_t m = 0;
  if (flags & O_CREAT) { va_list ap; va_start(ap, flags); m = va_arg(ap, int); va_end(ap); }
  if (creates(flags)) trip("open-for-write", p);
  static int (*real)(const char *, int, ...);
  if (!real) real = dlsym(RTLD_NEXT, "open");
  return real(p, flags, m);
}
int open64(const char *p, int flags, ...) {
  mode_t m = 0;
  if (flags & O_CREAT) { va_list ap; va_start(ap, flags); m = va_arg(ap, int); va_end(ap); }
  if (creates(flags)) trip("open64-for-write", p);
  static int (*real)(const char *, int, ...);
  if (!real) real = dlsym(RTLD_NEXT, "open64");
  return real(p, flags, m);
}
int openat(int d, const char *p, int flags, ...) {
  mode_t m = 0;
  if (flags & O_CREAT) { va_list ap; va_start(ap, flags); m = va_arg(ap, int); va_end(ap); }
  if (creates(flags)) trip("openat-for-write", p);
  static int (*real)(int, const char *, int, ...);
  if (!real) real = dlsym(RTLD_NEXT, "openat");
  return real(d, p, flags, m);
}
int creat(const char *p, mode_t m) { (void)m; trip("creat", p); return -1; }
FILE *fopen(const char *p, const char *mode) {
  if (strpbrk(mode, "wa+")) trip("fopen-for-write", p);
  static FILE *(*real)(const char *, const char *);
  if (!real) real = dlsym(RTLD_NEXT, "fopen");
  return real(p, mode);
}
