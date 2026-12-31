/* ---- RAM GUI runtime common layer: window table, event queue, framebuffers ----
 * Platform layers implement the ram_plat_gui_* hooks below using only OS APIs.
 * A headless backend is built in and selected with RAM_GUI_HEADLESS=1. */

typedef struct {
    int64_t kind;
    int64_t a;
    int64_t b;
    int64_t c;
    int64_t d;
} RamGuiEvent;

typedef struct RamGuiWindow {
    int64_t id;
    char* title;
    int64_t width;
    int64_t height;
    double scale;
    uint32_t* pixels;
    size_t pixel_count;
    uint64_t presented;
    RamGuiEvent* queue;
    size_t qhead;
    size_t qlen;
    size_t qcap;
    char* clipboard;
    bool headless;
    bool focused;
    void* native;
} RamGuiWindow;

static const char* ram_plat_gui_name(void);
static bool ram_plat_gui_open(RamGuiWindow* w, const char** err);
static void ram_plat_gui_destroy(RamGuiWindow* w);
static void ram_plat_gui_set_title(RamGuiWindow* w, const char* title);
static void ram_plat_gui_resize(RamGuiWindow* w);
static double ram_plat_gui_scale(RamGuiWindow* w);
static void ram_plat_gui_present(RamGuiWindow* w);
static void ram_plat_gui_pump(RamGuiWindow* w, int64_t wait_ms);
static bool ram_plat_gui_clipboard_get(RamGuiWindow* w, char** out);
static bool ram_plat_gui_clipboard_set(RamGuiWindow* w, const char* text);
static void ram_sleep_ms(int64_t ms);

static RamGuiWindow** ram_gui_windows = 0;
static size_t ram_gui_window_count = 0;
static size_t ram_gui_window_cap = 0;
static int64_t ram_gui_next_id = 1;

#define RAM_GUI_MAX_DIM 8192
#define RAM_GUI_MAX_PIXELS 16777216

static char* ram_gui_raw_strdup(const char* s) {
    if (!s) s = "";
    size_t n = strlen(s) + 1;
    char* out = (char*)ram_raw_malloc(n);
    memcpy(out, s, n);
    return out;
}

static bool ram_gui_headless_env(void) {
    const char* v = getenv("RAM_GUI_HEADLESS");
    return v && (strcmp(v, "1") == 0 || strcmp(v, "true") == 0);
}

static RamGuiWindow* ram_gui_find(int64_t id) {
    for (size_t i = 0; i < ram_gui_window_count; i++) {
        if (ram_gui_windows[i] && ram_gui_windows[i]->id == id) return ram_gui_windows[i];
    }
    return 0;
}

static bool ram_gui_valid_scalar(int64_t code) {
    return code >= 0 && code <= 0x10FFFF && !(code >= 0xD800 && code <= 0xDFFF);
}

static void ram_gui_push_event(RamGuiWindow* w, int64_t kind, int64_t a, int64_t b, int64_t c, int64_t d) {
    if (!w) return;
    if (w->qhead > 0 && w->qlen + 1 > w->qcap - w->qhead) {
        memmove(w->queue, w->queue + w->qhead, w->qlen * sizeof(RamGuiEvent));
        w->qhead = 0;
    }
    if (w->qlen + w->qhead >= w->qcap) {
        size_t cap = w->qcap ? w->qcap * 2 : 16;
        RamGuiEvent* q = (RamGuiEvent*)ram_raw_malloc(cap * sizeof(RamGuiEvent));
        if (w->qlen) memcpy(q, w->queue + w->qhead, w->qlen * sizeof(RamGuiEvent));
        ram_raw_free(w->queue);
        w->queue = q;
        w->qcap = cap;
        w->qhead = 0;
    }
    RamGuiEvent* ev = &w->queue[w->qhead + w->qlen];
    ev->kind = kind;
    ev->a = a;
    ev->b = b;
    ev->c = c;
    ev->d = d;
    w->qlen++;
}

