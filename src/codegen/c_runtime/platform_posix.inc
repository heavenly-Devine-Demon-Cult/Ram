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


/* ---- POSIX GUI backends ---- */
#if defined(RAM_GUI_X11_FORCE) || (defined(__linux__) && !defined(__ANDROID__))
#include <dlfcn.h>

typedef struct RamXDisplay RamXDisplay;
typedef struct RamXImage RamXImage;

typedef struct {
    int type;
    unsigned long serial;
    int send_event;
    RamXDisplay* display;
    unsigned long window;
    unsigned long root;
    unsigned long subwindow;
    unsigned long time;
    int x, y;
    int x_root, y_root;
    unsigned int state;
    unsigned int keycode;
    int same_screen;
} RamXKeyEvent;

typedef struct {
    int type;
    unsigned long serial;
    int send_event;
    RamXDisplay* display;
    unsigned long window;
    unsigned long root;
    unsigned long subwindow;
    unsigned long time;
    int x, y;
    int x_root, y_root;
    unsigned int state;
    unsigned int button;
    int same_screen;
} RamXButtonEvent;

typedef struct {
    int type;
    unsigned long serial;
    int send_event;
    RamXDisplay* display;
    unsigned long window;
    unsigned long root;
    unsigned long subwindow;
    unsigned long time;
    int x, y;
    int x_root, y_root;
    unsigned int state;
    char is_hint;
    char pad[7];
    int same_screen;
} RamXMotionEvent;

typedef struct {
    int type;
    unsigned long serial;
    int send_event;
    RamXDisplay* display;
    unsigned long event;
    unsigned long window;
    int x, y;
    int width, height;
    int border_width;
    unsigned long above;
    int override_redirect;
} RamXConfigureEvent;

typedef struct {
    int type;
    unsigned long serial;
    int send_event;
    RamXDisplay* display;
    unsigned long window;
    unsigned long message_type;
    int format;
    long data[5];
} RamXClientMessageEvent;

typedef struct {
    int type;
    unsigned long serial;
    int send_event;
    RamXDisplay* display;
    unsigned long window;
} RamXAnyWindowEvent;

struct RamXImage {
    int width, height, xoffset, format;
    char* data;
    int byte_order, bitmap_unit, bitmap_bit_order, bitmap_pad;
    int depth, bytes_per_line, bits_per_pixel;
    unsigned long red_mask, green_mask, blue_mask;
    void* obdata;
    struct {
        void* create_image;
        void* destroy_image;
        void* get_pixel;
        void* put_pixel;
        void* sub_image;
        void* add_pixel;
    } f;
};

typedef struct {
    void* lib;
    RamXDisplay* dpy;
    unsigned long window;
    unsigned long wm_delete;
    void* gc;
    RamXImage* ximage;
    uint32_t* bgrx;
    int screen;
    int width, height;
    void* (*open_display)(const char*);
    int (*close_display)(RamXDisplay*);
    int (*default_screen)(RamXDisplay*);
    unsigned long (*root_window)(RamXDisplay*, int);
    unsigned long (*create_simple_window)(RamXDisplay*, unsigned long, int, int, unsigned, unsigned, unsigned, unsigned long, unsigned long);
    int (*select_input)(RamXDisplay*, unsigned long, long);
    int (*store_name)(RamXDisplay*, unsigned long, const char*);
    int (*map_window)(RamXDisplay*, unsigned long);
    int (*flush)(RamXDisplay*);
    int (*pending)(RamXDisplay*);
    int (*next_event)(RamXDisplay*, void*);
    int (*resize_window)(RamXDisplay*, unsigned long, unsigned, unsigned);
    unsigned long (*intern_atom)(RamXDisplay*, const char*, int);
    int (*set_wm_protocols)(RamXDisplay*, unsigned long, unsigned long*, int);
    int (*lookup_string)(void*, char*, int, unsigned long*, void*);
    int (*free_mem)(void*);
    int (*destroy_window)(RamXDisplay*, unsigned long);
    void* (*create_gc)(RamXDisplay*, unsigned long, unsigned long, void*);
    int (*free_gc)(RamXDisplay*, void*);
    int (*put_image)(RamXDisplay*, unsigned long, void*, RamXImage*, int, int, int, int, unsigned, unsigned);
    RamXImage* (*create_image)(RamXDisplay*, void*, unsigned, int, int, char*, unsigned, unsigned, int, int);
    void* (*default_visual)(RamXDisplay*, int);
    int (*default_depth)(RamXDisplay*, int);
    int (*display_width)(RamXDisplay*, int);
    int (*display_width_mm)(RamXDisplay*, int);
} RamX11Gui;

static const char* ram_plat_gui_name(void) { return "x11"; }

