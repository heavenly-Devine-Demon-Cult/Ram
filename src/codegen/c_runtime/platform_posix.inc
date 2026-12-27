/* ---- RAM platform runtime: POSIX (Linux, Android, iOS, macOS) ---- */
#include <sys/types.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <dirent.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <arpa/inet.h>
#include <netdb.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <termios.h>
#include <sys/ioctl.h>
#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif

/* ---- POSIX thread, mutex, condition and clock primitives ---- */
struct RamOsThread {
    pthread_t thread;
    void* (*entry)(void*);
    void* arg;
};

struct RamOsMutex {
    pthread_mutex_t mu;
};

struct RamOsCond {
    pthread_cond_t cv;
};

static pthread_mutex_t ram_os_sync_mu = PTHREAD_MUTEX_INITIALIZER;

static void ram_os_sync_lock(void) {
    pthread_mutex_lock(&ram_os_sync_mu);
}

static void ram_os_sync_unlock(void) {
    pthread_mutex_unlock(&ram_os_sync_mu);
}

static void* ram_os_thread_trampoline(void* raw) {
    RamOsThread* t = (RamOsThread*)raw;
    return t->entry(t->arg);
}

static RamOsThread* ram_os_thread_start(void* (*entry)(void*), void* arg) {
    RamOsThread* t = (RamOsThread*)ram_raw_calloc(1, sizeof(RamOsThread));
    if (!t) return 0;
    t->entry = entry;
    t->arg = arg;
    if (pthread_create(&t->thread, 0, ram_os_thread_trampoline, t) != 0) {
        ram_raw_free(t);
        return 0;
    }
    return t;
}

static void ram_os_thread_join(RamOsThread* t) {
    if (!t) return;
    if (pthread_join(t->thread, 0) != 0) ram_fatal("cannot join thread");
    ram_raw_free(t);
}

static RamOsMutex* ram_os_mutex_new(void) {
    RamOsMutex* m = (RamOsMutex*)ram_raw_calloc(1, sizeof(RamOsMutex));
    if (!m) return 0;
    if (pthread_mutex_init(&m->mu, 0) != 0) {
        ram_raw_free(m);
        return 0;
    }
    return m;
}

static void ram_os_mutex_free(RamOsMutex* m) {
    if (!m) return;
    pthread_mutex_destroy(&m->mu);
    ram_raw_free(m);
}

static void ram_os_mutex_lock(RamOsMutex* m) {
    if (pthread_mutex_lock(&m->mu) != 0) ram_fatal("cannot lock mutex");
}

static bool ram_os_mutex_trylock(RamOsMutex* m) {
    int rc = pthread_mutex_trylock(&m->mu);
    if (rc == 0) return true;
    if (rc == EBUSY) return false;
    ram_fatal("cannot try-lock mutex");
    return false;
}

static void ram_os_mutex_unlock(RamOsMutex* m) {
    if (pthread_mutex_unlock(&m->mu) != 0) ram_fatal("cannot unlock mutex");
}

static RamOsCond* ram_os_cond_new(void) {
    RamOsCond* c = (RamOsCond*)ram_raw_calloc(1, sizeof(RamOsCond));
    if (!c) return 0;
    if (pthread_cond_init(&c->cv, 0) != 0) {
        ram_raw_free(c);
        return 0;
    }
    return c;
}

static void ram_os_cond_free(RamOsCond* c) {
    if (!c) return;
    pthread_cond_destroy(&c->cv);
    ram_raw_free(c);
}

static void ram_os_cond_wait(RamOsCond* c, RamOsMutex* m) {
    if (pthread_cond_wait(&c->cv, &m->mu) != 0) ram_fatal("cannot wait for condition");
}

static bool ram_os_cond_timedwait_ms(RamOsCond* c, RamOsMutex* m, int64_t timeout_ms) {
    if (timeout_ms < 0) timeout_ms = 0;
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) ram_fatal("cannot read clock for timeout");
    int64_t nsec = (int64_t)ts.tv_nsec + (timeout_ms % 1000) * 1000000LL;
    ts.tv_sec += (time_t)(timeout_ms / 1000 + nsec / 1000000000LL);
    ts.tv_nsec = (long)(nsec % 1000000000LL);
    int rc = pthread_cond_timedwait(&c->cv, &m->mu, &ts);
    if (rc == 0) return true;
    if (rc == ETIMEDOUT) return false;
    ram_fatal("cannot wait for condition timeout");
    return false;
}

static void ram_os_cond_signal(RamOsCond* c) {
    pthread_cond_signal(&c->cv);
}

static void ram_os_cond_broadcast(RamOsCond* c) {
    pthread_cond_broadcast(&c->cv);
}

static uintptr_t ram_os_thread_self(void) {
    return (uintptr_t)pthread_self();
}

static int64_t ram_os_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) ram_fatal("cannot read system clock");
    return (int64_t)ts.tv_sec * 1000 + (int64_t)(ts.tv_nsec / 1000000);
}

/* ---- terminal primitives for TUI programs (POSIX) ---- */
static int ram_term_raw_active = 0;
static struct termios ram_term_saved;

static bool ram_term_is_tty(void) {
    return isatty(STDIN_FILENO) && isatty(STDOUT_FILENO);
}

static bool ram_term_enter_raw(void) {
    if (!ram_term_is_tty()) return false;
    if (ram_term_raw_active) return true;
    if (tcgetattr(STDIN_FILENO, &ram_term_saved) != 0) {
        ram_fatal("cannot read terminal settings");
    }
    struct termios raw = ram_term_saved;
    cfmakeraw(&raw);
    raw.c_cc[VMIN] = 1;
    raw.c_cc[VTIME] = 0;
    if (tcsetattr(STDIN_FILENO, TCSAFLUSH, &raw) != 0) {
        ram_fatal("cannot enter raw terminal mode");
    }
    ram_term_raw_active = 1;
    return true;
}