/* Decode UTF-8 text input into individual Unicode scalar Text events. Malformed
 * byte sequences are skipped one byte at a time instead of becoming events. */
static void ram_gui_push_text_utf8(RamGuiWindow* w, const char* bytes, int len, int64_t mods) {
    if (!w || !bytes || len <= 0) return;
    const unsigned char* p = (const unsigned char*)bytes;
    int i = 0;
    while (i < len) {
        unsigned char c = p[i];
        uint32_t cp = 0;
        int n = 0;
        if (c < 0x80) {
            cp = c;
            n = 1;
        } else if ((c & 0xE0) == 0xC0) {
            cp = c & 0x1F;
            n = 2;
        } else if ((c & 0xF0) == 0xE0) {
            cp = c & 0x0F;
            n = 3;
        } else if ((c & 0xF8) == 0xF0) {
            cp = c & 0x07;
            n = 4;
        } else {
            i++;
            continue;
        }
        if (n > 1) {
            if (i + n > len) {
                i++;
                continue;
            }
            bool ok = true;
            for (int j = 1; j < n; j++) {
                if ((p[i + j] & 0xC0) != 0x80) {
                    ok = false;
                    break;
                }
                cp = (cp << 6) | (uint32_t)(p[i + j] & 0x3F);
            }
            if (!ok) {
                i++;
                continue;
            }
            if ((n == 2 && cp < 0x80) || (n == 3 && cp < 0x800) ||
                (n == 4 && cp < 0x10000) || !ram_gui_valid_scalar((int64_t)cp)) {
                i++;
                continue;
            }
        }
        i += n;
        if (cp >= 32 && cp != 127) {
            ram_gui_push_event(w, 10, (int64_t)cp, mods, 0, 0);
        }
    }
}

static bool ram_gui_pop_event(RamGuiWindow* w, int64_t out[5]) {
    if (!w || w->qlen == 0) return false;
    RamGuiEvent* ev = &w->queue[w->qhead];
    out[0] = ev->kind;
    out[1] = ev->a;
    out[2] = ev->b;
    out[3] = ev->c;
    out[4] = ev->d;
    w->qhead++;
    w->qlen--;
    if (w->qlen == 0) w->qhead = 0;
    return true;
}

static void ram_gui_resize_buffers(RamGuiWindow* w, int64_t width, int64_t height) {
    if (!w || width < 1 || height < 1 || width > RAM_GUI_MAX_DIM || height > RAM_GUI_MAX_DIM) return;
    if (width > RAM_GUI_MAX_PIXELS / height) return;
    uint32_t* pixels = (uint32_t*)ram_raw_calloc((size_t)(width * height), sizeof(uint32_t));
    ram_raw_free(w->pixels);
    w->pixels = pixels;
    w->pixel_count = (size_t)(width * height);
    w->width = width;
    w->height = height;
}

static bool ram_gui_valid_dims(int64_t width, int64_t height, const char** err, const char* what) {
    if (width < 1 || height < 1 || width > RAM_GUI_MAX_DIM || height > RAM_GUI_MAX_DIM) {
        if (err) *err = ram_str_dup("window width and height must be in 1..=8192");
        (void)what;
        return false;
    }
    if (width > RAM_GUI_MAX_PIXELS / height) {
        if (err) *err = ram_str_dup("window area exceeds the 16777216 pixel limit");
        return false;
    }
    return true;
}

static void ram_gui_free_window(RamGuiWindow* w) {
    if (!w) return;
    if (!w->headless) ram_plat_gui_destroy(w);
    ram_raw_free(w->pixels);
    ram_raw_free(w->queue);
    ram_raw_free(w->clipboard);
    ram_raw_free(w->title);
    ram_raw_free(w);
}

static const char* ram_gui_platform(void) {
    if (ram_gui_headless_env()) return "headless";
    return ram_plat_gui_name();
}