static bool ram_plat_gui_open(RamGuiWindow* w, const char** err) {
    void* lib = dlopen("libX11.so.6", RTLD_LAZY | RTLD_LOCAL);
    if (!lib) lib = dlopen("libX11.so", RTLD_LAZY | RTLD_LOCAL);
    if (!lib) {
        if (err) *err = "x11 GUI: libX11.so.6 was not found; install X11 runtime libraries or set RAM_GUI_HEADLESS=1";
        return false;
    }
    RamX11Gui* g = (RamX11Gui*)ram_raw_calloc(1, sizeof(RamX11Gui));
    g->lib = lib;
#define RAM_X11_LOAD(field, symbol) do { \
        *(void**)(&g->field) = dlsym(lib, symbol); \
        if (!g->field) { \
            if (err) *err = "x11 GUI: required libX11 symbol " symbol " was not found"; \
            ram_raw_free(g); \
            dlclose(lib); \
            return false; \
        } \
    } while (0)
    RAM_X11_LOAD(open_display, "XOpenDisplay");
    RAM_X11_LOAD(close_display, "XCloseDisplay");
    RAM_X11_LOAD(default_screen, "XDefaultScreen");
    RAM_X11_LOAD(root_window, "XRootWindow");
    RAM_X11_LOAD(create_simple_window, "XCreateSimpleWindow");
    RAM_X11_LOAD(select_input, "XSelectInput");
    RAM_X11_LOAD(store_name, "XStoreName");
    RAM_X11_LOAD(map_window, "XMapWindow");
    RAM_X11_LOAD(flush, "XFlush");
    RAM_X11_LOAD(pending, "XPending");
    RAM_X11_LOAD(next_event, "XNextEvent");
    RAM_X11_LOAD(resize_window, "XResizeWindow");
    RAM_X11_LOAD(intern_atom, "XInternAtom");
    RAM_X11_LOAD(set_wm_protocols, "XSetWMProtocols");
    RAM_X11_LOAD(lookup_string, "XLookupString");
    RAM_X11_LOAD(free_mem, "XFree");
    RAM_X11_LOAD(destroy_window, "XDestroyWindow");
    RAM_X11_LOAD(create_gc, "XCreateGC");
    RAM_X11_LOAD(free_gc, "XFreeGC");
    RAM_X11_LOAD(put_image, "XPutImage");
    RAM_X11_LOAD(create_image, "XCreateImage");
    RAM_X11_LOAD(default_visual, "XDefaultVisual");
    RAM_X11_LOAD(default_depth, "XDefaultDepth");
    RAM_X11_LOAD(display_width, "XDisplayWidth");
    RAM_X11_LOAD(display_width_mm, "XDisplayWidthMM");
#undef RAM_X11_LOAD
    g->dpy = g->open_display(NULL);
    if (!g->dpy) {
        if (err) *err = "x11 GUI: cannot open X display (is DISPLAY set and an X server running?); use RAM_GUI_HEADLESS=1 for headless mode";
        ram_raw_free(g);
        dlclose(lib);
        return false;
    }
    g->screen = g->default_screen(g->dpy);
    g->window = g->create_simple_window(g->dpy, g->root_window(g->dpy, g->screen),
                                        0, 0, (unsigned)w->width, (unsigned)w->height, 0, 0, 0);
    if (!g->window) {
        if (err) *err = "x11 GUI: XCreateSimpleWindow failed";
        g->close_display(g->dpy);
        ram_raw_free(g);
        dlclose(lib);
        return false;
    }
    g->gc = g->create_gc(g->dpy, g->window, 0, NULL);
    long mask = (1L << 0) | (1L << 1) | (1L << 2) | (1L << 3) | (1L << 6) |
                (1L << 13) | (1L << 15) | (1L << 17) | (1L << 21);
    g->select_input(g->dpy, g->window, mask);
    g->wm_delete = g->intern_atom(g->dpy, "WM_DELETE_WINDOW", 0);
    if (g->wm_delete) g->set_wm_protocols(g->dpy, g->window, &g->wm_delete, 1);
    g->store_name(g->dpy, g->window, w->title ? w->title : "");
    g->map_window(g->dpy, g->window);
    g->flush(g->dpy);
    w->native = g;
    return true;
}

static void ram_x11_free_image(RamX11Gui* g) {
    if (g->ximage) {
        RamXImage* img = g->ximage;
        img->data = 0;
        if (img->f.destroy_image) {
            void (*destroy_image)(RamXImage*) = (void (*)(RamXImage*))img->f.destroy_image;
            destroy_image(img);
        }
        g->ximage = 0;
    }
    ram_raw_free(g->bgrx);
    g->bgrx = 0;
}

static void ram_plat_gui_destroy(RamGuiWindow* w) {
    RamX11Gui* g = (RamX11Gui*)w->native;
    if (!g) return;
    ram_x11_free_image(g);
    if (g->gc) g->free_gc(g->dpy, g->gc);
    if (g->window) g->destroy_window(g->dpy, g->window);
    if (g->dpy) g->close_display(g->dpy);
    if (g->lib) dlclose(g->lib);
    ram_raw_free(g);
    w->native = 0;
}

static void ram_plat_gui_set_title(RamGuiWindow* w, const char* title) {
    RamX11Gui* g = (RamX11Gui*)w->native;
    if (!g || !g->dpy || !g->window) return;
    g->store_name(g->dpy, g->window, title ? title : "");
    g->flush(g->dpy);
}

static void ram_plat_gui_resize(RamGuiWindow* w) {
    RamX11Gui* g = (RamX11Gui*)w->native;
    if (!g || !g->dpy || !g->window) return;
    g->resize_window(g->dpy, g->window, (unsigned)w->width, (unsigned)w->height);
    g->flush(g->dpy);
}

static double ram_plat_gui_scale(RamGuiWindow* w) {
    RamX11Gui* g = (RamX11Gui*)w->native;
    if (!g || !g->dpy) return 1.0;
    int px = g->display_width(g->dpy, g->screen);
    int mm = g->display_width_mm(g->dpy, g->screen);
    if (px <= 0 || mm <= 0) return 1.0;
    double scale = ((double)px * 25.4) / ((double)mm * 96.0);
    if (scale < 0.5) scale = 0.5;
    if (scale > 4.0) scale = 4.0;
    return scale;
}