static void ram_term_leave_raw(void) {
    if (!ram_term_raw_active) return;
    if (tcsetattr(STDIN_FILENO, TCSANOW, &ram_term_saved) != 0) {
        ram_fatal("cannot restore terminal settings");
    }
    ram_term_raw_active = 0;
}

static void ram_term_size(int64_t* out_cols, int64_t* out_rows) {
    int64_t cols = 0;
    int64_t rows = 0;
    if (ram_term_is_tty()) {
        struct winsize ws;
        if (ioctl(STDOUT_FILENO, TIOCGWINSZ, &ws) == 0 && ws.ws_col > 0 && ws.ws_row > 0) {
            *out_cols = (int64_t)ws.ws_col;
            *out_rows = (int64_t)ws.ws_row;
            return;
        }
    }
    const char* ec = getenv("COLUMNS");
    const char* er = getenv("LINES");
    if (ec && *ec) {
        char* end = 0;
        long v = strtol(ec, &end, 10);
        if (end != ec && *end == 0 && v > 0) cols = (int64_t)v;
    }
    if (er && *er) {
        char* end = 0;
        long v = strtol(er, &end, 10);
        if (end != er && *end == 0 && v > 0) rows = (int64_t)v;
    }
    *out_cols = cols > 0 ? cols : 80;
    *out_rows = rows > 0 ? rows : 24;
}

/* Returns 0..255 for a byte, or -1 on timeout/EOF. */
static int64_t ram_term_read_byte(int64_t timeout_ms) {
    if (timeout_ms < -1) {
        ram_fatal("terminal read timeout must be -1 (wait forever) or non-negative");
    }
    int timeout = timeout_ms < 0 ? -1 : (timeout_ms > INT_MAX ? INT_MAX : (int)timeout_ms);
    for (;;) {
        struct pollfd pfd;
        pfd.fd = STDIN_FILENO;
        pfd.events = POLLIN;
        pfd.revents = 0;
        int rc = poll(&pfd, 1, timeout);
        if (rc < 0) {
            if (errno == EINTR) continue;
            ram_fatal("cannot poll terminal input");
        }
        if (rc == 0) return -1;
        if (pfd.revents & POLLNVAL) ram_fatal("cannot poll terminal input: invalid stdin descriptor");
        if (!(pfd.revents & (POLLIN | POLLHUP | POLLERR))) continue;
        unsigned char byte;
        ssize_t n = read(STDIN_FILENO, &byte, 1);
        if (n == 1) return (int64_t)byte;
        if (n == 0) return -1;
        if (errno == EINTR) continue;
        ram_fatal("cannot read terminal input");
    }
}

static void ram_term_write(const char* text) {
    if (!text) ram_fatal("term_write received a null string");
    size_t n = strlen(text);
    if (n > 0 && fwrite(text, 1, n, stdout) != n) {
        ram_fatal("cannot write to terminal output");
    }
    if (fflush(stdout) != 0) ram_fatal("cannot flush terminal output");
}


/* ---- POSIX filesystem, process, environment and time ---- */
static RamArr* ram_list_dir(const char* path) {
    DIR* d = opendir(path);
    if (!d) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot list directory `%.400s`", path);
        ram_fatal(msg);
    }
    RamArr* out = ram_arr_new(8);
    struct dirent* e;
    errno = 0;
    while ((e = readdir(d)) != NULL) {
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0) continue;
        ram_arr_push(out, (uint64_t)(uintptr_t)ram_str_dup(e->d_name));
    }
    if (errno != 0) {
        closedir(d);
        char msg[512];
        snprintf(msg, sizeof msg, "cannot list directory `%.400s`", path);
        ram_fatal(msg);
    }
    closedir(d);
    if (out->len > 1) qsort(out->data, (size_t)out->len, sizeof(uint64_t), ram_cmp_s);
    return out;
}

static void ram_make_dir(const char* path) {
    if (mkdir(path, 0777) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot create directory `%.400s`", path);
        ram_fatal(msg);
    }
}

static void ram_make_dir_all(const char* path) {
    size_t n = strlen(path);
    if (n == 0) ram_fatal("cannot create directory ``");
    char* buf = (char*)malloc(n + 1);
    memcpy(buf, path, n + 1);
    while (n > 1 && buf[n - 1] == '/') buf[--n] = '\0';
    for (size_t i = 1; i <= n; i++) {
        if (i == n || buf[i] == '/') {
            char saved = buf[i];
            buf[i] = '\0';
            if (buf[0] != '\0') {
                if (mkdir(buf, 0777) != 0 && errno != EEXIST) {
                    char msg[512];
                    snprintf(msg, sizeof msg, "cannot create directory `%.400s`", path);
                    ram_fatal(msg);
                }
                struct stat st;
                if (stat(buf, &st) != 0 || !S_ISDIR(st.st_mode)) {
                    char msg[512];
                    snprintf(msg, sizeof msg, "cannot create directory `%.400s`", path);
                    ram_fatal(msg);
                }
            }
            buf[i] = saved;
        }
    }
}

