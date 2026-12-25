//! C backend for RAM: emits portable GNU C11 that is compiled with clang/gcc.
//! This is the native-performance path:
//!
//!     ram build file.ram   ->   file.c   ->   native binary (clang -O3)
//!
//! The backend performs static type checking while it emits code. Every rule
//! here mirrors the runtime checks of the interpreter so both execution modes
//! agree on well-typed programs.

use std::collections::HashMap;

use crate::ast::*;
use crate::builtins;
use crate::match_check::{check_match, pattern_line, FieldKind, VariantShape};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CType {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    ArrInt,
    ArrFloat,
    ArrBool,
    ArrStr,
    ArrStruct(&'static str),
    ArrEnum(&'static str),
    /// Array whose element is itself an array (or another nested/reference value).
    ArrNested(&'static CType),
    /// Built-in string-keyed map with a statically known value type.
    Map(&'static CType),
    /// User-defined struct type; carries the source name (interned for the
    /// lifetime of the compiler process).
    Struct(&'static str),
    /// User-defined enum type (tag + payload slots).
    Enum(&'static str),
    /// Immutable tuple value. Elements are stored in a GC-managed RamTuple;
    /// the slice is leaked so CType can stay Copy.
    Tuple(&'static [CType]),
    /// First-class function value: parameters and return type, both leaked so
    /// CType can stay Copy. At runtime this is a GC-managed RamClosure pointer.
    Func(&'static [CType], &'static CType),
}

fn func_ct(params: Vec<CType>, ret: CType) -> CType {
    CType::Func(
        Box::leak(params.into_boxed_slice()),
        Box::leak(Box::new(ret)),
    )
}

fn struct_tag(name: &str) -> CType {
    CType::Struct(Box::leak(name.to_string().into_boxed_str()))
}

fn struct_print_fn(name: &str) -> String {
    format!("ram_print_s_{}", mangle(name))
}

fn struct_eq_fn(name: &str) -> String {
    format!("ram_eq_s_{}", mangle(name))
}

fn enum_tag(name: &str) -> CType {
    CType::Enum(Box::leak(name.to_string().into_boxed_str()))
}

fn enum_print_fn(name: &str) -> String {
    format!("ram_print_e_{}", mangle(name))
}

fn enum_eq_fn(name: &str) -> String {
    format!("ram_eq_e_{}", mangle(name))
}

fn enum_arr_index_fn(name: &str) -> String {
    format!("ram_arr_index_e_{}", mangle(name))
}

fn enum_arr_print_fn(name: &str) -> String {
    format!("ram_print_arr_e_{}", mangle(name))
}

fn ctype_field_kind(t: CType) -> FieldKind {
    match t {
        CType::Int => FieldKind::Int,
        CType::Float => FieldKind::Float,
        CType::Bool => FieldKind::Bool,
        CType::Str => FieldKind::Str,
        _ => FieldKind::NonScalar,
    }
}

fn c_int_lit(n: i64) -> String {
    if n == i64::MIN {
        "((int64_t)(-9223372036854775807LL - 1))".to_string()
    } else {
        format!("((int64_t){}LL)", n)
    }
}

fn c_float_lit(f: f64) -> String {
    if f.is_nan() {
        "(0.0/0.0)".to_string()
    } else if f.is_infinite() {
        if f.is_sign_negative() {
            "(-1.0/0.0)".to_string()
        } else {
            "(1.0/0.0)".to_string()
        }
    } else {
        format!("({:?})", f)
    }
}

fn payload_literal_cond(ft: CType, fp: &PayloadPattern, slot: &str) -> Option<String> {
    match fp {
        PayloadPattern::Int(n) => Some(format!("({} == {})", decode_u64(ft, slot), c_int_lit(*n))),
        PayloadPattern::Float(f) => {
            Some(format!("({} == {})", decode_u64(ft, slot), c_float_lit(*f)))
        }
        PayloadPattern::Bool(b) => Some(format!(
            "({} == {})",
            decode_u64(ft, slot),
            if *b { "true" } else { "false" }
        )),
        PayloadPattern::Str(st) => Some(format!(
            "(strcmp({}, {}) == 0)",
            decode_u64(ft, slot),
            c_escape(st)
        )),
        PayloadPattern::Wildcard | PayloadPattern::Binding(_) => None,
    }
}

/// C lvalue/field reference for a struct field (fields are `f_<mangled>` so
/// source field names never collide with C keywords).
fn c_field(base: &str, field: &str) -> String {
    format!("{}.f_{}", base, mangle(field))
}

impl CType {
    fn c_name(self) -> String {
        match self {
            CType::Int => "int64_t".to_string(),
            CType::Float => "double".to_string(),
            CType::Bool => "bool".to_string(),
            CType::Str => "const char*".to_string(),
            CType::Unit => "void".to_string(),
            CType::ArrInt
            | CType::ArrFloat
            | CType::ArrBool
            | CType::ArrStr
            | CType::ArrStruct(_)
            | CType::ArrEnum(_)
            | CType::ArrNested(_) => "RamArr*".to_string(),
            CType::Map(_) => "RamMap*".to_string(),
            CType::Struct(n) => format!("RamS_{}", mangle(n)),
            CType::Enum(n) => format!("RamE_{}", mangle(n)),
            CType::Tuple(_) => "RamTuple*".to_string(),
            CType::Func(_, _) => "RamClosure*".to_string(),
        }
    }

    fn name(self) -> String {
        match self {
            CType::Int => "Int".to_string(),
            CType::Float => "Float".to_string(),
            CType::Bool => "Bool".to_string(),
            CType::Str => "Str".to_string(),
            CType::Unit => "Unit".to_string(),
            CType::ArrInt => "[Int]".to_string(),
            CType::ArrFloat => "[Float]".to_string(),
            CType::ArrBool => "[Bool]".to_string(),
            CType::ArrStr => "[Str]".to_string(),
            CType::ArrStruct(n) => format!("[{}]", n),
            CType::ArrEnum(n) => format!("[{}]", n),
            CType::ArrNested(inner) => format!("[{}]", inner.name()),
            CType::Map(inner) => format!("Map<{}>", inner.name()),
            CType::Struct(n) => n.to_string(),
            CType::Enum(n) => n.to_string(),
            CType::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(|t| t.name()).collect();
                if elems.len() == 1 {
                    format!("({},)", parts[0])
                } else {
                    format!("({})", parts.join(", "))
                }
            }
            CType::Func(params, ret) => {
                let ps = params
                    .iter()
                    .map(|t| t.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                if *ret == CType::Unit {
                    format!("fn({})", ps)
                } else {
                    format!("fn({}) -> {}", ps, ret.name())
                }
            }
        }
    }

    fn is_num(self) -> bool {
        matches!(self, CType::Int | CType::Float)
    }

    fn is_array(self) -> bool {
        matches!(
            self,
            CType::ArrInt
                | CType::ArrFloat
                | CType::ArrBool
                | CType::ArrStr
                | CType::ArrStruct(_)
                | CType::ArrEnum(_)
                | CType::ArrNested(_)
        )
    }

    /// Element type for array types.
    fn elem(self) -> Option<CType> {
        match self {
            CType::ArrInt => Some(CType::Int),
            CType::ArrFloat => Some(CType::Float),
            CType::ArrBool => Some(CType::Bool),
            CType::ArrStr => Some(CType::Str),
            CType::ArrStruct(n) => Some(CType::Struct(n)),
            CType::ArrEnum(n) => Some(CType::Enum(n)),
            CType::ArrNested(inner) => Some(*inner),
            _ => None,
        }
    }

    fn from_elem(e: CType) -> Option<CType> {
        match e {
            CType::Int => Some(CType::ArrInt),
            CType::Float => Some(CType::ArrFloat),
            CType::Bool => Some(CType::ArrBool),
            CType::Str => Some(CType::ArrStr),
            CType::Struct(n) => Some(CType::ArrStruct(n)),
            CType::Enum(n) => Some(CType::ArrEnum(n)),
            CType::ArrNested(_) => Some(CType::ArrNested(Box::leak(Box::new(e)))),
            CType::ArrInt
            | CType::ArrFloat
            | CType::ArrBool
            | CType::ArrStr
            | CType::ArrStruct(_)
            | CType::ArrEnum(_)
            | CType::Map(_)
            | CType::Tuple(_)
            | CType::Func(_, _) => Some(CType::ArrNested(Box::leak(Box::new(e)))),
            _ => None,
        }
    }

    fn default_value(self) -> String {
        match self {
            CType::Int => "((int64_t)0)".to_string(),
            CType::Float => "0.0".to_string(),
            CType::Bool => "false".to_string(),
            CType::Str => "\"\"".to_string(),
            CType::Unit => String::new(),
            CType::ArrInt
            | CType::ArrFloat
            | CType::ArrBool
            | CType::ArrStr
            | CType::ArrStruct(_)
            | CType::ArrEnum(_)
            | CType::ArrNested(_) => "((RamArr*)0)".to_string(),
            CType::Map(_) => "((RamMap*)0)".to_string(),
            CType::Struct(_) | CType::Enum(_) => format!("({}){{0}}", self.c_name()),
            CType::Tuple(_) => "((RamTuple*)0)".to_string(),
            CType::Func(_, _) => "((RamClosure*)0)".to_string(),
        }
    }
}

/// Convert an AST type into a backend type. `structs` only needs to contain the
/// declared struct names (its value type is irrelevant). Built-in `Option<T>`
/// and `Result<T, E>` are registered as concrete enum instances in `enums` on
/// demand, so their logical name (for example `Result<Int, Str>`) is also the
/// key used by typedefs, helpers and diagnostics.
fn to_ctype<K>(
    t: &Type,
    structs: &HashMap<String, K>,
    enums: &mut HashMap<String, EnumInfo>,
) -> Result<CType, String> {
    match t {
        Type::Int => Ok(CType::Int),
        Type::Float => Ok(CType::Float),
        Type::Bool => Ok(CType::Bool),
        Type::Str => Ok(CType::Str),
        Type::Unit => Ok(CType::Unit),
        Type::Array(inner) => {
            let inner_ct = to_ctype(inner, structs, enums)?;
            CType::from_elem(inner_ct).ok_or_else(|| {
                format!(
                    "arrays of {} are not supported in compiled mode yet",
                    inner_ct.name()
                )
            })
        }
        Type::Tuple(elems) => {
            let mut cts = Vec::with_capacity(elems.len());
            for e in elems {
                let ct = to_ctype(e, structs, enums)?;
                if ct == CType::Unit {
                    return Err("Unit cannot be a tuple element".to_string());
                }
                cts.push(ct);
            }
            Ok(CType::Tuple(Box::leak(cts.into_boxed_slice())))
        }
        Type::Struct(name) => {
            if structs.contains_key(name.as_str()) {
                Ok(struct_tag(name))
            } else if enums.contains_key(name.as_str()) {
                Ok(enum_tag(name))
            } else {
                Err(format!("unknown struct type `{}`", name))
            }
        }
        Type::Generic(name, args) => {
            let mut parts = Vec::new();
            for a in args {
                parts.push(a.key());
            }
            let key = format!("{}<{}>", name, parts.join(", "));
            if structs.contains_key(&key) || enums.contains_key(&key) {
                if enums.contains_key(&key) {
                    Ok(enum_tag(&key))
                } else {
                    Ok(struct_tag(&key))
                }
            } else {
                Err(format!("unknown generic type `{}`", t.display()))
            }
        }
        Type::Func(params, ret) => {
            let mut cps = Vec::with_capacity(params.len());
            for p in params {
                let cp = to_ctype(p, structs, enums)?;
                if cp == CType::Unit {
                    return Err("function parameter cannot have type Unit".to_string());
                }
                cps.push(cp);
            }
            let cr = to_ctype(ret, structs, enums)?;
            Ok(func_ct(cps, cr))
        }
        Type::Param(name) => Err(format!("unresolved generic type parameter `{}`", name)),
        Type::Option(inner) => {
            let it = to_ctype(inner, structs, enums)?;
            if it == CType::Unit {
                return Err(
                    "Option<Unit> is not supported (Unit cannot be stored in an enum)".to_string(),
                );
            }
            let name = t.key();
            if !enums.contains_key(&name) {
                enums.insert(
                    name.clone(),
                    EnumInfo {
                        variants: vec![
                            VariantInfo {
                                name: "Some".to_string(),
                                fields: vec![it],
                            },
                            VariantInfo {
                                name: "None".to_string(),
                                fields: vec![],
                            },
                        ],
                    },
                );
            }
            Ok(enum_tag(&name))
        }
        Type::Result(ok, err) => {
            let okt = to_ctype(ok, structs, enums)?;
            let errt = to_ctype(err, structs, enums)?;
            if okt == CType::Unit || errt == CType::Unit {
                return Err("Result payload types cannot be Unit".to_string());
            }
            let name = t.key();
            if !enums.contains_key(&name) {
                enums.insert(
                    name.clone(),
                    EnumInfo {
                        variants: vec![
                            VariantInfo {
                                name: "Ok".to_string(),
                                fields: vec![okt],
                            },
                            VariantInfo {
                                name: "Err".to_string(),
                                fields: vec![errt],
                            },
                        ],
                    },
                );
            }
            Ok(enum_tag(&name))
        }
        Type::Map(inner) => {
            let it = to_ctype(inner, structs, enums)?;
            if it == CType::Unit {
                return Err("Map<Unit> is not supported (map values cannot be Unit)".to_string());
            }
            Ok(CType::Map(Box::leak(Box::new(it))))
        }
    }
}

#[derive(Clone)]
struct Var {
    ty: CType,
    mutable: bool,
    /// For captured variables, a direct C expression reading the closure
    /// environment slot instead of a C local variable.
    c_expr: Option<String>,
}

impl Var {
    fn local(ty: CType, mutable: bool) -> Var {
        Var {
            ty,
            mutable,
            c_expr: None,
        }
    }
}

#[derive(Clone)]
struct FnInfo {
    params: Vec<(String, CType)>,
    ret: CType,
}

#[derive(Clone)]
struct StructInfo {
    fields: Vec<(String, CType)>,
}

#[derive(Clone)]
struct VariantInfo {
    name: String,
    fields: Vec<CType>,
}

#[derive(Clone)]
struct EnumInfo {
    variants: Vec<VariantInfo>,
}

const HEADER: &str = r#"/* Generated by the RAM compiler. Do not edit by hand. */
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <errno.h>
#include <setjmp.h>

/* ---- automatic memory management (conservative mark-sweep GC) ----
 * Generated RAM code never frees strings, arrays, struct copies or enum copies.
 * Every runtime allocation goes through the GC below. Roots are found by
 * conservatively scanning the C stack and saved registers; objects are scanned
 * for pointers into GC blocks. This is intentionally simple and portable, and
 * keeps value semantics unchanged. */
typedef struct RamGcBlock {
    size_t size;
    struct RamGcBlock* next;
    int mark;
} RamGcBlock;

#define RAM_GC_HDR ((sizeof(RamGcBlock) + 15u) & ~(size_t)15u)

static RamGcBlock* ram_gc_blocks = 0;
static size_t ram_gc_bytes = 0;
static size_t ram_gc_min_threshold = 8u * 1024u * 1024u;
static size_t ram_gc_threshold = 8u * 1024u * 1024u;
static char* ram_gc_stack_base = 0;
static int ram_gc_collecting = 0;
static int ram_gc_log = 0;

static void ram_fatal(const char* msg);

static void* ram_gc_payload(RamGcBlock* b) {
    return (char*)b + RAM_GC_HDR;
}

static RamGcBlock* ram_gc_header(void* p) {
    return (RamGcBlock*)((char*)p - RAM_GC_HDR);
}

static RamGcBlock* ram_gc_find(uintptr_t v) {
    for (RamGcBlock* b = ram_gc_blocks; b; b = b->next) {
        /* Count pointers to the header too. Optimized C can keep the header
         * address (returned by malloc) in a register and compute the payload
         * as header + RAM_GC_HDR after the collection point. */
        uintptr_t start = (uintptr_t)b;
        uintptr_t end = (uintptr_t)ram_gc_payload(b) + b->size;
        if (v >= start && v < end) return b;
    }
    return 0;
}

typedef struct {
    RamGcBlock** items;
    size_t len;
    size_t cap;
} RamGcWork;

static void ram_gc_work_push(RamGcWork* w, RamGcBlock* b) {
    if (w->len == w->cap) {
        size_t cap = w->cap ? w->cap * 2 : 128;
        RamGcBlock** items = (RamGcBlock**)realloc(w->items, cap * sizeof(RamGcBlock*));
        if (!items) ram_fatal("out of memory");
        w->items = items;
        w->cap = cap;
    }
    w->items[w->len++] = b;
}

static void ram_gc_mark_value(uintptr_t v, RamGcWork* w) {
    if (v < 4096) return;
    RamGcBlock* b = ram_gc_find(v);
    if (b && !b->mark) {
        b->mark = 1;
        ram_gc_work_push(w, b);
    }
}

static void ram_gc_scan_range(const void* p, size_t bytes, RamGcWork* w) {
    /* Start on a pointer-aligned boundary. Stack locals are aligned, so a
     * byte-by-byte start would split every pointer across two reads. */
    uintptr_t a = (uintptr_t)p & ~(uintptr_t)(sizeof(uintptr_t) - 1);
    uintptr_t end = (uintptr_t)p + bytes;
    while (a + sizeof(uintptr_t) <= end) {
        uintptr_t v = 0;
        memcpy(&v, (const void*)a, sizeof(uintptr_t));
        ram_gc_mark_value(v, w);
        a += sizeof(uintptr_t);
    }
}

static void ram_gc_collect(void) {
    if (ram_gc_collecting || !ram_gc_blocks) return;
    ram_gc_collecting = 1;
    if (ram_gc_log) fprintf(stderr, "gc: collecting, bytes=%zu\n", ram_gc_bytes);
    for (RamGcBlock* b = ram_gc_blocks; b; b = b->next) b->mark = 0;
    RamGcWork work = {0, 0, 0};
    jmp_buf regs;
    setjmp(regs);
    ram_gc_scan_range(&regs, sizeof(regs), &work);
    if (ram_gc_stack_base) {
        char here = 0;
        uintptr_t a = (uintptr_t)&here;
        uintptr_t z = (uintptr_t)ram_gc_stack_base;
        if (a > z) { uintptr_t t = a; a = z; z = t; }
        ram_gc_scan_range((const void*)a, (size_t)(z - a), &work);
    }
    while (work.len > 0) {
        RamGcBlock* b = work.items[--work.len];
        ram_gc_scan_range(ram_gc_payload(b), b->size, &work);
    }
    free(work.items);
    size_t live = 0;
    RamGcBlock** pp = &ram_gc_blocks;
    while (*pp) {
        RamGcBlock* b = *pp;
        if (!b->mark) {
            *pp = b->next;
            free(b);
        } else {
            b->mark = 0;
            live += b->size;
            pp = &b->next;
        }
    }
    ram_gc_bytes = live;
    if (ram_gc_log) fprintf(stderr, "gc: live=%zu\n", live);
    size_t next = live * 2;
    if (next < ram_gc_min_threshold) next = ram_gc_min_threshold;
    ram_gc_threshold = next;
    ram_gc_collecting = 0;
}

static void ram_gc_init(void* stack_base) {
    ram_gc_stack_base = (char*)stack_base;
    ram_gc_log = getenv("RAM_GC_LOG") != 0;
    char* t = getenv("RAM_GC_THRESHOLD");
    if (t && *t) {
        unsigned long long v = strtoull(t, 0, 10);
        if (v >= 256) ram_gc_min_threshold = (size_t)v;
    }
    ram_gc_threshold = ram_gc_min_threshold;
}

static void* ram_gc_alloc(size_t n) {
    if (!ram_gc_collecting && ram_gc_stack_base && ram_gc_bytes > ram_gc_threshold) {
        ram_gc_collect();
    }
    RamGcBlock* b = (RamGcBlock*)malloc(RAM_GC_HDR + n);
    if (!b) ram_fatal("out of memory");
    b->size = n;
    b->next = ram_gc_blocks;
    ram_gc_blocks = b;
    ram_gc_bytes += n;
    return ram_gc_payload(b);
}

static void* ram_gc_calloc(size_t n, size_t size) {
    if (size != 0 && n > SIZE_MAX / size) ram_fatal("out of memory");
    size_t total = n * size;
    void* p = ram_gc_alloc(total);
    memset(p, 0, total);
    return p;
}

static void* ram_gc_realloc(void* ptr, size_t size) {
    if (!ptr) return ram_gc_alloc(size);
    RamGcBlock* b = ram_gc_header(ptr);
    size_t old = b->size;
    void* p = ram_gc_alloc(size);
    memcpy(p, ptr, old < size ? old : size);
    return p;
}

static void ram_gc_free(void* ptr) {
    (void)ptr;
}

/* Route all runtime and generated allocations through the GC. */
#define malloc ram_gc_alloc
#define calloc ram_gc_calloc
#define realloc ram_gc_realloc
#define free ram_gc_free

/* Command-line arguments, initialized in main(). */
static int ram_argc = 0;
static char** ram_argv = 0;

static const char* ram_str_concat(const char* a, const char* b) {
    size_t la = strlen(a);
    size_t lb = strlen(b);
    char* r = (char*)malloc(la + lb + 1);
    if (!r) { fprintf(stderr, "runtime error: out of memory\n"); exit(1); }
    memcpy(r, a, la);
    memcpy(r + la, b, lb);
    r[la + lb] = '\0';
    return r;
}

/* Number of Unicode code points in a UTF-8 string (matches the interpreter). */
static int64_t ram_str_len(const char* s) {
    int64_t n = 0;
    for (const unsigned char* p = (const unsigned char*)s; *p; ++p) {
        if ((*p & 0xC0) != 0x80) n++;
    }
    return n;
}

static void ram_fatal(const char* msg) {
    fprintf(stderr, "runtime error: %s\n", msg);
    exit(1);
}

/* ---- I/O, argv and string/number conversion helpers ---- */
static const char* ram_i2s(int64_t v) {
    char buf[32];
    snprintf(buf, sizeof buf, "%lld", (long long)v);
    size_t n = strlen(buf);
    char* r = (char*)malloc(n + 1);
    if (!r) ram_fatal("out of memory");
    memcpy(r, buf, n + 1);
    return r;
}

static const char* ram_d2s(double d) {
    char buf[64];
    snprintf(buf, sizeof buf, "%.15g", d);
    size_t n = strlen(buf);
    char* r = (char*)malloc(n + 1);
    if (!r) ram_fatal("out of memory");
    memcpy(r, buf, n + 1);
    return r;
}

static int ram_is_space(char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

static int64_t ram_s2i(const char* s) {
    const char* p = s;
    while (ram_is_space(*p)) p++;
    errno = 0;
    char* end = 0;
    long long v = strtoll(p, &end, 10);
    int bad = (end == p) || (errno == ERANGE);
    if (!bad) {
        while (ram_is_space(*end)) end++;
        if (*end != '\0') bad = 1;
    }
    if (bad) {
        char msg[320];
        snprintf(msg, sizeof msg, "cannot convert `%.250s` to Int", s);
        ram_fatal(msg);
    }
    return (int64_t)v;
}

static double ram_s2f(const char* s) {
    const char* p = s;
    while (ram_is_space(*p)) p++;
    errno = 0;
    char* end = 0;
    double v = strtod(p, &end);
    int bad = (end == p);
    if (!bad) {
        while (ram_is_space(*end)) end++;
        if (*end != '\0') bad = 1;
    }
    if (bad) {
        char msg[320];
        snprintf(msg, sizeof msg, "cannot convert `%.250s` to Float", s);
        ram_fatal(msg);
    }
    return v;
}

static bool ram_is_i(const char* s) {
    const char* p = s;
    while (ram_is_space(*p)) p++;
    errno = 0;
    char* end = 0;
    (void)strtoll(p, &end, 10);
    if (end == p || errno == ERANGE) return false;
    while (ram_is_space(*end)) end++;
    return *end == '\0';
}

static bool ram_is_f(const char* s) {
    const char* p = s;
    while (ram_is_space(*p)) p++;
    errno = 0;
    char* end = 0;
    (void)strtod(p, &end);
    if (end == p) return false;
    while (ram_is_space(*end)) end++;
    return *end == '\0';
}

static const char* ram_read_all(void) {
    size_t cap = 256, len = 0;
    char* buf = (char*)malloc(cap);
    if (!buf) ram_fatal("out of memory");
    for (;;) {
        if (len + 1 >= cap) {
            cap *= 2;
            char* nb = (char*)realloc(buf, cap);
            if (!nb) ram_fatal("out of memory");
            buf = nb;
        }
        size_t n = fread(buf + len, 1, cap - len - 1, stdin);
        len += n;
        if (n == 0) break;
    }
    if (ferror(stdin)) ram_fatal("cannot read standard input");
    buf[len] = '\0';
    return buf;
}

static const char* ram_read_line(void) {
    size_t cap = 128, len = 0;
    char* buf = (char*)malloc(cap);
    if (!buf) ram_fatal("out of memory");
    int c;
    while ((c = fgetc(stdin)) != EOF) {
        if (c == '\n') break;
        if (len + 1 >= cap) {
            cap *= 2;
            char* nb = (char*)realloc(buf, cap);
            if (!nb) ram_fatal("out of memory");
            buf = nb;
        }
        buf[len++] = (char)c;
    }
    if (len > 0 && buf[len - 1] == '\r') len--;
    buf[len] = '\0';
    return buf;
}

static const char* ram_read_file(const char* path) {
    FILE* f = fopen(path, "rb");
    if (!f) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot read file `%s`", path);
        ram_fatal(msg);
    }
    size_t cap = 4096, len = 0;
    char* buf = (char*)malloc(cap);
    if (!buf) { fclose(f); ram_fatal("out of memory"); }
    for (;;) {
        if (len == cap) {
            cap *= 2;
            char* nb = (char*)realloc(buf, cap);
            if (!nb) { fclose(f); free(buf); ram_fatal("out of memory"); }
            buf = nb;
        }
        size_t n = fread(buf + len, 1, cap - len, f);
        len += n;
        if (n == 0) break;
    }
    if (ferror(f)) {
        fclose(f);
        free(buf);
        char msg[512];
        snprintf(msg, sizeof msg, "cannot read file `%s`", path);
        ram_fatal(msg);
    }
    fclose(f);
    buf[len] = '\0';
    return buf;
}

static void ram_write_file(const char* path, const char* text) {
    FILE* f = fopen(path, "wb");
    if (!f) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot write file `%s`", path);
        ram_fatal(msg);
    }
    size_t n = strlen(text);
    if (n > 0 && fwrite(text, 1, n, f) != n) {
        fclose(f);
        char msg[512];
        snprintf(msg, sizeof msg, "cannot write file `%s`", path);
        ram_fatal(msg);
    }
    if (fclose(f) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot write file `%s`", path);
        ram_fatal(msg);
    }
}

static bool ram_file_exists(const char* path) {
    FILE* f = fopen(path, "rb");
    if (!f) return false;
    fclose(f);
    return true;
}

static void ram_append_file(const char* path, const char* text) {
    FILE* f = fopen(path, "ab");
    if (!f) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot append to file `%s`", path);
        ram_fatal(msg);
    }
    size_t n = strlen(text);
    if (n > 0 && fwrite(text, 1, n, f) != n) {
        fclose(f);
        char msg[512];
        snprintf(msg, sizeof msg, "cannot append to file `%s`", path);
        ram_fatal(msg);
    }
    if (fclose(f) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot append to file `%s`", path);
        ram_fatal(msg);
    }
}

static void ram_remove_file(const char* path) {
    if (remove(path) != 0) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot remove file `%s`", path);
        ram_fatal(msg);
    }
}

static const char* ram_env(const char* name) {
    const char* v = getenv(name);
    return v ? v : "";
}

static bool ram_env_exists(const char* name) {
    return getenv(name) != NULL;
}

/* Byte offset of the idx-th code point; idx == count yields the end offset. */
static int64_t ram_utf8_off(const char* s, int64_t idx) {
    int64_t n = 0;
    const unsigned char* p = (const unsigned char*)s;
    while (*p) {
        if ((*p & 0xC0) != 0x80) {
            if (n == idx) return (int64_t)(p - (const unsigned char*)s);
            n++;
        }
        p++;
    }
    return (int64_t)(p - (const unsigned char*)s);
}

/* One-code-point substring `s[i]`, UTF-8 aware and bounds-checked. */
static const char* ram_str_at(const char* s, int64_t i) {
    int64_t len = ram_str_len(s);
    if (i < 0 || i >= len) {
        char msg[128];
        snprintf(msg, sizeof msg, "index out of bounds: index %lld, length %lld",
                 (long long)i, (long long)len);
        ram_fatal(msg);
    }
    int64_t a = ram_utf8_off(s, i);
    int64_t b = ram_utf8_off(s, i + 1);
    int64_t n = b - a;
    char* r = (char*)malloc((size_t)n + 1);
    if (!r) ram_fatal("out of memory");
    memcpy(r, s + a, (size_t)n);
    r[n] = '\0';
    return r;
}

static void ram_slice_check(int64_t start, int64_t end, int64_t len) {
    if (start < 0 || end < start || end > len) {
        char msg[160];
        snprintf(msg, sizeof msg, "slice range out of bounds: %lld..%lld, length %lld",
                 (long long)start, (long long)end, (long long)len);
        ram_fatal(msg);
    }
}

/* Half-open code-point slice `s[start..end]`. */
static const char* ram_str_slice(const char* s, int64_t start, int64_t end) {
    int64_t len = ram_str_len(s);
    ram_slice_check(start, end, len);
    int64_t a = ram_utf8_off(s, start);
    int64_t b = ram_utf8_off(s, end);
    int64_t n = b - a;
    char* r = (char*)malloc((size_t)n + 1);
    if (!r) ram_fatal("out of memory");
    memcpy(r, s + a, (size_t)n);
    r[n] = '\0';
    return r;
}

static const char* ram_ascii_upper(const char* s) {
    size_t n = strlen(s);
    char* r = (char*)malloc(n + 1);
    if (!r) ram_fatal("out of memory");
    for (size_t i = 0; i < n; i++) {
        char c = s[i];
        r[i] = (c >= 'a' && c <= 'z') ? (char)(c - 'a' + 'A') : c;
    }
    r[n] = '\0';
    return r;
}

static const char* ram_ascii_lower(const char* s) {
    size_t n = strlen(s);
    char* r = (char*)malloc(n + 1);
    if (!r) ram_fatal("out of memory");
    for (size_t i = 0; i < n; i++) {
        char c = s[i];
        r[i] = (c >= 'A' && c <= 'Z') ? (char)(c - 'A' + 'a') : c;
    }
    r[n] = '\0';
    return r;
}

/* ---- string helpers: trim, contains, replace, index_of ---- */
static const char* ram_str_dup_range(const char* p, size_t n) {
    char* r = (char*)malloc(n + 1);
    if (!r) ram_fatal("out of memory");
    memcpy(r, p, n);
    r[n] = '\0';
    return r;
}

static const char* ram_str_trim(const char* s) {
    const char* a = s;
    while (*a && ram_is_space(*a)) a++;
    const char* b = s + strlen(s);
    while (b > a && ram_is_space(b[-1])) b--;
    return ram_str_dup_range(a, (size_t)(b - a));
}

static const char* ram_str_trim_start(const char* s) {
    const char* a = s;
    while (*a && ram_is_space(*a)) a++;
    return ram_str_dup_range(a, strlen(a));
}

static const char* ram_str_trim_end(const char* s) {
    size_t n = strlen(s);
    while (n > 0 && ram_is_space(s[n - 1])) n--;
    return ram_str_dup_range(s, n);
}

static const char* ram_str_repeat(const char* s, int64_t n) {
    if (n < 0) {
        char msg[96];
        snprintf(msg, sizeof msg, "repeat count must be non-negative, got %lld", (long long)n);
        ram_fatal(msg);
    }
    size_t len = strlen(s);
    if (len != 0 && (uint64_t)n > (SIZE_MAX - 1) / len) ram_fatal("repeat result is too large");
    size_t total = len * (size_t)n;
    char* r = (char*)malloc(total + 1);
    if (!r) ram_fatal("out of memory");
    for (int64_t i = 0; i < n; i++) memcpy(r + (size_t)i * len, s, len);
    r[total] = '\0';
    return r;
}

static bool ram_str_contains(const char* s, const char* sub) {
    return strstr(s, sub) != NULL;
}

static bool ram_str_starts_with(const char* s, const char* prefix) {
    return strncmp(s, prefix, strlen(prefix)) == 0;
}

static bool ram_str_ends_with(const char* s, const char* suffix) {
    size_t slen = strlen(s), suflen = strlen(suffix);
    if (suflen > slen) return false;
    return memcmp(s + slen - suflen, suffix, suflen) == 0;
}

/* Code-point index of the first occurrence of `sub`, or -1. */
static int64_t ram_str_index_of(const char* s, const char* sub) {
    const char* hit = strstr(s, sub);
    if (!hit) return -1;
    int64_t idx = 0;
    const unsigned char* p = (const unsigned char*)s;
    const unsigned char* end = (const unsigned char*)hit;
    while (p < end) {
        if ((*p & 0xC0) != 0x80) idx++;
        p++;
    }
    return idx;
}

static const char* ram_str_replace(const char* s, const char* old, const char* neu) {
    size_t slen = strlen(s), olen = strlen(old), nlen = strlen(neu);
    if (olen == 0) {
        int64_t cps = ram_str_len(s);
        size_t total = slen + (size_t)(cps + 1) * nlen;
        char* r = (char*)malloc(total + 1);
        if (!r) ram_fatal("out of memory");
        size_t pos = 0;
        for (size_t i = 0; i < slen; ) {
            memcpy(r + pos, neu, nlen);
            pos += nlen;
            size_t j = i + 1;
            while (j < slen && ((unsigned char)s[j] & 0xC0) == 0x80) j++;
            memcpy(r + pos, s + i, j - i);
            pos += j - i;
            i = j;
        }
        memcpy(r + pos, neu, nlen);
        pos += nlen;
        r[pos] = '\0';
        return r;
    }
    size_t occ = 0;
    const char* p = s;
    while ((p = strstr(p, old)) != NULL) {
        occ++;
        p += olen;
    }
    size_t total = slen + occ * nlen - occ * olen;
    char* r = (char*)malloc(total + 1);
    if (!r) ram_fatal("out of memory");
    size_t pos = 0;
    p = s;
    for (size_t k = 0; k < occ; k++) {
        const char* hit = strstr(p, old);
        size_t seg = (size_t)(hit - p);
        memcpy(r + pos, p, seg);
        pos += seg;
        memcpy(r + pos, neu, nlen);
        pos += nlen;
        p = hit + olen;
    }
    size_t tail = strlen(p);
    memcpy(r + pos, p, tail);
    pos += tail;
    r[pos] = '\0';
    return r;
}

/* ---- string formatting: fmt(template, args...) ---- */
typedef struct { char* data; size_t len; size_t cap; } RamBuf;

static void ram_buf_init(RamBuf* b) {
    b->cap = 64;
    b->len = 0;
    b->data = (char*)malloc(b->cap);
    if (!b->data) ram_fatal("out of memory");
    b->data[0] = '\0';
}

static void ram_buf_add(RamBuf* b, const char* p, size_t n) {
    if (b->len + n + 1 > b->cap) {
        while (b->len + n + 1 > b->cap) b->cap *= 2;
        char* d = (char*)realloc(b->data, b->cap);
        if (!d) ram_fatal("out of memory");
        b->data = d;
    }
    memcpy(b->data + b->len, p, n);
    b->len += n;
    b->data[b->len] = '\0';
}

static void ram_buf_ch(RamBuf* b, char c) {
    ram_buf_add(b, &c, 1);
}

/* `{}` takes arguments in order, `{N}` picks argument N (0-based), and
   `{{` / `}}` are literal braces. Every supplied argument must be used. */
static const char* ram_fmt(const char* tmpl, int64_t n, const char** parts) {
    RamBuf b;
    ram_buf_init(&b);
    char* used = (char*)calloc((size_t)(n > 0 ? n : 1), 1);
    if (!used) ram_fatal("out of memory");
    int64_t next = 0;
    size_t i = 0, len = strlen(tmpl);
    while (i < len) {
        char c = tmpl[i];
        if (c == '{') {
            if (i + 1 < len && tmpl[i + 1] == '{') {
                ram_buf_ch(&b, '{');
                i += 2;
                continue;
            }
            size_t j = i + 1;
            int64_t idx = -1;
            if (j < len && tmpl[j] == '}') {
                idx = next++;
                j++;
            } else {
                size_t start = j;
                int64_t v = 0;
                while (j < len && tmpl[j] >= '0' && tmpl[j] <= '9') {
                    if (v <= n) v = v * 10 + (int64_t)(tmpl[j] - '0');
                    j++;
                }
                if (j > start && j < len && tmpl[j] == '}') {
                    idx = v;
                    j++;
                }
            }
            if (idx < 0) ram_fatal("invalid format placeholder in format string");
            if (idx >= n) ram_fatal("not enough arguments for format placeholder");
            ram_buf_add(&b, parts[idx], strlen(parts[idx]));
            used[idx] = 1;
            i = j;
        } else if (c == '}') {
            if (i + 1 < len && tmpl[i + 1] == '}') {
                ram_buf_ch(&b, '}');
                i += 2;
                continue;
            }
            ram_fatal("unmatched `}` in format string");
        } else {
            ram_buf_ch(&b, c);
            i++;
        }
    }
    for (int64_t k = 0; k < n; k++) {
        if (!used[k]) {
            char msg[96];
            snprintf(msg, sizeof msg, "format argument %lld is never used", (long long)(k + 1));
            ram_fatal(msg);
        }
    }
    free(used);
    return b.data;
}

static int64_t ram_div(int64_t a, int64_t b, int is_mod) {
    if (b == 0) ram_fatal(is_mod ? "remainder by zero" : "division by zero");
    return is_mod ? (a % b) : (a / b);
}

/* ---- dynamic arrays ---- */
typedef struct { uint64_t* data; int64_t len; int64_t cap; } RamArr;
typedef struct { int64_t len; uint64_t data[]; } RamTuple;
static RamTuple* ram_tuple_new(int64_t len) {
    if (len < 0) ram_fatal("invalid tuple length");
    RamTuple* t = (RamTuple*)malloc(sizeof(RamTuple) + (size_t)len * sizeof(uint64_t));
    if (!t) ram_fatal("out of memory");
    t->len = len;
    for (int64_t i = 0; i < len; i++) t->data[i] = 0;
    return t;
}
static uint64_t ram_tuple_get(RamTuple* t, int64_t i) {
    if (!t || i < 0 || i >= t->len) ram_fatal("tuple index out of range");
    return t->data[i];
}

/* ---- string-keyed maps (insertion order preserved) ---- */
typedef struct { const char* key; uint64_t val; } RamMapEntry;
typedef struct { RamMapEntry* data; int64_t len; int64_t cap; } RamMap;
static RamMap* ram_map_new(void) {
    RamMap* m = (RamMap*)malloc(sizeof(RamMap));
    if (!m) ram_fatal("out of memory");
    m->cap = 8;
    m->data = (RamMapEntry*)malloc((size_t)m->cap * sizeof(RamMapEntry));
    if (!m->data) ram_fatal("out of memory");
    m->len = 0;
    return m;
}
static void ram_map_reserve(RamMap* m, int64_t need) {
    if (need <= m->cap) return;
    int64_t cap = m->cap;
    while (cap < need) cap *= 2;
    RamMapEntry* d = (RamMapEntry*)realloc(m->data, (size_t)cap * sizeof(RamMapEntry));
    if (!d) ram_fatal("out of memory");
    m->data = d;
    m->cap = cap;
}
static int64_t ram_map_find(RamMap* m, const char* key) {
    if (!m) return -1;
    for (int64_t i = 0; i < m->len; i++) {
        if (strcmp(m->data[i].key, key) == 0) return i;
    }
    return -1;
}
static void ram_map_set(RamMap* m, const char* key, uint64_t val) {
    int64_t i = ram_map_find(m, key);
    if (i >= 0) { m->data[i].val = val; return; }
    ram_map_reserve(m, m->len + 1);
    m->data[m->len].key = key;
    m->data[m->len].val = val;
    m->len++;
}
static bool ram_map_lookup(RamMap* m, const char* key, uint64_t* out) {
    int64_t i = ram_map_find(m, key);
    if (i < 0) return false;
    if (out) *out = m->data[i].val;
    return true;
}
static bool ram_map_has(RamMap* m, const char* key) {
    return ram_map_find(m, key) >= 0;
}
static bool ram_map_remove(RamMap* m, const char* key, uint64_t* out) {
    int64_t i = ram_map_find(m, key);
    if (i < 0) return false;
    if (out) *out = m->data[i].val;
    for (int64_t j = i; j + 1 < m->len; j++) m->data[j] = m->data[j + 1];
    m->len--;
    return true;
}
static void ram_map_clear(RamMap* m) {
    if (m) m->len = 0;
}

static RamArr* ram_arr_new(int64_t cap) {
    RamArr* a = (RamArr*)malloc(sizeof(RamArr));
    if (!a) ram_fatal("out of memory");
    if (cap < 4) cap = 4;
    a->data = (uint64_t*)malloc((size_t)cap * sizeof(uint64_t));
    if (!a->data) ram_fatal("out of memory");
    a->len = 0;
    a->cap = cap;
    return a;
}

static void ram_arr_reserve(RamArr* a, int64_t need) {
    if (need <= a->cap) return;
    int64_t cap = a->cap;
    while (cap < need) cap *= 2;
    uint64_t* d = (uint64_t*)realloc(a->data, (size_t)cap * sizeof(uint64_t));
    if (!d) ram_fatal("out of memory");
    a->data = d;
    a->cap = cap;
}

static void ram_arr_push(RamArr* a, uint64_t v) {
    ram_arr_reserve(a, a->len + 1);
    a->data[a->len++] = v;
}

/* ---- first-class functions (closures) ----
 * A closure is a GC-managed object holding a uniform code pointer, an arity
 * and an optional GC-managed environment array. Each environment slot is a
 * uint64_t-encoded RAM value; conservative GC scans the array payload, so
 * captured strings, arrays, maps, structs and closures stay alive. */
typedef uint64_t (*RamClosureCode)(void* env, int64_t argc, uint64_t* argv);
typedef struct RamClosure {
    RamClosureCode code;
    uint64_t* env;
    int64_t arity;
} RamClosure;

static RamClosure* ram_closure_new(RamClosureCode code, uint64_t* env, int64_t arity) {
    RamClosure* c = (RamClosure*)malloc(sizeof(RamClosure));
    if (!c) ram_fatal("out of memory");
    c->code = code;
    c->env = env;
    c->arity = arity;
    return c;
}

static uint64_t ram_closure_call(RamClosure* c, int64_t argc, uint64_t* argv) {
    if (!c || !c->code) ram_fatal("called a null function value");
    if (argc != c->arity) ram_fatal("function value called with the wrong number of arguments");
    return c->code((void*)c->env, argc, argv);
}

/* ---- string helpers over arrays: split, join ---- */
static RamArr* ram_str_split(const char* s, const char* sep) {
    RamArr* out = ram_arr_new(4);
    size_t slen = strlen(s), seplen = strlen(sep);
    if (seplen == 0) {
        /* Empty separator: one element per Unicode code point. */
        for (size_t i = 0; i < slen; ) {
            size_t j = i + 1;
            while (j < slen && ((unsigned char)s[j] & 0xC0) == 0x80) j++;
            const char* piece = ram_str_dup_range(s + i, j - i);
            ram_arr_push(out, (uint64_t)(uintptr_t)piece);
            i = j;
        }
        return out;
    }
    const char* cur = s;
    for (;;) {
        const char* hit = strstr(cur, sep);
        if (!hit) {
            const char* piece = ram_str_dup_range(cur, strlen(cur));
            ram_arr_push(out, (uint64_t)(uintptr_t)piece);
            break;
        }
        const char* piece = ram_str_dup_range(cur, (size_t)(hit - cur));
        ram_arr_push(out, (uint64_t)(uintptr_t)piece);
        cur = hit + seplen;
    }
    return out;
}

static const char* ram_str_join(RamArr* a, const char* sep) {
    size_t seplen = strlen(sep);
    size_t total = 0;
    for (int64_t i = 0; i < a->len; i++) {
        const char* s = (const char*)(uintptr_t)a->data[i];
        total += strlen(s);
        if (i + 1 < a->len) total += seplen;
    }
    char* r = (char*)malloc(total + 1);
    if (!r) ram_fatal("out of memory");
    size_t pos = 0;
    for (int64_t i = 0; i < a->len; i++) {
        const char* s = (const char*)(uintptr_t)a->data[i];
        size_t n = strlen(s);
        memcpy(r + pos, s, n);
        pos += n;
        if (i + 1 < a->len) {
            memcpy(r + pos, sep, seplen);
            pos += seplen;
        }
    }
    r[pos] = '\0';
    return r;
}

static void ram_write_lines(const char* path, RamArr* a) {
    FILE* f = fopen(path, "wb");
    if (!f) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot write file `%s`", path);
        ram_fatal(msg);
    }
    int bad = 0;
    for (int64_t i = 0; i < a->len && !bad; i++) {
        const char* s = (const char*)(uintptr_t)a->data[i];
        size_t n = strlen(s);
        if (n > 0 && fwrite(s, 1, n, f) != n) bad = 1;
        else if (fputc('\n', f) == EOF) bad = 1;
    }
    if (fclose(f) != 0) bad = 1;
    if (bad) {
        char msg[512];
        snprintf(msg, sizeof msg, "cannot write file `%s`", path);
        ram_fatal(msg);
    }
}

static RamArr* ram_read_lines(const char* path) {
    const char* text = ram_read_file(path);
    RamArr* out = ram_arr_new(4);
    size_t len = strlen(text);
    size_t start = 0;
    for (size_t i = 0; i <= len; i++) {
        if (i == len || text[i] == '\n') {
            if (i == len && start == len) break;
            size_t end = i;
            if (end > start && text[end - 1] == '\r') end--;
            const char* piece = ram_str_dup_range(text + start, end - start);
            ram_arr_push(out, (uint64_t)(uintptr_t)piece);
            start = i + 1;
        }
    }
    return out;
}

static uint64_t ram_arr_get(RamArr* a, int64_t i) {
    if (i < 0 || i >= a->len) ram_fatal("index out of bounds");
    return a->data[i];
}

static void ram_arr_set(RamArr* a, int64_t i, uint64_t v) {
    if (i < 0 || i >= a->len) ram_fatal("index out of bounds");
    a->data[i] = v;
}

static uint64_t ram_arr_pop(RamArr* a) {
    if (a->len <= 0) ram_fatal("pop from empty array");
    return a->data[--a->len];
}

/* ---- array search: index_of / contains ---- */
static int64_t ram_arr_index_i(RamArr* a, int64_t v) {
    for (int64_t i = 0; i < a->len; i++) {
        if ((int64_t)a->data[i] == v) return i;
    }
    return -1;
}

static int64_t ram_arr_index_d(RamArr* a, double v) {
    for (int64_t i = 0; i < a->len; i++) {
        double x;
        memcpy(&x, &a->data[i], sizeof x);
        if (x == v) return i;
    }
    return -1;
}

static int64_t ram_arr_index_b(RamArr* a, bool v) {
    for (int64_t i = 0; i < a->len; i++) {
        if ((a->data[i] != 0) == v) return i;
    }
    return -1;
}

static int64_t ram_arr_index_s(RamArr* a, const char* v) {
    for (int64_t i = 0; i < a->len; i++) {
        const char* x = (const char*)(uintptr_t)a->data[i];
        if (strcmp(x, v) == 0) return i;
    }
    return -1;
}

/* ---- array helpers: sort (new array), reverse (new array) ---- */
static RamArr* ram_arr_copy(RamArr* a) {
    RamArr* r = ram_arr_new(a->len);
    for (int64_t i = 0; i < a->len; i++) ram_arr_push(r, a->data[i]);
    return r;
}

static int ram_cmp_i(const void* pa, const void* pb) {
    int64_t x = (int64_t)(*(const uint64_t*)pa);
    int64_t y = (int64_t)(*(const uint64_t*)pb);
    return (x > y) - (x < y);
}

static int ram_cmp_d(const void* pa, const void* pb) {
    double x, y;
    memcpy(&x, pa, sizeof x);
    memcpy(&y, pb, sizeof y);
    int nx = isnan(x), ny = isnan(y);
    if (nx || ny) return nx - ny;
    return (x > y) - (x < y);
}

static int ram_cmp_s(const void* pa, const void* pb) {
    const char* x = (const char*)(uintptr_t)(*(const uint64_t*)pa);
    const char* y = (const char*)(uintptr_t)(*(const uint64_t*)pb);
    return strcmp(x, y);
}

static RamArr* ram_arr_sort(RamArr* a, int kind) {
    RamArr* r = ram_arr_copy(a);
    if (r->len > 1) {
        if (kind == 0) qsort(r->data, (size_t)r->len, sizeof(uint64_t), ram_cmp_i);
        else if (kind == 1) qsort(r->data, (size_t)r->len, sizeof(uint64_t), ram_cmp_d);
        else qsort(r->data, (size_t)r->len, sizeof(uint64_t), ram_cmp_s);
    }
    return r;
}

static RamArr* ram_arr_reverse(RamArr* a) {
    RamArr* r = ram_arr_new(a->len);
    for (int64_t i = a->len - 1; i >= 0; i--) ram_arr_push(r, a->data[i]);
    return r;
}

static uint64_t ram_f2u(double d) { uint64_t u; memcpy(&u, &d, sizeof u); return u; }
static double ram_u2f(uint64_t u) { double d; memcpy(&d, &u, sizeof d); return d; }

static void ram_print_arr_i(RamArr* a) {
    printf("[");
    for (int64_t i = 0; i < a->len; i++) {
        if (i) printf(", ");
        printf("%lld", (long long)(int64_t)a->data[i]);
    }
    printf("]");
}
static void ram_print_arr_f(RamArr* a) {
    printf("[");
    for (int64_t i = 0; i < a->len; i++) {
        if (i) printf(", ");
        printf("%.15g", ram_u2f(a->data[i]));
    }
    printf("]");
}
static void ram_print_arr_b(RamArr* a) {
    printf("[");
    for (int64_t i = 0; i < a->len; i++) {
        if (i) printf(", ");
        printf("%s", a->data[i] ? "true" : "false");
    }
    printf("]");
}
static void ram_print_arr_s(RamArr* a) {
    printf("[");
    for (int64_t i = 0; i < a->len; i++) {
        if (i) printf(", ");
        printf("%s", (const char*)(uintptr_t)a->data[i]);
    }
    printf("]");
}

"#;

/// Encode a typed value into a 64-bit array slot. Struct elements are stored as
/// a heap-allocated copy so arrays keep value semantics (reads and writes copy).
fn store_u64(ty: CType, code: &str) -> String {
    match ty {
        CType::Int => format!("((uint64_t)(int64_t)({}))", code),
        CType::Float => format!("ram_f2u({})", code),
        CType::Bool => format!("((uint64_t)(({}) ? 1 : 0))", code),
        CType::Str => format!("((uint64_t)(uintptr_t)({}))", code),
        CType::Struct(n) => {
            let tag = struct_tag(n).c_name();
            format!(
                "(({{ {}* __ram_sp = ({}*)malloc(sizeof({})); if (!__ram_sp) ram_fatal(\"out of memory\"); *__ram_sp = ({}); (uint64_t)(uintptr_t)__ram_sp; }}))",
                tag, tag, tag, code
            )
        }
        CType::Enum(n) => {
            let tag = enum_tag(n).c_name();
            format!(
                "(({{ {}* __ram_ep = ({}*)malloc(sizeof({})); if (!__ram_ep) ram_fatal(\"out of memory\"); *__ram_ep = ({}); (uint64_t)(uintptr_t)__ram_ep; }}))",
                tag, tag, tag, code
            )
        }
        CType::ArrInt
        | CType::ArrFloat
        | CType::ArrBool
        | CType::ArrStr
        | CType::ArrStruct(_)
        | CType::ArrEnum(_)
        | CType::ArrNested(_)
        | CType::Map(_)
        | CType::Tuple(_)
        | CType::Func(_, _) => format!("((uint64_t)(uintptr_t)({}))", code),
        _ => unreachable!("store_u64 called with non-element type"),
    }
}

/// Decode a raw 64-bit array slot into a value of type `ty`.
fn decode_u64(ty: CType, raw: &str) -> String {
    match ty {
        CType::Int => format!("((int64_t)({}))", raw),
        CType::Float => format!("ram_u2f({})", raw),
        CType::Bool => format!("(({}) != 0)", raw),
        CType::Str => format!("((const char*)(uintptr_t)({}))", raw),
        CType::Struct(n) => format!("(*(({}*)(uintptr_t)({})))", struct_tag(n).c_name(), raw),
        CType::Enum(n) => format!("(*(({}*)(uintptr_t)({})))", enum_tag(n).c_name(), raw),
        CType::ArrInt
        | CType::ArrFloat
        | CType::ArrBool
        | CType::ArrStr
        | CType::ArrStruct(_)
        | CType::ArrEnum(_)
        | CType::ArrNested(_) => format!("((RamArr*)(uintptr_t)({}))", raw),
        CType::Map(_) => format!("((RamMap*)(uintptr_t)({}))", raw),
        CType::Tuple(_) => format!("((RamTuple*)(uintptr_t)({}))", raw),
        CType::Func(_, _) => format!("((RamClosure*)(uintptr_t)({}))", raw),
        _ => unreachable!("decode_u64 called with non-element type"),
    }
}

/// Decode an element from a bounds-checked array slot.
fn load_from(ty: CType, arr_expr: &str, idx_expr: &str) -> String {
    decode_u64(ty, &format!("ram_arr_get({}, {})", arr_expr, idx_expr))
}

/// Context for turning AST types into concrete C types. Generic user-defined
/// structs and enums are monomorphized on demand: each concrete argument list
/// gets its own entry in `structs` / `enums`, keyed by `Name<Arg1, Arg2>`.
struct TypeCtx<'a> {
    structs: &'a mut HashMap<String, StructInfo>,
    struct_order: &'a mut Vec<String>,
    enums: &'a mut HashMap<String, EnumInfo>,
    generic_structs: &'a HashMap<String, StructDef>,
    generic_enums: &'a HashMap<String, EnumDef>,
    origins: &'a mut HashMap<String, Type>,
    stack: &'a mut Vec<String>,
}

impl<'a> TypeCtx<'a> {
    fn resolve(&mut self, t: &Type) -> Result<Type, String> {
        Ok(match t {
            Type::Int | Type::Float | Type::Bool | Type::Str | Type::Unit => t.clone(),
            Type::Struct(name) => Type::Struct(name.clone()),
            Type::Param(name) => Type::Param(name.clone()),
            Type::Array(inner) => Type::Array(Box::new(self.resolve(inner)?)),
            Type::Tuple(elems) => Type::Tuple(
                elems
                    .iter()
                    .map(|e| self.resolve(e))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Type::Option(inner) => Type::Option(Box::new(self.resolve(inner)?)),
            Type::Result(ok, err) => {
                Type::Result(Box::new(self.resolve(ok)?), Box::new(self.resolve(err)?))
            }
            Type::Map(inner) => Type::Map(Box::new(self.resolve(inner)?)),
            Type::Func(params, ret) => Type::Func(
                params
                    .iter()
                    .map(|p| self.resolve(p))
                    .collect::<Result<Vec<_>, _>>()?,
                Box::new(self.resolve(ret)?),
            ),
            Type::Generic(base, args) => {
                let mut resolved = Vec::with_capacity(args.len());
                for a in args {
                    resolved.push(self.resolve(a)?);
                }
                let key = generic_key(base, &resolved);
                self.origins
                    .entry(key.clone())
                    .or_insert_with(|| Type::Generic(base.clone(), resolved.clone()));
                if self.generic_structs.contains_key(base) {
                    self.instantiate_struct(base, &resolved)?;
                    Type::Struct(key)
                } else if self.generic_enums.contains_key(base) {
                    self.instantiate_enum(base, &resolved)?;
                    Type::Struct(key)
                } else {
                    return Err(format!("unknown generic type `{}`", t.display()));
                }
            }
        })
    }

    fn instantiate_struct(&mut self, base: &str, args: &[Type]) -> Result<(), String> {
        let sd = self.generic_structs[base].clone();
        if sd.type_params.len() != args.len() {
            return Err(format!(
                "{}: generic struct `{}` expects {} type argument(s), got {}",
                sd.line,
                strip_module_prefixes(base),
                sd.type_params.len(),
                args.len()
            ));
        }
        let key = generic_key(base, args);
        if self.structs.contains_key(&key) {
            return Ok(());
        }
        if self.stack.iter().any(|k| k == &key) {
            return Err(format!(
                "recursive struct types are not supported (involving `{}`); use an enum or Option for indirection",
                display_source_name(base)
            ));
        }
        let map: HashMap<String, Type> = sd
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        self.stack.push(key.clone());
        let mut fields = Vec::new();
        for (fname, fty) in &sd.fields {
            let subst = subst_type(fty, &map);
            let resolved = self.resolve(&subst).map_err(|e| {
                format!(
                    "{}: struct `{}`, field `{}`: {}",
                    sd.line,
                    strip_module_prefixes(base),
                    fname,
                    e
                )
            })?;
            if matches!(resolved, Type::Unit) {
                return Err(format!(
                    "{}: field `{}` of struct `{}` cannot have type Unit",
                    sd.line,
                    fname,
                    strip_module_prefixes(base)
                ));
            }
            let ct = to_ctype(&resolved, self.structs, self.enums).map_err(|e| {
                format!(
                    "{}: struct `{}`, field `{}`: {}",
                    sd.line,
                    strip_module_prefixes(base),
                    fname,
                    e
                )
            })?;
            fields.push((fname.clone(), ct));
        }
        self.stack.pop();
        self.structs.insert(key.clone(), StructInfo { fields });
        if !self.struct_order.iter().any(|k| k == &key) {
            self.struct_order.push(key);
        }
        Ok(())
    }

    fn instantiate_enum(&mut self, base: &str, args: &[Type]) -> Result<(), String> {
        let ed = self.generic_enums[base].clone();
        if ed.type_params.len() != args.len() {
            return Err(format!(
                "{}: generic enum `{}` expects {} type argument(s), got {}",
                ed.line,
                strip_module_prefixes(base),
                ed.type_params.len(),
                args.len()
            ));
        }
        let key = generic_key(base, args);
        if self.enums.contains_key(&key) {
            return Ok(());
        }
        let map: HashMap<String, Type> = ed
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        // Insert a placeholder first so a recursive enum such as List<T> can
        // mention itself inside a payload (payloads are heap-boxed in slots).
        self.enums.insert(
            key.clone(),
            EnumInfo {
                variants: Vec::new(),
            },
        );
        let mut variants = Vec::new();
        for v in &ed.variants {
            let mut fields = Vec::new();
            for fty in &v.fields {
                let subst = subst_type(fty, &map);
                let resolved = self.resolve(&subst).map_err(|e| {
                    format!(
                        "{}: enum `{}`, variant `{}`: {}",
                        v.line,
                        strip_module_prefixes(base),
                        v.name,
                        e
                    )
                })?;
                if matches!(resolved, Type::Unit) {
                    return Err(format!(
                        "{}: enum `{}`, variant `{}`: payload field cannot have type Unit",
                        v.line,
                        strip_module_prefixes(base),
                        v.name
                    ));
                }
                let ct = to_ctype(&resolved, self.structs, self.enums).map_err(|e| {
                    format!(
                        "{}: enum `{}`, variant `{}`: {}",
                        v.line,
                        strip_module_prefixes(base),
                        v.name,
                        e
                    )
                })?;
                fields.push(ct);
            }
            variants.push(VariantInfo {
                name: v.name.clone(),
                fields,
            });
        }
        self.enums.insert(key, EnumInfo { variants });
        Ok(())
    }
}

fn generic_key(base: &str, args: &[Type]) -> String {
    format!(
        "{}<{}>",
        base,
        args.iter().map(|a| a.key()).collect::<Vec<_>>().join(", ")
    )
}

pub fn generate(prog: &[Stmt]) -> Result<String, String> {
    // ---- collect top-level declarations ----
    let mut raw_enums: HashMap<String, &EnumDef> = HashMap::new();
    let mut generic_enums: HashMap<String, EnumDef> = HashMap::new();
    let mut all_enum_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for s in prog {
        if let Stmt::EnumDef(ed) = s {
            if ed.name == "Option" || ed.name == "Result" || ed.name == "Map" {
                return Err(format!(
                    "{}: `{}` is reserved for the built-in enum",
                    ed.line, ed.name
                ));
            }
            if !all_enum_names.insert(ed.name.clone()) {
                return Err(format!("{}: duplicate enum `{}`", ed.line, ed.name));
            }
            if ed.type_params.is_empty() {
                raw_enums.insert(ed.name.clone(), ed);
            } else {
                generic_enums.insert(ed.name.clone(), ed.clone());
            }
        }
    }
    let mut raw: HashMap<String, &StructDef> = HashMap::new();
    let mut generic_structs: HashMap<String, StructDef> = HashMap::new();
    let mut all_struct_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for s in prog {
        if let Stmt::StructDef(sd) = s {
            if sd.name == "Option" || sd.name == "Result" || sd.name == "Map" {
                return Err(format!(
                    "{}: `{}` is reserved for the built-in type",
                    sd.line, sd.name
                ));
            }
            if !all_struct_names.insert(sd.name.clone()) {
                return Err(format!("{}: duplicate struct `{}`", sd.line, sd.name));
            }
            if sd.type_params.is_empty() {
                raw.insert(sd.name.clone(), sd);
            } else {
                generic_structs.insert(sd.name.clone(), sd.clone());
            }
        }
    }
    for name in all_struct_names.intersection(&all_enum_names) {
        let line = raw_enums
            .get(name)
            .map(|e| e.line)
            .or_else(|| generic_enums.get(name).map(|e| e.line))
            .unwrap_or(0);
        return Err(format!(
            "{}: `{}` is defined as both a struct and an enum",
            line,
            strip_module_prefixes(name)
        ));
    }

    // --- lightweight validation of generic templates (full field checking
    // happens for every concrete instantiation) ---
    for sd in generic_structs.values() {
        if sd.fields.is_empty() {
            return Err(format!(
                "{}: struct `{}` must have at least one field",
                sd.line,
                strip_module_prefixes(&sd.name)
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for (fname, fty) in &sd.fields {
            if !seen.insert(fname.as_str()) {
                return Err(format!(
                    "{}: duplicate field `{}` in struct `{}`",
                    sd.line,
                    fname,
                    strip_module_prefixes(&sd.name)
                ));
            }
            if matches!(fty, Type::Unit) {
                return Err(format!(
                    "{}: field `{}` of struct `{}` cannot have type Unit",
                    sd.line,
                    fname,
                    strip_module_prefixes(&sd.name)
                ));
            }
        }
    }
    for ed in generic_enums.values() {
        if ed.variants.is_empty() {
            return Err(format!(
                "{}: enum `{}` must have at least one variant",
                ed.line,
                strip_module_prefixes(&ed.name)
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for v in &ed.variants {
            if !seen.insert(v.name.as_str()) {
                return Err(format!(
                    "{}: duplicate variant `{}` in enum `{}`",
                    v.line,
                    v.name,
                    strip_module_prefixes(&ed.name)
                ));
            }
            for fty in &v.fields {
                if matches!(fty, Type::Unit) {
                    return Err(format!(
                        "{}: enum `{}`, variant `{}`: payload field cannot have type Unit",
                        v.line,
                        strip_module_prefixes(&ed.name),
                        v.name
                    ));
                }
            }
        }
    }

    // Placeholders let mutually-referencing non-generic declarations resolve.
    let mut structs: HashMap<String, StructInfo> = raw
        .keys()
        .map(|n| (n.clone(), StructInfo { fields: Vec::new() }))
        .collect();
    let mut enum_registry: HashMap<String, EnumInfo> = raw_enums
        .keys()
        .map(|n| {
            (
                n.clone(),
                EnumInfo {
                    variants: Vec::new(),
                },
            )
        })
        .collect();
    let mut origins: HashMap<String, Type> = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut struct_order: Vec<String> = Vec::new();

    // ---- validate user enums and convert payload types ----
    let mut enum_names: Vec<String> = raw_enums.keys().cloned().collect();
    enum_names.sort();
    {
        let mut ctx = TypeCtx {
            structs: &mut structs,
            struct_order: &mut struct_order,
            enums: &mut enum_registry,
            generic_structs: &generic_structs,
            generic_enums: &generic_enums,
            origins: &mut origins,
            stack: &mut stack,
        };
        for name in &enum_names {
            let ed = raw_enums[name];
            if ed.variants.is_empty() {
                return Err(format!(
                    "{}: enum `{}` must have at least one variant",
                    ed.line,
                    strip_module_prefixes(name)
                ));
            }
            let mut seen = std::collections::HashSet::new();
            let mut variants = Vec::new();
            for v in &ed.variants {
                if !seen.insert(v.name.as_str()) {
                    return Err(format!(
                        "{}: duplicate variant `{}` in enum `{}`",
                        v.line,
                        v.name,
                        strip_module_prefixes(name)
                    ));
                }
                let mut fields = Vec::new();
                for fty in &v.fields {
                    let resolved = ctx.resolve(fty).map_err(|e| {
                        format!(
                            "{}: enum `{}`, variant `{}`: {}",
                            v.line,
                            strip_module_prefixes(name),
                            v.name,
                            e
                        )
                    })?;
                    if matches!(resolved, Type::Unit) {
                        return Err(format!(
                            "{}: enum `{}`, variant `{}`: payload field cannot have type Unit",
                            v.line,
                            strip_module_prefixes(name),
                            v.name
                        ));
                    }
                    let ct = to_ctype(&resolved, ctx.structs, ctx.enums).map_err(|e| {
                        format!(
                            "{}: enum `{}`, variant `{}`: {}",
                            v.line,
                            strip_module_prefixes(name),
                            v.name,
                            e
                        )
                    })?;
                    fields.push(ct);
                }
                variants.push(VariantInfo {
                    name: v.name.clone(),
                    fields,
                });
            }
            ctx.enums.insert(name.clone(), EnumInfo { variants });
        }

        // ---- validate non-generic structs and convert field types ----
        let mut snames: Vec<String> = raw.keys().cloned().collect();
        snames.sort();
        for name in &snames {
            let sd = raw[name];
            if sd.fields.is_empty() {
                return Err(format!(
                    "{}: struct `{}` must have at least one field",
                    sd.line,
                    strip_module_prefixes(name)
                ));
            }
            let mut seen = std::collections::HashSet::new();
            let mut fields = Vec::new();
            for (fname, fty) in &sd.fields {
                if !seen.insert(fname.as_str()) {
                    return Err(format!(
                        "{}: duplicate field `{}` in struct `{}`",
                        sd.line,
                        fname,
                        strip_module_prefixes(name)
                    ));
                }
                let resolved = ctx.resolve(fty).map_err(|e| {
                    format!(
                        "{}: struct `{}`, field `{}`: {}",
                        sd.line,
                        strip_module_prefixes(name),
                        fname,
                        e
                    )
                })?;
                if matches!(resolved, Type::Unit) {
                    return Err(format!(
                        "{}: field `{}` of struct `{}` cannot have type Unit",
                        sd.line,
                        fname,
                        strip_module_prefixes(name)
                    ));
                }
                let ct = to_ctype(&resolved, ctx.structs, ctx.enums).map_err(|e| {
                    format!(
                        "{}: struct `{}`, field `{}`: {}",
                        sd.line,
                        strip_module_prefixes(name),
                        fname,
                        e
                    )
                })?;
                fields.push((fname.clone(), ct));
            }
            ctx.structs.insert(name.clone(), StructInfo { fields });
        }
    }

    // Dependency order: structs nested by value must be typedef'd first.
    fn visit_struct(
        name: &str,
        structs: &HashMap<String, StructInfo>,
        state: &mut HashMap<String, u8>,
        order: &mut Vec<String>,
    ) -> Result<(), String> {
        match state.get(name).copied().unwrap_or(0) {
            1 => {
                return Err(format!(
                    "recursive struct types are not supported (involving `{}`)",
                    strip_module_prefixes(name)
                ))
            }
            2 => return Ok(()),
            _ => {}
        }
        state.insert(name.to_string(), 1);
        let info = &structs[name];
        for (_, ft) in &info.fields {
            if let CType::Struct(dep) = ft {
                visit_struct(dep, structs, state, order)?;
            }
        }
        state.insert(name.to_string(), 2);
        order.push(name.to_string());
        Ok(())
    }
    let mut all_structs: Vec<String> = structs.keys().cloned().collect();
    all_structs.sort();
    let mut order2: Vec<String> = Vec::new();
    let mut state: HashMap<String, u8> = HashMap::new();
    for n in &all_structs {
        visit_struct(n, &structs, &mut state, &mut order2)?;
    }
    struct_order = order2;

    // ---- collect function signatures ----
    // Generic functions are kept as AST templates and monomorphized on demand.
    let mut fns: HashMap<String, FnInfo> = HashMap::new();
    let mut generic_fns: HashMap<String, FnDef> = HashMap::new();
    let mut seen_fns: std::collections::HashSet<String> = std::collections::HashSet::new();
    {
        let mut ctx = TypeCtx {
            structs: &mut structs,
            struct_order: &mut struct_order,
            enums: &mut enum_registry,
            generic_structs: &generic_structs,
            generic_enums: &generic_enums,
            origins: &mut origins,
            stack: &mut stack,
        };
        for s in prog {
            if let Stmt::Fn(f) = s {
                if !seen_fns.insert(f.name.clone()) {
                    return Err(format!(
                        "{}: duplicate function `{}`",
                        f.line,
                        strip_module_prefixes(&f.name)
                    ));
                }
                if !f.type_params.is_empty() {
                    for p in &f.params {
                        if p.ty.is_none() {
                            return Err(format!(
                                "{}: parameter `{}` of generic function `{}` needs a type annotation",
                                f.line,
                                p.name,
                                strip_module_prefixes(&f.name)
                            ));
                        }
                    }
                    generic_fns.insert(f.name.clone(), f.clone());
                    continue;
                }
                let mut params = Vec::new();
                for p in &f.params {
                    let ty = match &p.ty {
                        Some(t) => {
                            let resolved = ctx.resolve(t)?;
                            to_ctype(&resolved, ctx.structs, ctx.enums)?
                        }
                        None => {
                            return Err(format!(
                                "{}: parameter `{}` of function `{}` needs a type annotation in compiled mode (e.g. `{}: Int` or `{}: purnanka`)",
                                f.line, p.name, f.name, p.name, p.name
                            ))
                        }
                    };
                    params.push((p.name.clone(), ty));
                }
                let ret = match &f.ret {
                    Some(t) => {
                        let resolved = ctx.resolve(t)?;
                        to_ctype(&resolved, ctx.structs, ctx.enums)?
                    }
                    None => CType::Unit,
                };
                fns.insert(f.name.clone(), FnInfo { params, ret });
            }
        }
    }
    let mut cg = Cg {
        fns,
        generic_fns,
        pending_instances: Vec::new(),
        pending_wrappers: Vec::new(),
        pending_lambdas: Vec::new(),
        named_wrappers: std::collections::HashSet::new(),
        generated_instances: std::collections::HashSet::new(),
        structs,
        struct_order,
        enums: enum_registry,
        generic_structs,
        generic_enums,
        origins,
        scopes: Vec::new(),
        loop_stack: Vec::new(),
        fn_ret: None,
        tmp: 0,
    };
    cg.gen_program(prog)
}

struct Cg {
    /// Non-generic functions by source name, plus monomorphized generic
    /// instances keyed by their unique C function key.
    fns: HashMap<String, FnInfo>,
    generic_fns: HashMap<String, FnDef>,
    /// Generic instances discovered during emission and emitted afterwards.
    pending_instances: Vec<(String, FnDef)>,
    /// Uniform-ABI wrappers for named functions used as values.
    pending_wrappers: Vec<String>,
    /// Anonymous function implementations and their uniform-ABI wrappers.
    pending_lambdas: Vec<String>,
    named_wrappers: std::collections::HashSet<String>,
    generated_instances: std::collections::HashSet<String>,
    structs: HashMap<String, StructInfo>,
    struct_order: Vec<String>,
    /// User enums plus concrete built-in `Option<T>` / `Result<T, E>` instances
    /// and monomorphized generic enum instances.
    enums: HashMap<String, EnumInfo>,
    generic_structs: HashMap<String, StructDef>,
    generic_enums: HashMap<String, EnumDef>,
    /// Maps each concrete `Name<Args>` key back to its AST generic type so
    /// generic-function inference can recover the type arguments.
    origins: HashMap<String, Type>,
    scopes: Vec<HashMap<String, Var>>,
    loop_stack: Vec<LoopCtx>,
    fn_ret: Option<CType>,
    tmp: usize,
}

/// C goto labels and optional RAM label for an enclosing loop.
struct LoopCtx {
    label: Option<String>,
    brk: String,
    cont: String,
}

fn line(buf: &mut String, indent: usize, s: &str) {
    for _ in 0..indent {
        buf.push_str("    ");
    }
    buf.push_str(s);
    buf.push('\n');
}

// --- helpers detecting explicit `return` inside tail expressions ------------
// A tail `if`/block whose branches use `return` is emitted in statement form.
// (Limitation: mixing `return` in only some branches of a tail `if` is not
// supported yet; use either all-return branches or an expression-style tail.)

fn stmts_have_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(stmt_has_return)
}

fn stmt_has_return(s: &Stmt) -> bool {
    match s {
        Stmt::Return(_) => true,
        Stmt::Fn(_)
        | Stmt::StructDef(_)
        | Stmt::EnumDef(_)
        | Stmt::Import { .. }
        | Stmt::Use { .. } => false,
        Stmt::Let { value, .. } | Stmt::LetPat { value, .. } => expr_has_return(value),
        Stmt::Expr { expr, .. } => expr_has_return(expr),
        Stmt::While { cond, body, .. } => expr_has_return(cond) || stmts_have_return(body),
        Stmt::For { iter, body, .. } => {
            let iter_ret = match iter {
                ForIter::Range { start, end } => expr_has_return(start) || expr_has_return(end),
                ForIter::Array(e) => expr_has_return(e),
            };
            iter_ret || stmts_have_return(body)
        }
        Stmt::Block(stmts) => stmts_have_return(stmts),
        Stmt::Break(_) | Stmt::Continue(_) => false,
    }
}

fn expr_has_return(e: &Expr) -> bool {
    match e {
        Expr::Try { expr, .. } | Expr::Unary { expr, .. } => expr_has_return(expr),
        Expr::Binary { lhs, rhs, .. } => expr_has_return(lhs) || expr_has_return(rhs),
        Expr::Call { args, .. } => args.iter().any(expr_has_return),
        Expr::CallValue { callee, args, .. } => {
            expr_has_return(callee) || args.iter().any(expr_has_return)
        }
        // A return inside a lambda belongs to the lambda, not the enclosing fn.
        Expr::Lambda { .. } => false,
        Expr::Array(elems) | Expr::Tuple(elems) => elems.iter().any(expr_has_return),
        Expr::Index { target, index, .. } => expr_has_return(target) || expr_has_return(index),
        Expr::Slice {
            target, start, end, ..
        } => expr_has_return(target) || expr_has_return(start) || expr_has_return(end),
        Expr::StructLit { fields, .. } => fields.iter().any(|(_, e)| expr_has_return(e)),
        Expr::EnumInit { args, .. } => args.iter().any(expr_has_return),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            expr_has_return(scrutinee)
                || arms.iter().any(|a| {
                    a.guard
                        .as_ref()
                        .map(|(g, _)| expr_has_return(g))
                        .unwrap_or(false)
                        || expr_has_return(&a.body)
                })
        }
        Expr::Field { target, .. } | Expr::TupleIndex { target, .. } => expr_has_return(target),
        Expr::FieldAssign { value, .. } => expr_has_return(value),
        Expr::Assign { value, .. } => expr_has_return(value),
        Expr::IndexAssign { index, value, .. } => expr_has_return(index) || expr_has_return(value),
        Expr::If {
            cond,
            then_body,
            else_branch,
        } => {
            expr_has_return(cond)
                || stmts_have_return(then_body)
                || else_branch.as_deref().map(expr_has_return).unwrap_or(false)
        }
        Expr::Block(stmts) => stmts_have_return(stmts),
        _ => false,
    }
}

fn params_sig(info: &FnInfo) -> String {
    if info.params.is_empty() {
        "void".to_string()
    } else {
        info.params
            .iter()
            .map(|(n, t)| format!("{} {}", t.c_name(), c_var(n)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Encode a RAM identifier into a safe C identifier fragment. Non-ASCII
/// characters (for example Devanagari identifiers) are hex-escaped so the
/// generated C stays portable across compilers.
fn mangle(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push_str(&format!("_u{:x}_", ch as u32));
        }
    }
    out
}

fn c_var(name: &str) -> String {
    format!("v_{}", mangle(name))
}

fn c_fn(name: &str) -> String {
    format!("ram_{}", mangle(name))
}

fn c_escape(s: &str) -> String {
    let mut out: Vec<u8> = vec![b'"'];
    for b in s.bytes() {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\t' => out.extend_from_slice(b"\\t"),
            b'\r' => out.extend_from_slice(b"\\r"),
            0..=0x1f | 0x7f => {
                out.extend_from_slice(format!("\\{:03o}", b).as_bytes());
            }
            _ => out.push(b),
        }
    }
    out.push(b'"');
    String::from_utf8(out).unwrap_or_else(|_| "\"\"".to_string())
}

impl Cg {
    fn gen_program(&mut self, prog: &[Stmt]) -> Result<String, String> {
        // Emit all code first. While doing so, generic calls register concrete
        // instances and inferred Option/Result constructors register enum
        // instances, so helper/typedef emission afterwards sees every type.
        let mut body = String::new();
        for s in prog {
            if let Stmt::Fn(f) = s {
                if f.type_params.is_empty() {
                    self.emit_fn(f, &mut body)?;
                    body.push('\n');
                }
            }
        }

        // Top-level statements become `main`.
        let mut main_buf = String::new();
        line(&mut main_buf, 0, "int main(int argc, char** argv) {");
        line(
            &mut main_buf,
            1,
            "ram_gc_init((char*)__builtin_frame_address(0) + 64);",
        );
        line(&mut main_buf, 1, "ram_argc = argc;");
        line(&mut main_buf, 1, "ram_argv = argv;");
        self.scopes.push(HashMap::new());
        self.loop_stack.clear();
        self.fn_ret = None;
        for s in prog {
            if !matches!(s, Stmt::Fn(_) | Stmt::StructDef(_) | Stmt::EnumDef(_)) {
                self.emit_stmt(s, &mut main_buf, 1)?;
            }
        }
        self.scopes.pop();
        line(&mut main_buf, 1, "return 0;");
        line(&mut main_buf, 0, "}");

        // Emit generic instances, including instances discovered by other
        // instances or by top-level code.
        let mut idx = 0;
        while idx < self.pending_instances.len() {
            let (key, f) = self.pending_instances[idx].clone();
            idx += 1;
            self.emit_fn_instance(&f, &key, &mut body)?;
            body.push('\n');
        }
        let mut pending_code = String::new();
        for w in &self.pending_wrappers {
            pending_code.push_str(w);
            pending_code.push('\n');
        }
        for l in &self.pending_lambdas {
            pending_code.push_str(l);
            pending_code.push('\n');
        }

        let mut out = String::new();
        out.push_str(HEADER);
        self.emit_enum_typedefs(&mut out);
        self.emit_struct_typedefs(&mut out);
        self.emit_enum_helper_defs(&mut out)?;
        self.emit_struct_helper_defs(&mut out)?;

        // Forward declarations so functions (and generic instances) can call
        // each other in any order.
        let mut names: Vec<String> = self.fns.keys().cloned().collect();
        names.sort();
        for name in &names {
            let info = self.fns.get(name).unwrap().clone();
            line(
                &mut out,
                0,
                &format!(
                    "static {} {}({});",
                    info.ret.c_name(),
                    c_fn(name),
                    params_sig(&info)
                ),
            );
        }
        out.push('\n');
        out.push_str(&pending_code);
        out.push_str(&body);
        out.push_str(&main_buf);
        Ok(out)
    }

    fn enum_names_sorted(&self) -> Vec<String> {
        let mut names: Vec<String> = self.enums.keys().cloned().collect();
        names.sort();
        names
    }

    fn emit_enum_typedefs(&self, out: &mut String) {
        let names = self.enum_names_sorted();
        if names.is_empty() {
            return;
        }
        out.push_str("/* ---- enums ---- */\n");
        for name in &names {
            let info = &self.enums[name];
            let max_arity = info
                .variants
                .iter()
                .map(|v| v.fields.len())
                .max()
                .unwrap_or(0);
            let mut body = String::from("    int64_t tag;\n");
            for i in 0..max_arity {
                body.push_str(&format!("    uint64_t p{};\n", i));
            }
            let tag = enum_tag(name).c_name();
            line(out, 0, &format!("typedef struct {{\n{}}} {};", body, tag));
            line(
                out,
                0,
                &format!("static void {}({} v);", enum_print_fn(name), tag),
            );
            line(
                out,
                0,
                &format!("static bool {}({} a, {} b);", enum_eq_fn(name), tag, tag),
            );
            line(
                out,
                0,
                &format!("static void {}(RamArr* a);", enum_arr_print_fn(name)),
            );
            line(
                out,
                0,
                &format!(
                    "static int64_t {}(RamArr* a, {} v);",
                    enum_arr_index_fn(name),
                    tag
                ),
            );
        }
        out.push('\n');
    }

    fn emit_enum_helper_defs(&mut self, out: &mut String) -> Result<(), String> {
        let names = self.enum_names_sorted();
        for name in &names {
            let info = self.enums[name].clone();
            let tag = enum_tag(name).c_name();
            let eprint = enum_print_fn(name);
            line(out, 0, &format!("static void {}({} v) {{", eprint, tag));
            line(out, 1, "switch (v.tag) {");
            for (idx, v) in info.variants.iter().enumerate() {
                line(out, 2, &format!("case {}:", idx));
                if v.fields.is_empty() {
                    line(
                        out,
                        3,
                        &format!(
                            "printf(\"%s\", {}); break;",
                            c_escape(&format!(
                                "{}.{}",
                                display_source_name(enum_base_name(name)),
                                v.name
                            ))
                        ),
                    );
                } else {
                    line(
                        out,
                        3,
                        &format!(
                            "printf(\"%s\", {});",
                            c_escape(&format!(
                                "{}.{}(",
                                display_source_name(enum_base_name(name)),
                                v.name
                            ))
                        ),
                    );
                    for (i, ft) in v.fields.iter().enumerate() {
                        if i > 0 {
                            line(out, 3, "printf(\", \");");
                        }
                        let slot = format!("v.p{}", i);
                        let decoded = decode_u64(*ft, &slot);
                        let pc = self.print_code(*ft, &decoded);
                        line(out, 3, &pc);
                    }
                    line(out, 3, "printf(\")\"); break;");
                }
            }
            line(out, 1, "}");
            line(out, 0, "}");

            let eqf = enum_eq_fn(name);
            line(
                out,
                0,
                &format!("static bool {}({} a, {} b) {{", eqf, tag, tag),
            );
            line(out, 1, "if (a.tag != b.tag) return false;");
            line(out, 1, "switch (a.tag) {");
            for (idx, v) in info.variants.iter().enumerate() {
                line(out, 2, &format!("case {}:", idx));
                if v.fields.is_empty() {
                    line(out, 3, "return true;");
                } else {
                    let mut conds = Vec::new();
                    for (i, ft) in v.fields.iter().enumerate() {
                        let lhs = decode_u64(*ft, &format!("a.p{}", i));
                        let rhs = decode_u64(*ft, &format!("b.p{}", i));
                        conds.push(self.eq_code(*ft, &lhs, &rhs));
                    }
                    line(out, 3, &format!("return {};", conds.join(" && ")));
                }
            }
            line(out, 1, "}");
            line(out, 1, "return false;");
            line(out, 0, "}");

            line(
                out,
                0,
                &format!("static void {}(RamArr* a) {{", enum_arr_print_fn(name)),
            );
            line(out, 1, "printf(\"[\");");
            line(out, 1, "for (int64_t i = 0; i < a->len; i++) {");
            line(out, 2, "if (i) printf(\", \");");
            line(
                out,
                2,
                &format!("{} v = *(({}*)(uintptr_t)a->data[i]);", tag, tag),
            );
            line(out, 2, &format!("{}(v);", eprint));
            line(out, 1, "}");
            line(out, 1, "printf(\"]\");");
            line(out, 0, "}");

            let eidx = enum_arr_index_fn(name);
            line(
                out,
                0,
                &format!("static int64_t {}(RamArr* a, {} v) {{", eidx, tag),
            );
            line(out, 1, "for (int64_t i = 0; i < a->len; i++) {");
            line(
                out,
                2,
                &format!("{} x = *(({}*)(uintptr_t)a->data[i]);", tag, tag),
            );
            line(out, 2, &format!("if ({}(x, v)) return i;", eqf));
            line(out, 1, "}");
            line(out, 1, "return -1;");
            line(out, 0, "}");
        }
        out.push('\n');
        Ok(())
    }

    fn emit_struct_typedefs(&self, out: &mut String) {
        if self.struct_order.is_empty() {
            return;
        }
        out.push_str("/* ---- structs ---- */\n");
        for name in &self.struct_order {
            let info = &self.structs[name];
            let mut body = String::new();
            for (fname, ft) in &info.fields {
                body.push_str(&format!("    {} f_{};\n", ft.c_name(), mangle(fname)));
            }
            line(
                out,
                0,
                &format!(
                    "typedef struct {{\n{}}} {};",
                    body,
                    struct_tag(name).c_name()
                ),
            );
        }
        out.push('\n');
        for name in &self.struct_order {
            let tag = struct_tag(name).c_name();
            line(
                out,
                0,
                &format!("static void {}({} v);", struct_print_fn(name), tag),
            );
            line(
                out,
                0,
                &format!("static void ram_print_arr_s_{}(RamArr* a);", mangle(name)),
            );
            line(
                out,
                0,
                &format!("static bool {}({} a, {} b);", struct_eq_fn(name), tag, tag),
            );
        }
        out.push('\n');
    }

    fn emit_struct_helper_defs(&mut self, out: &mut String) -> Result<(), String> {
        for name in self.struct_order.clone() {
            let info = self.structs.get(&name).unwrap().clone();
            line(
                out,
                0,
                &format!(
                    "static void {}({} v) {{",
                    struct_print_fn(&name),
                    struct_tag(&name).c_name()
                ),
            );
            line(
                out,
                1,
                &format!(
                    "printf(\"%s\", {});",
                    c_escape(display_source_name(enum_base_name(&name)))
                ),
            );
            line(out, 1, "printf(\" { \");");
            for (i, (fname, ft)) in info.fields.iter().enumerate() {
                if i > 0 {
                    line(out, 1, "printf(\", \");");
                }
                line(
                    out,
                    1,
                    &format!("printf(\"%s\", {});", c_escape(&format!("{}: ", fname))),
                );
                let fe = c_field("v", fname);
                let pc = self.print_code(*ft, &fe);
                line(out, 1, &pc);
            }
            line(out, 1, "printf(\" }\");");
            line(out, 0, "}");
            out.push('\n');
        }
        for name in self.struct_order.clone() {
            let tag = struct_tag(&name).c_name();
            line(
                out,
                0,
                &format!(
                    "static void ram_print_arr_s_{}(RamArr* a) {{",
                    mangle(&name)
                ),
            );
            line(out, 1, "printf(\"[\");");
            line(out, 1, "for (int64_t i = 0; i < a->len; i++) {");
            line(out, 2, "if (i) printf(\", \");");
            line(
                out,
                2,
                &format!(
                    "{}(*({}*)(uintptr_t)a->data[i]);",
                    struct_print_fn(&name),
                    tag
                ),
            );
            line(out, 1, "}");
            line(out, 1, "printf(\"]\");");
            line(out, 0, "}");
            out.push('\n');
        }
        for name in self.struct_order.clone() {
            let info = self.structs.get(&name).unwrap().clone();
            let tag = struct_tag(&name).c_name();
            line(
                out,
                0,
                &format!(
                    "static bool {}({} a, {} b) {{",
                    struct_eq_fn(&name),
                    tag,
                    tag
                ),
            );
            let mut conds: Vec<String> = Vec::new();
            for (fname, ft) in &info.fields {
                let a = c_field("a", fname);
                let b = c_field("b", fname);
                conds.push(self.eq_code(*ft, &a, &b));
            }
            let cond = if conds.is_empty() {
                "true".to_string()
            } else {
                conds.join(" && ")
            };
            line(out, 1, &format!("return {};", cond));
            line(out, 0, "}");
            out.push('\n');
        }
        Ok(())
    }

    fn ctype_of(&mut self, t: &Type) -> Result<CType, String> {
        let mut stack = Vec::new();
        let resolved = {
            let mut ctx = TypeCtx {
                structs: &mut self.structs,
                struct_order: &mut self.struct_order,
                enums: &mut self.enums,
                generic_structs: &self.generic_structs,
                generic_enums: &self.generic_enums,
                origins: &mut self.origins,
                stack: &mut stack,
            };
            ctx.resolve(t)?
        };
        to_ctype(&resolved, &self.structs, &mut self.enums)
    }

    /// Turn explicit or expected AST generic type arguments into a concrete
    /// specialized name (`base<arg1, arg2>`) and register the instance.
    fn specialize_generic_args(
        &mut self,
        base: &str,
        args: &[Type],
        is_enum: bool,
    ) -> Result<String, String> {
        let mut resolved = Vec::with_capacity(args.len());
        let mut stack = Vec::new();
        {
            let mut ctx = TypeCtx {
                structs: &mut self.structs,
                struct_order: &mut self.struct_order,
                enums: &mut self.enums,
                generic_structs: &self.generic_structs,
                generic_enums: &self.generic_enums,
                origins: &mut self.origins,
                stack: &mut stack,
            };
            for a in args {
                resolved.push(ctx.resolve(a)?);
            }
            let key = generic_key(base, &resolved);
            ctx.origins
                .entry(key)
                .or_insert_with(|| Type::Generic(base.to_string(), resolved.clone()));
            if is_enum {
                ctx.instantiate_enum(base, &resolved)?;
            } else {
                ctx.instantiate_struct(base, &resolved)?;
            }
        }
        Ok(generic_key(base, &resolved))
    }

    fn resolve_ast_type(&mut self, t: &Type) -> Result<Type, String> {
        let mut stack = Vec::new();
        let mut ctx = TypeCtx {
            structs: &mut self.structs,
            struct_order: &mut self.struct_order,
            enums: &mut self.enums,
            generic_structs: &self.generic_structs,
            generic_enums: &self.generic_enums,
            origins: &mut self.origins,
            stack: &mut stack,
        };
        ctx.resolve(t)
    }

    fn emit_fn(&mut self, f: &FnDef, buf: &mut String) -> Result<(), String> {
        let key = f.name.clone();
        self.emit_fn_with_key(f, &key, buf)
    }

    fn emit_fn_instance(&mut self, f: &FnDef, key: &str, buf: &mut String) -> Result<(), String> {
        self.emit_fn_with_key(f, key, buf)
    }

    fn emit_fn_with_key(&mut self, f: &FnDef, key: &str, buf: &mut String) -> Result<(), String> {
        let info = self.fns.get(key).unwrap().clone();
        line(
            buf,
            0,
            &format!(
                "static {} {}({}) {{",
                info.ret.c_name(),
                c_fn(key),
                params_sig(&info)
            ),
        );
        self.scopes.push(HashMap::new());
        for (n, t) in &info.params {
            self.declare_var(n, Var::local(*t, false), f.line)?;
        }
        let saved_ret = self.fn_ret;
        let saved_loop = std::mem::take(&mut self.loop_stack);
        self.fn_ret = Some(info.ret);
        let r = self.emit_fn_body(&f.body, info.ret, buf);
        self.fn_ret = saved_ret;
        self.loop_stack = saved_loop;
        self.scopes.pop();
        r?;
        line(buf, 0, "}");
        Ok(())
    }

    fn emit_fn_body(&mut self, body: &[Stmt], ret: CType, buf: &mut String) -> Result<(), String> {
        let n = body.len();
        let mut tail_handled = false;
        let mut i = 0;
        while i < n {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = &body[i] {
                    let returns_inside =
                        matches!(expr, Expr::If { .. } | Expr::Block(_)) && expr_has_return(expr);
                    if ret == CType::Unit || returns_inside {
                        // Statement form: branches use explicit `return`.
                        self.emit_stmt(&body[i], buf, 1)?;
                        tail_handled = !returns_inside;
                    } else {
                        let (code, ty) = self.emit_expr_expected(expr, Some(ret))?;
                        if ty != ret {
                            return Err(format!(
                                "function returns {} but its tail expression has type {}",
                                ret.name(),
                                ty.name()
                            ));
                        }
                        line(buf, 1, &format!("return {};", code));
                        tail_handled = true;
                    }
                    i += 1;
                    continue;
                }
            }
            self.emit_stmt(&body[i], buf, 1)?;
            i += 1;
        }
        if ret == CType::Unit {
            line(buf, 1, "return;");
        } else if !tail_handled {
            line(buf, 1, &format!("return {};", ret.default_value()));
        }
        Ok(())
    }

    fn declare_var(&mut self, name: &str, var: Var, line_no: usize) -> Result<(), String> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name) {
            return Err(format!(
                "{}: variable `{}` is already defined in this scope",
                line_no, name
            ));
        }
        scope.insert(name.to_string(), var);
        Ok(())
    }

    fn lookup_var(&self, name: &str) -> Option<Var> {
        for s in self.scopes.iter().rev() {
            if let Some(v) = s.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    fn fresh(&mut self, hint: &str) -> String {
        let n = self.tmp;
        self.tmp += 1;
        format!("__ram_{}_{}", hint, n)
    }

    /// C statements that print one value of `ty`. Arrays (including nested
    /// arrays) are printed with an inline loop so every element type works
    /// without needing a helper function per nested array shape.
    fn print_code(&mut self, ty: CType, code: &str) -> String {
        match ty {
            CType::Int => format!("printf(\"%lld\", (long long)({}));", code),
            CType::Float => format!("printf(\"%.15g\", (double)({}));", code),
            CType::Bool => format!("printf(\"%s\", ({}) ? \"true\" : \"false\");", code),
            CType::Str => format!("printf(\"%s\", {});", code),
            CType::Unit => "(void)0;".to_string(),
            CType::Struct(n) => format!("{}({});", struct_print_fn(n), code),
            CType::Enum(n) => format!("{}({});", enum_print_fn(n), code),
            CType::Tuple(elems) => {
                let ttmp = self.fresh("pt");
                let mut s = format!("{{ RamTuple* {} = {}; printf(\"(\"); ", ttmp, code);
                for (i, elem) in elems.iter().enumerate() {
                    if i > 0 {
                        s.push_str("printf(\", \"); ");
                    }
                    let vtmp = self.fresh("pv");
                    let load = decode_u64(*elem, &format!("ram_tuple_get({}, {})", ttmp, i));
                    let body = self.print_code(*elem, &vtmp);
                    s.push_str(&format!("{} {} = {}; {} ", elem.c_name(), vtmp, load, body));
                }
                if elems.len() == 1 {
                    s.push_str("printf(\",\"); ");
                }
                s.push_str("printf(\")\"); }");
                s
            }
            CType::Map(inner) => {
                let mtmp = self.fresh("pm");
                let itmp = self.fresh("pmi");
                let etmp = self.fresh("pme");
                let body = self.print_code(*inner, &decode_u64(*inner, &format!("{}.val", etmp)));
                format!(
                    "{{ RamMap* {mtmp} = {code}; printf(\"Map {{ \"); for (int64_t {itmp} = 0; {itmp} < {mtmp}->len; {itmp}++) {{ if ({itmp}) printf(\", \"); RamMapEntry {etmp} = {mtmp}->data[{itmp}]; printf(\"%s: \", {etmp}.key); {body} }} printf(\" }}\"); }}"
                )
            }
            CType::Func(_, _) => format!("printf(\"<fn>\"); (void)({});", code),
            _ if ty.is_array() => {
                let inner = ty.elem().unwrap();
                let atmp = self.fresh("pa");
                let itmp = self.fresh("pi");
                let vtmp = self.fresh("pv");
                let load = load_from(inner, &atmp, &itmp);
                let body = self.print_code(inner, &vtmp);
                format!(
                    "{{ RamArr* {atmp} = {code}; printf(\"[\"); for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ if ({itmp}) printf(\", \"); {} {vtmp} = {}; {} }} printf(\"]\"); }}",
                    inner.c_name(),
                    load,
                    body
                )
            }
            _ => unreachable!("print_code called with unsupported type"),
        }
    }

    /// C boolean expression comparing two values of the same type. Arrays
    /// compare deeply and structurally; structs and enums use their helpers.
    fn eq_code(&mut self, ty: CType, a: &str, b: &str) -> String {
        match ty {
            CType::Int | CType::Float | CType::Bool => format!("(({}) == ({}))", a, b),
            CType::Str => format!("(strcmp({}, {}) == 0)", a, b),
            CType::Unit => "true".to_string(),
            CType::Struct(n) => format!("{}({}, {})", struct_eq_fn(n), a, b),
            CType::Enum(n) => format!("{}({}, {})", enum_eq_fn(n), a, b),
            CType::Tuple(elems) => {
                let atmp = self.fresh("ta");
                let btmp = self.fresh("tb");
                let res = self.fresh("te");
                let mut s = format!(
                    "({{ bool {} = true; RamTuple* {} = {}; RamTuple* {} = {}; ",
                    res, atmp, a, btmp, b
                );
                for (i, elem) in elems.iter().enumerate() {
                    let av = decode_u64(*elem, &format!("ram_tuple_get({}, {})", atmp, i));
                    let bv = decode_u64(*elem, &format!("ram_tuple_get({}, {})", btmp, i));
                    let cmp = self.eq_code(*elem, &av, &bv);
                    s.push_str(&format!("if (!({})) {} = false; ", cmp, res));
                }
                s.push_str(&format!("{}; }})", res));
                s
            }
            CType::Map(inner) => {
                let atmp = self.fresh("ma");
                let btmp = self.fresh("mb");
                let itmp = self.fresh("mi");
                let jtmp = self.fresh("mj");
                let res = self.fresh("me");
                let etmp = self.fresh("mv");
                let av = decode_u64(*inner, &format!("{}.val", etmp));
                let bv = decode_u64(*inner, &format!("{}->data[{}].val", btmp, jtmp));
                let cmp = self.eq_code(*inner, &av, &bv);
                format!(
                    "({{ bool {res} = true; RamMap* {atmp} = {a}; RamMap* {btmp} = {b}; if ({atmp}->len != {btmp}->len) {res} = false; else for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ RamMapEntry {etmp} = {atmp}->data[{itmp}]; int64_t {jtmp} = ram_map_find({btmp}, {etmp}.key); if ({jtmp} < 0) {{ {res} = false; break; }} if (!({cmp})) {{ {res} = false; break; }} }} {res}; }})"
                )
            }
            CType::Func(_, _) => format!("(({}) == ({}))", a, b),
            _ if ty.is_array() => {
                let elem = ty.elem().unwrap();
                let atmp = self.fresh("ea");
                let btmp = self.fresh("eb");
                let itmp = self.fresh("ei");
                let res = self.fresh("ee");
                let vtmp = self.fresh("ev");
                let av = load_from(elem, &atmp, &itmp);
                let bv = load_from(elem, &btmp, &itmp);
                let cmp = self.eq_code(elem, &vtmp, &bv);
                format!(
                    "({{ bool {res} = true; RamArr* {atmp} = {a}; RamArr* {btmp} = {b}; if ({atmp}->len != {btmp}->len) {res} = false; else for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if (!({cmp})) {{ {res} = false; break; }} }} {res}; }})",
                    elem.c_name(),
                    av
                )
            }
            _ => unreachable!("eq_code called with unsupported type"),
        }
    }

    /// Finds the C label for `break`/`continue`, honouring an optional RAM loop label.
    fn resolve_jump(
        &self,
        label: &Option<String>,
        kind: &str,
        pick: impl Fn(&LoopCtx) -> &str,
    ) -> Result<String, String> {
        match label {
            None => match self.loop_stack.last() {
                Some(ctx) => Ok(pick(ctx).to_string()),
                None => Err(format!("`{}` outside of a loop", kind)),
            },
            Some(name) => match self
                .loop_stack
                .iter()
                .rev()
                .find(|ctx| ctx.label.as_deref() == Some(name.as_str()))
            {
                Some(ctx) => Ok(pick(ctx).to_string()),
                None => Err(format!(
                    "`{}` target `{}` is not an enclosing loop",
                    kind, name
                )),
            },
        }
    }

    // ---------------- statements ----------------

    /// Emit local declarations for an irrefutable destructuring pattern.
    /// `value_expr` is evaluated once (materialized in a temp for compound
    /// patterns) before any binding is declared.
    fn emit_bind_pattern(
        &mut self,
        pattern: &BindingPattern,
        value_expr: String,
        ty: CType,
        mutable: bool,
        line_no: usize,
        buf: &mut String,
        ind: usize,
    ) -> Result<(), String> {
        match pattern {
            BindingPattern::Name(name) => {
                if ty == CType::Unit {
                    return Err(format!(
                        "{}: cannot bind `{}` to a Unit value",
                        line_no, name
                    ));
                }
                self.declare_var(name, Var::local(ty, mutable), line_no)?;
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", ty.c_name(), c_var(name), value_expr),
                );
                Ok(())
            }
            BindingPattern::Wildcard => Ok(()),
            BindingPattern::Tuple(ps) => {
                let elems = match ty {
                    CType::Tuple(elems) => elems,
                    other => {
                        return Err(format!(
                            "{}: tuple pattern cannot destructure value of type {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                if elems.len() != ps.len() {
                    return Err(format!(
                        "{}: tuple pattern has {} element(s) but value type {} has {}",
                        line_no,
                        ps.len(),
                        ty.name(),
                        elems.len()
                    ));
                }
                let ttmp = self.fresh("let_t");
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", ty.c_name(), ttmp, value_expr),
                );
                for (i, pat) in ps.iter().enumerate() {
                    let elem = elems[i];
                    let raw = format!("ram_tuple_get({}, {})", ttmp, i);
                    let val = decode_u64(elem, &raw);
                    self.emit_bind_pattern(pat, val, elem, mutable, line_no, buf, ind)?;
                }
                Ok(())
            }
            BindingPattern::Struct { name, fields, .. } => {
                let sname = match ty {
                    CType::Struct(n) => n,
                    other => {
                        return Err(format!(
                            "{}: struct pattern `{}` cannot destructure value of type {}",
                            line_no,
                            display_source_name(name),
                            other.name()
                        ))
                    }
                };
                if enum_base_name(sname) != name {
                    return Err(format!(
                        "{}: struct pattern `{}` cannot destructure value of type {}",
                        line_no,
                        display_source_name(name),
                        strip_module_prefixes(sname)
                    ));
                }
                let info = self
                    .structs
                    .get(sname)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, name))?;
                let stmp = self.fresh("let_s");
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", ty.c_name(), stmp, value_expr),
                );
                for (fname, pat) in fields {
                    let fty = match info.fields.iter().find(|(n, _)| n == fname) {
                        Some((_, t)) => *t,
                        None => {
                            return Err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line_no, name, fname
                            ))
                        }
                    };
                    let fexpr = c_field(&stmp, fname);
                    self.emit_bind_pattern(pat, fexpr, fty, mutable, line_no, buf, ind)?;
                }
                Ok(())
            }
        }
    }

    fn emit_stmt(&mut self, stmt: &Stmt, buf: &mut String, ind: usize) -> Result<(), String> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line: line_no,
                ..
            } => {
                // Empty array literal: element type comes from the annotation.
                if let Expr::Array(elems) = value {
                    if elems.is_empty() {
                        let ct = match ty {
                            Some(t) => {
                                let ct = self.ctype_of(t)?;
                                if ct.elem().is_none() {
                                    return Err(format!(
                                        "{}: `{}` is annotated as {}, which cannot be initialised with an array literal",
                                        line_no,
                                        name,
                                        ct.name()
                                    ));
                                }
                                ct
                            }
                            None => {
                                return Err(format!(
                                    "{}: empty array literal needs a type annotation, e.g. `[Int]`",
                                    line_no
                                ))
                            }
                        };
                        self.declare_var(
                            name,
                            Var::local(ct, *mutable),
                            *line_no,
                        )?;
                        line(
                            buf,
                            ind,
                            &format!("{} {} = ram_arr_new(0);", ct.c_name(), c_var(name)),
                        );
                        return Ok(());
                    }
                }
                let ann_ty = match ty {
                    Some(t) => Some(self.ctype_of(t)?),
                    None => None,
                };
                let (code, vt) = self.emit_expr_expected(value, ann_ty)?;
                let final_ty = match ann_ty {
                    Some(ct) => {
                        if ct != vt {
                            return Err(format!(
                                "{}: `{}` is annotated as {} but the value has type {}",
                                line_no,
                                name,
                                ct.name(),
                                vt.name()
                            ));
                        }
                        ct
                    }
                    None => vt,
                };
                if final_ty == CType::Unit {
                    return Err(format!(
                        "{}: cannot bind `{}` to a Unit value",
                        line_no, name
                    ));
                }
                self.declare_var(
                    name,
                    Var::local(final_ty, *mutable),
                    *line_no,
                )?;
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", final_ty.c_name(), c_var(name), code),
                );
                Ok(())
            }
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line: line_no,
                ..
            } => {
                let ann_ty = match ty {
                    Some(t) => Some(self.ctype_of(t)?),
                    None => None,
                };
                let (code, vt) = self.emit_expr_expected(value, ann_ty)?;
                let final_ty = match ann_ty {
                    Some(ct) => {
                        if ct != vt {
                            return Err(format!(
                                "{}: pattern is annotated as {} but the value has type {}",
                                line_no,
                                ct.name(),
                                vt.name()
                            ));
                        }
                        ct
                    }
                    None => vt,
                };
                if final_ty == CType::Unit {
                    return Err(format!(
                        "{}: cannot destructure a Unit value",
                        line_no
                    ));
                }
                self.emit_bind_pattern(pattern, code, final_ty, *mutable, *line_no, buf, ind)
            }
            Stmt::Fn(f) => Err(format!(
                "{}: nested function `{}` is not supported yet (define functions at the top level)",
                f.line, f.name
            )),
            Stmt::Use { line, .. } => Err(format!(
                "{}: `use`/`upayoga` is only allowed at the top level",
                line
            )),
            Stmt::Import { line, .. } => Err(format!(
                "{}: import is only allowed at the top level",
                line
            )),
            Stmt::StructDef(sd) => Err(format!(
                "{}: nested struct definition `{}` is not supported (define structs at the top level)",
                sd.line, sd.name
            )),
            Stmt::EnumDef(ed) => Err(format!(
                "{}: nested enum definition `{}` is not supported (define enums at the top level)",
                ed.line, ed.name
            )),
            Stmt::Expr { expr, .. } => match expr {
                Expr::If {
                    cond,
                    then_body,
                    else_branch,
                } => self.emit_if_stmt(cond, then_body, else_branch.as_deref(), buf, ind),
                Expr::Block(stmts) => {
                    line(buf, ind, "{");
                    self.scopes.push(HashMap::new());
                    for s in stmts {
                        self.emit_stmt(s, buf, ind + 1)?;
                    }
                    self.scopes.pop();
                    line(buf, ind, "}");
                    Ok(())
                }
                _ => {
                    let (code, _) = self.emit_expr(expr)?;
                    line(buf, ind, &format!("(void)({});", code));
                    Ok(())
                }
            },
            Stmt::While {
                label,
                cond,
                body,
                line: line_no,
            } => {
                let (c, ct) = self.emit_expr(cond)?;
                if ct != CType::Bool {
                    return Err(format!(
                        "{}: `while` condition must be Bool, found {}",
                        line_no,
                        ct.name()
                    ));
                }
                let brk = self.fresh("brk");
                let cont = self.fresh("cont");
                self.loop_stack.push(LoopCtx {
                    label: label.clone(),
                    brk: brk.clone(),
                    cont: cont.clone(),
                });
                line(buf, ind, &format!("while ({}) {{", c));
                self.scopes.push(HashMap::new());
                for s in body {
                    self.emit_stmt(s, buf, ind + 1)?;
                }
                line(buf, ind + 1, &format!("{}: ;", cont));
                self.scopes.pop();
                self.loop_stack.pop();
                line(buf, ind, "}");
                line(buf, ind, &format!("{}: ;", brk));
                Ok(())
            }
            Stmt::For {
                label,
                var,
                iter,
                body,
                line: line_no,
            } => match iter {
                ForIter::Range { start, end } => {
                    let (s, st) = self.emit_expr(start)?;
                    let (e, et) = self.emit_expr(end)?;
                    if st != CType::Int || et != CType::Int {
                        return Err(format!(
                            "{}: `for` range bounds must be Int, found {} and {}",
                            line_no,
                            st.name(),
                            et.name()
                        ));
                    }
                    line(
                        buf,
                        ind,
                        &format!(
                            "for (int64_t {} = {}; {} < {}; {}++) {{",
                            c_var(var),
                            s,
                            c_var(var),
                            e,
                            c_var(var)
                        ),
                    );
                    let brk = self.fresh("brk");
                    let cont = self.fresh("cont");
                    self.loop_stack.push(LoopCtx {
                        label: label.clone(),
                        brk: brk.clone(),
                        cont: cont.clone(),
                    });
                    self.scopes.push(HashMap::new());
                    self.declare_var(
                        var,
                        Var::local(CType::Int, false),
                        *line_no,
                    )?;
                    for body_stmt in body {
                        self.emit_stmt(body_stmt, buf, ind + 1)?;
                    }
                    line(buf, ind + 1, &format!("{}: ;", cont));
                    self.scopes.pop();
                    self.loop_stack.pop();
                    line(buf, ind, "}");
                    line(buf, ind, &format!("{}: ;", brk));
                    Ok(())
                }
                ForIter::Array(iter_expr) => {
                    let (ac, at) = self.emit_expr(iter_expr)?;
                    if matches!(at, CType::Map(_)) {
                        let mtmp = self.fresh("map");
                        let itmp = self.fresh("i");
                        line(buf, ind, &format!("RamMap* {} = {};", mtmp, ac));
                        line(
                            buf,
                            ind,
                            &format!(
                                "for (int64_t {} = 0; {} < {}->len; {}++) {{",
                                itmp, itmp, mtmp, itmp
                            ),
                        );
                        let brk = self.fresh("brk");
                        let cont = self.fresh("cont");
                        self.loop_stack.push(LoopCtx {
                            label: label.clone(),
                            brk: brk.clone(),
                            cont: cont.clone(),
                        });
                        self.scopes.push(HashMap::new());
                        self.declare_var(
                            var,
                            Var::local(CType::Str, false),
                            *line_no,
                        )?;
                        line(
                            buf,
                            ind + 1,
                            &format!(
                                "const char* {} = {}->data[{}].key;",
                                c_var(var),
                                mtmp,
                                itmp
                            ),
                        );
                        for body_stmt in body {
                            self.emit_stmt(body_stmt, buf, ind + 1)?;
                        }
                        line(buf, ind + 1, &format!("{}: ;", cont));
                        self.scopes.pop();
                        self.loop_stack.pop();
                        line(buf, ind, "}");
                        line(buf, ind, &format!("{}: ;", brk));
                        return Ok(());
                    }
                    if at == CType::Str {
                        let stmp = self.fresh("s");
                        let itmp = self.fresh("i");
                        line(buf, ind, &format!("const char* {} = {};", stmp, ac));
                        line(
                            buf,
                            ind,
                            &format!(
                                "for (int64_t {} = 0; {} < ram_str_len({}); {}++) {{",
                                itmp, itmp, stmp, itmp
                            ),
                        );
                        let brk = self.fresh("brk");
                        let cont = self.fresh("cont");
                        self.loop_stack.push(LoopCtx {
                            label: label.clone(),
                            brk: brk.clone(),
                            cont: cont.clone(),
                        });
                        self.scopes.push(HashMap::new());
                        self.declare_var(
                            var,
                            Var::local(CType::Str, false),
                            *line_no,
                        )?;
                        line(
                            buf,
                            ind + 1,
                            &format!(
                                "const char* {} = ram_str_at({}, {});",
                                c_var(var),
                                stmp,
                                itmp
                            ),
                        );
                        for body_stmt in body {
                            self.emit_stmt(body_stmt, buf, ind + 1)?;
                        }
                        line(buf, ind + 1, &format!("{}: ;", cont));
                        self.scopes.pop();
                        self.loop_stack.pop();
                        line(buf, ind, "}");
                        line(buf, ind, &format!("{}: ;", brk));
                        return Ok(());
                    }
                    let elem = at.elem().ok_or_else(|| {
                        format!(
                            "{}: `for`/`prati` expects an array, a string, a Map or a range, found {}",
                            line_no,
                            at.name()
                        )
                    })?;
                    let atmp = self.fresh("arr");
                    let itmp = self.fresh("i");
                    line(buf, ind, &format!("RamArr* {} = {};", atmp, ac));
                    line(
                        buf,
                        ind,
                        &format!(
                            "for (int64_t {} = 0; {} < {}->len; {}++) {{",
                            itmp, itmp, atmp, itmp
                        ),
                    );
                    let brk = self.fresh("brk");
                    let cont = self.fresh("cont");
                    self.loop_stack.push(LoopCtx {
                        label: label.clone(),
                        brk: brk.clone(),
                        cont: cont.clone(),
                    });
                    self.scopes.push(HashMap::new());
                    self.declare_var(
                        var,
                        Var::local(elem, false),
                        *line_no,
                    )?;
                    line(
                        buf,
                        ind + 1,
                        &format!(
                            "{} {} = {};",
                            elem.c_name(),
                            c_var(var),
                            load_from(elem, &atmp, &itmp)
                        ),
                    );
                    for body_stmt in body {
                        self.emit_stmt(body_stmt, buf, ind + 1)?;
                    }
                    line(buf, ind + 1, &format!("{}: ;", cont));
                    self.scopes.pop();
                    self.loop_stack.pop();
                    line(buf, ind, "}");
                    line(buf, ind, &format!("{}: ;", brk));
                    Ok(())
                }
            },
            Stmt::Return(opt) => {
                let ret = match self.fn_ret {
                    Some(r) => r,
                    None => return Err("`return` outside of a function".into()),
                };
                match opt {
                    Some(e) => {
                        let (c, t) = self.emit_expr_expected(e, Some(ret))?;
                        if ret == CType::Unit {
                            return Err(
                                "cannot return a value from a function with no return type".into(),
                            );
                        }
                        if t != ret {
                            return Err(format!(
                                "return type mismatch: function returns {}, got {}",
                                ret.name(),
                                t.name()
                            ));
                        }
                        line(buf, ind, &format!("return {};", c));
                    }
                    None => {
                        if ret != CType::Unit {
                            return Err(format!(
                                "function must return a value of type {}",
                                ret.name()
                            ));
                        }
                        line(buf, ind, "return;");
                    }
                }
                Ok(())
            }
            Stmt::Break(label) => {
                let target = self.resolve_jump(label, "break", |ctx| &ctx.brk)?;
                line(buf, ind, &format!("goto {};", target));
                Ok(())
            }
            Stmt::Continue(label) => {
                let target = self.resolve_jump(label, "continue", |ctx| &ctx.cont)?;
                line(buf, ind, &format!("goto {};", target));
                Ok(())
            }
            Stmt::Block(stmts) => {
                line(buf, ind, "{");
                self.scopes.push(HashMap::new());
                for s in stmts {
                    self.emit_stmt(s, buf, ind + 1)?;
                }
                self.scopes.pop();
                line(buf, ind, "}");
                Ok(())
            }
        }
    }

    fn emit_if_stmt(
        &mut self,
        cond: &Expr,
        then_body: &[Stmt],
        else_branch: Option<&Expr>,
        buf: &mut String,
        ind: usize,
    ) -> Result<(), String> {
        let (c, ct) = self.emit_expr(cond)?;
        if ct != CType::Bool {
            return Err(format!("`if` condition must be Bool, found {}", ct.name()));
        }
        line(buf, ind, &format!("if ({}) {{", c));
        self.scopes.push(HashMap::new());
        for s in then_body {
            self.emit_stmt(s, buf, ind + 1)?;
        }
        self.scopes.pop();
        if let Some(eb) = else_branch {
            line(buf, ind, "} else {");
            self.scopes.push(HashMap::new());
            match eb {
                Expr::If {
                    cond: c2,
                    then_body: t2,
                    else_branch: e2,
                } => {
                    self.emit_if_stmt(c2, t2, e2.as_deref(), buf, ind + 1)?;
                }
                Expr::Block(stmts) => {
                    for s in stmts {
                        self.emit_stmt(s, buf, ind + 1)?;
                    }
                }
                other => {
                    let (code, _) = self.emit_expr(other)?;
                    line(buf, ind + 1, &format!("(void)({});", code));
                }
            }
            self.scopes.pop();
        }
        line(buf, ind, "}");
        Ok(())
    }

    // ---------------- expressions ----------------

    /// Return the concrete built-in enum type for `Option<T>` / `Result<T, E>`
    /// given already-converted payload types, registering its variant info.
    fn builtin_enum_ct(&mut self, base: &str, args: &[CType]) -> CType {
        let name = match (base, args) {
            ("Option", [t]) => format!("Option<{}>", t.name()),
            ("Result", [ok, err]) => format!("Result<{}, {}>", ok.name(), err.name()),
            _ => unreachable!("invalid built-in enum type arguments"),
        };
        if !self.enums.contains_key(&name) {
            let variants = match (base, args) {
                ("Option", [t]) => vec![
                    VariantInfo {
                        name: "Some".into(),
                        fields: vec![*t],
                    },
                    VariantInfo {
                        name: "None".into(),
                        fields: vec![],
                    },
                ],
                ("Result", [ok, err]) => vec![
                    VariantInfo {
                        name: "Ok".into(),
                        fields: vec![*ok],
                    },
                    VariantInfo {
                        name: "Err".into(),
                        fields: vec![*err],
                    },
                ],
                _ => unreachable!(),
            };
            self.enums.insert(name.clone(), EnumInfo { variants });
        }
        enum_tag(&name)
    }

    /// Recover an AST type from a backend type so generic parameters can be
    /// inferred from argument values.
    fn ctype_to_ast(&self, t: CType) -> Result<Type, String> {
        Ok(match t {
            CType::Int => Type::Int,
            CType::Float => Type::Float,
            CType::Bool => Type::Bool,
            CType::Str => Type::Str,
            CType::Unit => Type::Unit,
            CType::Struct(n) => {
                if let Some(t) = self.origins.get(n) {
                    t.clone()
                } else {
                    Type::Struct(n.to_string())
                }
            }
            CType::Enum(n) => {
                if let Some(t) = self.origins.get(n) {
                    t.clone()
                } else if is_builtin_enum_instance(n) {
                    let info = self.enums.get(n).ok_or_else(|| {
                        format!("internal error: missing built-in enum info `{}`", n)
                    })?;
                    let base = enum_base_name(n);
                    if base == "Option" {
                        Type::Option(Box::new(self.ctype_to_ast(info.variants[0].fields[0])?))
                    } else if base == "Result" {
                        Type::Result(
                            Box::new(self.ctype_to_ast(info.variants[0].fields[0])?),
                            Box::new(self.ctype_to_ast(info.variants[1].fields[0])?),
                        )
                    } else {
                        Type::Struct(n.to_string())
                    }
                } else {
                    Type::Struct(n.to_string())
                }
            }
            CType::Tuple(elems) => {
                let mut out = Vec::new();
                for e in elems {
                    out.push(self.ctype_to_ast(*e)?);
                }
                Type::Tuple(out)
            }
            CType::Map(inner) => Type::Map(Box::new(self.ctype_to_ast(*inner)?)),
            CType::Func(params, ret) => {
                let mut ps = Vec::with_capacity(params.len());
                for p in params {
                    ps.push(self.ctype_to_ast(*p)?);
                }
                Type::Func(ps, Box::new(self.ctype_to_ast(*ret)?))
            }
            _ if t.is_array() => Type::Array(Box::new(self.ctype_to_ast(t.elem().unwrap())?)),
            _ => return Err(format!("cannot map type {} back to source type", t.name())),
        })
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<(String, CType), String> {
        self.emit_expr_expected(expr, None)
    }

    fn emit_expr_expected(
        &mut self,
        expr: &Expr,
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        match expr {
            Expr::Int(v) => Ok((format!("INT64_C({})", v), CType::Int)),
            Expr::Float(v) => {
                let s = format!("{:?}", v);
                let s = if s.contains('.') || s.contains('e') || s.contains('E') {
                    s
                } else {
                    format!("{}.0", s)
                };
                Ok((s, CType::Float))
            }
            Expr::Bool(b) => Ok((b.to_string(), CType::Bool)),
            Expr::Str(s) => Ok((c_escape(s), CType::Str)),
            Expr::Array(elems) => {
                if elems.is_empty() {
                    return Err(
                        "empty array literal needs a type annotation, e.g. `let a: [Int] = []`"
                            .to_string(),
                    );
                }
                let mut codes: Vec<(String, CType)> = Vec::with_capacity(elems.len());
                let mut elem_ty: Option<CType> = expected.and_then(|t| t.elem());
                for e in elems {
                    let (c, t) = self.emit_expr_expected(e, elem_ty)?;
                    if t == CType::Unit {
                        return Err("array elements cannot be Unit".to_string());
                    }
                    match elem_ty {
                        None => elem_ty = Some(t),
                        Some(et) => {
                            if et != t {
                                return Err(format!(
                                    "array elements must all have the same type: expected {}, found {}",
                                    et.name(),
                                    t.name()
                                ));
                            }
                        }
                    }
                    codes.push((c, t));
                }
                let et = elem_ty.unwrap();
                let at = CType::from_elem(et).ok_or_else(|| {
                    format!(
                        "arrays of {} are not supported in compiled mode yet",
                        et.name()
                    )
                })?;
                let tmp = self.fresh("arr");
                let mut s = format!("({{ RamArr* {} = ram_arr_new({}); ", tmp, codes.len());
                for (c, _) in &codes {
                    s.push_str(&format!("ram_arr_push({}, {}); ", tmp, store_u64(et, c)));
                }
                s.push_str(&format!("{}; }})", tmp));
                Ok((s, at))
            }
            Expr::Tuple(elems) => {
                let expected_elems: Option<&'static [CType]> = match expected {
                    Some(CType::Tuple(ts)) if ts.len() == elems.len() => Some(ts),
                    _ => None,
                };
                let mut codes: Vec<(String, CType)> = Vec::with_capacity(elems.len());
                for (i, e) in elems.iter().enumerate() {
                    let exp = expected_elems.and_then(|ts| ts.get(i).copied());
                    let (c, t) = self.emit_expr_expected(e, exp)?;
                    if t == CType::Unit {
                        return Err("tuple elements cannot be Unit".to_string());
                    }
                    codes.push((c, t));
                }
                let tys: Vec<CType> = codes.iter().map(|(_, t)| *t).collect();
                let tup_ty = CType::Tuple(Box::leak(tys.into_boxed_slice()));
                let tmp = self.fresh("tup");
                let mut s = format!("({{ RamTuple* {} = ram_tuple_new({}); ", tmp, codes.len());
                for (i, (c, t)) in codes.iter().enumerate() {
                    let vtmp = self.fresh("tv");
                    s.push_str(&format!(
                        "{} {} = {}; {}->data[{}] = {}; ",
                        t.c_name(),
                        vtmp,
                        c,
                        tmp,
                        i,
                        store_u64(*t, &vtmp)
                    ));
                }
                s.push_str(&format!("{}; }})", tmp));
                Ok((s, tup_ty))
            }
            Expr::TupleIndex {
                target,
                index,
                line: line_no,
            } => {
                let (tc, tt) = self.emit_expr(target)?;
                let elems = match tt {
                    CType::Tuple(elems) => elems,
                    _ => {
                        return Err(format!(
                            "{}: cannot access tuple field .{} on a value of type {}",
                            line_no,
                            index,
                            tt.name()
                        ))
                    }
                };
                if *index >= elems.len() {
                    return Err(format!(
                        "{}: tuple index .{} out of range for tuple of length {}",
                        line_no,
                        index,
                        elems.len()
                    ));
                }
                let elem = elems[*index];
                let tmp = self.fresh("tg");
                let raw = format!("ram_tuple_get({}, {})", tmp, index);
                let val = decode_u64(elem, &raw);
                Ok((
                    format!("({{ RamTuple* {} = {}; {}; }})", tmp, tc, val),
                    elem,
                ))
            }
            Expr::StructLit {
                name,
                type_args,
                fields,
                line: line_no,
            } => {
                let specialized: String;
                let name: &str = if self.generic_structs.contains_key(name) {
                    if !type_args.is_empty() {
                        specialized = self.specialize_generic_args(name, type_args, false)?;
                        &specialized
                    } else if let Some(CType::Struct(n)) = expected {
                        match self.origins.get(n) {
                            Some(Type::Generic(base, _)) if base == name => n,
                            _ => {
                                return Err(format!(
                                    "{}: cannot infer type arguments for struct `{}`; write `{}<...> {{ ... }}` or add a type annotation",
                                    line_no,
                                    display_source_name(name),
                                    display_source_name(name)
                                ))
                            }
                        }
                    } else {
                        return Err(format!(
                            "{}: cannot infer type arguments for struct `{}`; write `{}<...> {{ ... }}` or add a type annotation",
                            line_no,
                            display_source_name(name),
                            display_source_name(name)
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return Err(format!(
                            "{}: struct `{}` does not take type arguments",
                            line_no,
                            display_source_name(name)
                        ));
                    }
                    name
                };
                let info = self
                    .structs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, name))?;
                let mut seen: Vec<&str> = Vec::new();
                for (fname, _) in fields {
                    if !info.fields.iter().any(|(d, _)| d == fname) {
                        return Err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line_no, name, fname
                        ));
                    }
                    if seen.contains(&fname.as_str()) {
                        return Err(format!(
                            "{}: field `{}` given more than once in `{}` literal",
                            line_no, fname, name
                        ));
                    }
                    seen.push(fname.as_str());
                }
                for (dname, _) in &info.fields {
                    if !seen.contains(&dname.as_str()) {
                        return Err(format!(
                            "{}: missing field `{}` in `{}` literal",
                            line_no, dname, name
                        ));
                    }
                }
                // Evaluate values in source order, then assemble the struct.
                let mut decls = String::new();
                let mut vals: Vec<(String, String)> = Vec::new();
                for (fname, fexpr) in fields {
                    let dt = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| *t)
                        .unwrap();
                    let (code, vt) = self.emit_expr_expected(fexpr, Some(dt))?;
                    if vt != dt {
                        return Err(format!(
                            "{}: field `{}` of struct `{}` expects {}, found {}",
                            line_no,
                            fname,
                            name,
                            dt.name(),
                            vt.name()
                        ));
                    }
                    let tmp = self.fresh("fld");
                    decls.push_str(&format!("{} {} = {}; ", dt.c_name(), tmp, code));
                    vals.push((fname.clone(), tmp));
                }
                let stmp = self.fresh("st");
                let mut s = format!(
                    "({{ {}{} {} = {{0}}; ",
                    decls,
                    struct_tag(name).c_name(),
                    stmp
                );
                for (fname, tmp) in &vals {
                    s.push_str(&format!("{} = {}; ", c_field(&stmp, fname), tmp));
                }
                s.push_str(&format!("{}; }})", stmp));
                Ok((s, struct_tag(name)))
            }
            Expr::MapNew {
                value_ty,
                line: line_no,
            } => {
                let inner = match value_ty {
                    Some(t) => self.ctype_of(t)?,
                    None => match expected {
                        Some(CType::Map(inner)) => *inner,
                        _ => {
                            return Err(format!(
                                "{}: cannot infer the Map value type; write `Map<Int>()` or add a type annotation",
                                line_no
                            ))
                        }
                    },
                };
                if inner == CType::Unit {
                    return Err(format!("{}: Map value type cannot be Unit", line_no));
                }
                let ty = CType::Map(Box::leak(Box::new(inner)));
                Ok(("ram_map_new()".to_string(), ty))
            }
            Expr::EnumInit {
                enum_name,
                type_args,
                variant,
                args,
                line: line_no,
            } => {
                if enum_name == "Option" || enum_name == "Result" {
                    // Resolve concrete type arguments either from explicit
                    // `Option<Int>.None` / `Result<Int, Str>.Ok(1)` syntax, from
                    // the expected type, or (for `Option.Some(1)`) the payload.
                    let explicit: Option<Vec<CType>> = if type_args.is_empty() {
                        None
                    } else {
                        let mut v = Vec::new();
                        for t in type_args {
                            v.push(self.ctype_of(t)?);
                        }
                        Some(v)
                    };
                    let mut concrete: Option<Vec<CType>> = explicit.clone();
                    if concrete.is_none() {
                        if let Some(CType::Enum(n)) = expected {
                            if enum_base_name(n) == enum_name {
                                let info = self.enums.get(n).cloned().ok_or_else(|| {
                                    format!("{}: unknown built-in enum `{}`", line_no, n)
                                })?;
                                if enum_name == "Option" {
                                    concrete = Some(vec![info.variants[0].fields[0]]);
                                } else {
                                    concrete = Some(vec![
                                        info.variants[0].fields[0],
                                        info.variants[1].fields[0],
                                    ]);
                                }
                            }
                        }
                    }
                    if concrete.is_none() && enum_name == "Option" && variant == "Some" {
                        // Evaluate the payload once to infer T; expected payload
                        // type is not known before that.
                        if args.len() != 1 {
                            return Err(format!(
                                "{}: variant `Option.Some` expects 1 value, got {}",
                                line_no,
                                args.len()
                            ));
                        }
                        let (code, vt) = self.emit_expr(&args[0])?;
                        if vt == CType::Unit {
                            return Err(format!("{}: Option.Some cannot hold Unit", line_no));
                        }
                        let etag = self.builtin_enum_ct("Option", &[vt]);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = 0; {}.p0 = {}; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tmp,
                                store_u64(vt, &code),
                                tmp
                            ),
                            etag,
                        ));
                    }
                    let concrete = match concrete {
                        Some(c) => c,
                        None => {
                            if enum_name == "Option" {
                                return Err(format!(
                                    "{}: cannot infer the type of `Option.{}`; write `Option<Int>.{}` (for example `Option<Int>.None`) or add a type annotation",
                                    line_no, variant, variant
                                ));
                            }
                            return Err(format!(
                                "{}: cannot infer the type of `Result.{}`; write `Result<T, E>.{}` (for example `Result<Int, Str>.Ok(1)`) or add a type annotation",
                                line_no, variant, variant
                            ));
                        }
                    };
                    if enum_name == "Option" && concrete.len() != 1 {
                        return Err(format!(
                            "{}: `Option` expects 1 type argument, got {}",
                            line_no,
                            concrete.len()
                        ));
                    }
                    if enum_name == "Result" && concrete.len() != 2 {
                        return Err(format!(
                            "{}: `Result` expects 2 type arguments, got {}",
                            line_no,
                            concrete.len()
                        ));
                    }
                    let (fields, tag): (Vec<CType>, usize) =
                        match (enum_name.as_str(), variant.as_str()) {
                            ("Option", "Some") => (vec![concrete[0]], 0),
                            ("Option", "None") => (vec![], 1),
                            ("Result", "Ok") => (vec![concrete[0]], 0),
                            ("Result", "Err") => (vec![concrete[1]], 1),
                            _ => {
                                return Err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    line_no, enum_name, variant
                                ))
                            }
                        };
                    if args.len() != fields.len() {
                        return Err(format!(
                            "{}: variant `{}.{}` expects {} value(s), got {}",
                            line_no,
                            enum_name,
                            variant,
                            fields.len(),
                            args.len()
                        ));
                    }
                    let etag = self.builtin_enum_ct(enum_name, &concrete);
                    let tmp = self.fresh("en");
                    let mut code = format!(
                        "({{ {} {} = {{0}}; {}.tag = {}; ",
                        etag.c_name(),
                        tmp,
                        tmp,
                        tag
                    );
                    for (i, a) in args.iter().enumerate() {
                        let ft = fields[i];
                        let (ac, vt) = self.emit_expr_expected(a, Some(ft))?;
                        if vt != ft {
                            return Err(format!(
                                "{}: value for `{}.{}` field {} expects {}, found {}",
                                line_no,
                                enum_name,
                                variant,
                                i + 1,
                                ft.name(),
                                vt.name()
                            ));
                        }
                        code.push_str(&format!("{}.p{} = {}; ", tmp, i, store_u64(ft, &ac)));
                    }
                    code.push_str(&format!("{}; }})", tmp));
                    return Ok((code, etag));
                }
                let specialized_enum: String;
                let enum_name: &str = if self.generic_enums.contains_key(enum_name.as_str()) {
                    if !type_args.is_empty() {
                        specialized_enum =
                            self.specialize_generic_args(enum_name, type_args, true)?;
                        &specialized_enum
                    } else if let Some(CType::Enum(n)) = expected {
                        match self.origins.get(n) {
                            Some(Type::Generic(base, _)) if base == enum_name => n,
                            _ => {
                                return Err(format!(
                                    "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                                    line_no,
                                    display_source_name(enum_name),
                                    display_source_name(enum_name),
                                    variant
                                ))
                            }
                        }
                    } else {
                        return Err(format!(
                            "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                            line_no,
                            display_source_name(enum_name),
                            display_source_name(enum_name),
                            variant
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return Err(format!(
                            "{}: enum `{}` does not take type arguments",
                            line_no,
                            display_source_name(enum_name)
                        ));
                    }
                    enum_name
                };
                let info = self
                    .enums
                    .get(enum_name)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown enum `{}`", line_no, enum_name))?;
                let (tag, vinfo) = info
                    .variants
                    .iter()
                    .enumerate()
                    .find(|(_, v)| &v.name == variant)
                    .ok_or_else(|| {
                        format!(
                            "{}: enum `{}` has no variant `{}`",
                            line_no, enum_name, variant
                        )
                    })?;
                if args.len() != vinfo.fields.len() {
                    return Err(format!(
                        "{}: variant `{}.{}` expects {} value(s), got {}",
                        line_no,
                        enum_name,
                        variant,
                        vinfo.fields.len(),
                        args.len()
                    ));
                }
                let etag = enum_tag(enum_name);
                let tmp = self.fresh("en");
                let mut s = format!(
                    "({{ {} {} = {{0}}; {}.tag = {}; ",
                    etag.c_name(),
                    tmp,
                    tmp,
                    tag
                );
                for (i, a) in args.iter().enumerate() {
                    let ft = vinfo.fields[i];
                    let (code, vt) = self.emit_expr_expected(a, Some(ft))?;
                    if vt != ft {
                        return Err(format!(
                            "{}: value for `{}.{}` field {} expects {}, found {}",
                            line_no,
                            enum_name,
                            variant,
                            i + 1,
                            ft.name(),
                            vt.name()
                        ));
                    }
                    s.push_str(&format!("{}.p{} = {}; ", tmp, i, store_u64(ft, &code)));
                }
                s.push_str(&format!("{}; }})", tmp));
                Ok((s, etag))
            }
            Expr::Match {
                scrutinee,
                arms,
                line: line_no,
            } => {
                let (sc, st) = self.emit_expr(scrutinee)?;
                let ename = match st {
                    CType::Enum(n) => n.to_string(),
                    other => {
                        return Err(format!(
                            "{}: `match`/`milana` expects an enum value, found {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let info = self
                    .enums
                    .get(&ename)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown enum `{}`", line_no, ename))?;
                let shapes: Vec<VariantShape<'_>> = info
                    .variants
                    .iter()
                    .map(|v| VariantShape {
                        name: &v.name,
                        fields: v.fields.iter().map(|t| ctype_field_kind(*t)).collect(),
                    })
                    .collect();
                check_match(enum_base_name(&ename), &shapes, arms, *line_no)?;
                let mtmp = self.fresh("m");
                let mut compiled: Vec<(String, String, String, String, CType)> = Vec::new();
                let mut result_ty: Option<CType> = None;
                for arm in arms {
                    self.scopes.push(HashMap::new());
                    let pat_line = pattern_line(&arm.pattern);
                    let (cond, binds_res): (String, Result<String, String>) = match &arm.pattern {
                        Pattern::Wildcard { .. } => ("1".to_string(), Ok(String::new())),
                        Pattern::Variant {
                            enum_name,
                            variant,
                            fields,
                            ..
                        } => {
                            if let Some(q) = enum_name {
                                let base = enum_base_name(&ename);
                                if q != &ename && q != base {
                                    self.scopes.pop();
                                    return Err(format!(
                                        "{}: pattern enum `{}` does not match value of enum `{}`",
                                        pat_line, q, ename
                                    ));
                                }
                            }
                            let found = info
                                .variants
                                .iter()
                                .enumerate()
                                .find(|(_, v)| &v.name == variant);
                            let (tag, vinfo) = match found {
                                Some(x) => x,
                                None => {
                                    self.scopes.pop();
                                    return Err(format!(
                                        "{}: enum `{}` has no variant `{}`",
                                        pat_line, ename, variant
                                    ));
                                }
                            };
                            if fields.len() != vinfo.fields.len() {
                                self.scopes.pop();
                                return Err(format!(
                                    "{}: pattern `{}.{}` expects {} binding(s), got {}",
                                    pat_line,
                                    ename,
                                    variant,
                                    vinfo.fields.len(),
                                    fields.len()
                                ));
                            }
                            let mut seen: Vec<&str> = Vec::new();
                            for b in fields.iter().filter_map(|p| match p {
                                PayloadPattern::Binding(name) => Some(name.as_str()),
                                _ => None,
                            }) {
                                if seen.contains(&b) {
                                    self.scopes.pop();
                                    return Err(format!(
                                        "{}: duplicate binding `{}` in pattern",
                                        pat_line, b
                                    ));
                                }
                                seen.push(b);
                            }
                            let mut cond = format!("({}.tag == {})", mtmp, tag);
                            let mut decls = String::new();
                            let mut res: Result<(), String> = Ok(());
                            for (i, fp) in fields.iter().enumerate() {
                                let ft = vinfo.fields[i];
                                let slot = format!("{}.p{}", mtmp, i);
                                match fp {
                                    PayloadPattern::Wildcard => {}
                                    PayloadPattern::Binding(name) => {
                                        if let Err(e) =
                                            self.declare_var(name, Var::local(ft, false), pat_line)
                                        {
                                            res = Err(e);
                                            break;
                                        }
                                        decls.push_str(&format!(
                                            "{} {} = {}; ",
                                            ft.c_name(),
                                            c_var(name),
                                            decode_u64(ft, &slot)
                                        ));
                                    }
                                    _ => {
                                        if let Some(lc) = payload_literal_cond(ft, fp, &slot) {
                                            cond.push_str(&format!(" && {}", lc));
                                        }
                                    }
                                }
                            }
                            match res {
                                Ok(()) => (cond, Ok(decls)),
                                Err(e) => (String::new(), Err(e)),
                            }
                        }
                        Pattern::Or { alternatives, .. } => {
                            let mut conds = Vec::new();
                            let mut res: Result<(), String> = Ok(());
                            for alt in alternatives {
                                match alt {
                                    Pattern::Variant {
                                        variant,
                                        fields,
                                        line,
                                        ..
                                    } => {
                                        match info
                                            .variants
                                            .iter()
                                            .enumerate()
                                            .find(|(_, v)| &v.name == variant)
                                        {
                                            Some((tag, vinfo)) => {
                                                if fields.len() != vinfo.fields.len() {
                                                    res = Err(format!(
                                                        "{}: pattern `{}.{}` expects {} binding(s), got {}",
                                                        line,
                                                        ename,
                                                        variant,
                                                        vinfo.fields.len(),
                                                        fields.len()
                                                    ));
                                                    break;
                                                }
                                                let mut c = format!("({}.tag == {})", mtmp, tag);
                                                let mut bad = false;
                                                for (i, fp) in fields.iter().enumerate() {
                                                    match fp {
                                                        PayloadPattern::Binding(_) => {
                                                            res = Err(format!(
                                                                "{}: or-pattern alternatives cannot bind names yet; use `_` for payload fields",
                                                                line
                                                            ));
                                                            bad = true;
                                                            break;
                                                        }
                                                        _ => {
                                                            if let Some(lc) = payload_literal_cond(
                                                                vinfo.fields[i],
                                                                fp,
                                                                &format!("{}.p{}", mtmp, i),
                                                            ) {
                                                                c.push_str(" && ");
                                                                c.push_str(&lc);
                                                            }
                                                        }
                                                    }
                                                }
                                                if bad {
                                                    break;
                                                }
                                                conds.push(format!("({})", c));
                                            }
                                            None => {
                                                res = Err(format!(
                                                    "{}: enum `{}` has no variant `{}`",
                                                    line, ename, variant
                                                ));
                                                break;
                                            }
                                        }
                                    }
                                    _ => {
                                        res = Err(format!(
                                            "{}: invalid or-pattern alternative",
                                            pattern_line(alt)
                                        ));
                                        break;
                                    }
                                }
                            }
                            match res {
                                Ok(()) => (conds.join(" || "), Ok(String::new())),
                                Err(e) => (String::new(), Err(e)),
                            }
                        }
                    };
                    let binds = match binds_res {
                        Ok(b) => b,
                        Err(e) => {
                            self.scopes.pop();
                            return Err(e);
                        }
                    };
                    let guard_res: Result<String, String> = match &arm.guard {
                        None => Ok("1".to_string()),
                        Some((gexpr, gline)) => match self.emit_expr(gexpr) {
                            Ok((gc, gt)) => {
                                if gt == CType::Bool {
                                    Ok(gc)
                                } else {
                                    Err(format!(
                                        "{}: `match` guard must be Bool, found {}",
                                        gline,
                                        gt.name()
                                    ))
                                }
                            }
                            Err(e) => Err(e),
                        },
                    };
                    let guard = match guard_res {
                        Ok(g) => g,
                        Err(e) => {
                            self.scopes.pop();
                            return Err(e);
                        }
                    };
                    let body_res = self.emit_expr_expected(&arm.body, expected);
                    self.scopes.pop();
                    let (bc, bt) = body_res?;
                    match result_ty {
                        None => result_ty = Some(bt),
                        Some(rt) => {
                            if rt != bt {
                                return Err(format!(
                                    "`match` arms have different types: {} and {}",
                                    rt.name(),
                                    bt.name()
                                ));
                            }
                        }
                    }
                    compiled.push((cond, binds, guard, bc, bt));
                }
                let rt = result_ty.unwrap_or(CType::Unit);
                let done = self.fresh("done");
                let res = self.fresh("res");
                let mut s = format!("({{ {} {} = {}; ", st.c_name(), mtmp, sc);
                if rt == CType::Unit {
                    s.push_str(&format!("int {} = 0; ", done));
                } else {
                    s.push_str(&format!(
                        "{} {} = {}; int {} = 0; ",
                        rt.c_name(),
                        res,
                        rt.default_value(),
                        done
                    ));
                }
                for (cond, binds, guard, body, _) in &compiled {
                    if rt == CType::Unit {
                        s.push_str(&format!(
                            "if (!{} && ({})) {{ {} if ({}) {{ {} = 1; (void)({}); }} }} ",
                            done, cond, binds, guard, done, body
                        ));
                    } else {
                        s.push_str(&format!(
                            "if (!{} && ({})) {{ {} if ({}) {{ {} = 1; {} = {}; }} }} ",
                            done, cond, binds, guard, done, res, body
                        ));
                    }
                }
                s.push_str(&format!(
                    "if (!{}) ram_fatal(\"no match arm matched\"); ",
                    done
                ));
                if rt == CType::Unit {
                    s.push_str("(void)0; })");
                } else {
                    s.push_str(&format!("{}; }})", res));
                }
                Ok((s, rt))
            }
            Expr::Field {
                target,
                field,
                line: line_no,
            } => {
                // `Option.None`: built-in unit variant, resolved from context.
                if let Expr::Ident { name, .. } = target.as_ref() {
                    if name == "Option" || name == "Result" {
                        if name != "Option" || field != "None" {
                            return Err(format!(
                                "{}: `{}.{}` is not a unit variant; write its payload arguments, e.g. `{}.{}(...)`, and give explicit type arguments when needed",
                                line_no, name, field, name, field
                            ));
                        }
                        let resolved = match expected {
                            Some(CType::Enum(n)) if enum_base_name(n) == "Option" => {
                                self.enums.get(n).map(|_| n)
                            }
                            _ => None,
                        };
                        let ename = match resolved {
                            Some(n) => n.to_string(),
                            None => {
                                return Err(format!(
                                    "{}: cannot infer the type of `Option.None`; write `Option<Int>.None` (for example) or add a type annotation",
                                    line_no
                                ))
                            }
                        };
                        let etag = enum_tag(&ename);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = 1; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tmp
                            ),
                            etag,
                        ));
                    }
                }
                // `List.Nil`: inferred unit variant of a generic user enum.
                if let Expr::Ident { name, .. } = target.as_ref() {
                    if self.generic_enums.contains_key(name.as_str()) {
                        let ename = match expected {
                            Some(CType::Enum(n)) => match self.origins.get(n) {
                                Some(Type::Generic(base, _)) if base == name => n,
                                _ => "",
                            },
                            _ => "",
                        };
                        if ename.is_empty() {
                            return Err(format!(
                                "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                                line_no,
                                display_source_name(name),
                                display_source_name(name),
                                field
                            ));
                        }
                        let info = self.enums.get(ename).cloned().ok_or_else(|| {
                            format!("{}: unknown enum `{}`", line_no, display_source_name(name))
                        })?;
                        let (tag, vinfo) = match info
                            .variants
                            .iter()
                            .enumerate()
                            .find(|(_, v)| &v.name == field)
                        {
                            Some(x) => x,
                            None => {
                                return Err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    line_no,
                                    display_source_name(name),
                                    field
                                ))
                            }
                        };
                        if !vinfo.fields.is_empty() {
                            return Err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line_no,
                                display_source_name(name),
                                field,
                                vinfo.fields.len()
                            ));
                        }
                        let etag = enum_tag(ename);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = {}; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tag,
                                tmp
                            ),
                            etag,
                        ));
                    }
                }
                // `Color.Red`: a unit enum variant when the target names an enum.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if let Some(info) = self.enums.get(name.as_str()).cloned() {
                        let (tag, vinfo) = match info
                            .variants
                            .iter()
                            .enumerate()
                            .find(|(_, v)| &v.name == field)
                        {
                            Some(x) => x,
                            None => {
                                return Err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    iline, name, field
                                ))
                            }
                        };
                        if !vinfo.fields.is_empty() {
                            return Err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line_no,
                                name,
                                field,
                                vinfo.fields.len()
                            ));
                        }
                        let etag = enum_tag(name);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = {}; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tag,
                                tmp
                            ),
                            etag,
                        ));
                    }
                }
                let (tc, tt) = self.emit_expr(target)?;
                let sname = match tt {
                    CType::Struct(n) => n.to_string(),
                    _ => {
                        return Err(format!(
                            "{}: cannot access field `{}` on a value of type {}",
                            line_no,
                            field,
                            tt.name()
                        ))
                    }
                };
                let info = self
                    .structs
                    .get(&sname)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, sname))?;
                let fty = info
                    .fields
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, t)| *t)
                    .ok_or_else(|| {
                        format!("{}: struct `{}` has no field `{}`", line_no, sname, field)
                    })?;
                let tmp = self.fresh("st");
                Ok((
                    format!(
                        "({{ {} {} = {}; {}; }})",
                        tt.c_name(),
                        tmp,
                        tc,
                        c_field(&tmp, field)
                    ),
                    fty,
                ))
            }
            Expr::FieldAssign {
                name,
                path,
                op,
                value,
                line: line_no,
            } => {
                let var = self
                    .lookup_var(name)
                    .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                if !var.mutable {
                    return Err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line_no, name
                    ));
                }
                // Resolve the path `a.b.c` to a C lvalue `v_a.f_b.f_c`.
                let mut fe = c_var(name);
                let mut cur_ty = var.ty;
                for (i, seg) in path.iter().enumerate() {
                    let sname = match cur_ty {
                        CType::Struct(n) => n.to_string(),
                        _ => {
                            return Err(if i == 0 {
                                format!(
                                    "{}: cannot assign a field of a value of type {} (only structs support `var.field = value`)",
                                    line_no,
                                    cur_ty.name()
                                )
                            } else {
                                format!(
                                    "{}: cannot assign field `{}` on a value of type {} (not a struct)",
                                    line_no,
                                    seg,
                                    cur_ty.name()
                                )
                            })
                        }
                    };
                    let info = self
                        .structs
                        .get(&sname)
                        .cloned()
                        .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, sname))?;
                    let ft = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == seg)
                        .map(|(_, t)| *t)
                        .ok_or_else(|| {
                            format!("{}: struct `{}` has no field `{}`", line_no, sname, seg)
                        })?;
                    fe = c_field(&fe, seg);
                    cur_ty = ft;
                }
                let fty = cur_ty;
                let field_name = path.last().cloned().unwrap_or_default();
                let (vc, vt) = self.emit_expr(value)?;
                let vtmp = self.fresh("v");
                match op {
                    None => {
                        if vt != fty {
                            return Err(format!(
                                "{}: cannot store {} in field `{}` of type {}",
                                line_no,
                                vt.name(),
                                field_name,
                                fty.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ {} {} = {}; {} = {}; {}; }})",
                                fty.c_name(),
                                vtmp,
                                vc,
                                fe,
                                vtmp,
                                vtmp
                            ),
                            fty,
                        ))
                    }
                    Some(bop) => {
                        let otmp = self.fresh("old");
                        let (rhs, rhs_ty) = self.binop_code(*bop, fty, &otmp, vt, &vc, *line_no)?;
                        if rhs_ty != fty {
                            return Err(format!(
                                "{}: cannot store {} in field `{}` of type {}",
                                line_no,
                                rhs_ty.name(),
                                field_name,
                                fty.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ {} {} = {}; {} {} = {}; {} = {}; {}; }})",
                                fty.c_name(),
                                otmp,
                                fe,
                                fty.c_name(),
                                vtmp,
                                rhs,
                                fe,
                                vtmp,
                                vtmp
                            ),
                            fty,
                        ))
                    }
                }
            }
            Expr::Ident {
                name,
                line: line_no,
            } => {
                if let Some(v) = self.lookup_var(name) {
                    let code = v.c_expr.unwrap_or_else(|| c_var(name));
                    return Ok((code, v.ty));
                }
                if self.fns.contains_key(name) {
                    return self.emit_named_function_value(name, *line_no);
                }
                if self.generic_fns.contains_key(name) {
                    return Err(format!(
                        "{}: generic function `{}` cannot be used as a value; wrap it in a lambda or call it with explicit type arguments",
                        line_no,
                        display_source_name(name)
                    ));
                }
                Err(format!("{}: undefined variable `{}`", line_no, name))
            }
            Expr::Unary {
                op,
                expr,
                line: line_no,
            } => {
                let (c, t) = self.emit_expr(expr)?;
                match op {
                    UnOp::Neg => {
                        if t == CType::Int {
                            Ok((format!("(-({}))", c), CType::Int))
                        } else if t == CType::Float {
                            Ok((format!("(-({}))", c), CType::Float))
                        } else {
                            Err(format!(
                                "{}: cannot apply unary `-` to {}",
                                line_no,
                                t.name()
                            ))
                        }
                    }
                    UnOp::Not => {
                        if t == CType::Bool {
                            Ok((format!("(!({}))", c), CType::Bool))
                        } else {
                            Err(format!(
                                "{}: cannot apply unary `!` to {}",
                                line_no,
                                t.name()
                            ))
                        }
                    }
                }
            }
            Expr::Binary {
                op,
                lhs,
                rhs,
                line: line_no,
            } => {
                if matches!(op, BinOp::And | BinOp::Or) {
                    let (lc, lt) = self.emit_expr(lhs)?;
                    let (rc, rt) = self.emit_expr(rhs)?;
                    if lt != CType::Bool || rt != CType::Bool {
                        return Err(format!(
                            "{}: `{}` requires Bool operands, found {} and {}",
                            line_no,
                            op.symbol(),
                            lt.name(),
                            rt.name()
                        ));
                    }
                    return Ok((format!("({} {} {})", lc, op.symbol(), rc), CType::Bool));
                }
                let (lc, lt) = self.emit_expr(lhs)?;
                let (rc, rt) = self.emit_expr(rhs)?;
                self.binop_code(*op, lt, &lc, rt, &rc, *line_no)
            }
            Expr::Call {
                name,
                type_args,
                args,
                line: line_no,
            } => self.emit_call(name, type_args, args, *line_no, expected),
            Expr::CallValue {
                callee,
                args,
                line: line_no,
            } => {
                let (cc, ct) = self.emit_expr(callee)?;
                let fty = match ct {
                    CType::Func(_, _) => ct,
                    other => {
                        return Err(format!(
                            "{}: this expression has type {} and is not callable",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let params = match fty {
                    CType::Func(ps, _) => ps,
                    _ => unreachable!(),
                };
                if args.len() != params.len() {
                    return Err(format!(
                        "{}: function value expects {} argument(s), got {}",
                        line_no,
                        params.len(),
                        args.len()
                    ));
                }
                let mut acodes = Vec::with_capacity(args.len());
                for (a, pt) in args.iter().zip(params.iter()) {
                    let (c, t) = self.emit_expr_expected(a, Some(*pt))?;
                    if t != *pt {
                        return Err(format!(
                            "{}: argument of type {} passed to function parameter of type {}",
                            line_no,
                            t.name(),
                            pt.name()
                        ));
                    }
                    acodes.push((c, t));
                }
                self.emit_closure_invoke(&cc, fty, acodes, *line_no)
            }
            Expr::Lambda {
                params,
                ret,
                body,
                line: line_no,
            } => self.emit_lambda(params, ret, body, *line_no, expected),
            Expr::Index {
                target,
                index,
                line: line_no,
            } => {
                let (tc, tt) = self.emit_expr(target)?;
                let (ic, it) = self.emit_expr(index)?;
                if it != CType::Int {
                    return Err(format!(
                        "{}: index must be Int, found {}",
                        line_no,
                        it.name()
                    ));
                }
                let itmp = self.fresh("i");
                if tt == CType::Str {
                    let stmp = self.fresh("str");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; int64_t {} = {}; ram_str_at({}, {}); }})",
                            stmp, tc, itmp, ic, stmp, itmp
                        ),
                        CType::Str,
                    ));
                }
                let elem = tt.elem().ok_or_else(|| {
                    format!("{}: cannot index a value of type {}", line_no, tt.name())
                })?;
                let atmp = self.fresh("arr");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; int64_t {} = {}; {}; }})",
                        atmp,
                        tc,
                        itmp,
                        ic,
                        load_from(elem, &atmp, &itmp)
                    ),
                    elem,
                ))
            }
            Expr::Slice {
                target,
                start,
                end,
                line: line_no,
            } => {
                let (tc, tt) = self.emit_expr(target)?;
                let (sc, st) = self.emit_expr(start)?;
                let (ec, et) = self.emit_expr(end)?;
                if st != CType::Int || et != CType::Int {
                    return Err(format!(
                        "{}: slice bounds must be Int, found {} and {}",
                        line_no,
                        st.name(),
                        et.name()
                    ));
                }
                let stmp = self.fresh("sl");
                let etmp = self.fresh("el");
                if tt == CType::Str {
                    let ttmp = self.fresh("str");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; int64_t {} = {}; int64_t {} = {}; ram_str_slice({}, {}, {}); }})",
                            ttmp, tc, stmp, sc, etmp, ec, ttmp, stmp, etmp
                        ),
                        CType::Str,
                    ));
                }
                let elem = tt.elem().ok_or_else(|| {
                    format!("{}: cannot slice a value of type {}", line_no, tt.name())
                })?;
                let atmp = self.fresh("arr");
                let ntmp = self.fresh("n");
                let rtmp = self.fresh("res");
                let jtmp = self.fresh("j");
                let pushed = store_u64(elem, &load_from(elem, &atmp, &jtmp));
                let mut code = String::from("({ ");
                code.push_str(&format!("RamArr* {} = {}; ", atmp, tc));
                code.push_str(&format!("int64_t {} = {}; ", stmp, sc));
                code.push_str(&format!("int64_t {} = {}; ", etmp, ec));
                code.push_str(&format!("int64_t {} = {}->len; ", ntmp, atmp));
                code.push_str(&format!("ram_slice_check({}, {}, {}); ", stmp, etmp, ntmp));
                code.push_str(&format!(
                    "RamArr* {} = ram_arr_new({} - {}); ",
                    rtmp, etmp, stmp
                ));
                code.push_str(&format!(
                    "for (int64_t {} = {}; {} < {}; {}++) {{ ram_arr_push({}, {}); }} ",
                    jtmp, stmp, jtmp, etmp, jtmp, rtmp, pushed
                ));
                code.push_str(&format!("{}; }})", rtmp));
                Ok((code, tt))
            }
            Expr::Assign {
                name,
                op,
                value,
                line: line_no,
            } => {
                let var = self
                    .lookup_var(name)
                    .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                if !var.mutable {
                    return Err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line_no, name
                    ));
                }
                let (vc, vt) = self.emit_expr(value)?;
                let (rhs_code, rhs_ty) = match op {
                    None => (vc, vt),
                    Some(bop) => self.binop_code(*bop, var.ty, &c_var(name), vt, &vc, *line_no)?,
                };
                if rhs_ty != var.ty {
                    return Err(format!(
                        "{}: cannot assign {} to variable `{}` of type {}",
                        line_no,
                        rhs_ty.name(),
                        name,
                        var.ty.name()
                    ));
                }
                Ok((format!("({} = {})", c_var(name), rhs_code), var.ty))
            }
            Expr::IndexAssign {
                name,
                index,
                op,
                value,
                line: line_no,
            } => {
                let var = self
                    .lookup_var(name)
                    .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                if !var.mutable {
                    return Err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line_no, name
                    ));
                }
                let elem = var.ty.elem().ok_or_else(|| {
                    format!(
                        "{}: cannot index-assign a value of type {}",
                        line_no,
                        var.ty.name()
                    )
                })?;
                let (ic, it) = self.emit_expr(index)?;
                if it != CType::Int {
                    return Err(format!(
                        "{}: array index must be Int, found {}",
                        line_no,
                        it.name()
                    ));
                }
                let (vc, vt) = self.emit_expr(value)?;
                let atmp = self.fresh("arr");
                let itmp = self.fresh("i");
                let vtmp = self.fresh("v");
                match op {
                    None => {
                        if vt != elem {
                            return Err(format!(
                                "{}: cannot store {} in array of {}",
                                line_no,
                                vt.name(),
                                elem.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ RamArr* {} = {}; int64_t {} = {}; {} {} = {}; ram_arr_set({}, {}, {}); {}; }})",
                                atmp,
                                c_var(name),
                                itmp,
                                ic,
                                elem.c_name(),
                                vtmp,
                                vc,
                                atmp,
                                itmp,
                                store_u64(elem, &vtmp),
                                vtmp
                            ),
                            elem,
                        ))
                    }
                    Some(bop) => {
                        let otmp = self.fresh("old");
                        let load = load_from(elem, &atmp, &itmp);
                        let (rhs, rhs_ty) =
                            self.binop_code(*bop, elem, &otmp, vt, &vc, *line_no)?;
                        if rhs_ty != elem {
                            return Err(format!(
                                "{}: cannot store {} in array of {}",
                                line_no,
                                rhs_ty.name(),
                                elem.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ RamArr* {} = {}; int64_t {} = {}; {} {} = {}; {} {} = {}; ram_arr_set({}, {}, {}); {}; }})",
                                atmp,
                                c_var(name),
                                itmp,
                                ic,
                                elem.c_name(),
                                otmp,
                                load,
                                elem.c_name(),
                                vtmp,
                                rhs,
                                atmp,
                                itmp,
                                store_u64(elem, &vtmp),
                                vtmp
                            ),
                            elem,
                        ))
                    }
                }
            }
            Expr::Try {
                expr,
                line: line_no,
            } => {
                let ret = match self.fn_ret {
                    Some(r) => r,
                    None => {
                        return Err(format!(
                            "{}: `?` can only be used inside a function returning Option or Result",
                            line_no
                        ))
                    }
                };
                let (inner, it) = self.emit_expr_expected(expr, Some(ret))?;
                if it != ret {
                    return Err(format!(
                        "{}: `?` operand has type {}, but the function returns {}; they must match exactly",
                        line_no,
                        it.name(),
                        ret.name()
                    ));
                }
                let base = match ret {
                    CType::Enum(n) => enum_base_name(n).to_string(),
                    _ => {
                        return Err(format!(
                        "{}: `?` can only be used in a function returning Option or Result, not {}",
                        line_no,
                        ret.name()
                    ))
                    }
                };
                if base != "Option" && base != "Result" {
                    return Err(format!(
                        "{}: `?` can only be used in a function returning Option or Result, not {}",
                        line_no,
                        ret.name()
                    ));
                }
                let ename = match ret {
                    CType::Enum(n) => n.to_string(),
                    _ => unreachable!(),
                };
                let info = self
                    .enums
                    .get(&ename)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown built-in enum `{}`", line_no, ename))?;
                let ok_fields = info.variants[0].fields.clone();
                let payload = if ok_fields.is_empty() {
                    CType::Unit
                } else {
                    ok_fields[0]
                };
                let tmp = self.fresh("tryv");
                let decoded = decode_u64(payload, &format!("{}.p0", tmp));
                Ok((
                    format!(
                        "({{ {} {} = {}; if ({}.tag != 0) return {}; {}; }})",
                        ret.c_name(),
                        tmp,
                        inner,
                        tmp,
                        tmp,
                        decoded
                    ),
                    payload,
                ))
            }
            Expr::If {
                cond,
                then_body,
                else_branch,
            } => {
                let (c, ct) = self.emit_expr(cond)?;
                if ct != CType::Bool {
                    return Err(format!("`if` condition must be Bool, found {}", ct.name()));
                }
                let (then_code, then_ty) = self.emit_block_expr_expected(then_body, expected)?;
                match else_branch {
                    Some(eb) => {
                        let (else_code, else_ty) = self.emit_expr_expected(eb, expected)?;
                        if then_ty != else_ty {
                            return Err(format!(
                                "`if` branches have different types: {} and {}",
                                then_ty.name(),
                                else_ty.name()
                            ));
                        }
                        if then_ty == CType::Unit {
                            Ok((
                                format!(
                                    "({{ if ({}) {{ (void)({}); }} else {{ (void)({}); }} (void)0; }})",
                                    c, then_code, else_code
                                ),
                                CType::Unit,
                            ))
                        } else {
                            let tmp = self.fresh("if");
                            Ok((
                                format!(
                                    "({{ {} {}; if ({}) {{ {} = {}; }} else {{ {} = {}; }} {}; }})",
                                    then_ty.c_name(),
                                    tmp,
                                    c,
                                    tmp,
                                    then_code,
                                    tmp,
                                    else_code,
                                    tmp
                                ),
                                then_ty,
                            ))
                        }
                    }
                    None => Ok((
                        format!("({{ if ({}) {{ (void)({}); }} (void)0; }})", c, then_code),
                        CType::Unit,
                    )),
                }
            }
            Expr::Block(stmts) => self.emit_block_expr_expected(stmts, expected),
        }
    }

    fn emit_block_expr_expected(
        &mut self,
        stmts: &[Stmt],
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        self.scopes.push(HashMap::new());
        let mut buf = String::new();
        let n = stmts.len();
        let mut tail: Option<&Expr> = None;
        let mut i = 0;
        while i < n {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = &stmts[i] {
                    tail = Some(expr);
                    i += 1;
                    continue;
                }
            }
            self.emit_stmt(&stmts[i], &mut buf, 1)?;
            i += 1;
        }
        let res = if let Some(t) = tail {
            let (code, ty) = self.emit_expr_expected(t, expected)?;
            let tmp = self.fresh("blk");
            Ok((
                format!(
                    "({{ {} {} {} = {}; {}; }})",
                    buf,
                    ty.c_name(),
                    tmp,
                    code,
                    tmp
                ),
                ty,
            ))
        } else {
            Ok((format!("({{ {} (void)0; }})", buf), CType::Unit))
        };
        self.scopes.pop();
        res
    }

    fn binop_code(
        &mut self,
        op: BinOp,
        lt: CType,
        lc: &str,
        rt: CType,
        rc: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        use BinOp::*;

        // Tuples: equality is deep/structural; no ordering or arithmetic.
        if matches!(lt, CType::Tuple(_)) || matches!(rt, CType::Tuple(_)) {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            let eq = self.eq_code(lt, lc, rc);
            return match op {
                Eq => Ok((eq, CType::Bool)),
                Ne => Ok((format!("(!({}))", eq), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Arrays: equality is deep/structural; no ordering or arithmetic.
        if lt.is_array() || rt.is_array() {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            let eq = self.eq_code(lt, lc, rc);
            return match op {
                Eq => Ok((eq, CType::Bool)),
                Ne => Ok((format!("(!({}))", eq), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Maps: equality is structural and order-insensitive; no ordering.
        if matches!(lt, CType::Map(_)) || matches!(rt, CType::Map(_)) {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            let eq = self.eq_code(lt, lc, rc);
            return match op {
                Eq => Ok((eq, CType::Bool)),
                Ne => Ok((format!("(!({}))", eq), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Strings: + is sandhi (concatenation), comparisons are lexicographic.
        if lt == CType::Str || rt == CType::Str {
            if lt != CType::Str || rt != CType::Str {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Add => Ok((format!("ram_str_concat({}, {})", lc, rc), CType::Str)),
                Eq => Ok((format!("(strcmp({}, {}) == 0)", lc, rc), CType::Bool)),
                Ne => Ok((format!("(strcmp({}, {}) != 0)", lc, rc), CType::Bool)),
                Lt => Ok((format!("(strcmp({}, {}) < 0)", lc, rc), CType::Bool)),
                Le => Ok((format!("(strcmp({}, {}) <= 0)", lc, rc), CType::Bool)),
                Gt => Ok((format!("(strcmp({}, {}) > 0)", lc, rc), CType::Bool)),
                Ge => Ok((format!("(strcmp({}, {}) >= 0)", lc, rc), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to Str and Str",
                    line_no,
                    op.symbol()
                )),
            };
        }

        // Enums: equality compares variant tags and payload fields.
        if let (CType::Enum(ln), CType::Enum(rn)) = (lt, rt) {
            if ln != rn {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("{}({}, {})", enum_eq_fn(ln), lc, rc), CType::Bool)),
                Ne => Ok((
                    format!("(!{}({}, {}))", enum_eq_fn(ln), lc, rc),
                    CType::Bool,
                )),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Structs: equality compares every field structurally.
        if let (CType::Struct(ln), CType::Struct(rn)) = (lt, rt) {
            if ln != rn {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("{}({}, {})", struct_eq_fn(ln), lc, rc), CType::Bool)),
                Ne => Ok((
                    format!("(!{}({}, {}))", struct_eq_fn(ln), lc, rc),
                    CType::Bool,
                )),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Function values: only identity equality.
        if matches!(lt, CType::Func(_, _)) || matches!(rt, CType::Func(_, _)) {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("(({}) == ({}))", lc, rc), CType::Bool)),
                Ne => Ok((format!("(({}) != ({}))", lc, rc), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Bools: only equality.
        if lt == CType::Bool || rt == CType::Bool {
            if lt != CType::Bool || rt != CType::Bool {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("({} == {})", lc, rc), CType::Bool)),
                Ne => Ok((format!("({} != {})", lc, rc), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to Bool",
                    line_no,
                    op.symbol()
                )),
            };
        }

        // Numbers, with Int -> Float promotion for mixed operands.
        if !lt.is_num() || !rt.is_num() {
            return Err(format!(
                "{}: cannot apply `{}` to {} and {}",
                line_no,
                op.symbol(),
                lt.name(),
                rt.name()
            ));
        }
        let (l2, r2, num_ty) = if lt == rt {
            (lc.to_string(), rc.to_string(), lt)
        } else {
            let l2 = if lt == CType::Int {
                format!("((double)({}))", lc)
            } else {
                lc.to_string()
            };
            let r2 = if rt == CType::Int {
                format!("((double)({}))", rc)
            } else {
                rc.to_string()
            };
            (l2, r2, CType::Float)
        };
        match op {
            Add | Sub | Mul | Div => {
                if num_ty == CType::Int && op == Div {
                    Ok((format!("ram_div({}, {}, 0)", l2, r2), CType::Int))
                } else {
                    Ok((format!("({} {} {})", l2, op.symbol(), r2), num_ty))
                }
            }
            Mod => {
                if num_ty != CType::Int {
                    return Err(format!(
                        "{}: `%` requires Int operands, found {} and {}",
                        line_no,
                        lt.name(),
                        rt.name()
                    ));
                }
                Ok((format!("ram_div({}, {}, 1)", l2, r2), CType::Int))
            }
            Eq | Ne | Lt | Le | Gt | Ge => {
                Ok((format!("({} {} {})", l2, op.symbol(), r2), CType::Bool))
            }
            And | Or => unreachable!("logical ops are handled in emit_expr"),
        }
    }

    fn emit_named_function_value(
        &mut self,
        name: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if self.generic_fns.contains_key(name) {
            return Err(format!(
                "{}: generic function `{}` cannot be used as a value; wrap it in a lambda or call it with explicit type arguments",
                line_no,
                display_source_name(name)
            ));
        }
        let info = self
            .fns
            .get(name)
            .cloned()
            .ok_or_else(|| format!("{}: undefined function `{}`", line_no, name))?;
        let wrap = format!("ram_wrap_{}", mangle(name));
        if self.named_wrappers.insert(name.to_string()) {
            let mut w = String::new();
            line(
                &mut w,
                0,
                &format!(
                    "static uint64_t {}(void* __raw_env, int64_t __argc, uint64_t* __argv) {{",
                    wrap
                ),
            );
            line(&mut w, 1, "(void)__raw_env;");
            line(
                &mut w,
                1,
                &format!(
                    "if (__argc != {}) ram_fatal(\"function value called with the wrong number of arguments\");",
                    info.params.len()
                ),
            );
            let mut arg_names = Vec::new();
            for (i, (_, pt)) in info.params.iter().enumerate() {
                let tmp = format!("__p{}", i);
                line(
                    &mut w,
                    1,
                    &format!(
                        "{} {} = {};",
                        pt.c_name(),
                        tmp,
                        decode_u64(*pt, &format!("__argv[{}]", i))
                    ),
                );
                arg_names.push(tmp);
            }
            if info.ret == CType::Unit {
                line(
                    &mut w,
                    1,
                    &format!("{}({});", c_fn(name), arg_names.join(", ")),
                );
                line(&mut w, 1, "return 0;");
            } else {
                let rtmp = self.fresh("wrapret");
                line(
                    &mut w,
                    1,
                    &format!(
                        "{} {} = {}({});",
                        info.ret.c_name(),
                        rtmp,
                        c_fn(name),
                        arg_names.join(", ")
                    ),
                );
                line(
                    &mut w,
                    1,
                    &format!("return {};", store_u64(info.ret, &rtmp)),
                );
            }
            line(&mut w, 0, "}");
            self.pending_wrappers.push(w);
        }
        let pts: Vec<CType> = info.params.iter().map(|(_, t)| *t).collect();
        let fty = func_ct(pts, info.ret);
        Ok((
            format!("ram_closure_new({}, 0, {})", wrap, info.params.len()),
            fty,
        ))
    }

    fn emit_closure_invoke(
        &mut self,
        closure_code: &str,
        fty: CType,
        arg_codes: Vec<(String, CType)>,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let (params, ret) = match fty {
            CType::Func(ps, r) => (ps, *r),
            _ => return Err(format!("{}: value is not a function", line_no)),
        };
        if arg_codes.len() != params.len() {
            return Err(format!(
                "{}: function value expects {} argument(s), got {}",
                line_no,
                params.len(),
                arg_codes.len()
            ));
        }
        let ctmp = self.fresh("cl");
        let atmp = self.fresh("av");
        let mut out = format!(
            "({{ RamClosure* {} = {}; uint64_t {}[{}]; ",
            ctmp,
            closure_code,
            atmp,
            arg_codes.len().max(1)
        );
        for (i, (code, ty)) in arg_codes.iter().enumerate() {
            out.push_str(&format!("{}[{}] = {}; ", atmp, i, store_u64(*ty, code)));
        }
        if ret == CType::Unit {
            out.push_str(&format!(
                "ram_closure_call({}, {}, {}); (void)0; }})",
                ctmp,
                arg_codes.len(),
                atmp
            ));
            return Ok((out, CType::Unit));
        }
        let rtmp = self.fresh("cr");
        let dtmp = self.fresh("cd");
        out.push_str(&format!(
            "uint64_t {} = ram_closure_call({}, {}, {}); {} {} = {}; {}; }})",
            rtmp,
            ctmp,
            arg_codes.len(),
            atmp,
            ret.c_name(),
            dtmp,
            decode_u64(ret, &rtmp),
            dtmp
        ));
        Ok((out, ret))
    }

    fn emit_lambda(
        &mut self,
        params: &[Param],
        ret_ann: &Option<Type>,
        body: &[Stmt],
        line_no: usize,
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        let mut ps: Vec<(String, CType)> = Vec::with_capacity(params.len());
        let mut seen = std::collections::HashSet::new();
        for p in params {
            if !seen.insert(p.name.clone()) {
                return Err(format!(
                    "{}: duplicate parameter `{}` in anonymous function",
                    line_no, p.name
                ));
            }
            let ty = match &p.ty {
                Some(t) => self
                    .ctype_of(t)
                    .map_err(|e| format!("{}: {}", line_no, e))?,
                None => {
                    return Err(format!(
                        "{}: lambda parameter `{}` needs a type annotation, e.g. `{}: Int`",
                        line_no, p.name, p.name
                    ))
                }
            };
            if ty == CType::Unit {
                return Err(format!(
                    "{}: lambda parameter `{}` cannot have type Unit",
                    line_no, p.name
                ));
            }
            ps.push((p.name.clone(), ty));
        }
        let ret = match ret_ann {
            Some(t) => self
                .ctype_of(t)
                .map_err(|e| format!("{}: {}", line_no, e))?,
            None => CType::Unit,
        };
        let fty = func_ct(ps.iter().map(|(_, t)| *t).collect(), ret);
        if let Some(exp) = expected {
            if exp != fty {
                return Err(format!(
                    "{}: anonymous function has type {} but {} was expected",
                    line_no,
                    fty.name(),
                    exp.name()
                ));
            }
        }

        // Snapshot every visible local (innermost binding wins). Arrays and
        // maps are still reference values; scalar/struct captures are copies.
        let mut names = std::collections::HashSet::new();
        let mut captures: Vec<(String, CType, String)> = Vec::new();
        for scope in self.scopes.iter().rev() {
            for (name, var) in scope.iter() {
                if names.insert(name.clone()) {
                    let expr = var.c_expr.clone().unwrap_or_else(|| c_var(name));
                    captures.push((name.clone(), var.ty, expr));
                }
            }
        }

        let typed_name = self.fresh("lambda_fn");
        let code_name = self.fresh("lambda_code");
        let mut lbuf = String::new();

        let mut sig = String::from("uint64_t* __env");
        for (n, t) in &ps {
            sig.push_str(&format!(", {} {}", t.c_name(), c_var(n)));
        }
        line(
            &mut lbuf,
            0,
            &format!("static {} {}({}) {{", ret.c_name(), typed_name, sig),
        );
        line(&mut lbuf, 1, "(void)__env;");
        self.scopes.push(HashMap::new());
        for (i, (name, ty, _)) in captures.iter().enumerate() {
            let expr = format!("({})", decode_u64(*ty, &format!("__env[{}]", i)));
            self.scopes.last_mut().unwrap().insert(
                name.clone(),
                Var {
                    ty: *ty,
                    mutable: false,
                    c_expr: Some(expr),
                },
            );
        }
        self.scopes.push(HashMap::new());
        for (n, t) in &ps {
            self.declare_var(n, Var::local(*t, false), line_no)?;
        }
        let saved_ret = self.fn_ret;
        let saved_loop = std::mem::take(&mut self.loop_stack);
        self.fn_ret = Some(ret);
        let emit_res = self.emit_fn_body(body, ret, &mut lbuf);
        self.fn_ret = saved_ret;
        self.loop_stack = saved_loop;
        self.scopes.pop();
        self.scopes.pop();
        emit_res?;
        line(&mut lbuf, 0, "}");

        line(
            &mut lbuf,
            0,
            &format!(
                "static uint64_t {}(void* __raw_env, int64_t __argc, uint64_t* __argv) {{",
                code_name
            ),
        );
        line(
            &mut lbuf,
            1,
            &format!(
                "if (__argc != {}) ram_fatal(\"function value called with the wrong number of arguments\");",
                ps.len()
            ),
        );
        let mut arg_names = Vec::new();
        for (i, (_, pt)) in ps.iter().enumerate() {
            let tmp = format!("__a{}", i);
            line(
                &mut lbuf,
                1,
                &format!(
                    "{} {} = {};",
                    pt.c_name(),
                    tmp,
                    decode_u64(*pt, &format!("__argv[{}]", i))
                ),
            );
            arg_names.push(tmp);
        }
        let mut call_args = String::from("(uint64_t*)__raw_env");
        for a in &arg_names {
            call_args.push_str(", ");
            call_args.push_str(a);
        }
        if ret == CType::Unit {
            line(&mut lbuf, 1, &format!("{}({});", typed_name, call_args));
            line(&mut lbuf, 1, "return 0;");
        } else {
            let rtmp = self.fresh("lret");
            line(
                &mut lbuf,
                1,
                &format!("{} {} = {}({});", ret.c_name(), rtmp, typed_name, call_args),
            );
            line(&mut lbuf, 1, &format!("return {};", store_u64(ret, &rtmp)));
        }
        line(&mut lbuf, 0, "}");
        self.pending_lambdas.push(lbuf);

        if captures.is_empty() {
            Ok((
                format!("ram_closure_new({}, 0, {})", code_name, ps.len()),
                fty,
            ))
        } else {
            let ename = self.fresh("env");
            let mut code = format!(
                "({{ uint64_t* {} = (uint64_t*)calloc({}, sizeof(uint64_t)); ",
                ename,
                captures.len()
            );
            for (i, (_, ty, expr)) in captures.iter().enumerate() {
                code.push_str(&format!("{}[{}] = {}; ", ename, i, store_u64(*ty, expr)));
            }
            code.push_str(&format!(
                "ram_closure_new({}, {}, {}); }})",
                code_name,
                ename,
                ps.len()
            ));
            Ok((code, fty))
        }
    }

    fn emit_call(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: &[Expr],
        line_no: usize,
        _expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        if self.generic_fns.contains_key(name) {
            return self.emit_generic_call(name, type_args, args, line_no);
        }
        if !type_args.is_empty() {
            return Err(format!(
                "{}: function `{}` is not generic and does not take type arguments",
                line_no,
                display_source_name(name)
            ));
        }
        if self.fns.contains_key(name) {
            let info = self.fns.get(name).unwrap().clone();
            return self.emit_direct_call(name, &info, args, line_no);
        }
        if let Some(var) = self.lookup_var(name) {
            let code = var.c_expr.unwrap_or_else(|| c_var(name));
            let fty = match var.ty {
                CType::Func(_, _) => var.ty,
                other => {
                    return Err(format!(
                        "{}: `{}` has type {} and is not callable",
                        line_no,
                        name,
                        other.name()
                    ))
                }
            };
            let params = match fty {
                CType::Func(ps, _) => ps,
                _ => unreachable!(),
            };
            if args.len() != params.len() {
                return Err(format!(
                    "{}: function value expects {} argument(s), got {}",
                    line_no,
                    params.len(),
                    args.len()
                ));
            }
            let mut acodes = Vec::with_capacity(args.len());
            for (a, pt) in args.iter().zip(params.iter()) {
                let (c, t) = self.emit_expr_expected(a, Some(*pt))?;
                if t != *pt {
                    return Err(format!(
                        "{}: argument of type {} passed to function parameter of type {}",
                        line_no,
                        t.name(),
                        pt.name()
                    ));
                }
                acodes.push((c, t));
            }
            return self.emit_closure_invoke(&code, fty, acodes, line_no);
        }
        if let Some(canon) = builtins::canonical(name) {
            return self.emit_builtin(canon, args, line_no);
        }
        Err(format!("{}: undefined function `{}`", line_no, name))
    }

    fn emit_direct_call(
        &mut self,
        name: &str,
        info: &FnInfo,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if args.len() != info.params.len() {
            return Err(format!(
                "{}: function `{}` expects {} argument(s), got {}",
                line_no,
                name,
                info.params.len(),
                args.len()
            ));
        }
        let mut codes = Vec::new();
        for (a, (pname, pt)) in args.iter().zip(info.params.iter()) {
            let (c, t) = self.emit_expr_expected(a, Some(*pt))?;
            if t != *pt {
                return Err(format!(
                    "{}: argument of type {} passed to parameter `{}` of function `{}`, which expects {}",
                    line_no,
                    t.name(),
                    pname,
                    name,
                    pt.name()
                ));
            }
            codes.push(c);
        }
        Ok((format!("{}({})", c_fn(name), codes.join(", ")), info.ret))
    }

    fn emit_generic_call(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let f = match self.generic_fns.get(name) {
            Some(f) => f.clone(),
            None => {
                return Err(format!(
                    "{}: undefined generic function `{}`",
                    line_no, name
                ))
            }
        };
        if args.len() != f.params.len() {
            return Err(format!(
                "{}: function `{}` expects {} argument(s), got {}",
                line_no,
                name,
                f.params.len(),
                args.len()
            ));
        }
        let mut codes = Vec::new();
        let mut ctypes = Vec::new();
        for a in args {
            let (c, t) = self.emit_expr(a)?;
            codes.push(c);
            ctypes.push(t);
        }
        let mut map: HashMap<String, Type> = HashMap::new();
        if !type_args.is_empty() {
            if type_args.len() != f.type_params.len() {
                return Err(format!(
                    "{}: generic function `{}` expects {} type argument(s), got {}",
                    line_no,
                    display_source_name(name),
                    f.type_params.len(),
                    type_args.len()
                ));
            }
            for (tp, t) in f.type_params.iter().zip(type_args.iter()) {
                let resolved = self.resolve_ast_type(t)?;
                map.insert(tp.clone(), resolved);
            }
        }
        for (p, ct) in f.params.iter().zip(ctypes.iter()) {
            let pt =
                p.ty.as_ref()
                    .expect("generic parameter annotation validated");
            let at = self.ctype_to_ast(*ct)?;
            unify_type(pt, &at, &mut map).map_err(|e| {
                format!(
                    "{}: argument of type {} passed to parameter `{}` of function `{}`: {}",
                    line_no,
                    ct.name(),
                    p.name,
                    name,
                    e
                )
            })?;
        }
        let missing: Vec<String> = f
            .type_params
            .iter()
            .filter(|tp| !map.contains_key(*tp))
            .map(|tp| format!("`{}`", tp))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "{}: cannot infer type parameter(s) {} for function `{}`; use a parameter whose type mentions them",
                line_no,
                missing.join(", "),
                name
            ));
        }
        let suffix: Vec<String> = f.type_params.iter().map(|tp| map[tp].display()).collect();
        let key = format!("{}#{}", name, suffix.join("_"));
        if !self.generated_instances.contains(&key) {
            let concrete = subst_fn_def(&f, &map);
            let mut params = Vec::new();
            for p in &concrete.params {
                let t = match &p.ty {
                    Some(t) => self.ctype_of(t)?,
                    None => unreachable!(),
                };
                params.push((p.name.clone(), t));
            }
            let ret = match &concrete.ret {
                Some(t) => self.ctype_of(t)?,
                None => CType::Unit,
            };
            self.generated_instances.insert(key.clone());
            self.fns.insert(key.clone(), FnInfo { params, ret });
            self.pending_instances.push((key.clone(), concrete));
        }
        let ret = self.fns[&key].ret;
        Ok((format!("{}({})", c_fn(&key), codes.join(", ")), ret))
    }

    /// Resolve the first argument of `push`/`pop` to a mutable array variable.
    fn mutable_array_var(
        &self,
        arg: &Expr,
        builtin: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let var_name = match arg {
            Expr::Ident { name, .. } => name.clone(),
            _ => {
                return Err(format!(
                    "{}: argument to `{}` must be a mutable array variable",
                    line_no, builtin
                ))
            }
        };
        let var = self
            .lookup_var(&var_name)
            .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, var_name))?;
        if !var.mutable {
            return Err(format!(
                "{}: `{}` needs a mutable array variable (declare it with `let mut`/`cara`)",
                line_no, builtin
            ));
        }
        let elem = var.ty.elem().ok_or_else(|| {
            format!(
                "{}: `{}` expects an array, found {}",
                line_no,
                builtin,
                var.ty.name()
            )
        })?;
        Ok((var_name, elem))
    }

    /// Resolve the first argument of `map_set`/`map_remove`/`map_clear` to a
    /// mutable Map variable and return its value type.
    fn mutable_map_var(
        &self,
        arg: &Expr,
        builtin: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let var_name = match arg {
            Expr::Ident { name, .. } => name.clone(),
            _ => {
                return Err(format!(
                    "{}: argument to `{}` must be a mutable Map variable",
                    line_no, builtin
                ))
            }
        };
        let var = self
            .lookup_var(&var_name)
            .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, var_name))?;
        if !var.mutable {
            return Err(format!(
                "{}: `{}` needs a mutable Map variable (declare it with `let mut`/`cara`)",
                line_no, builtin
            ));
        }
        let inner = match var.ty {
            CType::Map(inner) => *inner,
            other => {
                return Err(format!(
                    "{}: `{}` expects a Map, found {}",
                    line_no,
                    builtin,
                    other.name()
                ))
            }
        };
        Ok((var_name, inner))
    }

    fn emit_builtin(
        &mut self,
        canon: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        match canon {
            "map" | "filter" | "reduce" | "sort_by" => {
                let label = match canon {
                    "map" => "map/pratyek_parivartay",
                    "filter" => "filter/pratyek_chayana",
                    "reduce" => "reduce/sankalan",
                    _ => "sort_by/kramay_anusar",
                };
                let need = if canon == "reduce" { 3 } else { 2 };
                if args.len() != need {
                    return Err(format!(
                        "{}: `{}` expects {} arguments, got {}",
                        line_no,
                        label,
                        need,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let elem = at.elem().ok_or_else(|| {
                    format!(
                        "{}: `{}` expects an array as its first argument, found {}",
                        line_no,
                        label,
                        at.name()
                    )
                })?;
                if canon == "sort_by" {
                    let expected = func_ct(vec![elem, elem], CType::Int);
                    let (fc, ft) = self.emit_expr(&args[1])?;
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("ssrc");
                    let fvar = self.fresh("sfn");
                    let out = self.fresh("sout");
                    let i = self.fresh("si");
                    let j = self.fresh("sj");
                    let key = self.fresh("skey");
                    let av = self.fresh("sav");
                    let k = self.fresh("sk");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; RamArr* {out} = ram_arr_new({src}->len); for (int64_t {k} = 0; {k} < {src}->len; {k}++) {{ ram_arr_push({out}, {src}->data[{k}]); }} for (int64_t {i} = 1; {i} < {out}->len; {i}++) {{ uint64_t {key} = {out}->data[{i}]; int64_t {j} = {i} - 1; while ({j} >= 0) {{ uint64_t {av}[2]; {av}[0] = {out}->data[{j}]; {av}[1] = {key}; uint64_t __ram_cmp = ram_closure_call({fvar}, 2, {av}); if ((int64_t)__ram_cmp <= 0) break; {out}->data[{j} + 1] = {out}->data[{j}]; {j}--; }} {out}->data[{j} + 1] = {key}; }} {out}; }})"
                    );
                    return Ok((code, at));
                }
                if canon == "reduce" {
                    let (ic, it) = self.emit_expr(&args[1])?;
                    if it == CType::Unit {
                        return Err(format!(
                            "{}: `{}` initial value cannot be Unit",
                            line_no, label
                        ));
                    }
                    let expected = func_ct(vec![it, elem], it);
                    let (fc, ft) = self.emit_expr(&args[2])?;
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("rsrc");
                    let fvar = self.fresh("rfn");
                    let acc = self.fresh("racc");
                    let i = self.fresh("ri");
                    let av = self.fresh("rav");
                    let rv = self.fresh("rrv");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; {} {acc} = {ic}; RamClosure* {fvar} = {fc}; for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[2]; {av}[0] = {}; {av}[1] = {src}->data[{i}]; uint64_t {rv} = ram_closure_call({fvar}, 2, {av}); {acc} = {}; }} {acc}; }})",
                        it.c_name(),
                        store_u64(it, &acc),
                        decode_u64(it, &rv)
                    );
                    return Ok((code, it));
                }
                let (fc, ft) = self.emit_expr(&args[1])?;
                if canon == "filter" {
                    let expected = func_ct(vec![elem], CType::Bool);
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("fsrc");
                    let fvar = self.fresh("ffn");
                    let out = self.fresh("fout");
                    let i = self.fresh("fi");
                    let av = self.fresh("fav");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; RamArr* {out} = ram_arr_new({src}->len); for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; if (ram_closure_call({fvar}, 1, {av})) ram_arr_push({out}, {av}[0]); }} {out}; }})"
                    );
                    return Ok((code, at));
                }
                let (fps, fret) = match ft {
                    CType::Func(ps, r) => (ps, *r),
                    other => {
                        return Err(format!(
                            "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                            line_no,
                            label,
                            elem.name(),
                            other.name()
                        ))
                    }
                };
                if fps.len() != 1 || fps[0] != elem {
                    return Err(format!(
                        "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                        line_no,
                        label,
                        elem.name(),
                        ft.name()
                    ));
                }
                if fret == CType::Unit {
                    return Err(format!(
                        "{}: `{}` callback cannot return Unit",
                        line_no, label
                    ));
                }
                let out_ty = CType::from_elem(fret).ok_or_else(|| {
                    format!(
                        "{}: `{}` callback return type {} cannot be stored in an array",
                        line_no,
                        label,
                        fret.name()
                    )
                })?;
                let src = self.fresh("msrc");
                let fvar = self.fresh("mfn");
                let out = self.fresh("mout");
                let i = self.fresh("mi");
                let av = self.fresh("mav");
                let code = format!(
                    "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; RamArr* {out} = ram_arr_new({src}->len); for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; ram_arr_push({out}, ram_closure_call({fvar}, 1, {av})); }} {out}; }})"
                );
                Ok((code, out_ty))
            }
            "print" | "println" => {
                let mut s = String::from("({ ");
                for a in args {
                    let (c, t) = self.emit_expr(a)?;
                    let pc = self.print_code(t, &c);
                    s.push_str(&pc);
                    s.push(' ');
                }
                if canon == "println" {
                    s.push_str("printf(\"\\n\"); ");
                }
                s.push_str("(void)0; })");
                Ok((s, CType::Unit))
            }
            "len" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `len`/`maap` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t == CType::Str {
                    Ok((format!("ram_str_len({})", c), CType::Int))
                } else if t.elem().is_some() {
                    let tmp = self.fresh("len");
                    Ok((
                        format!("({{ RamArr* {} = {}; (int64_t)({}->len); }})", tmp, c, tmp),
                        CType::Int,
                    ))
                } else if let CType::Map(_) = t {
                    let tmp = self.fresh("len");
                    Ok((
                        format!("({{ RamMap* {} = {}; (int64_t)({}->len); }})", tmp, c, tmp),
                        CType::Int,
                    ))
                } else {
                    Err(format!(
                        "{}: `len`/`maap` expects a Str/vakya, an array or a Map, found {}",
                        line_no,
                        t.name()
                    ))
                }
            }
            "abs" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `abs`/`shuddha` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                match t {
                    CType::Int | CType::Float => {
                        let tmp = self.fresh("abs");
                        Ok((
                            format!(
                                "({{ {} {} = {}; {} < 0 ? -{} : {}; }})",
                                t.c_name(),
                                tmp,
                                c,
                                tmp,
                                tmp,
                                tmp
                            ),
                            t,
                        ))
                    }
                    other => Err(format!(
                        "{}: `abs`/`shuddha` expects a number, found {}",
                        line_no,
                        other.name()
                    )),
                }
            }
            "sqrt" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `sqrt`/`vargamula` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                match t {
                    CType::Int | CType::Float => {
                        Ok((format!("sqrt((double)({}))", c), CType::Float))
                    }
                    other => Err(format!(
                        "{}: `sqrt`/`vargamula` expects a number, found {}",
                        line_no,
                        other.name()
                    )),
                }
            }
            "push" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `push`/`yojay` expects 2 arguments (array, value), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var_name, elem) = self.mutable_array_var(&args[0], "push/yojay", line_no)?;
                let (vc, vt) = self.emit_expr(&args[1])?;
                if vt != elem {
                    return Err(format!(
                        "{}: cannot push {} into array of {}",
                        line_no,
                        vt.name(),
                        elem.name()
                    ));
                }
                let atmp = self.fresh("arr");
                let vtmp = self.fresh("val");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; {} {} = {}; ram_arr_push({}, {}); (void)0; }})",
                        atmp,
                        c_var(&var_name),
                        elem.c_name(),
                        vtmp,
                        vc,
                        atmp,
                        store_u64(elem, &vtmp)
                    ),
                    CType::Unit,
                ))
            }
            "pop" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `pop`/`apanay` expects 1 argument (array), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var_name, elem) = self.mutable_array_var(&args[0], "pop/apanay", line_no)?;
                let atmp = self.fresh("arr");
                let vtmp = self.fresh("val");
                let popped = format!("ram_arr_pop({})", atmp);
                let convert = decode_u64(elem, &popped);
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; {} {} = {}; {}; }})",
                        atmp,
                        c_var(&var_name),
                        elem.c_name(),
                        vtmp,
                        convert,
                        vtmp
                    ),
                    elem,
                ))
            }
            "args" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `args`/`yukti` expects 0 arguments, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let atmp = self.fresh("args");
                let itmp = self.fresh("ai");
                let raw = format!("ram_argv[{}]", itmp);
                let stored = store_u64(CType::Str, &raw);
                Ok((
                    format!(
                        "({{ RamArr* {} = ram_arr_new((int64_t)(ram_argc - 1)); for (int64_t {} = 1; {} < (int64_t)ram_argc; {}++) {{ ram_arr_push({}, {}); }} {}; }})",
                        atmp, itmp, itmp, itmp, atmp, stored, atmp
                    ),
                    CType::ArrStr,
                ))
            }
            "read_line" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `read_line`/`patha_pankti` expects 0 arguments, got {}",
                        line_no,
                        args.len()
                    ));
                }
                Ok(("ram_read_line()".to_string(), CType::Str))
            }
            "read_file" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `read_file`/`patha_patra` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `read_file`/`patha_patra` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_read_file({})", c), CType::Str))
            }
            "write_file" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `write_file`/`likh_patra` expects 2 arguments (path, text), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (pc, pt) = self.emit_expr(&args[0])?;
                let (tc, tt) = self.emit_expr(&args[1])?;
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `write_file`/`likh_patra` expects a Str path, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                if tt != CType::Str {
                    return Err(format!(
                        "{}: `write_file`/`likh_patra` expects Str text, found {}",
                        line_no,
                        tt.name()
                    ));
                }
                let ptmp = self.fresh("p");
                let ttmp = self.fresh("t");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_write_file({}, {}); (void)0; }})",
                        ptmp, pc, ttmp, tc, ptmp, ttmp
                    ),
                    CType::Unit,
                ))
            }
            "to_str" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `to_str`/`vakya_kuru` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                match t {
                    CType::Int => Ok((format!("ram_i2s({})", c), CType::Str)),
                    CType::Float => Ok((format!("ram_d2s({})", c), CType::Str)),
                    CType::Str => Ok((c, CType::Str)),
                    CType::Bool => {
                        let tmp = self.fresh("b");
                        Ok((
                            format!(
                                "({{ bool {} = {}; {} ? \"true\" : \"false\"; }})",
                                tmp, c, tmp
                            ),
                            CType::Str,
                        ))
                    }
                    other => Err(format!(
                        "{}: `to_str`/`vakya_kuru` expects Int, Float, Bool or Str, found {}",
                        line_no,
                        other.name()
                    )),
                }
            }
            "to_int" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `to_int`/`purnanka_kuru` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `to_int`/`purnanka_kuru` expects a Str, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_s2i({})", c), CType::Int))
            }
            "to_float" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `to_float`/`dashamsha_kuru` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `to_float`/`dashamsha_kuru` expects a Str, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_s2f({})", c), CType::Float))
            }
            "exit" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `exit`/`nirgama` expects 1 argument (code), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Int {
                    return Err(format!(
                        "{}: `exit`/`nirgama` expects an Int code, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("code");
                Ok((
                    format!(
                        "({{ int64_t {} = {}; exit((int){}); (void)0; }})",
                        tmp, c, tmp
                    ),
                    CType::Unit,
                ))
            }
            "split" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `split`/`vibhaj` expects 2 arguments (string, separator), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (pc, pt) = self.emit_expr(&args[1])?;
                if st != CType::Str {
                    return Err(format!(
                        "{}: `split`/`vibhaj` expects a Str, found {}",
                        line_no,
                        st.name()
                    ));
                }
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `split`/`vibhaj` expects a Str separator, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                let stmp = self.fresh("s");
                let septmp = self.fresh("sep");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_str_split({}, {}); }})",
                        stmp, sc, septmp, pc, stmp, septmp
                    ),
                    CType::ArrStr,
                ))
            }
            "join" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects 2 arguments (array of Str, separator), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (sc, st) = self.emit_expr(&args[1])?;
                if at != CType::ArrStr {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects an array of Str, found {}",
                        line_no,
                        at.name()
                    ));
                }
                if st != CType::Str {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects a Str separator, found {}",
                        line_no,
                        st.name()
                    ));
                }
                let atmp = self.fresh("arr");
                let septmp = self.fresh("sep");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; const char* {} = {}; ram_str_join({}, {}); }})",
                        atmp, ac, septmp, sc, atmp, septmp
                    ),
                    CType::Str,
                ))
            }
            "trim" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `trim`/`shodhay` expects 1 argument (string), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `trim`/`shodhay` expects a Str, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_str_trim({})", c), CType::Str))
            }
            "trim_start" | "trim_end" => {
                let (label, helper) = if canon == "trim_start" {
                    ("`trim_start`/`adi_shodhay`", "ram_str_trim_start")
                } else {
                    ("`trim_end`/`anta_shodhay`", "ram_str_trim_end")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                Ok((format!("{}({})", helper, c), CType::Str))
            }
            "repeat" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `repeat`/`punaravritti` expects 2 arguments (string, count), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (nc, nt) = self.emit_expr(&args[1])?;
                if st != CType::Str {
                    return Err(format!(
                        "{}: `repeat`/`punaravritti` expects a Str, found {}",
                        line_no,
                        st.name()
                    ));
                }
                if nt != CType::Int {
                    return Err(format!(
                        "{}: `repeat`/`punaravritti` expects an Int count, found {}",
                        line_no,
                        nt.name()
                    ));
                }
                let stmp = self.fresh("s");
                let ntmp = self.fresh("n");
                Ok((
                    format!(
                        "({{ const char* {} = {}; int64_t {} = {}; ram_str_repeat({}, {}); }})",
                        stmp, sc, ntmp, nc, stmp, ntmp
                    ),
                    CType::Str,
                ))
            }
            "contains" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `contains`/`antargata` expects 2 arguments (string and substring, or array and element), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if at == CType::Str {
                    if bt != CType::Str {
                        return Err(format!(
                            "{}: `contains`/`antargata` expects Str arguments, found {}",
                            line_no,
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; const char* {} = {}; ram_str_contains({}, {}); }})",
                            atmp, ac, btmp, bc, atmp, btmp
                        ),
                        CType::Bool,
                    ));
                }
                if let Some(elem) = at.elem() {
                    if bt != elem {
                        return Err(format!(
                            "{}: `contains`/`antargata` expects an element of type {} for this array, found {}",
                            line_no,
                            elem.name(),
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    let itmp = self.fresh("i");
                    let idx = self.fresh("idx");
                    let vtmp = self.fresh("v");
                    let load = load_from(elem, &atmp, &itmp);
                    let cmp = self.eq_code(elem, &vtmp, &btmp);
                    let search = format!(
                        "({{ RamArr* {atmp} = {ac}; {} {btmp} = {bc}; int64_t {idx} = -1; for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if ({cmp}) {{ {idx} = {itmp}; break; }} }} {idx}; }})",
                        elem.c_name(),
                        elem.c_name(),
                        load
                    );
                    return Ok((format!("(({}) >= 0)", search), CType::Bool));
                }
                Err(format!(
                    "{}: `contains`/`antargata` expects a Str or an array as its first argument, found {}",
                    line_no,
                    at.name()
                ))
            }
            "replace" => {
                if args.len() != 3 {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects 3 arguments (string, old, new), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (oc, ot) = self.emit_expr(&args[1])?;
                let (nc, nt) = self.emit_expr(&args[2])?;
                if st != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a Str, found {}",
                        line_no,
                        st.name()
                    ));
                }
                if ot != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a Str to replace, found {}",
                        line_no,
                        ot.name()
                    ));
                }
                if nt != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a replacement Str, found {}",
                        line_no,
                        nt.name()
                    ));
                }
                let stmp = self.fresh("s");
                let otmp = self.fresh("old");
                let ntmp = self.fresh("neu");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; const char* {} = {}; ram_str_replace({}, {}, {}); }})",
                        stmp, sc, otmp, oc, ntmp, nc, stmp, otmp, ntmp
                    ),
                    CType::Str,
                ))
            }
            "index_of" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `index_of`/`suchi` expects 2 arguments (string and substring, or array and element), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if at == CType::Str {
                    if bt != CType::Str {
                        return Err(format!(
                            "{}: `index_of`/`suchi` expects Str arguments, found {}",
                            line_no,
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; const char* {} = {}; ram_str_index_of({}, {}); }})",
                            atmp, ac, btmp, bc, atmp, btmp
                        ),
                        CType::Int,
                    ));
                }
                if let Some(elem) = at.elem() {
                    if bt != elem {
                        return Err(format!(
                            "{}: `index_of`/`suchi` expects an element of type {} for this array, found {}",
                            line_no,
                            elem.name(),
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    let itmp = self.fresh("i");
                    let idx = self.fresh("idx");
                    let vtmp = self.fresh("v");
                    let load = load_from(elem, &atmp, &itmp);
                    let cmp = self.eq_code(elem, &vtmp, &btmp);
                    let search = format!(
                        "({{ RamArr* {atmp} = {ac}; {} {btmp} = {bc}; int64_t {idx} = -1; for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if ({cmp}) {{ {idx} = {itmp}; break; }} }} {idx}; }})",
                        elem.c_name(),
                        elem.c_name(),
                        load
                    );
                    return Ok((search, CType::Int));
                }
                Err(format!(
                    "{}: `index_of`/`suchi` expects a Str or an array as its first argument, found {}",
                    line_no,
                    at.name()
                ))
            }
            "fmt" => {
                if args.is_empty() {
                    return Err(format!(
                        "{}: `fmt`/`samskara` expects at least 1 argument (template), got 0",
                        line_no
                    ));
                }
                let (tc, tt) = self.emit_expr(&args[0])?;
                if tt != CType::Str {
                    return Err(format!(
                        "{}: `fmt`/`samskara` expects a Str template, found {}",
                        line_no,
                        tt.name()
                    ));
                }
                let ttmp = self.fresh("tmpl");
                let mut setup = format!("const char* {} = {}; ", ttmp, tc);
                let mut names = Vec::new();
                for a in &args[1..] {
                    let (c, t) = self.emit_expr(a)?;
                    let p = self.fresh("fp");
                    match t {
                        CType::Int => {
                            setup.push_str(&format!("const char* {} = ram_i2s({}); ", p, c))
                        }
                        CType::Float => {
                            setup.push_str(&format!("const char* {} = ram_d2s({}); ", p, c))
                        }
                        CType::Str => setup.push_str(&format!("const char* {} = {}; ", p, c)),
                        CType::Bool => {
                            let bt = self.fresh("fb");
                            setup.push_str(&format!(
                                "bool {} = {}; const char* {} = {} ? \"true\" : \"false\"; ",
                                bt, c, p, bt
                            ));
                        }
                        other => {
                            return Err(format!(
                            "{}: `fmt`/`samskara` expects Int, Float, Bool or Str values, found {}",
                            line_no,
                            other.name()
                        ))
                        }
                    }
                    names.push(p);
                }
                let n = names.len();
                let parts_expr = if n == 0 {
                    "(const char**)0".to_string()
                } else {
                    format!("(const char*[]){{{}}}", names.join(", "))
                };
                Ok((
                    format!("({{ {}ram_fmt({}, {}, {}); }})", setup, ttmp, n, parts_expr),
                    CType::Str,
                ))
            }
            "starts_with" | "ends_with" => {
                let (label, helper) = if canon == "starts_with" {
                    ("`starts_with`/`purvapada`", "ram_str_starts_with")
                } else {
                    ("`ends_with`/`uttarapada`", "ram_str_ends_with")
                };
                if args.len() != 2 {
                    return Err(format!(
                        "{}: {} expects 2 arguments (string, {}), got {}",
                        line_no,
                        label,
                        if canon == "starts_with" {
                            "prefix"
                        } else {
                            "suffix"
                        },
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if at != CType::Str {
                    return Err(format!(
                        "{}: {} expects Str arguments, found {}",
                        line_no,
                        label,
                        at.name()
                    ));
                }
                if bt != CType::Str {
                    return Err(format!(
                        "{}: {} expects Str arguments, found {}",
                        line_no,
                        label,
                        bt.name()
                    ));
                }
                let atmp = self.fresh("a");
                let btmp = self.fresh("b");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; {}({}, {}); }})",
                        atmp, ac, btmp, bc, helper, atmp, btmp
                    ),
                    CType::Bool,
                ))
            }
            "file_exists" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `file_exists`/`patra_asti` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `file_exists`/`patra_asti` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let p = self.fresh("p");
                Ok((
                    format!("({{ const char* {} = {}; ram_file_exists({}); }})", p, c, p),
                    CType::Bool,
                ))
            }
            "append_file" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `append_file`/`sanyojay_patra` expects 2 arguments (path, text), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (pc, pt) = self.emit_expr(&args[0])?;
                let (tc, tt) = self.emit_expr(&args[1])?;
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `append_file`/`sanyojay_patra` expects a Str path, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                if tt != CType::Str {
                    return Err(format!(
                        "{}: `append_file`/`sanyojay_patra` expects Str text, found {}",
                        line_no,
                        tt.name()
                    ));
                }
                let ptmp = self.fresh("p");
                let ttmp = self.fresh("t");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_append_file({}, {}); (void)0; }})",
                        ptmp, pc, ttmp, tc, ptmp, ttmp
                    ),
                    CType::Unit,
                ))
            }
            "remove_file" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `remove_file`/`apanay_patra` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `remove_file`/`apanay_patra` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let p = self.fresh("p");
                Ok((
                    format!(
                        "({{ const char* {} = {}; ram_remove_file({}); (void)0; }})",
                        p, c, p
                    ),
                    CType::Unit,
                ))
            }
            "floor" | "ceil" | "round" => {
                let (label, helper) = match canon {
                    "floor" => ("`floor`/`bhumi`", "floor"),
                    "ceil" => ("`ceil`/`vitana`", "ceil"),
                    _ => ("`round`/`vritta`", "round"),
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (Float), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Float {
                    return Err(format!(
                        "{}: {} expects a Float, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("x");
                Ok((
                    format!(
                        "({{ double {} = {}; (int64_t){}({}); }})",
                        tmp, c, helper, tmp
                    ),
                    CType::Int,
                ))
            }
            "min" | "max" => {
                let (label, is_min) = if canon == "min" {
                    ("`min`/`nyunatama`", true)
                } else {
                    ("`max`/`adhikatama`", false)
                };
                if args.len() != 2 {
                    return Err(format!(
                        "{}: {} expects 2 arguments (Int or Float), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if !matches!(at, CType::Int | CType::Float) {
                    return Err(format!(
                        "{}: {} expects Int or Float values, found {}",
                        line_no,
                        label,
                        at.name()
                    ));
                }
                if !matches!(bt, CType::Int | CType::Float) {
                    return Err(format!(
                        "{}: {} expects Int or Float values, found {}",
                        line_no,
                        label,
                        bt.name()
                    ));
                }
                let atmp = self.fresh("a");
                let btmp = self.fresh("b");
                let cmp = if is_min { "<" } else { ">" };
                if at == CType::Int && bt == CType::Int {
                    Ok((
                        format!(
                            "({{ int64_t {} = {}; int64_t {} = {}; {} {} {} ? {} : {}; }})",
                            atmp, ac, btmp, bc, atmp, cmp, btmp, atmp, btmp
                        ),
                        CType::Int,
                    ))
                } else {
                    let conv_a = if at == CType::Int {
                        format!("(double)({})", ac)
                    } else {
                        ac
                    };
                    let conv_b = if bt == CType::Int {
                        format!("(double)({})", bc)
                    } else {
                        bc
                    };
                    Ok((
                        format!(
                            "({{ double {} = {}; double {} = {}; {} {} {} ? {} : {}; }})",
                            atmp, conv_a, btmp, conv_b, atmp, cmp, btmp, atmp, btmp
                        ),
                        CType::Float,
                    ))
                }
            }
            "sort" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `sort`/`kramay` expects 1 argument (array), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                let kind = match t {
                    CType::ArrInt => 0,
                    CType::ArrFloat => 1,
                    CType::ArrStr => 2,
                    CType::ArrBool
                    | CType::ArrStruct(_)
                    | CType::ArrEnum(_)
                    | CType::ArrNested(_) => {
                        return Err(format!(
                            "{}: `sort`/`kramay` expects an array of Int, Float or Str, found {}",
                            line_no,
                            t.name()
                        ))
                    }
                    other => {
                        return Err(format!(
                            "{}: `sort`/`kramay` expects an array, found {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let tmp = self.fresh("arr");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; ram_arr_sort({}, {}); }})",
                        tmp, c, tmp, kind
                    ),
                    t,
                ))
            }
            "reverse" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `reverse`/`viparyay` expects 1 argument (array), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if !matches!(
                    t,
                    CType::ArrInt
                        | CType::ArrFloat
                        | CType::ArrBool
                        | CType::ArrStr
                        | CType::ArrStruct(_)
                        | CType::ArrEnum(_)
                        | CType::ArrNested(_)
                ) {
                    return Err(format!(
                        "{}: `reverse`/`viparyay` expects an array, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("arr");
                Ok((
                    format!("({{ RamArr* {} = {}; ram_arr_reverse({}); }})", tmp, c, tmp),
                    t,
                ))
            }
            "is_int" | "is_float" => {
                let (label, helper) = if canon == "is_int" {
                    ("`is_int`/`purnanka_asti`", "ram_is_i")
                } else {
                    ("`is_float`/`dashamsha_asti`", "ram_is_f")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("s");
                Ok((
                    format!("({{ const char* {} = {}; {}({}); }})", tmp, c, helper, tmp),
                    CType::Bool,
                ))
            }
            "read_all" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `read_all`/`patha_sarvam` expects 0 arguments, got {}",
                        line_no,
                        args.len()
                    ));
                }
                Ok(("ram_read_all()".to_string(), CType::Str))
            }
            "read_lines" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `read_lines`/`patha_panktayah` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `read_lines`/`patha_panktayah` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("p");
                Ok((
                    format!(
                        "({{ const char* {} = {}; ram_read_lines({}); }})",
                        tmp, c, tmp
                    ),
                    CType::ArrStr,
                ))
            }
            "write_lines" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `write_lines`/`likh_panktayah` expects 2 arguments (path, lines), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (pc, pt) = self.emit_expr(&args[0])?;
                let (lc, lt) = self.emit_expr(&args[1])?;
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `write_lines`/`likh_panktayah` expects a Str path, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                if lt != CType::ArrStr {
                    return Err(format!(
                        "{}: `write_lines`/`likh_panktayah` expects a [Str] array of lines, found {}",
                        line_no,
                        lt.name()
                    ));
                }
                let ptmp = self.fresh("p");
                let ltmp = self.fresh("ls");
                Ok((
                    format!(
                        "({{ const char* {} = {}; RamArr* {} = {}; ram_write_lines({}, {}); (void)0; }})",
                        ptmp, pc, ltmp, lc, ptmp, ltmp
                    ),
                    CType::Unit,
                ))
            }
            "to_upper" | "to_lower" => {
                let (label, helper) = if canon == "to_upper" {
                    ("`to_upper`/`maha_akshara`", "ram_ascii_upper")
                } else {
                    ("`to_lower`/`laghu_akshara`", "ram_ascii_lower")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("s");
                Ok((
                    format!("({{ const char* {} = {}; {}({}); }})", tmp, c, helper, tmp),
                    CType::Str,
                ))
            }
            "env" | "env_exists" => {
                let (label, helper) = if canon == "env" {
                    ("`env`/`paryavarana`", "ram_env")
                } else {
                    ("`env_exists`/`paryavarana_asti`", "ram_env_exists")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (name), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str name, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("n");
                let ret = if canon == "env" {
                    CType::Str
                } else {
                    CType::Bool
                };
                Ok((
                    format!("({{ const char* {} = {}; {}({}); }})", tmp, c, helper, tmp),
                    ret,
                ))
            }
            "map_set" => {
                if args.len() != 3 {
                    return Err(format!(
                        "{}: `map_set` expects 3 arguments (map, key, value), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var, inner) = self.mutable_map_var(&args[0], "map_set", line_no)?;
                let (kc, kt) = self.emit_expr(&args[1])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `map_set` key must be Str, found {}",
                        line_no,
                        kt.name()
                    ));
                }
                let (vc, vt) = self.emit_expr_expected(&args[2], Some(inner))?;
                if vt != inner {
                    return Err(format!(
                        "{}: `map_set` expects a value of type {}, found {}",
                        line_no,
                        inner.name(),
                        vt.name()
                    ));
                }
                let mtmp = self.fresh("m");
                let ktmp = self.fresh("k");
                let vtmp = self.fresh("v");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; const char* {} = {}; {} {} = {}; ram_map_set({}, {}, {}); (void)0; }})",
                        mtmp,
                        c_var(&var),
                        ktmp,
                        kc,
                        inner.c_name(),
                        vtmp,
                        vc,
                        mtmp,
                        ktmp,
                        store_u64(inner, &vtmp)
                    ),
                    CType::Unit,
                ))
            }
            "map_get" | "map_remove" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `{}` expects 2 arguments (map, key), got {}",
                        line_no,
                        canon,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                let inner = match mt {
                    CType::Map(inner) => *inner,
                    other => {
                        return Err(format!(
                            "{}: `{}` expects a Map, found {}",
                            line_no,
                            canon,
                            other.name()
                        ))
                    }
                };
                let (kc, kt) = self.emit_expr(&args[1])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `{}` key must be Str, found {}",
                        line_no,
                        canon,
                        kt.name()
                    ));
                }
                let lookup = if canon == "map_remove" {
                    let (var, _) = self.mutable_map_var(&args[0], "map_remove", line_no)?;
                    let _ = mc;
                    format!("ram_map_remove({}, {{K}}, &{{RAW}})", c_var(&var))
                } else {
                    format!("ram_map_lookup({{M}}, {{K}}, &{{RAW}})")
                };
                let et = self.builtin_enum_ct("Option", &[inner]);
                let etn = et.c_name();
                let mtmp = self.fresh("m");
                let ktmp = self.fresh("k");
                let otmp = self.fresh("opt");
                let raw = self.fresh("raw");
                let call = if canon == "map_remove" {
                    lookup.replace("{K}", &ktmp).replace("{RAW}", &raw)
                } else {
                    lookup
                        .replace("{M}", &mtmp)
                        .replace("{K}", &ktmp)
                        .replace("{RAW}", &raw)
                };
                let m_init = if canon == "map_remove" {
                    String::new()
                } else {
                    format!("RamMap* {} = {}; ", mtmp, mc)
                };
                Ok((
                    format!(
                        "({{ {}const char* {} = {}; {} {} = {{0}}; uint64_t {} = 0; if ({}) {{ {}.tag = 0; {}.p0 = {}; }} else {{ {}.tag = 1; }} {}; }})",
                        m_init, ktmp, kc, etn, otmp, raw, call, otmp, otmp, raw, otmp, otmp
                    ),
                    et,
                ))
            }
            "map_has" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `map_has` expects 2 arguments (map, key), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                if !matches!(mt, CType::Map(_)) {
                    return Err(format!(
                        "{}: `map_has` expects a Map, found {}",
                        line_no,
                        mt.name()
                    ));
                }
                let (kc, kt) = self.emit_expr(&args[1])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `map_has` key must be Str, found {}",
                        line_no,
                        kt.name()
                    ));
                }
                let mtmp = self.fresh("m");
                let ktmp = self.fresh("k");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; const char* {} = {}; ram_map_has({}, {}); }})",
                        mtmp, mc, ktmp, kc, mtmp, ktmp
                    ),
                    CType::Bool,
                ))
            }
            "map_keys" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_keys` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                if !matches!(mt, CType::Map(_)) {
                    return Err(format!(
                        "{}: `map_keys` expects a Map, found {}",
                        line_no,
                        mt.name()
                    ));
                }
                let mtmp = self.fresh("m");
                let atmp = self.fresh("a");
                let itmp = self.fresh("i");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; RamArr* {} = ram_arr_new({}->len); for (int64_t {} = 0; {} < {}->len; {}++) {{ ram_arr_push({}, {}); }} {}; }})",
                        mtmp,
                        mc,
                        atmp,
                        mtmp,
                        itmp,
                        itmp,
                        mtmp,
                        itmp,
                        atmp,
                        store_u64(CType::Str, &format!("{}->data[{}].key", mtmp, itmp)),
                        atmp
                    ),
                    CType::ArrStr,
                ))
            }
            "map_values" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_values` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                let inner = match mt {
                    CType::Map(inner) => *inner,
                    other => {
                        return Err(format!(
                            "{}: `map_values` expects a Map, found {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let at = CType::from_elem(inner).ok_or_else(|| {
                    format!("{}: arrays of {} are not supported", line_no, inner.name())
                })?;
                let mtmp = self.fresh("m");
                let atmp = self.fresh("a");
                let itmp = self.fresh("i");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; RamArr* {} = ram_arr_new({}->len); for (int64_t {} = 0; {} < {}->len; {}++) {{ ram_arr_push({}, {}->data[{}].val); }} {}; }})",
                        mtmp, mc, atmp, mtmp, itmp, itmp, mtmp, itmp, atmp, mtmp, itmp, atmp
                    ),
                    at,
                ))
            }
            "map_clear" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_clear` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var, _) = self.mutable_map_var(&args[0], "map_clear", line_no)?;
                let mtmp = self.fresh("m");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; ram_map_clear({}); (void)0; }})",
                        mtmp,
                        c_var(&var),
                        mtmp
                    ),
                    CType::Unit,
                ))
            }
            _ => Err(format!("{}: unknown builtin `{}`", line_no, canon)),
        }
    }
}