static void ram_plat_gui_present(RamGuiWindow* w) {
    RamX11Gui* g = (RamX11Gui*)w->native;
    if (!g || !g->dpy || !g->window || !g->gc || !w->pixels || w->pixel_count == 0) return;
    if (!g->bgrx || g->width != (int)w->width || g->height != (int)w->height) {
        ram_x11_free_image(g);
        g->width = (int)w->width;
        g->height = (int)w->height;
        g->bgrx = (uint32_t*)ram_raw_malloc(w->pixel_count * sizeof(uint32_t));
        int depth = g->default_depth(g->dpy, g->screen);
        if (depth < 24) depth = 24;
        g->ximage = g->create_image(g->dpy, g->default_visual(g->dpy, g->screen), (unsigned)depth,
                                    2, 0, (char*)g->bgrx, (unsigned)w->width, (unsigned)w->height, 32, (int)(w->width * 4));
        if (!g->ximage) {
            ram_raw_free(g->bgrx);
            g->bgrx = 0;
            return;
        }
    }
    for (size_t i = 0; i < w->pixel_count; i++) {
        uint32_t p = w->pixels[i];
        uint32_t r = (p >> 24) & 0xff;
        uint32_t gr = (p >> 16) & 0xff;
        uint32_t b = (p >> 8) & 0xff;
        g->bgrx[i] = (r << 16) | (gr << 8) | b;
    }
    g->put_image(g->dpy, g->window, g->gc, g->ximage, 0, 0, 0, 0, (unsigned)w->width, (unsigned)w->height);
    g->flush(g->dpy);
}

static int64_t ram_x11_keysym(unsigned long ks) {
    if (ks >= 0xffbe && ks <= 0xffc9) return 20 + (int64_t)(ks - 0xffbe);
    switch (ks) {
        case 0xff1b: return 1;
        case 0xff0d: return 2;
        case 0xff08: return 3;
        case 0xff09: return 4;
        case 0xffff: return 5;
        case 0xff63: return 6;
        case 0xff51: return 7;
        case 0xff53: return 8;
        case 0xff52: return 9;
        case 0xff54: return 10;
        case 0xff50: return 11;
        case 0xff57: return 12;
        case 0xff55: return 13;
        case 0xff56: return 14;
        default: return 0;
    }
}

static int64_t ram_x11_mods(unsigned int state) {
    int64_t m = 0;
    if (state & 1) m |= 1;
    if (state & 4) m |= 2;
    if (state & 8) m |= 4;
    if (state & 64) m |= 8;
    return m;
}

static void ram_plat_gui_pump(RamGuiWindow* w, int64_t wait_ms) {
    RamX11Gui* g = (RamX11Gui*)w->native;
    if (!g || !g->dpy) return;
    if (!g->pending(g->dpy) && wait_ms > 0) {
        g->flush(g->dpy);
        usleep((useconds_t)((wait_ms > 50 ? 50 : wait_ms) * 1000));
    }
    while (g->pending(g->dpy) > 0) {
        long ev[24];
        memset(ev, 0, sizeof ev);
        g->next_event(g->dpy, ev);
        int type = *(int*)ev;
        switch (type) {
            case 2:
            case 3: {
                RamXKeyEvent* ke = (RamXKeyEvent*)ev;
                int64_t code = ram_x11_keysym(ke->keycode);
                char buf[32];
                unsigned long ks = 0;
                int len = g->lookup_string(ke, buf, (int)sizeof buf, &ks, NULL);
                if (ks) code = ram_x11_keysym(ks);
                int64_t mods = ram_x11_mods(ke->state);
                ram_gui_push_event(w, type == 2 ? 8 : 9, code, mods, 0, 0);
                if (type == 2) ram_gui_push_text_utf8(w, buf, len, mods);
                break;
            }
            case 4:
            case 5: {
                RamXButtonEvent* be = (RamXButtonEvent*)ev;
                if (be->button == 4 || be->button == 5 || be->button == 6 || be->button == 7) {
                    if (type == 4) {
                        int64_t c = 0, d = 0;
                        if (be->button == 4) d = 1;
                        else if (be->button == 5) d = -1;
                        else if (be->button == 6) c = -1;
                        else c = 1;
                        ram_gui_push_event(w, 7, be->x, be->y, c, d);
                    }
                } else if (be->button >= 1 && be->button <= 3) {
                    ram_gui_push_event(w, type == 4 ? 4 : 5, be->x, be->y, (int64_t)be->button, 0);
                }
                break;
            }
            case 6: {
                RamXMotionEvent* me = (RamXMotionEvent*)ev;
                int64_t buttons = 0;
                if (me->state & (1u << 8)) buttons |= 1;
                if (me->state & (1u << 9)) buttons |= 2;
                if (me->state & (1u << 10)) buttons |= 4;
                ram_gui_push_event(w, 6, me->x, me->y, buttons, 0);
                break;
            }
            case 9:
            case 10: {
                RamXAnyWindowEvent* fe = (RamXAnyWindowEvent*)ev;
                if (fe->window == g->window) {
                    w->focused = (type == 9);
                    ram_gui_push_event(w, type == 9 ? 11 : 12, 0, 0, 0, 0);
                }
                break;
            }
            case 12:
                ram_gui_push_event(w, 3, 0, 0, 0, 0);
                break;
            case 22: {
                RamXConfigureEvent* ce = (RamXConfigureEvent*)ev;
                if (ce->width > 0 && ce->height > 0 &&
                    ((int64_t)ce->width != w->width || (int64_t)ce->height != w->height)) {
                    ram_gui_resize_buffers(w, ce->width, ce->height);
                    ram_gui_push_event(w, 2, ce->width, ce->height, 0, 0);
                }
                break;
            }
            case 33: {
                RamXClientMessageEvent* cm = (RamXClientMessageEvent*)ev;
                if (cm->window == g->window && g->wm_delete && (unsigned long)cm->data[0] == g->wm_delete) {
                    ram_gui_push_event(w, 1, 0, 0, 0, 0);
                }
                break;
            }
            default:
                break;
        }
    }
}

static bool ram_plat_gui_clipboard_get(RamGuiWindow* w, char** out) {
    if (!out) return false;
    /* X11 selection ownership is not implemented in 0.52; keep a per-window
     * in-process clipboard so copy/paste works inside one RAM app. */
    *out = ram_gui_raw_strdup(w->clipboard ? w->clipboard : "");
    return true;
}

static bool ram_plat_gui_clipboard_set(RamGuiWindow* w, const char* text) {
    (void)w;
    (void)text;
    return true;
}