static void ram_remove_dir(const char* path) {
    if (rmdir(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
}

static void ram_remove_tree(const char* path) {
    struct stat st;
    if (lstat(path, &st) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
    if (!S_ISDIR(st.st_mode)) {
        if (unlink(path) != 0) {
            char msg[512];
            snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
            ram_fatal(msg);
        }
        return;
    }
    DIR* d = opendir(path);
    if (!d) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
    struct dirent* e;
    while ((e = readdir(d)) != NULL) {
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0) continue;
        const char* child = ram_path_join(path, e->d_name);
        ram_remove_tree(child);
    }
    closedir(d);
    if (rmdir(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
}

static void ram_remove_dir_all(const char* path) {
    ram_remove_tree(path);
}

static void ram_rename_path(const char* oldp, const char* newp) {
    if (rename(oldp, newp) != 0) {
        char msg[1024];
        snprintf(msg, sizeof msg, "cannot rename `%.400s` to `%.400s`", oldp, newp);
        ram_fatal(msg);
    }
}


static int64_t ram_file_size(const char* path) {
    struct stat st;
    if (stat(path, &st) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot stat `%.400s`", path);
        ram_fatal(msg);
    }
    return (int64_t)st.st_size;
}

static bool ram_is_file(const char* path) {
    struct stat st;
    return stat(path, &st) == 0 && S_ISREG(st.st_mode);
}

static bool ram_is_dir(const char* path) {
    struct stat st;
    return stat(path, &st) == 0 && S_ISDIR(st.st_mode);
}

static bool ram_path_exists(const char* path) {
    struct stat st;
    return stat(path, &st) == 0;
}

static const char* ram_cwd(void) {
    size_t cap = 256;
    for (;;) {
        char* buf = (char*)malloc(cap);
        if (getcwd(buf, cap)) return buf;
        if (errno != ERANGE || cap > 1024 * 1024) {
            ram_fatal("cannot get current directory");
        }
        cap *= 2;
    }
}

static void ram_set_cwd(const char* path) {
    if (chdir(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot change directory to `%.400s`", path);
        ram_fatal(msg);
    }
}

static char** ram_build_argv(const char* program, RamArr* args) {
    char** argv = (char**)malloc(((size_t)args->len + 2) * sizeof(char*));
    argv[0] = (char*)program;
    for (int64_t i = 0; i < args->len; i++) {
        argv[i + 1] = (char*)(uintptr_t)args->data[i];
    }
    argv[args->len + 1] = NULL;
    return argv;
}

static void ram_exec_child(const char* program, RamArr* args, int errfd) {
    char** argv = ram_build_argv(program, args);
    execvp(program, argv);
    int e = errno;
    if (errfd >= 0) {
        ssize_t ignored = write(errfd, &e, sizeof e);
        (void)ignored;
    }
    _exit(127);
}

static int64_t ram_wait_code(int status) {
    if (WIFEXITED(status)) return (int64_t)WEXITSTATUS(status);
    if (WIFSIGNALED(status)) return 128 + (int64_t)WTERMSIG(status);
    return 1;
}

static void ram_report_exec_error(const char* program) {
    char msg[512];
    snprintf(msg, sizeof msg, "cannot run command `%.400s`", program);
    ram_fatal(msg);
}

static int64_t ram_run_command(const char* program, RamArr* args) {
    if (!*program) ram_fatal("cannot run empty command name");
    int ep[2];
    if (pipe(ep) != 0) ram_fatal("cannot create pipe");
    fcntl(ep[1], F_SETFD, FD_CLOEXEC);
    pid_t pid = fork();
    if (pid < 0) ram_fatal("cannot fork process");
    if (pid == 0) {
        close(ep[0]);
        ram_exec_child(program, args, ep[1]);
    }
    close(ep[1]);
    int err = 0;
    ssize_t n;
    do { n = read(ep[0], &err, sizeof err); } while (n < 0 && errno == EINTR);
    close(ep[0]);
    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
    if (n == (ssize_t)sizeof err) ram_report_exec_error(program);
    return ram_wait_code(status);
}

static const char* ram_command_output(const char* program, RamArr* args) {
    if (!*program) ram_fatal("cannot run empty command name");
    int outp[2], ep[2];
    if (pipe(outp) != 0 || pipe(ep) != 0) ram_fatal("cannot create pipe");
    fcntl(ep[1], F_SETFD, FD_CLOEXEC);
    pid_t pid = fork();
    if (pid < 0) ram_fatal("cannot fork process");
    if (pid == 0) {
        close(outp[0]);
        close(ep[0]);
        if (dup2(outp[1], STDOUT_FILENO) < 0) _exit(127);
        close(outp[1]);
        ram_exec_child(program, args, ep[1]);
    }
    close(outp[1]);
    close(ep[1]);
    size_t cap = 4096, len = 0;
    char* buf = (char*)malloc(cap);
    for (;;) {
        if (len + 1 >= cap) {
            cap *= 2;
            buf = (char*)realloc(buf, cap);
        }
        ssize_t n = read(outp[0], buf + len, cap - len - 1);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) { close(outp[0]); ram_fatal("cannot read command output"); }
        if (n == 0) break;
        len += (size_t)n;
    }
    buf[len] = '\0';
    close(outp[0]);
    int err = 0;
    ssize_t en;
    do { en = read(ep[0], &err, sizeof err); } while (en < 0 && errno == EINTR);
    close(ep[0]);
    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
    if (en == (ssize_t)sizeof err) ram_report_exec_error(program);
    if (!ram_utf8_valid(buf)) {
        char msg[512];
        snprintf(msg, sizeof msg, "command `%.400s` produced invalid UTF-8 output", program);
        ram_fatal(msg);
    }
    return buf;
}

static void ram_set_env(const char* name, const char* value) {
    if (!*name || strchr(name, '=') != NULL) ram_fatal("invalid environment variable name or value");
    if (setenv(name, value, 1) != 0) ram_fatal("cannot set environment variable");
}

static void ram_unset_env(const char* name) {
    if (!*name || strchr(name, '=') != NULL) ram_fatal("invalid environment variable name");
    unsetenv(name);
}

static int64_t ram_now_secs(void) {
    time_t t = time(NULL);
    if (t == (time_t)-1) ram_fatal("cannot read system clock");
    return (int64_t)t;
}

static int64_t ram_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) ram_fatal("cannot read system clock");
    return (int64_t)ts.tv_sec * 1000 + (int64_t)(ts.tv_nsec / 1000000);
}

static void ram_sleep_ms(int64_t ms) {
    if (ms < 0) {
        char msg[160];
        snprintf(msg, sizeof msg, "sleep duration must be non-negative, found %lld", (long long)ms);
        ram_fatal(msg);
    }
    struct timespec req;
    req.tv_sec = (time_t)(ms / 1000);
    req.tv_nsec = (long)((ms % 1000) * 1000000);
    while (nanosleep(&req, &req) != 0 && errno == EINTR) {}
}


/* ---- POSIX system random source ---- */
static RamArr* ram_random_bytes(int64_t n) {
    if (n < 0) {
        char msg[160];
        snprintf(msg, sizeof msg, "random byte count must be non-negative, found %lld", (long long)n);
        ram_fatal(msg);
    }
    if (n > 16 * 1024 * 1024) ram_fatal("random byte count is too large (limit 16777216)");
    int fd = open("/dev/urandom", O_RDONLY);
    if (fd < 0) ram_fatal("cannot open `/dev/urandom`");
    RamArr* out = ram_arr_new(n);
    int64_t got = 0;
    unsigned char buf[4096];
    while (got < n) {
        size_t want = (size_t)((n - got) > (int64_t)sizeof buf ? (int64_t)sizeof buf : (n - got));
        ssize_t r = read(fd, buf, want);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) { close(fd); ram_fatal("cannot read `/dev/urandom`"); }
        for (ssize_t i = 0; i < r; i++) ram_arr_push(out, buf[i]);
        got += (int64_t)r;
    }
    close(fd);
    return out;
}

/* ---- 0.42 sockets and basic networking (POSIX) ----
 * Native socket handles are OS file descriptors. Only descriptors registered
 * here are accepted by socket builtins, so RAM code cannot close stdin/stdout
 * or an unrelated file descriptor by guessing an Int. The interpreter keeps a
 * separate handle table with the same API and lifetime rules. */
#define RAM_NET_MAX_SOCKETS 1024
#define RAM_NET_MAX_IO (16 * 1024 * 1024)
enum { RAM_SOCK_LISTENER = 1, RAM_SOCK_STREAM = 2, RAM_SOCK_UDP = 3 };
typedef struct { int fd; int kind; } RamSockSlot;
static RamSockSlot ram_net_sockets[RAM_NET_MAX_SOCKETS];
static int ram_net_socket_count = 0;

static int ram_net_kind(int fd) {
    for (int i = 0; i < ram_net_socket_count; i++) {
        if (ram_net_sockets[i].fd == fd) return ram_net_sockets[i].kind;
    }
    return 0;
}

static bool ram_net_register(int fd, int kind) {
    if (ram_net_socket_count >= RAM_NET_MAX_SOCKETS) return false;
    ram_net_sockets[ram_net_socket_count].fd = fd;
    ram_net_sockets[ram_net_socket_count].kind = kind;
    ram_net_socket_count++;
    return true;
}

static bool ram_net_remove(int fd) {
    for (int i = 0; i < ram_net_socket_count; i++) {
        if (ram_net_sockets[i].fd == fd) {
            for (int j = i + 1; j < ram_net_socket_count; j++) {
                ram_net_sockets[j - 1] = ram_net_sockets[j];
            }
            ram_net_socket_count--;
            return true;
        }
    }
    return false;
}

static void ram_net_set_err(const char** err, const char* op, const char* detail) {
    char buf[640];
    snprintf(buf, sizeof buf, "%s: %s", op, detail);
    *err = ram_str_dup(buf);
}

static const char* ram_net_kind_phrase(int kind) {
    if (kind == RAM_SOCK_LISTENER) return "TCP listener";
    if (kind == RAM_SOCK_STREAM) return "connected TCP stream";
    if (kind == RAM_SOCK_UDP) return "UDP socket";
    return "socket";
}

static bool ram_net_lookup(int64_t handle, int want_kind, const char* op, int* out_fd, const char** err) {
    int fd = (handle >= 0 && handle <= INT_MAX) ? (int)handle : -1;
    int kind = fd >= 0 ? ram_net_kind(fd) : 0;
    if (kind == 0) {
        char msg[192];
        snprintf(msg, sizeof msg, "unknown or closed socket handle %lld", (long long)handle);
        ram_net_set_err(err, op, msg);
        return false;
    }
    if (want_kind != 0 && kind != want_kind) {
        char msg[192];
        snprintf(msg, sizeof msg, "socket handle %lld is not a %s",
                 (long long)handle, ram_net_kind_phrase(want_kind));
        ram_net_set_err(err, op, msg);
        return false;
    }
    *out_fd = fd;
    return true;
}

static bool ram_net_validate_port(int64_t port, bool allow_zero, const char* op, const char** err) {
    int64_t low = allow_zero ? 0 : 1;
    if (port < low || port > 65535) {
        char msg[192];
        snprintf(msg, sizeof msg, "port must be in %lld..=65535, found %lld",
                 (long long)low, (long long)port);
        ram_net_set_err(err, op, msg);
        return false;
    }
    return true;
}

static bool ram_net_check_timeout(int64_t timeout_ms, const char* op, const char** err) {
    if (timeout_ms < -1) {
        char msg[192];
        snprintf(msg, sizeof msg, "timeout_ms must be >= -1, found %lld", (long long)timeout_ms);
        ram_net_set_err(err, op, msg);
        return false;
    }
    return true;
}

static bool ram_net_check_max_bytes(int64_t max_bytes, int64_t cap, const char* op, const char** err) {
    if (max_bytes < 1 || max_bytes > cap) {
        char msg[192];
        snprintf(msg, sizeof msg, "max_bytes must be in 1..=%lld, found %lld",
                 (long long)cap, (long long)max_bytes);
        ram_net_set_err(err, op, msg);
        return false;
    }
    return true;
}

static int64_t ram_net_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000 + (int64_t)(ts.tv_nsec / 1000000);
}

