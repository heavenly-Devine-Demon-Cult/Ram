/* ---- RAM platform runtime: Windows (MinGW-w64, Win32 APIs) ----
 * This layer uses Win32/CRT APIs only; no POSIX compatibility libraries or
 * third-party runtime libraries are required. Networking/TUI terminal builtins
 * currently return controlled "not available" errors on Windows; the portable
 * core, file/process/time/env APIs, threads, channels, tasks and mutexes work. */
#define WIN32_LEAN_AND_MEAN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0600
#endif
#include <windows.h>
#include <bcrypt.h>
#include <io.h>
#include <direct.h>
#include <process.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <time.h>

/* ---- Win32 thread, mutex, condition and clock primitives ---- */
struct RamOsThread {
    HANDLE handle;
    DWORD id;
    void* (*entry)(void*);
    void* arg;
};

struct RamOsMutex {
    CRITICAL_SECTION cs;
};

struct RamOsCond {
    CONDITION_VARIABLE cv;
};

static SRWLOCK ram_os_sync_srw = SRWLOCK_INIT;

static void ram_os_sync_lock(void) {
    AcquireSRWLockExclusive(&ram_os_sync_srw);
}

static void ram_os_sync_unlock(void) {
    ReleaseSRWLockExclusive(&ram_os_sync_srw);
}

static DWORD WINAPI ram_os_thread_trampoline(LPVOID raw) {
    RamOsThread* t = (RamOsThread*)raw;
    return (DWORD)t->entry(t->arg);
}

static RamOsThread* ram_os_thread_start(void* (*entry)(void*), void* arg) {
    RamOsThread* t = (RamOsThread*)ram_raw_calloc(1, sizeof(RamOsThread));
    if (!t) return 0;
    t->entry = entry;
    t->arg = arg;
    t->handle = CreateThread(NULL, 0, ram_os_thread_trampoline, t, 0, &t->id);
    if (!t->handle) {
        ram_raw_free(t);
        return 0;
    }
    return t;
}

static void ram_os_thread_join(RamOsThread* t) {
    if (!t) return;
    DWORD rc = WaitForSingleObject(t->handle, INFINITE);
    if (rc != WAIT_OBJECT_0) ram_fatal("cannot join thread");
    CloseHandle(t->handle);
    ram_raw_free(t);
}

static RamOsMutex* ram_os_mutex_new(void) {
    RamOsMutex* m = (RamOsMutex*)ram_raw_calloc(1, sizeof(RamOsMutex));
    if (!m) return 0;
    InitializeCriticalSection(&m->cs);
    return m;
}

static void ram_os_mutex_free(RamOsMutex* m) {
    if (!m) return;
    DeleteCriticalSection(&m->cs);
    ram_raw_free(m);
}

static void ram_os_mutex_lock(RamOsMutex* m) {
    EnterCriticalSection(&m->cs);
}

static bool ram_os_mutex_trylock(RamOsMutex* m) {
    return TryEnterCriticalSection(&m->cs) != 0;
}

static void ram_os_mutex_unlock(RamOsMutex* m) {
    LeaveCriticalSection(&m->cs);
}

static RamOsCond* ram_os_cond_new(void) {
    RamOsCond* c = (RamOsCond*)ram_raw_calloc(1, sizeof(RamOsCond));
    if (!c) return 0;
    InitializeConditionVariable(&c->cv);
    return c;
}

static void ram_os_cond_free(RamOsCond* c) {
    ram_raw_free(c);
}

static void ram_os_cond_wait(RamOsCond* c, RamOsMutex* m) {
    if (!SleepConditionVariableCS(&c->cv, &m->cs, INFINITE)) {
        ram_fatal("cannot wait for condition");
    }
}

static bool ram_os_cond_timedwait_ms(RamOsCond* c, RamOsMutex* m, int64_t timeout_ms) {
    if (timeout_ms < 0) timeout_ms = 0;
    DWORD wait_ms = timeout_ms > 0x7fffffffLL ? 0x7fffffffUL : (DWORD)timeout_ms;
    BOOL ok = SleepConditionVariableCS(&c->cv, &m->cs, wait_ms);
    if (ok) return true;
    DWORD err = GetLastError();
    if (err == ERROR_TIMEOUT) return false;
    ram_fatal("cannot wait for condition timeout");
    return false;
}

static void ram_os_cond_signal(RamOsCond* c) {
    WakeConditionVariable(&c->cv);
}

static void ram_os_cond_broadcast(RamOsCond* c) {
    WakeAllConditionVariable(&c->cv);
}

static uintptr_t ram_os_thread_self(void) {
    return (uintptr_t)GetCurrentThreadId();
}

static int64_t ram_os_now_ms(void) {
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    ULARGE_INTEGER u;
    u.LowPart = ft.dwLowDateTime;
    u.HighPart = ft.dwHighDateTime;
    return (int64_t)((u.QuadPart - 116444736000000000ULL) / 10000ULL);
}

/* ---- Windows console terminal primitives ---- */
static int ram_term_raw_active = 0;
static DWORD ram_term_saved_in_mode = 0;
static DWORD ram_term_saved_out_mode = 0;