#elif defined(__ANDROID__) && defined(RAM_GUI_ANDROID_NATIVE)
#include <android/native_window.h>
#include <android/input.h>
#include <android/keycodes.h>

/* The NativeActivity packaging glue attaches the current window and input
 * queue here. A standalone Android process has no activity surface, so window
 * creation reports a clear error unless RAM_GUI_HEADLESS=1 is used. Activity
 * callbacks run on a different thread than the RAM UI loop: a mutex protects
 * the surface and input-queue pointers (including a retained ANativeWindow
 * reference so the backend never acquires a surface after destruction), and
 * lifecycle/request flags use compiler atomic builtins. */
static pthread_mutex_t ram_gui_android_lock = PTHREAD_MUTEX_INITIALIZER;
static void* ram_gui_android_window = 0;
static AInputQueue* ram_gui_android_input_queue = 0;
static int ram_gui_android_pending_close = 0;
static int ram_gui_android_pending_resume = 0;
static int ram_gui_android_pending_pause = 0;
static int ram_gui_android_pending_focus = 0;
static int ram_gui_android_pending_redraw = 0;
static int ram_gui_android_pending_resize = 0;
static int ram_gui_android_pending_width = 0;
static int ram_gui_android_pending_height = 0;

static ANativeWindow* ram_gui_android_acquire_window(void) {
    pthread_mutex_lock(&ram_gui_android_lock);
    ANativeWindow* window = (ANativeWindow*)ram_gui_android_window;
    if (window) ANativeWindow_acquire(window);
    pthread_mutex_unlock(&ram_gui_android_lock);
    return window;
}
static void ram_gui_android_set_flag(int* flag) {
    __atomic_store_n(flag, 1, __ATOMIC_RELEASE);
}
static int ram_gui_android_take_flag(int* flag) {
    return __atomic_exchange_n(flag, 0, __ATOMIC_ACQ_REL);
}

/* Public hooks used by the generated Android NativeActivity glue. Lifecycle
 * callbacks run on the activity thread, so they only set atomic flags which
 * the RAM UI thread drains in ram_plat_gui_pump before touching a window
 * queue or input queue. */
void ram_gui_android_attach_window(void* window) {
    ANativeWindow* old = 0;
    pthread_mutex_lock(&ram_gui_android_lock);
    old = (ANativeWindow*)ram_gui_android_window;
    if (window != ram_gui_android_window) {
        if (window) ANativeWindow_acquire((ANativeWindow*)window);
        ram_gui_android_window = window;
    } else {
        old = 0;
    }
    pthread_mutex_unlock(&ram_gui_android_lock);
    if (old) ANativeWindow_release(old);
}
void ram_gui_android_detach_window(void) {
    pthread_mutex_lock(&ram_gui_android_lock);
    ANativeWindow* old = (ANativeWindow*)ram_gui_android_window;
    ram_gui_android_window = 0;
    pthread_mutex_unlock(&ram_gui_android_lock);
    if (old) ANativeWindow_release(old);
}
void ram_gui_android_attach_input_queue(void* queue) {
    pthread_mutex_lock(&ram_gui_android_lock);
    ram_gui_android_input_queue = (AInputQueue*)queue;
    pthread_mutex_unlock(&ram_gui_android_lock);
}
void ram_gui_android_detach_input_queue(void* queue) {
    pthread_mutex_lock(&ram_gui_android_lock);
    if (!queue || ram_gui_android_input_queue == (AInputQueue*)queue) {
        ram_gui_android_input_queue = 0;
    }
    pthread_mutex_unlock(&ram_gui_android_lock);
}
void ram_gui_android_request_close(void) { ram_gui_android_set_flag(&ram_gui_android_pending_close); }
void ram_gui_android_request_resume(void) { ram_gui_android_set_flag(&ram_gui_android_pending_resume); }
void ram_gui_android_request_pause(void) { ram_gui_android_set_flag(&ram_gui_android_pending_pause); }
void ram_gui_android_request_focus(int has_focus) {
    __atomic_store_n(&ram_gui_android_pending_focus, has_focus ? 1 : -1, __ATOMIC_RELEASE);
}
void ram_gui_android_request_redraw(void) { ram_gui_android_set_flag(&ram_gui_android_pending_redraw); }
void ram_gui_android_request_resize(int width, int height) {
    if (width <= 0 || height <= 0) return;
    __atomic_store_n(&ram_gui_android_pending_width, width, __ATOMIC_RELEASE);
    __atomic_store_n(&ram_gui_android_pending_height, height, __ATOMIC_RELEASE);
    ram_gui_android_set_flag(&ram_gui_android_pending_resize);
}
void ram_gui_android_push_event(int64_t id, int64_t kind, int64_t a, int64_t b, int64_t c, int64_t d) {
    ram_gui_inject_event(id, kind, a, b, c, d);
}

static int64_t ram_android_ram_key(int32_t code) {
    switch (code) {
        case AKEYCODE_ESCAPE: return 1;
        case AKEYCODE_ENTER:
        case AKEYCODE_DPAD_CENTER: return 2;
        case AKEYCODE_DEL: return 3;
        case AKEYCODE_TAB: return 4;
        case AKEYCODE_FORWARD_DEL: return 5;
        case AKEYCODE_INSERT: return 6;
        case AKEYCODE_DPAD_LEFT: return 7;
        case AKEYCODE_DPAD_RIGHT: return 8;
        case AKEYCODE_DPAD_UP: return 9;
        case AKEYCODE_DPAD_DOWN: return 10;
        case AKEYCODE_MOVE_HOME: return 11;
        case AKEYCODE_MOVE_END: return 12;
        case AKEYCODE_PAGE_UP: return 13;
        case AKEYCODE_PAGE_DOWN: return 14;
        default:
            if (code >= AKEYCODE_F1 && code <= AKEYCODE_F12) return 20 + (int64_t)(code - AKEYCODE_F1);
            return 0;
    }
}