static int64_t ram_net_deadline(int64_t timeout_ms) {
    return timeout_ms < 0 ? -1 : ram_net_now_ms() + timeout_ms;
}

static bool ram_net_expired(int64_t deadline) {
    return deadline >= 0 && ram_net_now_ms() >= deadline;
}

/* 1 = ready, 0 = timed out, -1 = poll error. */
static int ram_net_wait(int fd, short events, int64_t deadline) {
    for (;;) {
        int wait = -1;
        if (deadline >= 0) {
            int64_t rem = deadline - ram_net_now_ms();
            if (rem <= 0) wait = 0;
            else if (rem > INT_MAX) wait = INT_MAX;
            else wait = (int)rem;
        }
        struct pollfd pfd;
        pfd.fd = fd;
        pfd.events = events;
        pfd.revents = 0;
        int r = poll(&pfd, 1, wait);
        if (r < 0 && errno == EINTR) continue;
        if (r < 0) return -1;
        if (r == 0 && deadline >= 0 && ram_net_expired(deadline)) return 0;
        if (r == 0) return 0;
        return 1;
    }
}

static bool ram_net_set_timeout_err(const char* op, const char** err) {
    ram_net_set_err(err, op, "timed out");
    return false;
}

static bool ram_net_set_errno_err(const char* op, const char* what, int code, const char** err) {
    char detail[360];
    snprintf(detail, sizeof detail, "%s: %s", what, strerror(code ? code : EIO));
    ram_net_set_err(err, op, detail);
    return false;
}