static const char* ram_gui_window_create(const char* title, int64_t width, int64_t height, int64_t* out_id) {
    if (!title) title = "";
    const char* err = 0;
    if (!ram_gui_valid_dims(width, height, &err, "gui_window_create")) return err;
    RamGuiWindow* w = (RamGuiWindow*)ram_raw_calloc(1, sizeof(RamGuiWindow));
    w->title = ram_gui_raw_strdup(title);
    w->width = width;
    w->height = height;
    w->pixel_count = (size_t)(width * height);
    w->pixels = (uint32_t*)ram_raw_calloc(w->pixel_count, sizeof(uint32_t));
    w->clipboard = ram_gui_raw_strdup("");
    w->scale = 1.0;
    w->focused = true;
    w->headless = ram_gui_headless_env();
    if (!w->headless) {
        const char* open_err = 0;
        if (!ram_plat_gui_open(w, &open_err)) {
            const char* msg = open_err ? open_err : "GUI backend could not create a window";
            ram_gui_free_window(w);
            return msg;
        }
    }
    w->id = ram_gui_next_id++;
    if (ram_gui_window_count == ram_gui_window_cap) {
        size_t cap = ram_gui_window_cap ? ram_gui_window_cap * 2 : 8;
        RamGuiWindow** arr = (RamGuiWindow**)ram_raw_malloc(cap * sizeof(RamGuiWindow*));
        if (ram_gui_window_count) memcpy(arr, ram_gui_windows, ram_gui_window_count * sizeof(RamGuiWindow*));
        ram_raw_free(ram_gui_windows);
        ram_gui_windows = arr;
        ram_gui_window_cap = cap;
    }
    ram_gui_windows[ram_gui_window_count++] = w;
    if (out_id) *out_id = w->id;
    return 0;
}

static void ram_gui_window_destroy(int64_t id) {
    for (size_t i = 0; i < ram_gui_window_count; i++) {
        if (ram_gui_windows[i] && ram_gui_windows[i]->id == id) {
            RamGuiWindow* w = ram_gui_windows[i];
            for (size_t j = i + 1; j < ram_gui_window_count; j++) ram_gui_windows[j - 1] = ram_gui_windows[j];
            ram_gui_window_count--;
            ram_gui_free_window(w);
            return;
        }
    }
}

static bool ram_gui_window_set_title(int64_t id, const char* title) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return false;
    if (!title) title = "";
    char* copy = ram_gui_raw_strdup(title);
    ram_raw_free(w->title);
    w->title = copy;
    if (!w->headless) ram_plat_gui_set_title(w, title);
    return true;
}

static const char* ram_gui_window_resize(int64_t id, int64_t width, int64_t height) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return ram_str_dup("unknown window handle");
    const char* err = 0;
    if (!ram_gui_valid_dims(width, height, &err, "gui_window_resize")) return err;
    uint32_t* pixels = (uint32_t*)ram_raw_calloc((size_t)(width * height), sizeof(uint32_t));
    ram_raw_free(w->pixels);
    w->pixels = pixels;
    w->pixel_count = (size_t)(width * height);
    w->width = width;
    w->height = height;
    /* Explicit resize is reported synchronously on every backend, matching the
     * interpreter/headless behavior. Native configure/size callbacks only emit
     * Resize when the dimensions differ from the current window size. */
    ram_gui_push_event(w, 2, width, height, 0, 0);
    if (!w->headless) ram_plat_gui_resize(w);
    return 0;
}

static void ram_gui_window_size(int64_t id, int64_t* out_w, int64_t* out_h) {
    RamGuiWindow* w = ram_gui_find(id);
    if (out_w) *out_w = w ? w->width : 0;
    if (out_h) *out_h = w ? w->height : 0;
}

static double ram_gui_window_scale(int64_t id) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return 0.0;
    if (w->headless) return 1.0;
    double s = ram_plat_gui_scale(w);
    return s > 0.0 ? s : 1.0;
}