static int64_t ram_android_ram_mods(int32_t meta) {
    int64_t mods = 0;
    if (meta & AMETA_SHIFT_ON) mods |= 1;
    if (meta & AMETA_CTRL_ON) mods |= 2;
    if (meta & AMETA_ALT_ON) mods |= 4;
    return mods;
}

static void ram_android_text_key(RamGuiWindow* w, int32_t code, int32_t meta) {
    int ch = 0;
    bool shift = (meta & AMETA_SHIFT_ON) != 0;
    if (code == AKEYCODE_SPACE) {
        ch = ' ';
    } else if (code >= AKEYCODE_A && code <= AKEYCODE_Z) {
        ch = 'a' + (code - AKEYCODE_A);
        if (shift) ch = ch - 'a' + 'A';
    } else if (code >= AKEYCODE_0 && code <= AKEYCODE_9) {
        static const char shifted_digits[] = ")!@#$%^&*(";
        ch = shift ? shifted_digits[code - AKEYCODE_0] : '0' + (code - AKEYCODE_0);
    } else {
        switch (code) {
            case AKEYCODE_COMMA: ch = shift ? '<' : ','; break;
            case AKEYCODE_PERIOD: ch = shift ? '>' : '.'; break;
            case AKEYCODE_MINUS: ch = shift ? '_' : '-'; break;
            case AKEYCODE_EQUALS: ch = shift ? '+' : '='; break;
            case AKEYCODE_LEFT_BRACKET: ch = shift ? '{' : '['; break;
            case AKEYCODE_RIGHT_BRACKET: ch = shift ? '}' : ']'; break;
            case AKEYCODE_BACKSLASH: ch = shift ? '|' : '\\'; break;
            case AKEYCODE_SEMICOLON: ch = shift ? ':' : ';'; break;
            case AKEYCODE_APOSTROPHE: ch = shift ? '"' : '\''; break;
            case AKEYCODE_SLASH: ch = shift ? '?' : '/'; break;
            case AKEYCODE_GRAVE: ch = shift ? '~' : '`'; break;
            case AKEYCODE_STAR: ch = '*'; break;
            case AKEYCODE_POUND: ch = '#'; break;
            case AKEYCODE_AT: ch = '@'; break;
            case AKEYCODE_PLUS: ch = '+'; break;
            default: break;
        }
    }
    if (ch > 0) ram_gui_push_event(w, 10, (int64_t)ch, ram_android_ram_mods(meta), 0, 0);
}

static void ram_android_handle_input(RamGuiWindow* w, AInputEvent* ev) {
    int32_t type = AInputEvent_getType(ev);
    if (type == AINPUT_EVENT_TYPE_KEY) {
        int32_t action = AKeyEvent_getAction(ev);
        int32_t code = AKeyEvent_getKeyCode(ev);
        int32_t meta = AKeyEvent_getMetaState(ev);
        int32_t repeat = AKeyEvent_getRepeatCount(ev);
        int64_t mods = ram_android_ram_mods(meta);
        if (action == AKEY_EVENT_ACTION_DOWN) {
            if (code == AKEYCODE_BACK) {
                if (repeat == 0) ram_gui_push_event(w, 1, 0, 0, 0, 0);
            } else {
                int64_t key = ram_android_ram_key(code);
                if (key > 0) ram_gui_push_event(w, 8, key, mods, repeat > 0 ? 1 : 0, 0);
                ram_android_text_key(w, code, meta);
            }
        } else if (action == AKEY_EVENT_ACTION_UP) {
            int64_t key = ram_android_ram_key(code);
            if (key > 0) ram_gui_push_event(w, 9, key, mods, 0, 0);
        }
    } else if (type == AINPUT_EVENT_TYPE_MOTION) {
        int32_t action = AMotionEvent_getAction(ev) & AMOTION_EVENT_ACTION_MASK;
        int64_t x = (int64_t)(AMotionEvent_getX(ev, 0) + 0.5f);
        int64_t y = (int64_t)(AMotionEvent_getY(ev, 0) + 0.5f);
        if (action == AMOTION_EVENT_ACTION_DOWN) {
            ram_gui_push_event(w, 4, x, y, 1, 1);
        } else if (action == AMOTION_EVENT_ACTION_UP || action == AMOTION_EVENT_ACTION_CANCEL) {
            ram_gui_push_event(w, 5, x, y, 1, 1);
        } else if (action == AMOTION_EVENT_ACTION_MOVE) {
            ram_gui_push_event(w, 6, x, y, 1, 0);
        }
    }
}

static void ram_android_pump_input(RamGuiWindow* w) {
    if (!w) return;
    /* Holding the lock while consuming events keeps the queue pointer valid
     * until onInputQueueDestroyed returns on the activity thread. */
    pthread_mutex_lock(&ram_gui_android_lock);
    AInputQueue* q = ram_gui_android_input_queue;
    if (q) {
        for (int guard = 0; guard < 64; guard++) {
            AInputEvent* ev = 0;
            if (AInputQueue_getEvent(q, &ev) < 0 || !ev) break;
            if (AInputQueue_preDispatchEvent(q, ev)) continue;
            ram_android_handle_input(w, ev);
            AInputQueue_finishEvent(q, ev, 1);
        }
    }
    pthread_mutex_unlock(&ram_gui_android_lock);
}

typedef struct {
    int used;
} RamAndroidGui;

static const char* ram_plat_gui_name(void) { return "android"; }

static bool ram_plat_gui_open(RamGuiWindow* w, const char** err) {
    ANativeWindow* window = ram_gui_android_acquire_window();
    if (!window) {
        if (err) *err = "android GUI: no NativeActivity window is attached yet (Android packaging must host the activity and forward lifecycle/touch events); use RAM_GUI_HEADLESS=1 for headless mode";
        return false;
    }
    ANativeWindow_release(window);
    RamAndroidGui* g = (RamAndroidGui*)ram_raw_calloc(1, sizeof(RamAndroidGui));
    g->used = 1;
    w->native = g;
    return true;
}