static bool ram_net_set_invalid_text_err(const char* op, const char** err) {
    ram_net_set_err(err, op, "received invalid UTF-8 or NUL byte");
    return false;
}

static bool ram_net_nonblock(int fd, const char* op, const char** err) {
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0) {
        ram_net_set_errno_err(op, "cannot configure socket", errno, err);
        return false;
    }
    return true;
}

static bool ram_net_resolve(const char* host, int64_t port, int socktype, int flags,
                            const char* op, struct addrinfo** out, const char** err) {
    if (!host || !*host) {
        ram_net_set_err(err, op, "host must not be empty");
        return false;
    }
    char service[24];
    snprintf(service, sizeof service, "%lld", (long long)port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof hints);
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = socktype;
    hints.ai_flags = flags;
    int rc = getaddrinfo(host, service, &hints, out);
    if (rc != 0 || !*out) {
        char msg[520];
        snprintf(msg, sizeof msg, "cannot resolve host `%.400s`", host);
        ram_net_set_err(err, op, msg);
        return false;
    }
    return true;
}

static bool ram_net_recv_some(int fd, void* buf, size_t cap, int64_t deadline,
                              const char* op, ssize_t* got, const char** err) {
    for (;;) {
        int w = ram_net_wait(fd, POLLIN, deadline);
        if (w < 0) return ram_net_set_errno_err(op, "read failed", errno, err);
        if (w == 0) return ram_net_set_timeout_err(op, err);
        ssize_t n = recv(fd, buf, cap, 0);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (ram_net_expired(deadline)) return ram_net_set_timeout_err(op, err);
            continue;
        }
        if (n < 0) return ram_net_set_errno_err(op, "read failed", errno, err);
        *got = n;
        return true;
    }
}

static bool ram_net_send_all(int fd, const unsigned char* data, size_t len, int64_t deadline,
                             const char* op, int64_t* written, const char** err) {
    size_t off = 0;
    while (off < len) {
        int w = ram_net_wait(fd, POLLOUT, deadline);
        if (w < 0) return ram_net_set_errno_err(op, "write failed", errno, err);
        if (w == 0) return ram_net_set_timeout_err(op, err);
        ssize_t n = send(fd, data + off, len - off, MSG_NOSIGNAL);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (ram_net_expired(deadline)) return ram_net_set_timeout_err(op, err);
            continue;
        }
        if (n < 0) return ram_net_set_errno_err(op, "write failed", errno, err);
        if (n == 0) {
            ram_net_set_err(err, op, "write failed: connection closed");
            return false;
        }
        off += (size_t)n;
    }
    *written = (int64_t)off;
    return true;
}

static bool ram_tcp_connect(const char* host, int64_t port, int64_t timeout_ms,
                            int64_t* out_fd, const char** out_err) {
    const char* op = "tcp_connect";
    if (!ram_net_validate_port(port, false, op, out_err)) return false;
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    struct addrinfo* res = 0;
    if (!ram_net_resolve(host, port, SOCK_STREAM, 0, op, &res, out_err)) return false;
    int64_t deadline = ram_net_deadline(timeout_ms);
    int connected = -1;
    int last_err = 0;
    bool timed_out = false;
    for (struct addrinfo* ai = res; ai && connected < 0; ai = ai->ai_next) {
        if (ram_net_expired(deadline)) { timed_out = true; break; }
        int fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (fd < 0) { last_err = errno; continue; }
        if (!ram_net_nonblock(fd, op, out_err)) { close(fd); freeaddrinfo(res); return false; }
        int rc = connect(fd, ai->ai_addr, ai->ai_addrlen);
        if (rc == 0) { connected = fd; break; }
        if (errno == EINPROGRESS) {
            int w = ram_net_wait(fd, POLLOUT, deadline);
            if (w == 1) {
                int soerr = 0;
                socklen_t slen = sizeof soerr;
                if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &soerr, &slen) == 0 && soerr == 0) {
                    connected = fd;
                    break;
                }
                last_err = soerr ? soerr : errno;
            } else if (w == 0) {
                timed_out = true;
                close(fd);
                break;
            } else {
                last_err = errno;
            }
        } else {
            last_err = errno;
        }
        close(fd);
    }
    freeaddrinfo(res);
    if (connected < 0) {
        if (timed_out) ram_net_set_err(out_err, op, "timed out");
        else ram_net_set_errno_err(op, "connect failed", last_err ? last_err : ECONNREFUSED, out_err);
        return false;
    }
    if (!ram_net_register(connected, RAM_SOCK_STREAM)) {
        close(connected);
        ram_net_set_err(out_err, op, "too many open sockets (limit 1024)");
        return false;
    }
    *out_fd = connected;
    return true;
}

