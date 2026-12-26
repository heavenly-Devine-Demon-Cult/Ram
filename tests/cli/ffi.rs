use crate::common::*;

fn compile_c_object(cc: &str, src: &Path, obj: &Path) -> bool {
    Command::new(cc)
        .arg("-c")
        .arg(src)
        .arg("-o")
        .arg(obj)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn find_ar() -> Option<&'static str> {
    for ar in ["ar", "llvm-ar"] {
        let ok = Command::new(ar)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Some(ar);
        }
    }
    None
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

#[test]
fn pointer_builtins_work_in_both_modes_and_with_sanskrit_aliases() {
    let src = r#"struct SuchakKosha { ptr: RawPtr }
dhruva p = ank_suchak(42)
likh_pankti(suchak_ank(p))
likh_pankti(suchak_shunya(p))
likh_pankti(suchak_shunya(shunya_suchak()))
likh_pankti(p == shunya_suchak())
dhruva q = ptr_from_int(42)
likh_pankti(p == q)
likh_pankti(ptr_null() == ptr_from_int(0))
dhruva h1 = SuchakKosha { ptr: p }
dhruva h2 = SuchakKosha { ptr: q }
likh_pankti(h1 == h2)
dhruva xs: [RawPtr] = [p, q]
likh_pankti(xs[0] == xs[1])
"#;
    let (i_ok, i_out, i_err) = run_src("ptr_builtins_interp", src);
    assert!(i_ok, "interpreter pointer builtins failed: {}", i_err);
    let expected = "42\nfalse\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\n";
    assert_eq!(i_out, expected);
    if let Some((ok, out, err)) = build_and_run_src("ptr_builtins_native", src) {
        assert!(ok, "native pointer builtins failed: {}", err);
        assert_eq!(out, expected);
    }
}

#[test]
fn ffi_calls_scalars_strings_pointers_and_callbacks() {
    let Some(cc) = find_cc() else {
        eprintln!("note: skipping FFI call test (no C compiler found)");
        return;
    };
    let dir = workdir("ffi_calls");
    let helper_c = dir.join("ffi_helper.c");
    let helper_o = dir.join("ffi_helper.o");
    write_file(
        &helper_c,
        r#"#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
#include <stdio.h>

int64_t ffi_add(int64_t a, int64_t b) { return a + b; }
double ffi_scale(double x) { return x * 2.5; }
bool ffi_invert(bool b) { return !b; }
const char* ffi_greet(const char* name) {
    static char buf[512];
    snprintf(buf, sizeof buf, "namaste, %s!", name);
    return buf;
}
void* ffi_alloc(int64_t n) { return calloc((size_t)n, 1); }
void ffi_fill(void* p, int64_t n, int64_t v) {
    unsigned char* b = (unsigned char*)p;
    for (int64_t i = 0; i < n; i++) b[i] = (unsigned char)v;
}
int64_t ffi_sum(void* p, int64_t n) {
    unsigned char* b = (unsigned char*)p;
    int64_t total = 0;
    for (int64_t i = 0; i < n; i++) total += b[i];
    return total;
}
void ffi_free(void* p) { free(p); }
int64_t ffi_apply(int64_t (*cb)(int64_t, int64_t), int64_t a, int64_t b) {
    return cb(a, b);
}
void ffi_repeat(void (*cb)(int64_t), int64_t n) {
    for (int64_t i = 0; i < n; i++) cb(i);
}
"#,
    );
    assert!(
        compile_c_object(cc, &helper_c, &helper_o),
        "failed to compile C FFI fixture"
    );

    let main = dir.join("main.ram");
    write_file(
        &main,
        r#"extern "C" {
    fn ffi_add(a: Int, b: Int) -> Int
    fn ffi_scale(x: Float) -> Float
    fn ffi_invert(b: Bool) -> Bool
    fn ffi_greet(name: Str) -> Str
    fn ffi_alloc(n: Int) -> RawPtr
    fn ffi_fill(p: RawPtr, n: Int, v: Int)
    fn ffi_sum(p: RawPtr, n: Int) -> Int
    fn ffi_free(p: RawPtr)
    fn ffi_apply(cb: fn(Int, Int) -> Int, a: Int, b: Int) -> Int
    fn ffi_repeat(cb: fn(Int), n: Int)
}

fn ffi_mul(a: Int, b: Int) -> Int { phala a * b; }
fn ffi_show(i: Int) { likh_pankti(i); }

fn main() {
    likh_pankti(ffi_add(20, 22));
    likh_pankti(ffi_scale(4.0));
    likh_pankti(ffi_invert(true));
    dhruva first = ffi_greet("राम");
    dhruva second = ffi_greet("two");
    likh_pankti(first);
    likh_pankti(second);
    dhruva p = ffi_alloc(4);
    likh_pankti(suchak_shunya(p));
    ffi_fill(p, 4, 3);
    likh_pankti(ffi_sum(p, 4));
    ffi_free(p);
    likh_pankti(ffi_apply(ffi_mul, 6, 7));
    ffi_repeat(ffi_show, 3);
}
main();
"#,
    );

    let (ok, out, err) = check_file(&main);
    assert!(ok, "ram check failed: {}\n{}", out, err);
    let emit = Command::new(ram())
        .arg("emit-c")
        .arg(&main)
        .output()
        .unwrap();
    assert!(emit.status.success());
    let c_text = String::from_utf8_lossy(&emit.stdout);
    assert!(c_text.contains("extern int64_t ffi_add(int64_t a0, int64_t a1);"));
    assert!(c_text.contains("ram_ffi_str("));

    let exe = dir.join("prog");
    let build = Command::new(ram())
        .arg("build")
        .arg(&main)
        .arg("-o")
        .arg(&exe)
        .arg("--link-object")
        .arg(&helper_o)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "ram build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    let expected = "42\n10\nfalse\nnamaste, राम!\nnamaste, two!\nfalse\n12\n42\n0\n1\n2\n";
    assert!(
        run.status.success(),
        "native FFI program failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);

    // The interpreter must reject FFI explicitly rather than diverge silently.
    let (i_ok, _, i_err) = run_file(&main);
    assert!(!i_ok, "interpreter unexpectedly ran an FFI program");
    assert!(
        i_err.contains("interpreter does not execute foreign calls"),
        "missing interpreter FFI diagnostic: {}",
        i_err
    );
    assert!(i_err.contains("ram build"), "{}", i_err);

    // A missing object produces a linker diagnostic that points at the build metadata.
    let bad = Command::new(ram())
        .arg("build")
        .arg(&main)
        .arg("-o")
        .arg(dir.join("missing_link"))
        .arg("--link-object")
        .arg(dir.join("does_not_exist.o"))
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let bad_err = String::from_utf8_lossy(&bad.stderr);
    assert!(
        bad_err.contains("C compiler/linker") && bad_err.contains("link_libs"),
        "unexpected linker diagnostic: {}",
        bad_err
    );
}