static bool ram_term_is_tty(void) {
    return _isatty(_fileno(stdin)) && _isatty(_fileno(stdout));
}

static bool ram_term_enter_raw(void) {
    if (!ram_term_is_tty()) return false;
    if (ram_term_raw_active) return true;
    HANDLE hin = GetStdHandle(STD_INPUT_HANDLE);
    HANDLE hout = GetStdHandle(STD_OUTPUT_HANDLE);
    if (hin == INVALID_HANDLE_VALUE || hout == INVALID_HANDLE_VALUE) return false;
    if (!GetConsoleMode(hin, &ram_term_saved_in_mode)) return false;
    if (!GetConsoleMode(hout, &ram_term_saved_out_mode)) return false;
    DWORD in_mode = ram_term_saved_in_mode & ~(ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT);
    DWORD out_mode = ram_term_saved_out_mode | ENABLE_PROCESSED_OUTPUT | 0x0004u;
    if (!SetConsoleMode(hin, in_mode)) ram_fatal("cannot enter raw terminal mode");
    SetConsoleMode(hout, out_mode);
    ram_term_raw_active = 1;
    return true;
}

static void ram_term_leave_raw(void) {
    if (!ram_term_raw_active) return;
    HANDLE hin = GetStdHandle(STD_INPUT_HANDLE);
    HANDLE hout = GetStdHandle(STD_OUTPUT_HANDLE);
    if (hin != INVALID_HANDLE_VALUE) SetConsoleMode(hin, ram_term_saved_in_mode);
    if (hout != INVALID_HANDLE_VALUE) SetConsoleMode(hout, ram_term_saved_out_mode);
    ram_term_raw_active = 0;
}