static bool ram_tcp_listen(const char* host, int64_t port, int64_t* out_fd, const char** out_err) {
    const char* op = "tcp_listen";
    if (!ram_net_validate_port(port, true, op, out_err)) return false;
    struct addrinfo* res = 0;
    if (!ram_net_resolve(host, port, SOCK_STREAM, AI_PASSIVE, op, &res, out_err)) return false;
    int listening = -1;
    int last_err = 0;
    for (struct addrinfo* ai = res; ai; ai = ai->ai_next) {
        int fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (fd < 0) { last_err = errno; continue; }
        int yes = 1;
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
        if (bind(fd, ai->ai_addr, ai->ai_addrlen) == 0 && listen(fd, 128) == 0) {
            if (!ram_net_nonblock(fd, op, out_err)) { close(fd); freeaddrinfo(res); return false; }
            listening = fd;
            break;
        }
        last_err = errno;
        close(fd);
    }
    freeaddrinfo(res);
    if (listening < 0) {
        ram_net_set_errno_err(op, "bind failed", last_err ? last_err : EADDRINUSE, out_err);
        return false;
    }
    if (!ram_net_register(listening, RAM_SOCK_LISTENER)) {
        close(listening);
        ram_net_set_err(out_err, op, "too many open sockets (limit 1024)");
        return false;
    }
    *out_fd = listening;
    return true;
}

static bool ram_tcp_accept(int64_t handle, int64_t timeout_ms, int64_t* out_fd, const char** out_err) {
    const char* op = "tcp_accept";
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int listener = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_LISTENER, op, &listener, out_err)) return false;
    int64_t deadline = ram_net_deadline(timeout_ms);
    for (;;) {
        int w = ram_net_wait(listener, POLLIN, deadline);
        if (w < 0) return ram_net_set_errno_err(op, "accept failed", errno, out_err);
        if (w == 0) return ram_net_set_timeout_err(op, out_err);
        int fd = accept(listener, 0, 0);
        if (fd < 0 && errno == EINTR) continue;
        if (fd < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (ram_net_expired(deadline)) return ram_net_set_timeout_err(op, out_err);
            continue;
        }
        if (fd < 0) return ram_net_set_errno_err(op, "accept failed", errno, out_err);
        if (!ram_net_nonblock(fd, op, out_err)) { close(fd); return false; }
        if (!ram_net_register(fd, RAM_SOCK_STREAM)) {
            close(fd);
            ram_net_set_err(out_err, op, "too many open sockets (limit 1024)");
            return false;
        }
        *out_fd = fd;
        return true;
    }
}

static bool ram_tcp_read_text(int64_t handle, int64_t max_bytes, int64_t timeout_ms,
                              const char** out_text, const char** out_err) {
    const char* op = "tcp_read";
    if (!ram_net_check_max_bytes(max_bytes, RAM_NET_MAX_IO, op, out_err)) return false;
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    size_t cap = (size_t)(max_bytes > 65536 ? 65536 : max_bytes);
    char* buf = (char*)malloc(cap + 1);
    if (!buf) ram_fatal("out of memory");
    ssize_t got = 0;
    int64_t deadline = ram_net_deadline(timeout_ms);
    if (!ram_net_recv_some(fd, buf, cap, deadline, op, &got, out_err)) return false;
    buf[got] = '\0';
    if (memchr(buf, 0, (size_t)got) != NULL || !ram_utf8_valid(buf)) {
        return ram_net_set_invalid_text_err(op, out_err);
    }
    *out_text = buf;
    return true;
}

static bool ram_tcp_read_bytes(int64_t handle, int64_t max_bytes, int64_t timeout_ms,
                               RamArr** out_data, const char** out_err) {
    const char* op = "tcp_read_bytes";
    if (!ram_net_check_max_bytes(max_bytes, RAM_NET_MAX_IO, op, out_err)) return false;
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    size_t cap = (size_t)(max_bytes > 65536 ? 65536 : max_bytes);
    unsigned char* buf = (unsigned char*)malloc(cap);
    if (!buf) ram_fatal("out of memory");
    ssize_t got = 0;
    int64_t deadline = ram_net_deadline(timeout_ms);
    if (!ram_net_recv_some(fd, buf, cap, deadline, op, &got, out_err)) return false;
    RamArr* out = ram_arr_new(got);
    for (ssize_t i = 0; i < got; i++) ram_arr_push(out, buf[i]);
    *out_data = out;
    return true;
}

static bool ram_tcp_read_until(int64_t handle, const char* delim, int64_t max_bytes,
                               int64_t timeout_ms, const char** out_text, const char** out_err) {
    const char* op = "tcp_read_until";
    if (!delim || !*delim) {
        ram_net_set_err(out_err, op, "delimiter must not be empty");
        return false;
    }
    if (!ram_net_check_max_bytes(max_bytes, RAM_NET_MAX_IO, op, out_err)) return false;
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    size_t dlen = strlen(delim);
    size_t max = (size_t)max_bytes;
    RamBuf b;
    ram_buf_init(&b);
    int64_t deadline = ram_net_deadline(timeout_ms);
    for (;;) {
        unsigned char ch = 0;
        ssize_t got = 0;
        if (!ram_net_recv_some(fd, &ch, 1, deadline, op, &got, out_err)) return false;
        if (got == 0) {
            ram_net_set_err(out_err, op, "connection closed before delimiter");
            return false;
        }
        ram_buf_ch(&b, (char)ch);
        if (b.len > max) {
            char msg[192];
            snprintf(msg, sizeof msg, "exceeded max_bytes limit of %lld", (long long)max_bytes);
            ram_net_set_err(out_err, op, msg);
            return false;
        }
        if (b.len >= dlen && memcmp(b.data + b.len - dlen, delim, dlen) == 0) break;
    }
    if (memchr(b.data, 0, b.len) != NULL || !ram_utf8_valid(b.data)) {
        return ram_net_set_invalid_text_err(op, out_err);
    }
    *out_text = b.data;
    return true;
}