#[test]
fn ffi_null_string_and_invalid_utf8_are_checked_at_runtime() {
    let Some(cc) = find_cc() else {
        eprintln!("note: skipping FFI string safety test (no C compiler found)");
        return;
    };
    let dir = workdir("ffi_string_safety");
    let c_file = dir.join("bad_strings.c");
    let obj = dir.join("bad_strings.o");
    write_file(
        &c_file,
        r#"#include <stddef.h>
const char* ffi_null_str(void) { return NULL; }
const char* ffi_bad_utf8(void) {
    static const char bad[] = { (char)0xFF, 0 };
    return bad;
}
"#,
    );
    assert!(compile_c_object(cc, &c_file, &obj));

    for (name, symbol, expected) in [
        ("null_str", "ffi_null_str", "returned NULL for Str"),
        ("bad_utf8", "ffi_bad_utf8", "returned invalid UTF-8 for Str"),
    ] {
        let file = dir.join(format!("{}.ram", name));
        write_file(
            &file,
            &format!(
                "extern \"C\" {{ fn {}() -> Str }}\nlikh_pankti({}());\n",
                symbol, symbol
            ),
        );
        let exe = dir.join(name);
        let build = Command::new(ram())
            .arg("build")
            .arg(&file)
            .arg("-o")
            .arg(&exe)
            .arg("--link-object")
            .arg(&obj)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "build failed: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();
        assert!(!run.status.success(), "{} unexpectedly succeeded", name);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            stderr.contains(expected) && stderr.contains(symbol),
            "unexpected runtime diagnostic: {}",
            stderr
        );
    }
}

#[test]
fn pub_extern_blocks_and_sanskrit_bahya_work_across_modules() {
    let Some(cc) = find_cc() else {
        eprintln!("note: skipping FFI module test (no C compiler found)");
        return;
    };
    let dir = workdir("ffi_modules");
    let c_file = dir.join("lib.c");
    let obj = dir.join("lib.o");
    write_file(
        &c_file,
        r#"#include <stdint.h>
int64_t ffi_add(int64_t a, int64_t b) { return a + b; }
double ffi_scale(double x) { return x * 2.5; }
"#,
    );
    assert!(compile_c_object(cc, &c_file, &obj));
    write_file(
        &dir.join("lib/native.ram"),
        "prakasha bahya \"C\" {\n    fn ffi_add(a: Int, b: Int) -> Int\n}\n",
    );
    let main = dir.join("main.ram");
    write_file(
        &main,
        r#"import "lib/native.ram" as nat
use nat.ffi_add as jodo
bahya "C" {
    fn ffi_scale(x: Float) -> Float
}
likh_pankti(jodo(20, 22))
likh_pankti(ffi_scale(4.0))
"#,
    );
    let (ok, out, err) = check_file(&main);
    assert!(ok, "check failed: {}\n{}", out, err);
    let exe = dir.join("prog");
    let build = Command::new(ram())
        .arg("build")
        .arg(&main)
        .arg("-o")
        .arg(&exe)
        .arg("--link-object")
        .arg(&obj)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "module build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n10\n");
    let (i_ok, _, i_err) = run_file(&main);
    assert!(
        !i_ok && i_err.contains("interpreter does not execute"),
        "{}",
        i_err
    );
}