static void ram_plat_gui_destroy(RamGuiWindow* w) {
    RamAndroidGui* g = (RamAndroidGui*)w->native;
    if (!g) return;
    ram_raw_free(g);
    w->native = 0;
}

static void ram_plat_gui_set_title(RamGuiWindow* w, const char* title) {
    (void)w;
    (void)title;
}

static void ram_plat_gui_resize(RamGuiWindow* w) {
    ANativeWindow* window = ram_gui_android_acquire_window();
    if (!window) return;
    ANativeWindow_setBuffersGeometry(window, (int32_t)w->width, (int32_t)w->height, WINDOW_FORMAT_RGBA_8888);
    ANativeWindow_release(window);
}

static double ram_plat_gui_scale(RamGuiWindow* w) {
    (void)w;
    return 1.0;
}

static void ram_plat_gui_present(RamGuiWindow* w) {
    if (!w || !w->pixels || w->pixel_count == 0) return;
    ANativeWindow* window = ram_gui_android_acquire_window();
    if (!window) return;
    ANativeWindow_setBuffersGeometry(window, (int32_t)w->width, (int32_t)w->height, WINDOW_FORMAT_RGBA_8888);
    ANativeWindow_Buffer buf;
    if (ANativeWindow_lock(window, &buf, NULL) != 0) {
        ANativeWindow_release(window);
        return;
    }
    uint8_t* dst = (uint8_t*)buf.bits;
    int32_t stride = buf.stride * 4;
    for (int64_t y = 0; y < w->height && y < buf.height; y++) {
        uint32_t* row = (uint32_t*)(dst + (size_t)y * (size_t)stride);
        for (int64_t x = 0; x < w->width && x < buf.width; x++) {
            uint32_t p = w->pixels[(size_t)(y * w->width + x)];
            uint32_t r = (p >> 24) & 0xff;
            uint32_t gr = (p >> 16) & 0xff;
            uint32_t b = (p >> 8) & 0xff;
            uint32_t a = p & 0xff;
            row[x] = (a << 24) | (b << 16) | (gr << 8) | r;
        }
    }
    ANativeWindow_unlockAndPost(window);
    ANativeWindow_release(window);
}

static void ram_plat_gui_pump(RamGuiWindow* w, int64_t wait_ms) {
    if (!w) return;
    if (ram_gui_android_take_flag(&ram_gui_android_pending_close)) {
        ram_gui_push_event(w, 1, 0, 0, 0, 0);
    }
    if (ram_gui_android_take_flag(&ram_gui_android_pending_resume)) {
        ram_gui_push_event(w, 14, 0, 0, 0, 0);
    }
    if (ram_gui_android_take_flag(&ram_gui_android_pending_pause)) {
        ram_gui_push_event(w, 13, 0, 0, 0, 0);
    }
    int focus = __atomic_exchange_n(&ram_gui_android_pending_focus, 0, __ATOMIC_ACQ_REL);
    if (focus != 0) {
        ram_gui_push_event(w, focus > 0 ? 11 : 12, 0, 0, 0, 0);
    }
    if (ram_gui_android_take_flag(&ram_gui_android_pending_redraw)) {
        ram_gui_push_event(w, 3, 0, 0, 0, 0);
    }
    if (ram_gui_android_take_flag(&ram_gui_android_pending_resize)) {
        int width = __atomic_load_n(&ram_gui_android_pending_width, __ATOMIC_ACQUIRE);
        int height = __atomic_load_n(&ram_gui_android_pending_height, __ATOMIC_ACQUIRE);
        if (width > 0 && height > 0 && (width != w->width || height != w->height)) {
            ram_gui_resize_buffers(w, width, height);
            ram_gui_push_event(w, 2, width, height, 0, 0);
        }
    }
    ram_android_pump_input(w);
    if (wait_ms > 0) ram_sleep_ms(wait_ms > 50 ? 50 : wait_ms);
}

static bool ram_plat_gui_clipboard_get(RamGuiWindow* w, char** out) {
    if (!out) return false;
    *out = ram_gui_raw_strdup(w->clipboard ? w->clipboard : "");
    return true;
}

static bool ram_plat_gui_clipboard_set(RamGuiWindow* w, const char* text) {
    (void)w;
    (void)text;
    return true;
}

#elif defined(__APPLE__) && defined(RAM_GUI_IOS_UIKIT)
#import <UIKit/UIKit.h>
#import <QuartzCore/QuartzCore.h>

/* ---- iOS GUI backend (UIKit window + UIImageView/CoreGraphics presentation) ---- */
static RamGuiWindow* ram_gui_ios_active = 0;
static UIWindow* ram_gui_ios_window = nil;
static UIView* ram_gui_ios_view = nil;
static UIImageView* ram_gui_ios_image_view = nil;

@interface RamGuiIosView : UIView <UIKeyInput>
@property (nonatomic, assign) RamGuiWindow* ramWindow;
@end

@implementation RamGuiIosView

- (BOOL)canBecomeFirstResponder { return YES; }
- (BOOL)hasText { return YES; }

