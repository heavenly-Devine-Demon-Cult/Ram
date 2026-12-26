#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>

int64_t ffi_add(int64_t a, int64_t b) { return a + b; }

double ffi_scale(double x) { return x * 2.5; }

const char* ffi_greet(const char* name) {
    static char buf[256];
    snprintf(buf, sizeof buf, "namaste, %s!", name);
    return buf;
}

void* ffi_buffer_new(int64_t n) { return calloc((size_t)n, 1); }

void ffi_buffer_fill(void* p, int64_t n, int64_t value) {
    unsigned char* bytes = (unsigned char*)p;
    for (int64_t i = 0; i < n; i++) bytes[i] = (unsigned char)value;
}

int64_t ffi_buffer_sum(void* p, int64_t n) {
    unsigned char* bytes = (unsigned char*)p;
    int64_t total = 0;
    for (int64_t i = 0; i < n; i++) total += bytes[i];
    return total;
}

void ffi_buffer_free(void* p) { free(p); }

int64_t ffi_apply(int64_t (*cb)(int64_t, int64_t), int64_t a, int64_t b) {
    return cb(a, b);
}