static bool ram_tcp_read_exact(int64_t handle, int64_t count, int64_t timeout_ms,
                               RamArr** out_data, const char** out_err) {
    const char* op = "tcp_read_exact";
    if (count < 0 || count > RAM_NET_MAX_IO) {
        char msg[192];
        snprintf(msg, sizeof msg, "count must be in 0..=%lld, found %lld",
                 (long long)RAM_NET_MAX_IO, (long long)count);
        ram_net_set_err(out_err, op, msg);
        return false;
    }
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    size_t want = (size_t)count;
    unsigned char* buf = (unsigned char*)malloc(want ? want : 1);
    if (!buf) ram_fatal("out of memory");
    size_t got = 0;
    int64_t deadline = ram_net_deadline(timeout_ms);
    while (got < want) {
        ssize_t n = 0;
        if (!ram_net_recv_some(fd, buf + got, want - got, deadline, op, &n, out_err)) return false;
        if (n == 0) {
            char msg[192];
            snprintf(msg, sizeof msg, "connection closed after %lld of %lld bytes",
                     (long long)got, (long long)want);
            ram_net_set_err(out_err, op, msg);
            return false;
        }
        got += (size_t)n;
    }
    RamArr* out = ram_arr_new((int64_t)got);
    for (size_t i = 0; i < got; i++) ram_arr_push(out, buf[i]);
    *out_data = out;
    return true;
}

static bool ram_tcp_write_text(int64_t handle, const char* text, int64_t timeout_ms,
                               int64_t* out_written, const char** out_err) {
    const char* op = "tcp_write";
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    int64_t deadline = ram_net_deadline(timeout_ms);
    return ram_net_send_all(fd, (const unsigned char*)text, strlen(text), deadline,
                            op, out_written, out_err);
}

static bool ram_tcp_write_bytes(int64_t handle, RamArr* data, int64_t timeout_ms,
                                int64_t* out_written, const char** out_err) {
    const char* op = "tcp_write_bytes";
    unsigned char* raw = (unsigned char*)malloc(data->len ? (size_t)data->len : 1);
    if (!raw) ram_fatal("out of memory");
    for (int64_t i = 0; i < data->len; i++) {
        int64_t v = (int64_t)data->data[i];
        if (v < 0 || v > 255) {
            char msg[192];
            snprintf(msg, sizeof msg, "byte at index %lld must be in 0..=255, found %lld",
                     (long long)i, (long long)v);
            ram_net_set_err(out_err, op, msg);
            return false;
        }
        raw[i] = (unsigned char)v;
    }
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    int64_t deadline = ram_net_deadline(timeout_ms);
    return ram_net_send_all(fd, raw, (size_t)data->len, deadline, op, out_written, out_err);
}

static bool ram_tcp_shutdown_stream(int64_t handle, const char* how, const char** out_err) {
    const char* op = "tcp_shutdown";
    int mode = -1;
    if (strcmp(how, "read") == 0) mode = SHUT_RD;
    else if (strcmp(how, "write") == 0) mode = SHUT_WR;
    else if (strcmp(how, "both") == 0) mode = SHUT_RDWR;
    if (mode < 0) {
        char msg[200];
        snprintf(msg, sizeof msg, "how must be \"read\", \"write\" or \"both\", found `%.120s`", how);
        ram_net_set_err(out_err, op, msg);
        return false;
    }
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    if (shutdown(fd, mode) != 0) return ram_net_set_errno_err(op, "shutdown failed", errno, out_err);
    return true;
}

static bool ram_socket_close_handle(int64_t handle, const char* op, const char** out_err) {
    int fd = (handle >= 0 && handle <= INT_MAX) ? (int)handle : -1;
    if (fd < 0 || !ram_net_remove(fd)) {
        char msg[192];
        snprintf(msg, sizeof msg, "unknown or closed socket handle %lld", (long long)handle);
        ram_net_set_err(out_err, op, msg);
        return false;
    }
    close(fd);
    return true;
}

static bool ram_tcp_local_port_value(int64_t handle, const char* op, int64_t* out_port, const char** out_err) {
    int fd = -1;
    if (!ram_net_lookup(handle, 0, op, &fd, out_err)) return false;
    struct sockaddr_storage ss;
    socklen_t len = sizeof ss;
    if (getsockname(fd, (struct sockaddr*)&ss, &len) != 0) {
        return ram_net_set_errno_err(op, "local address failed", errno, out_err);
    }
    int port = 0;
    if (ss.ss_family == AF_INET) port = ntohs(((struct sockaddr_in*)&ss)->sin_port);
    else if (ss.ss_family == AF_INET6) port = ntohs(((struct sockaddr_in6*)&ss)->sin6_port);
    *out_port = port;
    return true;
}

static bool ram_net_format_addr(const struct sockaddr* sa, socklen_t len, char* out, size_t outsz) {
    char host[NI_MAXHOST];
    char serv[NI_MAXSERV];
    if (getnameinfo(sa, len, host, sizeof host, serv, sizeof serv,
                    NI_NUMERICHOST | NI_NUMERICSERV) != 0) return false;
    if (sa->sa_family == AF_INET6) snprintf(out, outsz, "[%s]:%s", host, serv);
    else snprintf(out, outsz, "%s:%s", host, serv);
    return true;
}

static bool ram_tcp_local_addr_text(int64_t handle, const char* op, const char** out_addr, const char** out_err) {
    int fd = -1;
    if (!ram_net_lookup(handle, 0, op, &fd, out_err)) return false;
    struct sockaddr_storage ss;
    socklen_t len = sizeof ss;
    if (getsockname(fd, (struct sockaddr*)&ss, &len) != 0) {
        return ram_net_set_errno_err(op, "local address failed", errno, out_err);
    }
    char buf[256];
    if (!ram_net_format_addr((struct sockaddr*)&ss, len, buf, sizeof buf)) {
        ram_net_set_err(out_err, op, "local address failed");
        return false;
    }
    *out_addr = ram_str_dup(buf);
    return true;
}