- (void)pushTextUTF8:(const char*)s {
    RamGuiWindow* w = self.ramWindow;
    if (!w || !s) return;
    const unsigned char* p = (const unsigned char*)s;
    while (*p) {
        int64_t cp = 0;
        if (*p < 0x80) {
            cp = *p++;
        } else if ((*p & 0xE0) == 0xC0) {
            cp = (*p++ & 0x1F) << 6;
            if ((*p & 0xC0) == 0x80) cp |= (*p++ & 0x3F);
        } else if ((*p & 0xF0) == 0xE0) {
            cp = (*p++ & 0x0F) << 12;
            if ((*p & 0xC0) == 0x80) cp |= (*p++ & 0x3F) << 6;
            if ((*p & 0xC0) == 0x80) cp |= (*p++ & 0x3F);
        } else if ((*p & 0xF8) == 0xF0) {
            cp = (*p++ & 0x07) << 18;
            if ((*p & 0xC0) == 0x80) cp |= (*p++ & 0x3F) << 12;
            if ((*p & 0xC0) == 0x80) cp |= (*p++ & 0x3F) << 6;
            if ((*p & 0xC0) == 0x80) cp |= (*p++ & 0x3F);
        } else {
            p++;
        }
        if (cp > 0) ram_gui_push_event(w, 10, cp, 0, 0, 0);
    }
}

- (void)insertText:(NSString*)text {
    [self pushTextUTF8:[text UTF8String]];
}

- (void)deleteBackward {
    RamGuiWindow* w = self.ramWindow;
    if (w) ram_gui_push_event(w, 8, 3, 0, 0, 0);
}

- (void)emitTouches:(NSSet<UITouch*>*)touches kind:(int64_t)kind released:(BOOL)released {
    RamGuiWindow* w = self.ramWindow;
    if (!w) return;
    double scale = 1.0;
    if (self.window && self.window.screen) scale = (double)self.window.screen.scale;
    if (scale <= 0.0) scale = 1.0;
    for (UITouch* t in touches) {
        CGPoint p = [t locationInView:self];
        int64_t x = (int64_t)(p.x * scale + 0.5);
        int64_t y = (int64_t)(p.y * scale + 0.5);
        if (kind == 6) ram_gui_push_event(w, 6, x, y, 1, 1);
        else ram_gui_push_event(w, kind, x, y, 1, 1);
        (void)released;
    }
}

- (void)touchesBegan:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    (void)event;
    [self emitTouches:touches kind:4 released:NO];
}

- (void)touchesMoved:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    (void)event;
    [self emitTouches:touches kind:6 released:NO];
}

- (void)touchesEnded:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    (void)event;
    [self emitTouches:touches kind:5 released:YES];
    [self becomeFirstResponder];
}

- (void)touchesCancelled:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    (void)event;
    [self emitTouches:touches kind:5 released:YES];
}

- (void)layoutSubviews {
    [super layoutSubviews];
    RamGuiWindow* w = self.ramWindow;
    if (!w) return;
    double scale = (double)[UIScreen mainScreen].scale;
    if (scale <= 0.0) scale = 1.0;
    int64_t nw = (int64_t)(self.bounds.size.width * scale + 0.5);
    int64_t nh = (int64_t)(self.bounds.size.height * scale + 0.5);
    if (nw > 0 && nh > 0 && (nw != w->width || nh != w->height)) {
        ram_gui_resize_buffers(w, nw, nh);
        ram_gui_push_event(w, 2, nw, nh, 0, 0);
    }
}

- (void)appPaused:(NSNotification*)note {
    (void)note;
    if (ram_gui_ios_active) ram_gui_push_event(ram_gui_ios_active, 13, 0, 0, 0, 0);
}
- (void)appResumed:(NSNotification*)note {
    (void)note;
    if (ram_gui_ios_active) ram_gui_push_event(ram_gui_ios_active, 14, 0, 0, 0, 0);
}
- (void)appFocusIn:(NSNotification*)note {
    (void)note;
    if (ram_gui_ios_active) ram_gui_push_event(ram_gui_ios_active, 11, 0, 0, 0, 0);
}
- (void)appFocusOut:(NSNotification*)note {
    (void)note;
    if (ram_gui_ios_active) ram_gui_push_event(ram_gui_ios_active, 12, 0, 0, 0, 0);
}
- (void)appTerminate:(NSNotification*)note {
    (void)note;
    if (ram_gui_ios_active) ram_gui_push_event(ram_gui_ios_active, 1, 0, 0, 0, 0);
}
@end

typedef struct { int used; } RamIosGui;

static const char* ram_plat_gui_name(void) { return "ios"; }

static bool ram_plat_gui_open(RamGuiWindow* w, const char** err) {
    @autoreleasepool {
        if (ram_gui_ios_active) {
            if (err) *err = "ios GUI: only one native window is supported in 0.52";
            return false;
        }
        (void)[UIApplication sharedApplication];
        RamIosGui* g = (RamIosGui*)ram_raw_calloc(1, sizeof(RamIosGui));
        g->used = 1;
        double scale = (double)[UIScreen mainScreen].scale;
        if (scale <= 0.0) scale = 1.0;
        CGRect screen = [UIScreen mainScreen].bounds;
        UIWindow* win = [[UIWindow alloc] initWithFrame:screen];
        RamGuiIosView* view = [[RamGuiIosView alloc] initWithFrame:CGRectMake(0, 0, w->width / scale, w->height / scale)];
        view.ramWindow = w;
        view.backgroundColor = [UIColor blackColor];
        view.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
        UIImageView* imageView = [[UIImageView alloc] initWithFrame:view.bounds];
        imageView.contentMode = UIViewContentModeScaleToFill;
        imageView.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
        imageView.userInteractionEnabled = NO;
        [view addSubview:imageView];
        UIViewController* vc = [[UIViewController alloc] init];
        vc.view = view;
        win.rootViewController = vc;
        ram_gui_ios_active = w;
        ram_gui_ios_window = win;
        ram_gui_ios_view = view;
        ram_gui_ios_image_view = imageView;
        NSNotificationCenter* nc = [NSNotificationCenter defaultCenter];
        [nc addObserver:view selector:@selector(appPaused:) name:UIApplicationDidEnterBackgroundNotification object:nil];
        [nc addObserver:view selector:@selector(appResumed:) name:UIApplicationWillEnterForegroundNotification object:nil];
        [nc addObserver:view selector:@selector(appFocusIn:) name:UIApplicationDidBecomeActiveNotification object:nil];
        [nc addObserver:view selector:@selector(appFocusOut:) name:UIApplicationWillResignActiveNotification object:nil];
        [nc addObserver:view selector:@selector(appTerminate:) name:UIApplicationWillTerminateNotification object:nil];
        [win makeKeyAndVisible];
        [win layoutIfNeeded];
        w->native = g;
        return true;
    }
}