#[test]
fn paired_ffi_examples_build_and_print_the_same_output() {
    let Some(cc) = find_cc() else {
        eprintln!("note: skipping FFI example test (no C compiler found)");
        return;
    };
    let dir = workdir("ffi_examples");
    let obj = dir.join("ffi_helper.o");
    let helper_c = example("ffi_helper.c");
    assert!(compile_c_object(cc, &helper_c, &obj));
    let expected = "add = 42\nscale = 10\nnamaste, RAM!\nnull = false\nsum = 12\ncallback = 42\n";
    for name in ["ffi_bridge", "ffi_bridge_en"] {
        let file = example(&format!("{}.ram", name));
        let (ok, out, err) = check_file(&file);
        assert!(ok, "ram check failed for {}: {}\n{}", name, out, err);
        let exe = dir.join(name);
        let build = Command::new(ram())
            .arg("build")
            .arg(&file)
            .arg("-o")
            .arg(&exe)
            .arg("--link-object")
            .arg(&obj)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "build failed for {}: {}",
            name,
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();
        assert!(run.status.success(), "{} failed", name);
        assert_eq!(String::from_utf8_lossy(&run.stdout), expected, "{}", name);
    }
}

#[test]
fn ffi_rejects_unsafe_types_signatures_and_callback_mismatches() {
    let cases: [(&str, &str, &str); 13] = [
        (
            "ffi_bad_param",
            "extern \"C\" { fn f(xs: [Int]) -> Int }\n",
            "not supported at the C ABI boundary",
        ),
        (
            "ffi_bad_return_struct",
            "struct P { x: Int }\nextern \"C\" { fn f() -> P }\n",
            "not supported at the C ABI boundary",
        ),
        (
            "ffi_bad_return_callback",
            "extern \"C\" { fn f() -> fn(Int) -> Int }\n",
            "not supported at the C ABI boundary",
        ),
        (
            "ffi_unit_param",
            "extern \"C\" { fn f(x: Unit) }\n",
            "not supported at the C ABI boundary",
        ),
        (
            "ffi_bad_abi",
            "extern \"stdcall\" { fn f() -> Int }\n",
            "unsupported calling convention",
        ),
        (
            "ffi_body",
            "extern \"C\" { fn f() -> Int { phala 1; } }\n",
            "extern declarations have no RAM body",
        ),
        (
            "ffi_nested",
            "fn main() { extern \"C\" { fn f() -> Int } }\nmain();\n",
            "only allowed at the top level",
        ),
        (
            "ffi_generic",
            "extern \"C\" { fn f<T>(x: T) -> T }\n",
            "generic extern functions are not supported",
        ),
        (
            "ffi_non_ascii_symbol",
            "extern \"C\" { fn π() -> Int }\n",
            "ASCII C identifier",
        ),
        (
            "ffi_c_keyword_symbol",
            "extern \"C\" { fn int() -> Int }\n",
            "ASCII C identifier",
        ),
        (
            "ffi_arity",
            "extern \"C\" { fn f(a: Int) -> Int }\nf(1, 2);\n",
            "expects 1 argument(s), got 2",
        ),
        (
            "ffi_callback_mismatch",
            "extern \"C\" { fn apply(cb: fn(Int) -> Int, x: Int) -> Int }\nfn pair(a: Int, b: Int) -> Int { phala a + b; }\napply(pair, 1);\n",
            "callback parameter `cb`",
        ),
        (
            "ffi_callback_lambda",
            "extern \"C\" { fn apply(cb: fn(Int) -> Int, x: Int) -> Int }\napply(fn(x: Int) -> Int { phala x + 1; }, 1);\n",
            "must name a top-level RAM function",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, out, err) = check_src(name, src);
        assert!(!ok, "{} unexpectedly passed check", name);
        let combined = format!("{}\n{}", out, err);
        assert!(
            combined.contains(needle),
            "{}: expected `{}`, got:\n{}",
            name,
            needle,
            combined
        );
    }
}