static bool ram_tcp_peer_addr_text(int64_t handle, const char* op, const char** out_addr, const char** out_err) {
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_STREAM, op, &fd, out_err)) return false;
    struct sockaddr_storage ss;
    socklen_t len = sizeof ss;
    if (getpeername(fd, (struct sockaddr*)&ss, &len) != 0) {
        return ram_net_set_errno_err(op, "peer address failed", errno, out_err);
    }
    char buf[256];
    if (!ram_net_format_addr((struct sockaddr*)&ss, len, buf, sizeof buf)) {
        ram_net_set_err(out_err, op, "peer address failed");
        return false;
    }
    *out_addr = ram_str_dup(buf);
    return true;
}

static bool ram_udp_bind_socket(const char* host, int64_t port, int64_t* out_fd, const char** out_err) {
    const char* op = "udp_bind";
    if (!ram_net_validate_port(port, true, op, out_err)) return false;
    struct addrinfo* res = 0;
    if (!ram_net_resolve(host, port, SOCK_DGRAM, AI_PASSIVE, op, &res, out_err)) return false;
    int bound = -1;
    int last_err = 0;
    for (struct addrinfo* ai = res; ai; ai = ai->ai_next) {
        int fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (fd < 0) { last_err = errno; continue; }
        if (bind(fd, ai->ai_addr, ai->ai_addrlen) == 0) {
            if (!ram_net_nonblock(fd, op, out_err)) { close(fd); freeaddrinfo(res); return false; }
            bound = fd;
            break;
        }
        last_err = errno;
        close(fd);
    }
    freeaddrinfo(res);
    if (bound < 0) {
        ram_net_set_errno_err(op, "bind failed", last_err ? last_err : EADDRINUSE, out_err);
        return false;
    }
    if (!ram_net_register(bound, RAM_SOCK_UDP)) {
        close(bound);
        ram_net_set_err(out_err, op, "too many open sockets (limit 1024)");
        return false;
    }
    *out_fd = bound;
    return true;
}

static bool ram_udp_send_datagram(int64_t handle, const char* host, int64_t port,
                                  const char* text, int64_t timeout_ms,
                                  int64_t* out_written, const char** out_err) {
    const char* op = "udp_send_to";
    if (!ram_net_validate_port(port, false, op, out_err)) return false;
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    struct addrinfo* res = 0;
    if (!ram_net_resolve(host, port, SOCK_DGRAM, 0, op, &res, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_UDP, op, &fd, out_err)) { freeaddrinfo(res); return false; }
    int64_t deadline = ram_net_deadline(timeout_ms);
    int last_err = 0;
    bool sent = false;
    size_t len = strlen(text);
    for (struct addrinfo* ai = res; ai && !sent; ai = ai->ai_next) {
        for (;;) {
            ssize_t n = sendto(fd, text, len, 0, ai->ai_addr, ai->ai_addrlen);
            if (n >= 0) { *out_written = (int64_t)n; sent = true; break; }
            if (errno == EINTR) continue;
            if (errno == EAGAIN || errno == EWOULDBLOCK) {
                int w = ram_net_wait(fd, POLLOUT, deadline);
                if (w < 0) { last_err = errno; break; }
                if (w == 0) { freeaddrinfo(res); return ram_net_set_timeout_err(op, out_err); }
                continue;
            }
            last_err = errno;
            break;
        }
    }
    freeaddrinfo(res);
    if (!sent) {
        ram_net_set_errno_err(op, "send failed", last_err ? last_err : EIO, out_err);
        return false;
    }
    return true;
}

static bool ram_udp_recv_datagram(int64_t handle, int64_t max_bytes, int64_t timeout_ms,
                                  RamTuple** out_tuple, const char** out_err) {
    const char* op = "udp_recv_from";
    if (max_bytes < 1 || max_bytes > 65536) {
        char msg[192];
        snprintf(msg, sizeof msg, "max_bytes must be in 1..=65536, found %lld", (long long)max_bytes);
        ram_net_set_err(out_err, op, msg);
        return false;
    }
    if (!ram_net_check_timeout(timeout_ms, op, out_err)) return false;
    int fd = -1;
    if (!ram_net_lookup(handle, RAM_SOCK_UDP, op, &fd, out_err)) return false;
    size_t cap = (size_t)max_bytes;
    char* buf = (char*)malloc(cap + 1);
    if (!buf) ram_fatal("out of memory");
    int64_t deadline = ram_net_deadline(timeout_ms);
    struct sockaddr_storage ss;
    socklen_t slen = sizeof ss;
    ssize_t got = 0;
    for (;;) {
        int w = ram_net_wait(fd, POLLIN, deadline);
        if (w < 0) return ram_net_set_errno_err(op, "receive failed", errno, out_err);
        if (w == 0) return ram_net_set_timeout_err(op, out_err);
        got = recvfrom(fd, buf, cap, 0, (struct sockaddr*)&ss, &slen);
        if (got < 0 && errno == EINTR) continue;
        if (got < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (ram_net_expired(deadline)) return ram_net_set_timeout_err(op, out_err);
            continue;
        }
        if (got < 0) return ram_net_set_errno_err(op, "receive failed", errno, out_err);
        break;
    }
    buf[got] = '\0';
    if (memchr(buf, 0, (size_t)got) != NULL || !ram_utf8_valid(buf)) {
        return ram_net_set_invalid_text_err(op, out_err);
    }
    char host[NI_MAXHOST];
    char serv[NI_MAXSERV];
    if (getnameinfo((struct sockaddr*)&ss, slen, host, sizeof host, serv, sizeof serv,
                    NI_NUMERICHOST | NI_NUMERICSERV) != 0) {
        ram_net_set_err(out_err, op, "receive failed: cannot format source address");
        return false;
    }
    int64_t port = strtoll(serv, NULL, 10);
    RamTuple* t = ram_tuple_new(3);
    t->data[0] = (uint64_t)(uintptr_t)buf;
    t->data[1] = (uint64_t)(uintptr_t)ram_str_dup(host);
    t->data[2] = (uint64_t)port;
    *out_tuple = t;
    return true;
}