static void ram_term_size(int64_t* out_cols, int64_t* out_rows) {
    int64_t cols = 0;
    int64_t rows = 0;
    HANDLE hout = GetStdHandle(STD_OUTPUT_HANDLE);
    CONSOLE_SCREEN_BUFFER_INFO info;
    if (hout != INVALID_HANDLE_VALUE && GetConsoleScreenBufferInfo(hout, &info)) {
        int c = (int)(info.srWindow.Right - info.srWindow.Left + 1);
        int r = (int)(info.srWindow.Bottom - info.srWindow.Top + 1);
        if (c > 0 && r > 0) {
            *out_cols = (int64_t)c;
            *out_rows = (int64_t)r;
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

static int64_t ram_term_read_byte(int64_t timeout_ms) {
    if (timeout_ms < -1) {
        ram_fatal("terminal read timeout must be -1 (wait forever) or non-negative");
    }
    DWORD wait_ms = INFINITE;
    if (timeout_ms >= 0) {
        wait_ms = timeout_ms > 0x7fffffffLL ? 0x7fffffffUL : (DWORD)timeout_ms;
    }
    HANDLE hin = GetStdHandle(STD_INPUT_HANDLE);
    DWORD rc = WaitForSingleObject(hin, wait_ms);
    if (rc == WAIT_TIMEOUT) return -1;
    if (rc != WAIT_OBJECT_0) ram_fatal("cannot wait for terminal input");
    unsigned char byte = 0;
    int got = _read(_fileno(stdin), &byte, 1);
    if (got == 1) return (int64_t)byte;
    if (got == 0) return -1;
    if (errno == EINTR) return -1;
    ram_fatal("cannot read terminal input");
    return -1;
}

static void ram_term_write(const char* text) {
    if (!text) ram_fatal("term_write received a null string");
    size_t n = strlen(text);
    if (n > 0 && fwrite(text, 1, n, stdout) != n) {
        ram_fatal("cannot write to terminal output");
    }
    if (fflush(stdout) != 0) ram_fatal("cannot flush terminal output");
}

/* ---- Windows filesystem ---- */
static bool ram_win_is_sep(char c) {
    return c == '/' || c == '\\';
}

static RamArr* ram_list_dir(const char* path) {
    size_t plen = strlen(path);
    char* pattern = (char*)malloc(plen + 3);
    if (!pattern) ram_fatal("out of memory");
    memcpy(pattern, path, plen);
    if (plen == 0 || !ram_win_is_sep(pattern[plen - 1])) pattern[plen++] = '/';
    pattern[plen++] = '*';
    pattern[plen] = '\0';
    WIN32_FIND_DATAA data;
    HANDLE h = FindFirstFileA(pattern, &data);
    free(pattern);
    if (h == INVALID_HANDLE_VALUE) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot list directory `%.400s`", path);
        ram_fatal(msg);
    }
    RamArr* out = ram_arr_new(8);
    do {
        if (strcmp(data.cFileName, ".") == 0 || strcmp(data.cFileName, "..") == 0) continue;
        ram_arr_push(out, (uint64_t)(uintptr_t)ram_str_dup(data.cFileName));
    } while (FindNextFileA(h, &data));
    DWORD err = GetLastError();
    if (err != ERROR_NO_MORE_FILES) {
        FindClose(h);
        char msg[512];
        snprintf(msg, sizeof msg, "cannot list directory `%.400s`", path);
        ram_fatal(msg);
    }
    FindClose(h);
    if (out->len > 1) qsort(out->data, (size_t)out->len, sizeof(uint64_t), ram_cmp_s);
    return out;
}

static void ram_make_dir(const char* path) {
    if (_mkdir(path) != 0) {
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
    while (n > 1 && ram_win_is_sep(buf[n - 1])) buf[--n] = '\0';
    for (size_t i = 1; i <= n; i++) {
        if (i == n || ram_win_is_sep(buf[i])) {
            char saved = buf[i];
            buf[i] = '\0';
            if (buf[0] != '\0') {
                if (!(i == 2 && buf[1] == ':')) {
                    if (_mkdir(buf) != 0 && errno != EEXIST) {
                        char msg[512];
                        snprintf(msg, sizeof msg, "cannot create directory `%.400s`", path);
                        ram_fatal(msg);
                    }
                    struct _stat64 st;
                    if (_stat64(buf, &st) != 0 || (st.st_mode & _S_IFDIR) == 0) {
                        char msg[512];
                        snprintf(msg, sizeof msg, "cannot create directory `%.400s`", path);
                        ram_fatal(msg);
                    }
                }
            }
            buf[i] = saved;
        }
    }
    free(buf);
}

static void ram_remove_dir(const char* path) {
    if (_rmdir(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
}

static void ram_remove_tree(const char* path) {
    DWORD attrs = GetFileAttributesA(path);
    if (attrs == INVALID_FILE_ATTRIBUTES) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
    if (!(attrs & FILE_ATTRIBUTE_DIRECTORY)) {
        if (_unlink(path) != 0) {
            char msg[512];
            snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
            ram_fatal(msg);
        }
        return;
    }
    size_t plen = strlen(path);
    char* pattern = (char*)malloc(plen + 3);
    if (!pattern) ram_fatal("out of memory");
    memcpy(pattern, path, plen);
    if (plen == 0 || !ram_win_is_sep(pattern[plen - 1])) pattern[plen++] = '/';
    pattern[plen++] = '*';
    pattern[plen] = '\0';
    WIN32_FIND_DATAA data;
    HANDLE h = FindFirstFileA(pattern, &data);
    free(pattern);
    if (h == INVALID_HANDLE_VALUE) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
    do {
        if (strcmp(data.cFileName, ".") == 0 || strcmp(data.cFileName, "..") == 0) continue;
        const char* child = ram_path_join(path, data.cFileName);
        ram_remove_tree(child);
    } while (FindNextFileA(h, &data));
    FindClose(h);
    if (_rmdir(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove directory `%.400s`", path);
        ram_fatal(msg);
    }
}

static void ram_remove_dir_all(const char* path) {
    ram_remove_tree(path);
}

static void ram_rename_path(const char* oldp, const char* newp) {
    if (!MoveFileExA(oldp, newp, MOVEFILE_REPLACE_EXISTING)) {
        char msg[1024];
        snprintf(msg, sizeof msg, "cannot rename `%.400s` to `%.400s`", oldp, newp);
        ram_fatal(msg);
    }
}

static int64_t ram_file_size(const char* path) {
    struct _stat64 st;
    if (_stat64(path, &st) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot stat `%.400s`", path);
        ram_fatal(msg);
    }
    return (int64_t)st.st_size;
}

static bool ram_is_file(const char* path) {
    struct _stat64 st;
    return _stat64(path, &st) == 0 && (st.st_mode & _S_IFREG) != 0;
}

static bool ram_is_dir(const char* path) {
    struct _stat64 st;
    return _stat64(path, &st) == 0 && (st.st_mode & _S_IFDIR) != 0;
}

static bool ram_path_exists(const char* path) {
    struct _stat64 st;
    return _stat64(path, &st) == 0;
}

static const char* ram_cwd(void) {
    size_t cap = 256;
    for (;;) {
        char* buf = (char*)malloc(cap);
        if (!buf) ram_fatal("out of memory");
        if (_getcwd(buf, (int)cap)) return buf;
        free(buf);
        if (errno != ERANGE || cap > 1024 * 1024) ram_fatal("cannot get current directory");
        cap *= 2;
    }
}

static void ram_set_cwd(const char* path) {
    if (_chdir(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot change directory to `%.400s`", path);
        ram_fatal(msg);
    }
}

/* ---- Windows process commands ---- */
static void ram_win_append_quoted(char** buf, size_t* len, size_t* cap, const char* s) {
    size_t need = strlen(s) * 2 + 4;
    if (*len + need >= *cap) {
        while (*len + need >= *cap) *cap *= 2;
        *buf = (char*)realloc(*buf, *cap);
        if (!*buf) ram_fatal("out of memory");
    }
    char* p = *buf + *len;
    *p++ = '"';
    size_t backslashes = 0;
    for (const char* q = s; *q; q++) {
        if (*q == '\\') {
            backslashes++;
        } else if (*q == '"') {
            for (size_t i = 0; i < backslashes * 2 + 1; i++) *p++ = '\\';
            *p++ = '"';
            backslashes = 0;
        } else {
            for (size_t i = 0; i < backslashes; i++) *p++ = '\\';
            backslashes = 0;
            *p++ = *q;
        }
    }
    for (size_t i = 0; i < backslashes * 2; i++) *p++ = '\\';
    *p++ = '"';
    *len = (size_t)(p - *buf);
}

static char* ram_win_command_line(const char* program, RamArr* args) {
    size_t cap = strlen(program) * 2 + 64;
    size_t len = 0;
    char* buf = (char*)malloc(cap);
    if (!buf) ram_fatal("out of memory");
    buf[0] = '\0';
    ram_win_append_quoted(&buf, &len, &cap, program);
    for (int64_t i = 0; i < args->len; i++) {
        if (len + 1 >= cap) {
            cap *= 2;
            buf = (char*)realloc(buf, cap);
            if (!buf) ram_fatal("out of memory");
        }
        buf[len++] = ' ';
        buf[len] = '\0';
        ram_win_append_quoted(&buf, &len, &cap, (const char*)(uintptr_t)args->data[i]);
    }
    buf[len] = '\0';
    return buf;
}

static void ram_report_exec_error(const char* program) {
    char msg[512];
    snprintf(msg, sizeof msg, "cannot run command `%.400s`", program);
    ram_fatal(msg);
}

static int64_t ram_run_command(const char* program, RamArr* args) {
    if (!*program) ram_fatal("cannot run empty command name");
    char* cmdline = ram_win_command_line(program, args);
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof si);
    memset(&pi, 0, sizeof pi);
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, cmdline, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi)) {
        free(cmdline);
        ram_report_exec_error(program);
    }
    free(cmdline);
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD code = 1;
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return (int64_t)code;
}

static const char* ram_command_output(const char* program, RamArr* args) {
    if (!*program) ram_fatal("cannot run empty command name");
    char* cmdline = ram_win_command_line(program, args);
    SECURITY_ATTRIBUTES sa;
    memset(&sa, 0, sizeof sa);
    sa.nLength = sizeof sa;
    sa.bInheritHandle = TRUE;
    HANDLE readp = NULL, writep = NULL;
    if (!CreatePipe(&readp, &writep, &sa, 0)) {
        free(cmdline);
        ram_fatal("cannot create pipe");
    }
    SetHandleInformation(readp, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof si);
    memset(&pi, 0, sizeof pi);
    si.cb = sizeof si;
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    si.hStdOutput = writep;
    si.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    if (!CreateProcessA(NULL, cmdline, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi)) {
        CloseHandle(readp);
        CloseHandle(writep);
        free(cmdline);
        ram_report_exec_error(program);
    }
    free(cmdline);
    CloseHandle(writep);
    size_t cap = 4096, len = 0;
    char* buf = (char*)malloc(cap);
    if (!buf) ram_fatal("out of memory");
    for (;;) {
        if (len + 1 >= cap) {
            cap *= 2;
            buf = (char*)realloc(buf, cap);
            if (!buf) ram_fatal("out of memory");
        }
        DWORD n = 0;
        if (!ReadFile(readp, buf + len, (DWORD)(cap - len - 1), &n, NULL)) {
            CloseHandle(readp);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            ram_fatal("cannot read command output");
        }
        if (n == 0) break;
        len += (size_t)n;
    }
    buf[len] = '\0';
    CloseHandle(readp);
    WaitForSingleObject(pi.hProcess, INFINITE);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    if (!ram_utf8_valid(buf)) {
        char msg[512];
        snprintf(msg, sizeof msg, "command `%.400s` produced invalid UTF-8 output", program);
        ram_fatal(msg);
    }
    return buf;
}

static void ram_set_env(const char* name, const char* value) {
    if (!*name || strchr(name, '=') != NULL) ram_fatal("invalid environment variable name or value");
    if (!SetEnvironmentVariableA(name, value)) ram_fatal("cannot set environment variable");
}

static void ram_unset_env(const char* name) {
    if (!*name || strchr(name, '=') != NULL) ram_fatal("invalid environment variable name");
    SetEnvironmentVariableA(name, NULL);
}

static int64_t ram_now_secs(void) {
    time_t t = time(NULL);
    if (t == (time_t)-1) ram_fatal("cannot read system clock");
    return (int64_t)t;
}

static int64_t ram_now_ms(void) {
    return ram_os_now_ms();
}

static void ram_sleep_ms(int64_t ms) {
    if (ms < 0) {
        char msg[160];
        snprintf(msg, sizeof msg, "sleep duration must be non-negative, found %lld", (long long)ms);
        ram_fatal(msg);
    }
    while (ms > 0) {
        DWORD chunk = ms > 0x7fffffffLL ? 0x7fffffffUL : (DWORD)ms;
        Sleep(chunk);
        ms -= (int64_t)chunk;
    }
}

/* ---- Windows system random source (BCryptGenRandom) ---- */
static RamArr* ram_random_bytes(int64_t n) {
    if (n < 0) {
        char msg[160];
        snprintf(msg, sizeof msg, "random byte count must be non-negative, found %lld", (long long)n);
        ram_fatal(msg);
    }
    if (n > 16 * 1024 * 1024) ram_fatal("random byte count is too large (limit 16777216)");
    RamArr* out = ram_arr_new(n);
    int64_t got = 0;
    unsigned char buf[4096];
    while (got < n) {
        ULONG want = (ULONG)((n - got) > (int64_t)sizeof buf ? (int64_t)sizeof buf : (n - got));
        if (BCryptGenRandom(NULL, buf, want, BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0) {
            ram_fatal("cannot generate random bytes");
        }
        for (ULONG i = 0; i < want; i++) ram_arr_push(out, buf[i]);
        got += (int64_t)want;
    }
    return out;
}

/* ---- Windows networking stubs (controlled errors in this foundation stage) ---- */
static bool ram_win_net_unavailable(const char* op, const char** out_err) {
    if (out_err) {
        char msg[256];
        snprintf(msg, sizeof msg, "%s: networking builtins are not available on the Windows runtime yet", op);
        *out_err = ram_str_dup(msg);
    }
    return false;
}

static bool ram_tcp_connect(const char* host, int64_t port, int64_t timeout_ms, int64_t* out_fd, const char** out_err) {
    (void)host; (void)port; (void)timeout_ms; if (out_fd) *out_fd = 0;
    return ram_win_net_unavailable("tcp_connect", out_err);
}
static bool ram_tcp_listen(const char* host, int64_t port, int64_t* out_fd, const char** out_err) {
    (void)host; (void)port; if (out_fd) *out_fd = 0;
    return ram_win_net_unavailable("tcp_listen", out_err);
}
static bool ram_tcp_accept(int64_t handle, int64_t timeout_ms, int64_t* out_fd, const char** out_err) {
    (void)handle; (void)timeout_ms; if (out_fd) *out_fd = 0;
    return ram_win_net_unavailable("tcp_accept", out_err);
}
static bool ram_tcp_read_text(int64_t handle, int64_t max_bytes, int64_t timeout_ms, const char** out_text, const char** out_err) {
    (void)handle; (void)max_bytes; (void)timeout_ms; if (out_text) *out_text = 0;
    return ram_win_net_unavailable("tcp_read_text", out_err);
}
static bool ram_tcp_read_bytes(int64_t handle, int64_t max_bytes, int64_t timeout_ms, RamArr** out_data, const char** out_err) {
    (void)handle; (void)max_bytes; (void)timeout_ms; if (out_data) *out_data = 0;
    return ram_win_net_unavailable("tcp_read_bytes", out_err);
}
static bool ram_tcp_read_until(int64_t handle, const char* delim, int64_t max_bytes, int64_t timeout_ms, const char** out_text, const char** out_err) {
    (void)handle; (void)delim; (void)max_bytes; (void)timeout_ms; if (out_text) *out_text = 0;
    return ram_win_net_unavailable("tcp_read_until", out_err);
}
static bool ram_tcp_read_exact(int64_t handle, int64_t count, int64_t timeout_ms, RamArr** out_data, const char** out_err) {
    (void)handle; (void)count; (void)timeout_ms; if (out_data) *out_data = 0;
    return ram_win_net_unavailable("tcp_read_exact", out_err);
}
static bool ram_tcp_write_text(int64_t handle, const char* text, int64_t timeout_ms, int64_t* out_written, const char** out_err) {
    (void)handle; (void)text; (void)timeout_ms; if (out_written) *out_written = 0;
    return ram_win_net_unavailable("tcp_write_text", out_err);
}
static bool ram_tcp_write_bytes(int64_t handle, RamArr* data, int64_t timeout_ms, int64_t* out_written, const char** out_err) {
    (void)handle; (void)data; (void)timeout_ms; if (out_written) *out_written = 0;
    return ram_win_net_unavailable("tcp_write_bytes", out_err);
}
static bool ram_tcp_shutdown_stream(int64_t handle, const char* how, const char** out_err) {
    (void)handle; (void)how;
    return ram_win_net_unavailable("tcp_shutdown_stream", out_err);
}
static bool ram_socket_close_handle(int64_t handle, const char* op, const char** out_err) {
    (void)handle; (void)op;
    return ram_win_net_unavailable("socket_close", out_err);
}
static bool ram_tcp_local_port_value(int64_t handle, const char* op, int64_t* out_port, const char** out_err) {
    (void)handle; if (out_port) *out_port = 0;
    return ram_win_net_unavailable(op, out_err);
}
static bool ram_tcp_local_addr_text(int64_t handle, const char* op, const char** out_addr, const char** out_err) {
    (void)handle; if (out_addr) *out_addr = 0;
    return ram_win_net_unavailable(op, out_err);
}
static bool ram_tcp_peer_addr_text(int64_t handle, const char* op, const char** out_addr, const char** out_err) {
    (void)handle; if (out_addr) *out_addr = 0;
    return ram_win_net_unavailable(op, out_err);
}
static bool ram_udp_bind_socket(const char* host, int64_t port, int64_t* out_fd, const char** out_err) {
    (void)host; (void)port; if (out_fd) *out_fd = 0;
    return ram_win_net_unavailable("udp_bind", out_err);
}
static bool ram_udp_send_datagram(int64_t handle, const char* host, int64_t port, const char* text, int64_t timeout_ms, int64_t* out_written, const char** out_err) {
    (void)handle; (void)host; (void)port; (void)text; (void)timeout_ms; if (out_written) *out_written = 0;
    return ram_win_net_unavailable("udp_send_to", out_err);
}
static bool ram_udp_recv_datagram(int64_t handle, int64_t max_bytes, int64_t timeout_ms, RamTuple** out_tuple, const char** out_err) {
    (void)handle; (void)max_bytes; (void)timeout_ms; if (out_tuple) *out_tuple = 0;
    return ram_win_net_unavailable("udp_recv_from", out_err);
}

/* ---- Windows GUI backend (Win32 window + GDI DIB presentation) ---- */
typedef struct {
    HWND hwnd;
    uint32_t* bgrx;
    int64_t bgrx_pixels;
    uint32_t high_surrogate;
} RamWinGui;

static int64_t ram_gui_win_key(WPARAM vk) {
    switch (vk) {
        case VK_ESCAPE: return 1;
        case VK_RETURN: return 2;
        case VK_BACK: return 3;
        case VK_TAB: return 4;
        case VK_DELETE: return 5;
        case VK_INSERT: return 6;
        case VK_LEFT: return 7;
        case VK_RIGHT: return 8;
        case VK_UP: return 9;
        case VK_DOWN: return 10;
        case VK_HOME: return 11;
        case VK_END: return 12;
        case VK_PRIOR: return 13;
        case VK_NEXT: return 14;
        case VK_F1: return 20;
        case VK_F2: return 21;
        case VK_F3: return 22;
        case VK_F4: return 23;
        case VK_F5: return 24;
        case VK_F6: return 25;
        case VK_F7: return 26;
        case VK_F8: return 27;
        case VK_F9: return 28;
        case VK_F10: return 29;
        case VK_F11: return 30;
        case VK_F12: return 31;
        default: return 0;
    }
}

static int64_t ram_gui_win_mods(void) {
    int64_t m = 0;
    if (GetKeyState(VK_SHIFT) & 0x8000) m |= 1;
    if (GetKeyState(VK_CONTROL) & 0x8000) m |= 2;
    if (GetKeyState(VK_MENU) & 0x8000) m |= 4;
    if ((GetKeyState(VK_LWIN) & 0x8000) || (GetKeyState(VK_RWIN) & 0x8000)) m |= 8;
    return m;
}

static int64_t ram_gui_win_buttons(WPARAM wp) {
    int64_t b = 0;
    if (wp & MK_LBUTTON) b |= 1;
    if (wp & MK_MBUTTON) b |= 2;
    if (wp & MK_RBUTTON) b |= 4;
    return b;
}

static LRESULT CALLBACK ram_gui_win_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    RamGuiWindow* w = 0;
    if (msg == WM_NCCREATE) {
        CREATESTRUCTW* cs = (CREATESTRUCTW*)lp;
        w = (RamGuiWindow*)cs->lpCreateParams;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)w);
        if (w) {
            RamWinGui* g = (RamWinGui*)w->native;
            if (g) g->hwnd = hwnd;
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    w = (RamGuiWindow*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (!w) return DefWindowProcW(hwnd, msg, wp, lp);
    switch (msg) {
        case WM_CLOSE:
            ram_gui_push_event(w, 1, 0, 0, 0, 0);
            return 0;
        case WM_SIZE:
            if (wp != SIZE_MINIMIZED) {
                int64_t nw = (int64_t)LOWORD(lp);
                int64_t nh = (int64_t)HIWORD(lp);
                if (nw > 0 && nh > 0 && (nw != w->width || nh != w->height)) {
                    ram_gui_resize_buffers(w, nw, nh);
                    ram_gui_push_event(w, 2, nw, nh, 0, 0);
                }
            }
            return 0;
        case WM_PAINT: {
            PAINTSTRUCT ps;
            BeginPaint(hwnd, &ps);
            EndPaint(hwnd, &ps);
            ram_gui_push_event(w, 3, 0, 0, 0, 0);
            return 0;
        }
        case WM_KEYDOWN:
        case WM_SYSKEYDOWN:
            ram_gui_push_event(w, 8, ram_gui_win_key(wp), ram_gui_win_mods(), (lp & 0x40000000) ? 1 : 0, 0);
            return 0;
        case WM_KEYUP:
        case WM_SYSKEYUP:
            ram_gui_push_event(w, 9, ram_gui_win_key(wp), ram_gui_win_mods(), 0, 0);
            return 0;
        case WM_CHAR: {
            RamWinGui* g = (RamWinGui*)w->native;
            uint32_t cu = (uint32_t)wp;
            if (cu >= 0xD800 && cu <= 0xDBFF) {
                if (g) g->high_surrogate = cu;
                return 0;
            }
            if (cu >= 0xDC00 && cu <= 0xDFFF) {
                if (g && g->high_surrogate) {
                    uint32_t cp = 0x10000u + ((g->high_surrogate - 0xD800u) << 10) + (cu - 0xDC00u);
                    g->high_surrogate = 0;
                    ram_gui_push_event(w, 10, (int64_t)cp, ram_gui_win_mods(), 0, 0);
                }
                return 0;
            }
            if (g) g->high_surrogate = 0;
            if (cu >= 32 && cu != 127 && cu <= 0x10FFFF) {
                ram_gui_push_event(w, 10, (int64_t)cu, ram_gui_win_mods(), 0, 0);
            }
            return 0;
        }
        case WM_LBUTTONDOWN:
            SetCapture(hwnd);
            ram_gui_push_event(w, 4, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), 1, 0);
            return 0;
        case WM_MBUTTONDOWN:
            SetCapture(hwnd);
            ram_gui_push_event(w, 4, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), 2, 0);
            return 0;
        case WM_RBUTTONDOWN:
            SetCapture(hwnd);
            ram_gui_push_event(w, 4, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), 3, 0);
            return 0;
        case WM_LBUTTONUP:
            ReleaseCapture();
            ram_gui_push_event(w, 5, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), 1, 0);
            return 0;
        case WM_MBUTTONUP:
            ReleaseCapture();
            ram_gui_push_event(w, 5, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), 2, 0);
            return 0;
        case WM_RBUTTONUP:
            ReleaseCapture();
            ram_gui_push_event(w, 5, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), 3, 0);
            return 0;
        case WM_MOUSEMOVE:
            ram_gui_push_event(w, 6, (int)(int16_t)LOWORD(lp), (int)(int16_t)HIWORD(lp), ram_gui_win_buttons(wp), 0);
            return 0;
        case WM_MOUSEWHEEL: {
            POINT pt;
            pt.x = (int)(int16_t)LOWORD(lp);
            pt.y = (int)(int16_t)HIWORD(lp);
            ScreenToClient(hwnd, &pt);
            int delta = (int)(int16_t)HIWORD(wp);
            ram_gui_push_event(w, 7, pt.x, pt.y, 0, delta / WHEEL_DELTA);
            return 0;
        }
        case WM_SETFOCUS:
            w->focused = true;
            ram_gui_push_event(w, 11, 0, 0, 0, 0);
            return 0;
        case WM_KILLFOCUS: {
            RamWinGui* g = (RamWinGui*)w->native;
            if (g) g->high_surrogate = 0;
            w->focused = false;
            ram_gui_push_event(w, 12, 0, 0, 0, 0);
            return 0;
        }
        default:
            return DefWindowProcW(hwnd, msg, wp, lp);
    }
}