#[test]
fn ffi_manifest_link_metadata_cache_and_native_test_runner() {
    let Some(cc) = find_cc() else {
        eprintln!("note: skipping FFI manifest test (no C compiler found)");
        return;
    };
    let proj = workdir("ffi_manifest");
    let native = proj.join("native");
    write_file(
        &proj.join("src/main.ram"),
        r#"extern "C" {
    fn ffi_choice() -> Int
    fn ffi_lib_add(a: Int, b: Int) -> Int
}
likh_pankti(ffi_choice())
likh_pankti(ffi_lib_add(20, 22))
"#,
    );
    write_file(
        &native.join("choice1.c"),
        "#include <stdint.h>\nint64_t ffi_choice(void) { return 1; }\n",
    );
    write_file(
        &native.join("choice2.c"),
        "#include <stdint.h>\nint64_t ffi_choice(void) { return 2; }\n",
    );
    write_file(
        &native.join("libadd.c"),
        "#include <stdint.h>\nint64_t ffi_lib_add(int64_t a, int64_t b) { return a + b; }\n",
    );
    assert!(compile_c_object(
        cc,
        &native.join("choice1.c"),
        &native.join("choice1.o")
    ));
    assert!(compile_c_object(
        cc,
        &native.join("choice2.c"),
        &native.join("choice2.o")
    ));
    let lib_obj = native.join("libadd.o");
    assert!(compile_c_object(cc, &native.join("libadd.c"), &lib_obj));

    let mut link_lines = Vec::new();
    if let Some(ar) = find_ar() {
        let archive = native.join("libramffi_linktest.a");
        let _ = fs::remove_file(&archive);
        let made = Command::new(ar)
            .arg("rcs")
            .arg(&archive)
            .arg(&lib_obj)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "ar failed: {}",
            String::from_utf8_lossy(&made.stderr)
        );
        link_lines.push("link_search = [\"native\"]".to_string());
        link_lines.push("link_libs = [\"ramffi_linktest\"]".to_string());
    } else {
        // Without an archiver, link the library object directly and still test
        // array parsing, object linking and cache-key coverage below.
        link_lines.push("link_objects = [\"native/libadd.o\", \"native/choice1.o\"]".to_string());
    }
    let manifest_with = |object: &str| {
        let mut text = String::from(
            "[package]\nname = \"ffi_manifest\"\nversion = \"0.1.0\"\n\n[build]\nopt = \"O0\"\n",
        );
        for line in &link_lines {
            if !line.starts_with("link_objects") {
                text.push_str(line);
                text.push('\n');
            }
        }
        if link_lines.iter().any(|l| l.starts_with("link_objects")) {
            text.push_str(&format!(
                "link_objects = [\"native/libadd.o\", \"{}\"]\n",
                object
            ));
        } else {
            text.push_str(&format!("link_objects = [\"{}\"]\n", object));
        }
        text
    };
    fs::write(proj.join("ram.toml"), manifest_with("native/choice1.o")).unwrap();

    let build = |dir: &Path| {
        let out = Command::new(ram())
            .arg("build")
            .current_dir(dir)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    let (ok, out, err) = build(&proj);
    assert!(ok, "project build failed:\n{}\n{}", out, err);
    let exe = proj.join("target").join("ffi_manifest");
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n42\n");

    // Same generated C, different linked object: the cache key must change.
    fs::write(proj.join("ram.toml"), manifest_with("native/choice2.o")).unwrap();
    let (ok, out, err) = build(&proj);
    assert!(ok, "second project build failed:\n{}\n{}", out, err);
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "2\n42\n");

    // Default `ram test` skips the interpreter for FFI files and runs native.
    write_file(
        &proj.join("tests/ffi_test.ram"),
        r#"extern "C" { fn ffi_lib_add(a: Int, b: Int) -> Int }
fn test_ffi_native_add() {
    samata_pariksha(ffi_lib_add(20, 22), 42)
}
"#,
    );
    let test = Command::new(ram())
        .arg("test")
        .current_dir(&proj)
        .output()
        .unwrap();
    let test_out = String::from_utf8_lossy(&test.stdout);
    assert!(
        test.status.success(),
        "default FFI test failed:\nstdout: {}\nstderr: {}",
        test_out,
        String::from_utf8_lossy(&test.stderr)
    );
    assert!(test_out.contains("interpreter skipped"), "{}", test_out);
    assert!(
        test_out.contains("test result: ok. 1 passed; 0 failed"),
        "{}",
        test_out
    );

    // Explicit interpreter mode reports a clear FFI rejection instead of passing.
    let test_i = Command::new(ram())
        .arg("test")
        .arg("--interp")
        .current_dir(&proj)
        .output()
        .unwrap();
    assert!(!test_i.status.success());
    let ti_out = String::from_utf8_lossy(&test_i.stdout);
    assert!(
        ti_out.contains("interpreter does not execute foreign calls"),
        "{}",
        ti_out
    );
}