static void ram_plat_gui_destroy(RamGuiWindow* w) {
    @autoreleasepool {
        RamIosGui* g = (RamIosGui*)w->native;
        if (ram_gui_ios_view) {
            [[NSNotificationCenter defaultCenter] removeObserver:ram_gui_ios_view];
            [ram_gui_ios_view resignFirstResponder];
        }
        if (ram_gui_ios_window) ram_gui_ios_window.hidden = YES;
        if (ram_gui_ios_active == w) ram_gui_ios_active = 0;
        ram_gui_ios_image_view = nil;
        ram_gui_ios_view = nil;
        ram_gui_ios_window = nil;
        ram_raw_free(g);
        w->native = 0;
    }
}

static void ram_plat_gui_set_title(RamGuiWindow* w, const char* title) {
    (void)w;
    (void)title;
}

static void ram_plat_gui_resize(RamGuiWindow* w) {
    @autoreleasepool {
        if (!ram_gui_ios_window || !ram_gui_ios_view) return;
        double scale = (double)[UIScreen mainScreen].scale;
        if (scale <= 0.0) scale = 1.0;
        ram_gui_ios_view.frame = CGRectMake(0, 0, w->width / scale, w->height / scale);
        [ram_gui_ios_window layoutIfNeeded];
    }
}

static double ram_plat_gui_scale(RamGuiWindow* w) {
    (void)w;
    double scale = (double)[UIScreen mainScreen].scale;
    return scale > 0.0 ? scale : 1.0;
}

static void ram_plat_gui_present(RamGuiWindow* w) {
    if (!ram_gui_ios_image_view || !w->pixels || w->pixel_count == 0) return;
    @autoreleasepool {
        size_t n = w->pixel_count * 4;
        NSMutableData* data = [NSMutableData dataWithLength:n];
        if (!data) return;
        uint8_t* out = (uint8_t*)data.mutableBytes;
        for (size_t i = 0; i < w->pixel_count; i++) {
            uint32_t p = w->pixels[i];
            uint32_t r = (p >> 24) & 0xff;
            uint32_t gr = (p >> 16) & 0xff;
            uint32_t b = (p >> 8) & 0xff;
            uint32_t a = p & 0xff;
            out[i * 4 + 0] = (uint8_t)((r * a + 127) / 255);
            out[i * 4 + 1] = (uint8_t)((gr * a + 127) / 255);
            out[i * 4 + 2] = (uint8_t)((b * a + 127) / 255);
            out[i * 4 + 3] = (uint8_t)a;
        }
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
        if (!provider) return;
        CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
        CGImageRef image = CGImageCreate((size_t)w->width, (size_t)w->height, 8, 32, (size_t)w->width * 4,
                                         space, kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast,
                                         provider, NULL, false, kCGRenderingIntentDefault);
        if (image) {
            ram_gui_ios_image_view.image = [UIImage imageWithCGImage:image];
            CGImageRelease(image);
        }
        CGColorSpaceRelease(space);
        CGDataProviderRelease(provider);
    }
}

static void ram_plat_gui_pump(RamGuiWindow* w, int64_t wait_ms) {
    (void)w;
    @autoreleasepool {
        double seconds = (double)(wait_ms > 50 ? 50 : wait_ms) / 1000.0;
        NSDate* until = [NSDate dateWithTimeIntervalSinceNow:seconds];
        [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode beforeDate:until];
    }
}

static bool ram_plat_gui_clipboard_get(RamGuiWindow* w, char** out) {
    (void)w;
    if (!out) return false;
    @autoreleasepool {
        NSString* s = [UIPasteboard generalPasteboard].string;
        if (!s) {
            *out = ram_gui_raw_strdup("");
            return false;
        }
        const char* utf8 = [s UTF8String];
        *out = ram_gui_raw_strdup(utf8 ? utf8 : "");
        return true;
    }
}

static bool ram_plat_gui_clipboard_set(RamGuiWindow* w, const char* text) {
    (void)w;
    @autoreleasepool {
        NSString* s = [NSString stringWithUTF8String:(text ? text : "")];
        if (!s) return false;
        [UIPasteboard generalPasteboard].string = s;
        return true;
    }
}

#else
static const char* ram_plat_gui_name(void) { return "headless"; }

static bool ram_plat_gui_open(RamGuiWindow* w, const char** err) {
    (void)w;
    if (err) *err = "no native GUI backend is compiled for this platform; set RAM_GUI_HEADLESS=1 to use the headless window backend";
    return false;
}

static void ram_plat_gui_destroy(RamGuiWindow* w) { (void)w; }
static void ram_plat_gui_set_title(RamGuiWindow* w, const char* title) { (void)w; (void)title; }
static void ram_plat_gui_resize(RamGuiWindow* w) { (void)w; }
static double ram_plat_gui_scale(RamGuiWindow* w) { (void)w; return 1.0; }
static void ram_plat_gui_present(RamGuiWindow* w) { (void)w; }
static void ram_plat_gui_pump(RamGuiWindow* w, int64_t wait_ms) { (void)w; if (wait_ms > 0) ram_sleep_ms(wait_ms > 50 ? 50 : wait_ms); }
static bool ram_plat_gui_clipboard_get(RamGuiWindow* w, char** out) { (void)w; if (out) *out = ram_gui_raw_strdup(""); return false; }
static bool ram_plat_gui_clipboard_set(RamGuiWindow* w, const char* text) { (void)w; (void)text; return false; }
#endif