static const char* ram_plat_gui_name(void) { return "win32"; }

static bool ram_plat_gui_open(RamGuiWindow* w, const char** err) {
    static bool registered = false;
    HINSTANCE inst = GetModuleHandleW(NULL);
    if (!registered) {
        WNDCLASSEXW wc;
        memset(&wc, 0, sizeof wc);
        wc.cbSize = sizeof wc;
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpfnWndProc = ram_gui_win_proc;
        wc.hInstance = inst;
        wc.hCursor = LoadCursorW(NULL, MAKEINTRESOURCEW(32512)); /* IDC_ARROW */
        wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
        wc.lpszClassName = L"RamGuiWindow";
        if (!RegisterClassExW(&wc)) {
            if (err) *err = "win32 GUI: RegisterClassExW failed";
            return false;
        }
        registered = true;
    }
    int wlen = MultiByteToWideChar(CP_UTF8, 0, w->title ? w->title : "", -1, NULL, 0);
    if (wlen <= 0) {
        if (err) *err = "win32 GUI: invalid UTF-8 window title";
        return false;
    }
    wchar_t* wtitle = (wchar_t*)ram_raw_malloc((size_t)wlen * sizeof(wchar_t));
    MultiByteToWideChar(CP_UTF8, 0, w->title ? w->title : "", -1, wtitle, wlen);
    RECT rc;
    rc.left = 0; rc.top = 0; rc.right = (LONG)w->width; rc.bottom = (LONG)w->height;
    DWORD style = WS_OVERLAPPEDWINDOW;
    AdjustWindowRectEx(&rc, style, FALSE, 0);
    RamWinGui* g = (RamWinGui*)ram_raw_calloc(1, sizeof(RamWinGui));
    w->native = g;
    HWND hwnd = CreateWindowExW(0, L"RamGuiWindow", wtitle, style | WS_VISIBLE,
                                CW_USEDEFAULT, CW_USEDEFAULT, rc.right - rc.left, rc.bottom - rc.top,
                                NULL, NULL, inst, w);
    ram_raw_free(wtitle);
    if (!hwnd) {
        if (err) *err = "win32 GUI: CreateWindowExW failed";
        w->native = 0;
        ram_raw_free(g);
        return false;
    }
    g->hwnd = hwnd;
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    return true;
}