static const char* ram_gui_present(int64_t id, RamArr* pixels) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return ram_str_dup("unknown window handle");
    if (!pixels) return ram_str_dup("pixels array must not be null");
    if ((size_t)pixels->len != w->pixel_count) {
        char* msg = (char*)ram_raw_malloc(160);
        snprintf(msg, 160, "expected %zu pixels for %lldx%lld, got %lld",
                 w->pixel_count, (long long)w->width, (long long)w->height, (long long)pixels->len);
        const char* out = ram_str_dup(msg);
        ram_raw_free(msg);
        return out;
    }
    for (size_t i = 0; i < w->pixel_count; i++) {
        int64_t v = (int64_t)pixels->data[i];
        if (v < 0 || (uint64_t)v > 0xffffffffULL) {
            char* msg = (char*)ram_raw_malloc(192);
            snprintf(msg, 192, "pixel at index %zu must be in 0..=4294967295, got %lld", i, (long long)v);
            const char* out = ram_str_dup(msg);
            ram_raw_free(msg);
            return out;
        }
        w->pixels[i] = (uint32_t)v;
    }
    if (!w->headless) ram_plat_gui_present(w);
    w->presented++;
    return 0;
}

static bool ram_gui_request_redraw(int64_t id) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return false;
    ram_gui_push_event(w, 3, 0, 0, 0, 0);
    return true;
}

static void ram_gui_poll_event(int64_t id, int64_t timeout_ms, int64_t out[5]) {
    out[0] = out[1] = out[2] = out[3] = out[4] = 0;
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return;
    int64_t start = ram_os_now_ms();
    for (;;) {
        if (ram_gui_pop_event(w, out)) return;
        if (w->headless) {
            if (timeout_ms == 0) return;
            if (timeout_ms > 0) {
                int64_t elapsed = ram_os_now_ms() - start;
                if (elapsed >= timeout_ms) return;
                int64_t remain = timeout_ms - elapsed;
                ram_sleep_ms(remain < 5 ? remain : 5);
            } else {
                ram_sleep_ms(5);
            }
            continue;
        }
        if (timeout_ms == 0) {
            ram_plat_gui_pump(w, 0);
            ram_gui_pop_event(w, out);
            return;
        }
        int64_t elapsed = ram_os_now_ms() - start;
        if (timeout_ms > 0 && elapsed >= timeout_ms) return;
        int64_t remain = timeout_ms < 0 ? -1 : timeout_ms - elapsed;
        int64_t wait = remain < 0 ? 50 : (remain < 50 ? remain : 50);
        if (wait < 1) wait = 1;
        ram_plat_gui_pump(w, wait);
        if (ram_gui_pop_event(w, out)) return;
    }
}

static const char* ram_gui_clipboard_get(int64_t id) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return ram_str_dup("");
    if (w->headless) return ram_str_dup(w->clipboard);
    char* raw = 0;
    if (!ram_plat_gui_clipboard_get(w, &raw) || !raw) return ram_str_dup("");
    const char* out = ram_str_dup(raw);
    ram_raw_free(raw);
    return out;
}

static bool ram_gui_clipboard_set(int64_t id, const char* text) {
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return false;
    if (!text) text = "";
    char* copy = ram_gui_raw_strdup(text);
    ram_raw_free(w->clipboard);
    w->clipboard = copy;
    if (w->headless) return true;
    return ram_plat_gui_clipboard_set(w, text);
}

static bool ram_gui_inject_event(int64_t id, int64_t kind, int64_t a, int64_t b, int64_t c, int64_t d) {
    if (kind < 1 || kind > 14) return false;
    if (kind == 10 && !ram_gui_valid_scalar(a)) return false;
    RamGuiWindow* w = ram_gui_find(id);
    if (!w) return false;
    ram_gui_push_event(w, kind, a, b, c, d);
    return true;
}