static void ram_plat_gui_destroy(RamGuiWindow* w) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (g) {
        if (g->hwnd) DestroyWindow(g->hwnd);
        ram_raw_free(g->bgrx);
        ram_raw_free(g);
        w->native = 0;
    }
}

static void ram_plat_gui_set_title(RamGuiWindow* w, const char* title) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (!g || !g->hwnd) return;
    int n = MultiByteToWideChar(CP_UTF8, 0, title ? title : "", -1, NULL, 0);
    if (n <= 0) return;
    wchar_t* wt = (wchar_t*)ram_raw_malloc((size_t)n * sizeof(wchar_t));
    MultiByteToWideChar(CP_UTF8, 0, title ? title : "", -1, wt, n);
    SetWindowTextW(g->hwnd, wt);
    ram_raw_free(wt);
}

static void ram_plat_gui_resize(RamGuiWindow* w) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (!g || !g->hwnd) return;
    RECT rc;
    rc.left = 0; rc.top = 0; rc.right = (LONG)w->width; rc.bottom = (LONG)w->height;
    AdjustWindowRectEx(&rc, WS_OVERLAPPEDWINDOW, FALSE, 0);
    SetWindowPos(g->hwnd, NULL, 0, 0, rc.right - rc.left, rc.bottom - rc.top,
                 SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
}

static double ram_plat_gui_scale(RamGuiWindow* w) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (!g || !g->hwnd) return 1.0;
    HDC dc = GetDC(g->hwnd);
    int dpi = dc ? GetDeviceCaps(dc, LOGPIXELSX) : 96;
    if (dc) ReleaseDC(g->hwnd, dc);
    return dpi > 0 ? (double)dpi / 96.0 : 1.0;
}

static void ram_plat_gui_present(RamGuiWindow* w) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (!g || !g->hwnd || !w->pixels || w->pixel_count == 0) return;
    if (g->bgrx_pixels != (int64_t)w->pixel_count) {
        ram_raw_free(g->bgrx);
        g->bgrx = (uint32_t*)ram_raw_malloc(w->pixel_count * sizeof(uint32_t));
        g->bgrx_pixels = (int64_t)w->pixel_count;
    }
    for (size_t i = 0; i < w->pixel_count; i++) {
        uint32_t p = w->pixels[i];
        uint32_t r = (p >> 24) & 0xff;
        uint32_t gr = (p >> 16) & 0xff;
        uint32_t b = (p >> 8) & 0xff;
        g->bgrx[i] = (r << 16) | (gr << 8) | b;
    }
    HDC dc = GetDC(g->hwnd);
    if (!dc) return;
    RECT rc;
    GetClientRect(g->hwnd, &rc);
    int cw = rc.right - rc.left;
    int ch = rc.bottom - rc.top;
    BITMAPINFO bmi;
    memset(&bmi, 0, sizeof bmi);
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = (LONG)w->width;
    bmi.bmiHeader.biHeight = -(LONG)w->height;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    StretchDIBits(dc, 0, 0, cw, ch, 0, 0, (int)w->width, (int)w->height,
                  g->bgrx, &bmi, DIB_RGB_COLORS, SRCCOPY);
    ReleaseDC(g->hwnd, dc);
}

static void ram_plat_gui_pump(RamGuiWindow* w, int64_t wait_ms) {
    MSG msg;
    while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (wait_ms > 0) {
        DWORD wait = (DWORD)(wait_ms > 50 ? 50 : wait_ms);
        MsgWaitForMultipleObjects(0, NULL, FALSE, wait, QS_ALLINPUT);
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    (void)w;
}

static bool ram_plat_gui_clipboard_get(RamGuiWindow* w, char** out) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (!g || !out) return false;
    *out = 0;
    if (!OpenClipboard(g->hwnd)) return false;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    if (!h) {
        CloseClipboard();
        return false;
    }
    wchar_t* ptr = (wchar_t*)GlobalLock(h);
    if (!ptr) {
        CloseClipboard();
        return false;
    }
    int n = WideCharToMultiByte(CP_UTF8, 0, ptr, -1, NULL, 0, NULL, NULL);
    if (n <= 0) {
        GlobalUnlock(h);
        CloseClipboard();
        return false;
    }
    char* buf = (char*)ram_raw_malloc((size_t)n);
    WideCharToMultiByte(CP_UTF8, 0, ptr, -1, buf, n, NULL, NULL);
    GlobalUnlock(h);
    CloseClipboard();
    *out = buf;
    return true;
}

static bool ram_plat_gui_clipboard_set(RamGuiWindow* w, const char* text) {
    RamWinGui* g = (RamWinGui*)w->native;
    if (!g || !g->hwnd) return false;
    if (!text) text = "";
    int n = MultiByteToWideChar(CP_UTF8, 0, text, -1, NULL, 0);
    if (n <= 0) return false;
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, (size_t)n * sizeof(wchar_t));
    if (!mem) return false;
    wchar_t* ptr = (wchar_t*)GlobalLock(mem);
    if (!ptr) {
        GlobalFree(mem);
        return false;
    }
    MultiByteToWideChar(CP_UTF8, 0, text, -1, ptr, n);
    GlobalUnlock(mem);
    if (!OpenClipboard(g->hwnd)) {
        GlobalFree(mem);
        return false;
    }
    EmptyClipboard();
    if (!SetClipboardData(CF_UNICODETEXT, mem)) {
        GlobalFree(mem);
        CloseClipboard();
        return false;
    }
    CloseClipboard();
    return true;
}
