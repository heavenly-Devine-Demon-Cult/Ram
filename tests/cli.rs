//! End-to-end tests for the `ram` CLI: interpreter, static checking and the
//! native C backend. Every feature claimed in the README is exercised here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn ram() -> &'static str {
    env!("CARGO_BIN_EXE_ram")
}

fn workdir(name: &str) -> PathBuf {
    let mut d = std::env::temp_dir();
    d.push(format!("ram_cli_{}_{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run_file(file: &Path) -> (bool, String, String) {
    let out = Command::new(ram()).arg("run").arg(file).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn run_src(name: &str, src: &str) -> (bool, String, String) {
    let dir = workdir(name);
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    run_file(&file)
}

fn check_file(file: &Path) -> (bool, String, String) {
    let out = Command::new(ram()).arg("check").arg(file).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn check_src(name: &str, src: &str) -> (bool, String, String) {
    let dir = workdir(name);
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    check_file(&file)
}

fn find_cc() -> Option<&'static str> {
    for cc in ["clang", "gcc", "cc"] {
        let ok = Command::new(cc)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Some(cc);
        }
    }
    None
}

/// Compile a RAM file natively with `ram build` and execute the binary.
/// Returns None when no C compiler is available on this machine.
fn build_and_run(name: &str, file: &Path) -> Option<(bool, String, String)> {
    if find_cc().is_none() {
        eprintln!(
            "note: skipping native test `{}` (no C compiler found)",
            name
        );
        return None;
    }
    let dir = workdir(&format!("build_{}", name));
    let exe = dir.join("prog");
    let out = Command::new(ram())
        .arg("build")
        .arg(file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram build failed for {}:\nstdout: {}\nstderr: {}",
        name,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    Some((
        run.status.success(),
        String::from_utf8_lossy(&run.stdout).to_string(),
        String::from_utf8_lossy(&run.stderr).to_string(),
    ))
}

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name)
}

const FIB_OUT: &str = "0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n";

const TOUR_OUT: &str = "Namaste, Jagat!\nnegative\nzero\npositive\nodd sum = 25 (big)\naverage = 3.5\npromoted = 3.5\nabs = 7 sqrt = 12 len = 3\nk = 6\nanswer = 42\n";

const DEVA_OUT: &str = "नमस्ते, जगत्!\nयोग = 5\n0\n1\n2\n";

#[test]
fn hello_sanskrit_program_runs() {
    let (ok, out, err) = run_src("hello", "likh_pankti(\"Namaste, Jagat!\")\n");
    assert!(ok, "stderr: {}", err);
    assert_eq!(out, "Namaste, Jagat!\n");
}

#[test]
fn fib_sanskrit_and_english_produce_identical_output() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("fib.ram"));
    assert!(ok_sa, "Sanskrit fib failed: {}", err_sa);
    assert_eq!(out_sa, FIB_OUT);

    let (ok_en, out_en, err_en) = run_file(&example("fib_en.ram"));
    assert!(ok_en, "English fib failed: {}", err_en);
    assert_eq!(out_en, FIB_OUT);
    assert_eq!(out_sa, out_en);
}

#[test]
fn mixed_keyword_tour_runs() {
    let (ok, out, err) = run_file(&example("tour.ram"));
    assert!(ok, "tour failed: {}", err);
    assert_eq!(out, TOUR_OUT);
}

#[test]
fn pure_english_program_matches_sanskrit_program() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("tour.ram"));
    assert!(ok_sa, "tour.ram failed: {}", err_sa);
    let (ok_en, out_en, err_en) = run_file(&example("tour_en.ram"));
    assert!(ok_en, "tour_en.ram failed: {}", err_en);
    assert_eq!(out_en, TOUR_OUT);
    assert_eq!(
        out_sa, out_en,
        "English and Sanskrit programs must produce identical output"
    );
}

#[test]
fn devanagari_program_runs() {
    let (ok, out, err) = run_file(&example("devanagari.ram"));
    assert!(ok, "devanagari failed: {}", err);
    assert_eq!(out, DEVA_OUT);
}

#[test]
fn native_build_matches_interpreter_on_all_examples() {
    let cases: [(&str, &str, &str); 5] = [
        ("fib", "fib.ram", FIB_OUT),
        ("fib_en", "fib_en.ram", FIB_OUT),
        ("tour", "tour.ram", TOUR_OUT),
        ("tour_en", "tour_en.ram", TOUR_OUT),
        ("devanagari", "devanagari.ram", DEVA_OUT),
    ];
    for (name, file, expected) in cases {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, expected, "interpreter output differs for {}", file);

        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", file, n_err);
        assert_eq!(
            n_out, i_out,
            "native and interpreter outputs differ for {}",
            file
        );
    }
}

#[test]
fn static_checks_reject_bad_programs() {
    // Immutable assignment.
    let (ok, _, err) = check_src("immutable", "dhruva x = 1\ncara y = 2\ny = 3\nx = 4\n");
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Type annotation mismatch.
    let (ok, _, err) = check_src("type_mismatch", "dhruva x: purnanka = \"vakya\"\n");
    assert!(!ok);
    assert!(
        err.contains("annotated as Int"),
        "unexpected error: {}",
        err
    );

    // Wrong argument type.
    let (ok, _, err) = check_src(
        "arg_type",
        "kriya f(a: purnanka) -> purnanka { phala a }\nf(\"x\")\n",
    );
    assert!(!ok);
    assert!(
        err.contains("argument of type"),
        "unexpected error: {}",
        err
    );

    // Float remainder is rejected.
    let (ok, _, err) = check_src("float_mod", "likh_pankti(5.0 % 2.0)\n");
    assert!(!ok);
    assert!(err.contains("requires Int"), "unexpected error: {}", err);

    // Undefined variable.
    let (ok, _, err) = check_src("undef", "likh_pankti(ghost)\n");
    assert!(!ok);
    assert!(
        err.contains("undefined variable"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn interpreter_enforces_the_same_static_rules() {
    let (ok, _, err) = run_src("immutable_run", "dhruva x = 1\nx = 2\n");
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    let (ok, _, err) = run_src("type_run", "cara x = 1\nx = 2.5\n");
    assert!(!ok);
    assert!(err.contains("cannot assign"), "unexpected error: {}", err);

    let (ok, _, err) = run_src("ret_run", "kriya f() -> purnanka { phala \"no\" }\nf()\n");
    assert!(!ok);
    assert!(err.contains("returns Int"), "unexpected error: {}", err);
}

#[test]
fn runtime_errors_are_reported_in_both_modes() {
    let src = "cara x = 1\nx = x / 0\n";
    let (ok, _, err) = run_src("divzero_run", src);
    assert!(!ok);
    assert!(
        err.contains("division by zero"),
        "unexpected error: {}",
        err
    );

    if find_cc().is_some() {
        let dir = workdir("divzero_native");
        let file = dir.join("main.ram");
        fs::write(&file, src).unwrap();
        let exe = dir.join("prog");
        let b = Command::new(ram())
            .arg("build")
            .arg(&file)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            b.status.success(),
            "build failed: {}",
            String::from_utf8_lossy(&b.stderr)
        );
        let r = Command::new(&exe).output().unwrap();
        assert!(!r.status.success());
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(
            err.contains("division by zero"),
            "unexpected stderr: {}",
            err
        );
    }
}

#[test]
fn syntax_errors_are_clear_english_diagnostics() {
    let (ok, _, err) = run_src("syntax", "kriya f( -> {\n");
    assert!(!ok);
    assert!(err.contains("expected"), "unexpected error: {}", err);
    assert!(
        err.contains("main.ram"),
        "error should name the file: {}",
        err
    );
}

#[test]
fn functions_can_call_functions_defined_later_and_be_recursive() {
    let src = r#"
kriya main() -> purnanka {
    phala helper(6)
}
kriya helper(n: purnanka) -> purnanka {
    yadi n <= 1 { phala 1 }
    phala n * helper(n - 1)
}
likh_pankti(main())
"#;
    let (ok, out, err) = run_src("factorial", src);
    assert!(ok, "failed: {}", err);
    assert_eq!(out, "720\n");
}

#[test]
fn string_sandhi_and_unicode_length() {
    let src = "dhruva s = \"नमस्ते\" + \" \" + \"जगत्\"\nlikh_pankti(maap(s))\nlikh_pankti(s)\n";
    let (ok, out, err) = run_src("unicode_len", src);
    assert!(ok, "failed: {}", err);
    assert_eq!(out, "11\nनमस्ते जगत्\n");
}

fn build_and_run_src(name: &str, src: &str) -> Option<(bool, String, String)> {
    let dir = workdir(&format!("bsrc_{}", name));
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    build_and_run(name, &file)
}

const ARRAYS_OUT: &str = "nums = [3, 1, 4, 1, 5, 9, 2, 6]\nlen = 8\nsum = 31\nnums[2] = 4\nafter updates = [3, 10, 10, 1, 5, 9, 2, 6]\npush 7 -> [3, 10, 10, 1, 5, 9, 2, 6, 7]\npop -> 7, now [3, 10, 10, 1, 5, 9, 2, 6]\nname: ram\nname: sita\nname: lakshmana\n[Rama, sita, lakshmana]\nweights = [1.5, 2.25, 0.5] total = 4.25\nflags = [true, false, true, false]\npopped = false, now [true, false, true]\nsquares = [0, 1, 4, 9, 16]\n";

#[test]
fn arrays_sanskrit_and_english_programs_match() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("arrays.ram"));
    assert!(ok_sa, "arrays.ram failed: {}", err_sa);
    assert_eq!(out_sa, ARRAYS_OUT);

    let (ok_en, out_en, err_en) = run_file(&example("arrays_en.ram"));
    assert!(ok_en, "arrays_en.ram failed: {}", err_en);
    assert_eq!(out_en, ARRAYS_OUT);
    assert_eq!(
        out_sa, out_en,
        "Sanskrit and English array programs must agree"
    );
}

#[test]
fn arrays_native_build_matches_interpreter() {
    for name in ["arrays.ram", "arrays_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", name, n_err);
        assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", name);
    }
}

#[test]
fn arrays_reference_semantics_aliasing_and_live_iteration() {
    // Arrays are shared reference values: passing or aliasing an array variable
    // lets the callee mutate the same storage; push inside a `for` loop extends
    // the live iteration exactly the same way in both modes.
    let src = r#"
kriya add_all(xs: [purnanka], v: purnanka) -> purnanka {
    // Parameters are immutable bindings; alias into a mutable local to mutate
    // the shared array storage.
    cara ys = xs
    cara i = 0
    yavat i < maap(ys) {
        ys[i] += v
        i = i + 1
    }
    phala maap(ys)
}

cara a = [1, 2, 3]
dhruva b = a
dhruva n = add_all(a, 10)
likh_pankti("n = ", n, " a = ", a, " b = ", b)

cara grow = [1, 2]
prati x madhye grow {
    yadi maap(grow) < 4 {
        yojay(grow, x + 10)
    }
    likh_pankti("item ", x)
}
likh_pankti("grow = ", grow)
"#;
    // Note: `cara i` inside a function is fine; `i = i + 1` requires mutability.
    let expected = "n = 3 a = [11, 12, 13] b = [11, 12, 13]\nitem 1\nitem 2\nitem 11\nitem 12\ngrow = [1, 2, 11, 12]\n";
    let (ok, out, err) = run_src("arrays_alias", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("arrays_alias", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native semantics differ");
    }
}

#[test]
fn iast_keywords_and_builtins_run() {
    let src = r#"
kriyā total(xs: [pūrṇāṅka]) -> pūrṇāṅka {
    cara t = 0
    prati x madhye xs {
        t = t + x
    }
    phala t
}

cara nums = [1, 2, 3]
yojay(nums, 4)
likh_paṅkti("māp = ", māp(nums), " total = ", total(nums))
dhruva last = apanay(nums)
yadi last == 4 {
    likh_paṅkti("popped 4, now ", nums)
} anyathā {
    likh_paṅkti("unexpected")
}
kriyā half(x: daśāṃśa) -> daśāṃśa { phala x / 2.0 }
likh_paṅkti(half(5.0))
"#;
    let expected = "māp = 4 total = 10\npopped 4, now [1, 2, 3]\n2.5\n";
    let (ok, out, err) = run_src("iast", src);
    assert!(ok, "IAST program failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("iast", src) {
        assert!(n_ok, "IAST native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn array_static_errors_are_rejected() {
    // Index assignment to an immutable binding.
    let (ok, _, err) = check_src("arr_imm", "dhruva a = [1, 2]\na[0] = 5\n");
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Compound index assignment also needs mutability.
    let (ok, _, err) = check_src("arr_imm_cmp", "dhruva a = [1, 2]\na[0] += 5\n");
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // push/pop on an immutable array variable.
    let (ok, _, err) = check_src("arr_push_imm", "dhruva a = [1, 2]\nyojay(a, 3)\n");
    assert!(!ok);
    assert!(err.contains("mutable"), "unexpected error: {}", err);

    // push of the wrong element type.
    let (ok, _, err) = check_src("arr_push_ty", "cara a = [1, 2]\nyojay(a, \"x\")\n");
    assert!(!ok);
    assert!(err.contains("cannot push"), "unexpected error: {}", err);

    // Index assignment of the wrong element type.
    let (ok, _, err) = check_src("arr_set_ty", "cara a = [1, 2]\na[0] = 2.5\n");
    assert!(!ok);
    assert!(err.contains("cannot store"), "unexpected error: {}", err);

    // Mixed element types in a literal.
    let (ok, _, err) = check_src("arr_mixed", "dhruva a = [1, \"two\"]\n");
    assert!(!ok);
    assert!(err.contains("same type"), "unexpected error: {}", err);

    // Empty literal without an annotation.
    let (ok, _, err) = check_src("arr_empty", "cara a = []\n");
    assert!(!ok);
    assert!(err.contains("type annotation"), "unexpected error: {}", err);

    // Indexing a non-array.
    let (ok, _, err) = check_src("arr_index_non", "dhruva x = 5\nlikh_pankti(x[0])\n");
    assert!(!ok);
    assert!(err.contains("cannot index"), "unexpected error: {}", err);

    // Non-Int index.
    let (ok, _, err) = check_src(
        "arr_index_float",
        "dhruva a = [1, 2]\nlikh_pankti(a[0.5])\n",
    );
    assert!(!ok);
    assert!(
        err.contains("index must be Int"),
        "unexpected error: {}",
        err
    );

    // Nested array literals still have to agree on their element type.
    let (ok, _, err) = check_src(
        "arr_nested_mismatch",
        "dhruva a = [[1, 2], [\"x\"]]\nlikh_pankti(a)\n",
    );
    assert!(!ok);
    assert!(err.contains("same type"), "unexpected error: {}", err);
}

const STRUCTS_OUT: &str = "a = Bindu { x: 3, y: 4 }\ndurnam(a) = 5\na (unchanged) = Bindu { x: 3, y: 4 }\nb (copy) = Bindu { x: 12, y: 5 }\nc = Bindu { x: 12, y: 5 }\ns = Vidyarthi { nama: Sita, ayu: 20, sthana: Bindu { x: 1.5, y: 2.5 }, sakriya: true }\ns.nama = Sita, s.sthana.x = 1.5\ns updated = Vidyarthi { nama: Sita, ayu: 21, sthana: Bindu { x: 3, y: 5 }, sakriya: true }\nactive? true\ny = Yatra { naam: yatra, padani: [1, 2, 3, 4] }\nfirst step = 1, steps = 4\nstep 1 step 2 step 3 step 4 \n";

#[test]
fn structs_sanskrit_and_english_programs_match() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("structs.ram"));
    assert!(ok_sa, "structs.ram failed: {}", err_sa);
    assert_eq!(out_sa, STRUCTS_OUT);

    let (ok_en, out_en, err_en) = run_file(&example("structs_en.ram"));
    assert!(ok_en, "structs_en.ram failed: {}", err_en);
    assert_eq!(out_en, STRUCTS_OUT);
    assert_eq!(
        out_sa, out_en,
        "Sanskrit and English struct programs must agree"
    );
}

#[test]
fn structs_native_build_matches_interpreter() {
    for name in ["structs.ram", "structs_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", name, n_err);
        assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", name);
    }
}

#[test]
fn structs_value_semantics_and_if_expression() {
    let src = r#"
rachana Kosh {
    v: purnanka
}

kriya bump(b: Kosh) -> Kosh {
    phala Kosh { v: b.v + 1 }
}

kriya classify(b: Kosh) -> vakya {
    yadi b.v > 5 { "bada" } anyatha { "chota" }
}

cara x = Kosh { v: 1 }
cara y = bump(x)
x.v += 10
likh_pankti(x, " ", y)
cara z = yadi x.v > 5 { Kosh { v: x.v * 2 } } anyatha { Kosh { v: 0 } }
likh_pankti(z, " ", classify(z), " ", classify(y))
likh_pankti(Kosh { v: 3 }.v)
"#;
    let expected = "Kosh { v: 11 } Kosh { v: 2 }\nKosh { v: 22 } bada chota\n3\n";
    let (ok, out, err) = run_src("struct_value", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("struct_value", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native semantics differ");
    }
}

#[test]
fn iast_and_devanagari_struct_keyword_run() {
    let src = "racanā Bindu { x: pūrṇāṅka, y: pūrṇāṅka }\ncara b = Bindu { x: 1, y: 2 }\nlikh_paṅkti(b.x + b.y, \" \", b)\n";
    let (ok, out, err) = run_src("iast_struct", src);
    assert!(ok, "IAST struct failed: {}", err);
    assert_eq!(out, "3 Bindu { x: 1, y: 2 }\n");

    let src =
        "रचना बिन्दु { x: पूर्णाङ्क, y: पूर्णाङ्क }\nचर ब = बिन्दु { x: २, y: ३ }\nलिख्_पङ्क्ति(ब.x * ब.y)\n";
    let (ok, out, err) = run_src("deva_struct", src);
    assert!(ok, "Devanagari struct failed: {}", err);
    assert_eq!(out, "6\n");
}

#[test]
fn struct_static_errors_are_rejected() {
    // Immutable field assignment.
    let (ok, _, err) = check_src(
        "st_imm",
        "rachana P { x: purnanka }\ndhruva p = P { x: 1 }\np.x = 2\n",
    );
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Compound field assignment also needs mutability.
    let (ok, _, err) = check_src(
        "st_imm_cmp",
        "rachana P { x: purnanka }\ndhruva p = P { x: 1 }\np.x += 2\n",
    );
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Wrong field type in a literal.
    let (ok, _, err) = check_src(
        "st_lit_ty",
        "rachana P { x: purnanka }\ncara p = P { x: \"no\" }\n",
    );
    assert!(!ok);
    assert!(err.contains("expects Int"), "unexpected error: {}", err);

    // Wrong field type in an assignment.
    let (ok, _, err) = check_src(
        "st_set_ty",
        "rachana P { x: purnanka }\ncara p = P { x: 1 }\np.x = 2.5\n",
    );
    assert!(!ok);
    assert!(err.contains("cannot store"), "unexpected error: {}", err);

    // Unknown / missing / duplicate fields.
    let (ok, _, err) = check_src(
        "st_unknown_f",
        "rachana P { x: purnanka }\ncara p = P { x: 1, y: 2 }\n",
    );
    assert!(!ok);
    assert!(err.contains("has no field"), "unexpected error: {}", err);

    let (ok, _, err) = check_src(
        "st_missing_f",
        "rachana P { x: purnanka, y: purnanka }\ncara p = P { x: 1 }\n",
    );
    assert!(!ok);
    assert!(err.contains("missing field"), "unexpected error: {}", err);

    let (ok, _, err) = check_src("st_dup_f", "rachana P { x: purnanka, x: purnanka }\n");
    assert!(!ok);
    assert!(err.contains("duplicate field"), "unexpected error: {}", err);

    let (ok, _, err) = check_src(
        "st_dup_lit",
        "rachana P { x: purnanka }\ncara p = P { x: 1, x: 2 }\n",
    );
    assert!(!ok);
    assert!(err.contains("more than once"), "unexpected error: {}", err);

    // Unknown struct in literal / annotation.
    let (ok, _, err) = check_src("st_unknown", "cara p = Ghost { x: 1 }\n");
    assert!(!ok);
    assert!(err.contains("unknown struct"), "unexpected error: {}", err);

    let (ok, _, err) = check_src("st_unknown_ann", "cara p: Ghost = 1\n");
    assert!(!ok);
    assert!(
        err.contains("unknown struct type"),
        "unexpected error: {}",
        err
    );

    // Unknown field type in a struct definition.
    let (ok, _, err) = check_src("st_bad_field_ty", "rachana P { x: Ghost }\n");
    assert!(!ok);
    assert!(
        err.contains("unknown struct type"),
        "unexpected error: {}",
        err
    );

    // Recursive by-value structs.
    let (ok, _, err) = check_src("st_recursive", "rachana P { q: Q }\nrachana Q { p: P }\n");
    assert!(!ok);
    assert!(
        err.contains("recursive struct"),
        "unexpected error: {}",
        err
    );

    // Empty struct.
    let (ok, _, err) = check_src("st_empty", "rachana P { }\n");
    assert!(!ok);
    assert!(
        err.contains("at least one field"),
        "unexpected error: {}",
        err
    );

    // Unit field.
    let (ok, _, err) = check_src("st_unit_field", "rachana P { x: shunya }\n");
    assert!(!ok);
    assert!(
        err.contains("cannot have type Unit"),
        "unexpected error: {}",
        err
    );

    // Field access / assignment on a non-struct.
    let (ok, _, err) = check_src("st_field_non", "cara n = 1\ncara m = n.x\n");
    assert!(!ok);
    assert!(
        err.contains("cannot access field"),
        "unexpected error: {}",
        err
    );

    let (ok, _, err) = check_src("st_set_non", "cara n = 1\nn.x = 2\n");
    assert!(!ok);
    assert!(
        err.contains("cannot assign a field"),
        "unexpected error: {}",
        err
    );

    // Nested field assignment through a non-struct intermediate field.
    let (ok, _, err) = check_src(
        "st_nested_bad",
        "rachana A { x: purnanka }\nrachana B { a: A }\ncara b = B { a: A { x: 1 } }\nb.a.x.y = 2\n",
    );
    assert!(!ok);
    assert!(
        err.contains("cannot assign field"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn arrays_of_structs_work_in_both_modes() {
    let src = r#"
rachana Bindu { x: purnanka, y: purnanka }
rachana Kosh { naam: vakya, pts: [Bindu] }

kriya sum_x(ps: [Bindu]) -> purnanka {
    cara t = 0
    prati p madhye ps {
        t = t + p.x
    }
    phala t
}

cara pts = [Bindu { x: 1, y: 2 }, Bindu { x: 3, y: 4 }]
yojay(pts, Bindu { x: 5, y: 6 })
likh_pankti("pts = ", pts)
likh_pankti("len = ", maap(pts), " sum_x = ", sum_x(pts))
pts[1] = Bindu { x: pts[1].x + 10, y: pts[1].y }
likh_pankti("pts after update = ", pts)

cara copy = pts[0]
copy.x = 99
likh_pankti("copy = ", copy, " first = ", pts[0])

dhruva popped = apanay(pts)
likh_pankti("popped = ", popped, " remaining = ", pts)
prati p madhye pts {
    likh_pankti(p.x, "-", p.y)
}

dhruva k = Kosh { naam: "k", pts: pts }
likh_pankti("k = ", k)

cara fresh: [Bindu] = []
yojay(fresh, Bindu { x: 7, y: 8 })
likh_pankti("fresh = ", fresh)
"#;
    let expected = "pts = [Bindu { x: 1, y: 2 }, Bindu { x: 3, y: 4 }, Bindu { x: 5, y: 6 }]\nlen = 3 sum_x = 9\npts after update = [Bindu { x: 1, y: 2 }, Bindu { x: 13, y: 4 }, Bindu { x: 5, y: 6 }]\ncopy = Bindu { x: 99, y: 2 } first = Bindu { x: 1, y: 2 }\npopped = Bindu { x: 5, y: 6 } remaining = [Bindu { x: 1, y: 2 }, Bindu { x: 13, y: 4 }]\n1-2\n13-4\nk = Kosh { naam: k, pts: [Bindu { x: 1, y: 2 }, Bindu { x: 13, y: 4 }] }\nfresh = [Bindu { x: 7, y: 8 }]\n";
    let (ok, out, err) = run_src("arr_struct", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("arr_struct", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native semantics differ");
    }
}

#[test]
fn nested_field_assignment_works_in_both_modes() {
    let src = r#"
rachana Bindu { x: purnanka, y: purnanka }
rachana Kosh { a: Bindu, b: Bindu }
cara k = Kosh { a: Bindu { x: 1, y: 2 }, b: Bindu { x: 10, y: 20 } }
k.a.x += 4
k.b.y *= 3
k.a.y = 99
likh_pankti(k)
"#;
    let expected = "Kosh { a: Bindu { x: 5, y: 99 }, b: Bindu { x: 10, y: 60 } }\n";
    let (ok, out, err) = run_src("nested_field", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("nested_field", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }

    // Immutable root rejects nested field assignment in both modes.
    let bad = "rachana Bindu { x: purnanka }\nrachana Kosh { a: Bindu }\ndhruva k = Kosh { a: Bindu { x: 1 } }\nk.a.x = 2\n";
    let (ok, _, err) = run_src("nested_field_imm", bad);
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);
    let (ok, _, err) = check_src("nested_field_imm_chk", bad);
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Intermediate non-struct rejected in interpreter too.
    let bad2 = "rachana Bindu { x: purnanka }\nrachana Kosh { a: Bindu }\ncara k = Kosh { a: Bindu { x: 1 } }\nk.a.x.y = 2\n";
    let (ok, _, err) = run_src("nested_field_bad", bad2);
    assert!(!ok);
    assert!(
        err.contains("cannot assign field"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn struct_errors_match_in_interpreter() {
    // Immutable field assignment in interpreter.
    let (ok, _, err) = run_src(
        "st_imm_run",
        "rachana P { x: purnanka }\ndhruva p = P { x: 1 }\np.x = 2\n",
    );
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Wrong field type in interpreter.
    let (ok, _, err) = run_src(
        "st_ty_run",
        "rachana P { x: purnanka }\ncara p = P { x: 1 }\np.x = \"no\"\n",
    );
    assert!(!ok);
    assert!(err.contains("cannot store"), "unexpected error: {}", err);

    // Missing field in interpreter.
    let (ok, _, err) = run_src(
        "st_missing_run",
        "rachana P { x: purnanka, y: purnanka }\ncara p = P { x: 1 }\n",
    );
    assert!(!ok);
    assert!(err.contains("missing field"), "unexpected error: {}", err);

    // Recursive struct rejected by interpreter too.
    let (ok, _, err) = run_src("st_rec_run", "rachana P { p: P }\n");
    assert!(!ok);
    assert!(
        err.contains("recursive struct"),
        "unexpected error: {}",
        err
    );

    // Arrays of structs work in the interpreter too (native parity is tested separately).
    let (ok, out, err) = run_src("st_arr_run", "rachana P { x: purnanka }\ndhruva a = [P { x: 1 }, P { x: 2 }]\nprati p madhye a { likh_pankti(p.x) }\n");
    assert!(ok, "interpreter array of structs failed: {}", err);
    assert_eq!(out, "1\n2\n");
}

#[test]
fn array_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "oob",
            "cara a = [1, 2, 3]\nlikh_pankti(a[3])\n",
            "index out of bounds",
        ),
        (
            "neg_index",
            "cara a = [1, 2, 3]\nlikh_pankti(a[0 - 1])\n",
            "index out of bounds",
        ),
        (
            "pop_empty",
            "cara a: [purnanka] = []\nlikh_pankti(apanay(a))\n",
            "empty array",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );

        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

const SLICES_OUT: &str = "length = 11\nfirst = न, last = ्\ngreeting = नमस्\nmiddle = ते\nramaa\nnums = [10, 99, 30, 40, 50]\ntail = [30, 40, 50] copy = [20, 30, 40]\n";

#[test]
fn slices_sanskrit_and_english_programs_match() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("slices.ram"));
    assert!(ok_sa, "slices.ram failed: {}", err_sa);
    assert_eq!(out_sa, SLICES_OUT);
    let (ok_en, out_en, err_en) = run_file(&example("slices_en.ram"));
    assert!(ok_en, "slices_en.ram failed: {}", err_en);
    assert_eq!(out_en, SLICES_OUT);
}

#[test]
fn slices_native_build_matches_interpreter() {
    for name in ["slices.ram", "slices_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", name, n_err);
        assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", name);
    }
}

#[test]
fn string_index_and_slice_unicode_and_arrays_slice_copy() {
    let src = r#"
dhruva s = "नमस्ते जगत्"
likh_pankti(maap(s), " ", s[0], s[1], s[6], s[7])
likh_pankti(s[0..4], "|", s[4..6], "|", s[0..0], "|", s[0..maap(s)])
likh_pankti("hello"[1..4], " ", "hello"[4])
likh_pankti(("ab" + "cd")[1..3])

cara a = [10, 20, 30, 40, 50]
dhruva b = a[1..4]
yojay(a, 60)
likh_pankti(a, " ", b, " len=", maap(b))

rachana P { x: purnanka }
cara ps = [P { x: 1 }, P { x: 2 }, P { x: 3 }]
cara q = ps[0..2]
cara p0 = q[0]
p0.x = 9
q[0] = p0
likh_pankti(ps, " ", q)
"#;
    let expected = "11 नम ज\nनमस्|ते||नमस्ते जगत्\nell o\nbc\n[10, 20, 30, 40, 50, 60] [20, 30, 40] len=3\n[P { x: 1 }, P { x: 2 }, P { x: 3 }] [P { x: 9 }, P { x: 2 }]\n";
    let (ok, out, err) = run_src("slice_ok", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("slice_ok", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native slice semantics differ");
    }
}

#[test]
fn slice_static_errors_are_rejected() {
    for (name, src, needle) in [
        (
            "slice_int",
            "cara n = 5\nlikh_pankti(n[0..1])\n",
            "cannot slice",
        ),
        (
            "slice_idx_int",
            "cara n = 5\nlikh_pankti(n[0])\n",
            "cannot index",
        ),
        (
            "slice_float_idx",
            "dhruva s = \"abc\"\nlikh_pankti(s[1.5])\n",
            "index must be Int",
        ),
        (
            "slice_float_bound",
            "dhruva s = \"abc\"\nlikh_pankti(s[0..1.5])\n",
            "slice bounds must be Int",
        ),
        (
            "slice_str_bound",
            "dhruva s = \"abc\"\nlikh_pankti(s[\"a\"..1])\n",
            "slice bounds must be Int",
        ),
        (
            "slice_assign",
            "dhruva s = \"abc\"\ns[0..1] = \"x\"\n",
            "invalid assignment target",
        ),
    ] {
        let (ok, _, err) = check_src(&format!("st_{}", name), src);
        assert!(!ok, "`{}` unexpectedly accepted", name);
        assert!(err.contains(needle), "error for {} was: {}", name, err);
        let (ok, _, err) = run_src(&format!("st_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interp error for {} was: {}",
            name,
            err
        );
    }
}

#[test]
fn slice_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "str_oob",
            "dhruva s = \"abc\"\nlikh_pankti(s[3])\n",
            "index out of bounds",
        ),
        (
            "str_neg",
            "dhruva s = \"abc\"\nlikh_pankti(s[0 - 1])\n",
            "index out of bounds",
        ),
        (
            "uni_oob",
            "dhruva s = \"नमस्ते\"\nlikh_pankti(s[6])\n",
            "index out of bounds",
        ),
        (
            "str_slice_hi",
            "dhruva s = \"abc\"\nlikh_pankti(s[0..4])\n",
            "slice range out of bounds",
        ),
        (
            "str_slice_rev",
            "dhruva s = \"abc\"\nlikh_pankti(s[2..1])\n",
            "slice range out of bounds",
        ),
        (
            "str_slice_neg",
            "dhruva s = \"abc\"\nlikh_pankti(s[0 - 1..2])\n",
            "slice range out of bounds",
        ),
        (
            "arr_slice_hi",
            "dhruva a = [1, 2, 3]\nlikh_pankti(a[1..4])\n",
            "slice range out of bounds",
        ),
        (
            "arr_slice_lo",
            "dhruva a = [1, 2, 3]\nlikh_pankti(a[0 - 2..2])\n",
            "slice range out of bounds",
        ),
        (
            "arr_slice_rev",
            "dhruva a = [1, 2, 3]\nlikh_pankti(a[2..0])\n",
            "slice range out of bounds",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

// ---- Milestone 3: argv, stdin, files, conversions, exit ----

const IO_OUT: &str = "arg count = 0\nstdin line = []\nfile starts with: // RAM \nn + 1 = -41, f * 2 = 5\nto_str: 123 | 2.5 | true | ok\n";

fn run_io(mut cmd: Command, input: Option<&str>) -> (Option<i32>, String, String) {
    use std::io::Write;
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    if let Some(inp) = input {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(inp.as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn build_exe(name: &str, file: &Path) -> Option<PathBuf> {
    if find_cc().is_none() {
        eprintln!(
            "note: skipping native test `{}` (no C compiler found)",
            name
        );
        return None;
    }
    let dir = workdir(&format!("exe_{}", name));
    let exe = dir.join("prog");
    let out = Command::new(ram())
        .arg("build")
        .arg(file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram build failed for {}:\nstdout: {}\nstderr: {}",
        name,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Some(exe)
}

#[test]
fn io_example_runs_in_both_modes() {
    for name in ["io.ram", "io_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, IO_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("io_example_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, IO_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn cli_args_stdin_and_exit_work_in_both_modes() {
    let src = r#"dhruva a = args()
likh_pankti("n=", maap(a))
prati i in 0..maap(a) {
    likh_pankti(i, ":", a[i])
}
dhruva nama = read_line()
dhruva umar = to_int(read_line())
likh_pankti("nama=", nama, " umar=", umar + 1)
yadi maap(a) > 0 { nirgama(3) }
"#;
    let dir = workdir("io_args");
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let input = "Sita\n20\n";
    let expected = "n=2\n0:alpha\n1:beta\nnama=Sita umar=21\n";

    let mut cmd = Command::new(ram());
    cmd.arg("run").arg(&file).args(["alpha", "beta"]);
    let (code, out, err) = run_io(cmd, Some(input));
    assert_eq!(code, Some(3), "interpreter stderr: {}", err);
    assert_eq!(out, expected);

    if let Some(exe) = build_exe("io_args", &file) {
        let mut cmd = Command::new(&exe);
        cmd.args(["alpha", "beta"]);
        let (ncode, nout, nerr) = run_io(cmd, Some(input));
        assert_eq!(ncode, Some(3), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn files_and_conversions_roundtrip_in_both_modes() {
    let make_src = |target: &str| {
        format!(
            r#"cara target = "{target}"
write_file(target, "prathama\n")
likh_pankti("read1=", read_file(target))
write_file(target, "dvitiiya पंक्ति\n")
likh_pankti("read2=", read_file(target))
likh_pankti("ints=", to_int(" -12 "), ",", to_int("+7"))
likh_pankti("floats=", to_float(" 1.25 "), ",", to_float("-0.5"))
likh_pankti("strs=", to_str(255), ",", to_str(0 - 3), ",", to_str(1.5), ",", to_str(1 == 2), ",", to_str("x"))
"#
        )
    };
    let expected = "read1=prathama\n\nread2=dvitiiya पंक्ति\n\nints=-12,7\nfloats=1.25,-0.5\nstrs=255,-3,1.5,false,x\n";

    let dir = workdir("io_files_interp");
    let src_file = dir.join("main.ram");
    let target = dir.join("data.txt");
    fs::write(&src_file, make_src(&target.to_string_lossy())).unwrap();
    let (ok, out, err) = run_file(&src_file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    assert_eq!(fs::read_to_string(&target).unwrap(), "dvitiiya पंक्ति\n");

    let ndir = workdir("io_files_native_src");
    let nsrc = ndir.join("main.ram");
    let ntarget = ndir.join("data.txt");
    fs::write(&nsrc, make_src(&ntarget.to_string_lossy())).unwrap();
    if let Some(exe) = build_exe("io_files", &nsrc) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
        assert_eq!(fs::read_to_string(&ntarget).unwrap(), "dvitiiya पंक्ति\n");
    }
}

#[test]
fn io_iast_builtins_run_in_both_modes() {
    let src = r#"dhruva a = yukti()
dhruva s = vākya_kuru(42)
dhruva n = pūrṇāṅka_kuru(" 7 ")
dhruva f = daśāṃśa_kuru("1.5")
likh_pankti(s, " ", n + 1, " ", f * 2.0, " ", maap(a))
"#;
    let (ok, out, err) = run_src("io_iast", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, "42 8 3 0\n");
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("io_iast", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, out);
    }
}

#[test]
fn io_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 7] = [
        (
            "read_missing",
            "dhruva s = read_file(\"/nonexistent_ram_xyz/file\")\n",
            "cannot read file `/nonexistent_ram_xyz/file`",
        ),
        (
            "write_missing",
            "write_file(\"/nonexistent_ram_xyz/file\", \"x\")\n",
            "cannot write file `/nonexistent_ram_xyz/file`",
        ),
        (
            "to_int_bad",
            "likh_pankti(to_int(\"abc\"))\n",
            "cannot convert `abc` to Int",
        ),
        ("to_int_empty", "likh_pankti(to_int(\"   \"))\n", "to Int"),
        (
            "to_int_trailing",
            "likh_pankti(to_int(\"12abc\"))\n",
            "to Int",
        ),
        (
            "to_float_bad",
            "likh_pankti(to_float(\"1.2.3\"))\n",
            "to Float",
        ),
        (
            "to_float_empty",
            "likh_pankti(to_float(\"\"))\n",
            "to Float",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("io_rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("io_rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

#[test]
fn io_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 8] = [
        (
            "to_str_arr",
            "likh_pankti(to_str([1, 2]))\n",
            "expects Int, Float, Bool or Str",
        ),
        (
            "to_int_int",
            "likh_pankti(to_int(5))\n",
            "`to_int`/`purnanka_kuru` expects a Str",
        ),
        (
            "to_float_int",
            "likh_pankti(to_float(3))\n",
            "`to_float`/`dashamsha_kuru` expects a Str",
        ),
        (
            "args_arg",
            "likh_pankti(args(1))\n",
            "`args`/`yukti` expects 0 arguments",
        ),
        (
            "read_line_arg",
            "read_line(1)\n",
            "`read_line`/`patha_pankti` expects 0 arguments",
        ),
        (
            "read_file_int",
            "likh_pankti(read_file(1))\n",
            "`read_file`/`patha_patra` expects a Str path",
        ),
        (
            "write_file_text",
            "write_file(\"x\", 1)\n",
            "`write_file`/`likh_patra` expects Str text",
        ),
        (
            "exit_str",
            "exit(\"x\")\n",
            "`exit`/`nirgama` expects an Int code",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("io_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("io_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- String builtins: split, join, trim, contains, replace, index_of ----

const STRINGS_OUT: &str = "parts = [ram, lang, systems] (3)\njoined = ram | lang | systems\ncodepoints = [र, ा, म] (3)\nnamaste = नमस्ते जगत्\ntrimmed = [namaste]\nhas lang = true\nhas xyz = false\nreplace = ॐ-b-ॐ\ninsert = -a-b-c-\nindex = 7\nmissing = -1, empty = 0\nempty join = []\n";

#[test]
fn string_examples_sanskrit_and_english_match_in_both_modes() {
    for name in ["strings.ram", "strings_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, STRINGS_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("strings_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, STRINGS_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn string_builtin_edges_match_in_both_modes() {
    let src = r#"dhruva e: [vakya] = []
likh_pankti("[", sanyojay(e, ","), "]")
likh_pankti(vibhaj("", ""), " ", vibhaj("", ","), " ", vibhaj("a,,b", ","))
likh_pankti(parivartay("aaaa", "aa", "b"))
likh_pankti("[" , shodhay("\t x y \r\n"), "]")
likh_pankti(suchi("ééx", "x"), " ", antargata("", ""), " ", antargata("abc", ""))
"#;
    let expected = "[]\n[] [] [a, , b]\nbb\n[x y]\n2 true true\n";
    let (ok, out, err) = run_src("str_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("str_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn string_builtin_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 11] = [
        (
            "split_str",
            "vibhaj(1, \",\")\n",
            "`split`/`vibhaj` expects a Str",
        ),
        (
            "split_sep",
            "likh_pankti(vibhaj(\"a\", 1))\n",
            "`split`/`vibhaj` expects a Str separator",
        ),
        (
            "split_arity",
            "likh_pankti(vibhaj(\"a\"))\n",
            "`split`/`vibhaj` expects 2 arguments",
        ),
        (
            "join_arr",
            "likh_pankti(sanyojay([1, 2], \",\"))\n",
            "`join`/`sanyojay` expects an array of Str",
        ),
        (
            "join_sep",
            "likh_pankti(sanyojay([\"a\"], 1))\n",
            "`join`/`sanyojay` expects a Str separator",
        ),
        (
            "trim_int",
            "likh_pankti(shodhay(1))\n",
            "`trim`/`shodhay` expects a Str",
        ),
        (
            "trim_arity",
            "likh_pankti(shodhay())\n",
            "`trim`/`shodhay` expects 1 argument",
        ),
        (
            "contains_int",
            "likh_pankti(antargata(\"a\", 1))\n",
            "`contains`/`antargata` expects Str arguments",
        ),
        (
            "replace_new",
            "likh_pankti(parivartay(\"a\", \"a\", 1))\n",
            "`replace`/`parivartay` expects a replacement Str",
        ),
        (
            "index_int",
            "likh_pankti(suchi(\"a\", 1))\n",
            "`index_of`/`suchi` expects Str arguments",
        ),
        (
            "replace_arity",
            "likh_pankti(parivartay(\"a\", \"a\"))\n",
            "`replace`/`parivartay` expects 3 arguments",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("str_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("str_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- Modules: import / agama ----

const MODULES_OUT: &str = "kendra = Bindu { x: 0, y: 0 }\nsthana = Bindu { x: 3, y: 4 }\nduri = 7\nnames = shunya | eka | dvi\n";

#[test]
fn module_examples_sanskrit_and_english_match_in_both_modes() {
    for name in ["modules.ram", "modules_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, MODULES_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("modules_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, MODULES_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn nested_imports_relative_paths_and_import_once() {
    let dir = workdir("modules_nested");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/c.ram"),
        "likh_pankti(\"loading c\")\nkriya cval() -> purnanka { 10 }\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/b.ram"),
        "agama \"c.ram\"\nkriya bval() -> purnanka { cval() + 5 }\n",
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        "agama \"lib/b.ram\"\nimport \"lib/c.ram\"\nlikh_pankti(cval(), \" \", bval())\n",
    )
    .unwrap();
    let expected = "loading c\n10 15\n";
    let (ok, out, err) = run_file(&main);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some(exe) = build_exe("modules_nested", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn import_keyword_spellings_work_in_both_modes() {
    let dir = workdir("modules_spellings");
    fs::write(
        dir.join("lib.ram"),
        "kriya vriddhi(n: purnanka) -> purnanka { n + 1 }\n",
    )
    .unwrap();
    let main = dir.join("main.ram");
    for (i, kw) in ["import", "agama", "āgama", "आगम"].iter().enumerate() {
        fs::write(
            &main,
            format!("{kw} \"lib.ram\"\nlikh_pankti(vriddhi(4))\n"),
        )
        .unwrap();
        let (ok, out, err) = run_file(&main);
        assert!(ok, "{} failed: {}", kw, err);
        assert_eq!(out, "5\n");
        if let Some(exe) = build_exe(&format!("modules_spelling_{}", i), &main) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "{} native stderr: {}", kw, nerr);
            assert_eq!(nout, "5\n");
        }
    }
}

#[test]
fn import_errors_are_reported_in_both_modes() {
    let dir = workdir("modules_err");
    fs::write(dir.join("lib.ram"), "kriya libfn() -> purnanka { 1 }\n").unwrap();
    fs::write(dir.join("x.ram"), "agama \"y.ram\"\n").unwrap();
    fs::write(dir.join("y.ram"), "agama \"x.ram\"\n").unwrap();
    fs::write(dir.join("dup_lib.ram"), "kriya dup() -> purnanka { 1 }\n").unwrap();
    let cases: [(&str, &str, &str); 5] = [
        (
            "missing.ram",
            "import \"nope.ram\"\nlikh_pankti(\"unreachable\")\n",
            "cannot import `nope.ram`",
        ),
        (
            "syntax.ram",
            "import 5\n",
            "expected a string literal path after `import`/`agama`",
        ),
        ("cycle.ram", "agama \"x.ram\"\n", "import cycle"),
        (
            "nested.ram",
            "kriya f() -> purnanka {\n    import \"lib.ram\"\n    1\n}\nlikh_pankti(f())\n",
            "import is only allowed at the top level",
        ),
        (
            "duplicate.ram",
            "import \"dup_lib.ram\"\nkriya dup() -> purnanka { 1 }\nlikh_pankti(\"unreachable\")\n",
            "duplicate function `dup`",
        ),
    ];
    for (name, src, needle) in cases {
        let file = dir.join(name);
        fs::write(&file, src).unwrap();
        let (ok, _, err) = run_file(&file);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_file(&file);
        assert!(!cok, "checker accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- String formatting: fmt / samskara ----

const FMT_OUT: &str = "Namaste, Sita! Next year you are 22.\ntwo before one\n{not a placeholder} = 42\nno args, literal braces { }\nunicode: नमस्ते / 3.5 / true\n7 + 7 = 14\n";

#[test]
fn fmt_examples_sanskrit_and_english_match_in_both_modes() {
    for name in ["fmt.ram", "fmt_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, FMT_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("fmt_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, FMT_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn fmt_edges_match_in_both_modes() {
    let src = r#"dhruva t = "{}: {1} and {}"
likh_pankti(samskara(t, "a", "b"))
likh_pankti("[", samskara(""), "]")
likh_pankti(samskara("{}", 1 == 2), " ", samskara("{}", 0 - 5), " ", samskara("{}", 2.5))
"#;
    let expected = "a: b and b\n[]\nfalse -5 2.5\n";
    let (ok, out, err) = run_src("fmt_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("fmt_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn fmt_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 8] = [
        (
            "fmt_missing",
            "likh_pankti(fmt(\"{}\"))\n",
            "not enough arguments for format placeholder",
        ),
        (
            "fmt_index_oob",
            "likh_pankti(fmt(\"{5}\", \"a\"))\n",
            "not enough arguments for format placeholder",
        ),
        (
            "fmt_bad",
            "likh_pankti(fmt(\"{x}\", 1))\n",
            "invalid format placeholder",
        ),
        (
            "fmt_lone_open",
            "likh_pankti(fmt(\"a {\", 1))\n",
            "invalid format placeholder",
        ),
        (
            "fmt_rbrace",
            "likh_pankti(fmt(\"a } b\"))\n",
            "unmatched `}` in format string",
        ),
        (
            "fmt_unused",
            "likh_pankti(fmt(\"hi\", 1))\n",
            "format argument 1 is never used",
        ),
        (
            "fmt_unused2",
            "likh_pankti(fmt(\"{} {}\", 1))\n",
            "not enough arguments",
        ),
        (
            "fmt_extra",
            "likh_pankti(fmt(\"{} {0}\", 1, 2))\n",
            "format argument 2 is never used",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("fmt_rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("fmt_rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

#[test]
fn fmt_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "fmt_noargs",
            "likh_pankti(fmt())\n",
            "`fmt`/`samskara` expects at least 1 argument",
        ),
        (
            "fmt_tmpl",
            "likh_pankti(fmt(5))\n",
            "`fmt`/`samskara` expects a Str template",
        ),
        (
            "fmt_arr",
            "likh_pankti(fmt(\"{}\", [1, 2]))\n",
            "`fmt`/`samskara` expects Int, Float, Bool or Str values",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("fmt_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("fmt_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- Stdlib helpers: starts_with, ends_with, file helpers, math helpers ----

const STDLIB_OUT: &str = "prefix = true, suffix = true, wrong = false\nexists = true, missing = false\nfloor = 2, -3\nceil = 3, -2\nround = 3, -3, 2\nmin = 3, 2\nmax = 7, -1.5\n";

#[test]
fn stdlib_examples_match_in_both_modes() {
    for name in ["stdlib.ram", "stdlib_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, STDLIB_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("stdlib_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, STDLIB_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn stdlib_file_helpers_and_math_match_in_both_modes() {
    let make_src = |target: &str| {
        format!(
            r#"dhruva p = "{target}"
likh_pankti("e0=", patra_asti(p))
sanyojay_patra(p, "eka\n")
sanyojay_patra(p, "dvi\n")
likh_pankti("e1=", patra_asti(p), " text=[", parivartay(read_file(p), "\n", ";"), "]")
apanay_patra(p)
likh_pankti("e2=", patra_asti(p))
likh_pankti(purvapada("नमस्ते", "नम"), " ", uttarapada("नमस्ते", "स्ते"), " ", purvapada("abc", ""), " ", uttarapada("abc", ""), " ", purvapada("abc", "abcd"), " ", uttarapada("abc", "zabc"))
likh_pankti(bhumi(0.0 - 0.5), " ", vitana(0.5), " ", vritta(0.5), " ", vritta(0.0 - 0.5))
likh_pankti(nyunatama(0 - 2, 0 - 5), " ", adhikatama(0 - 2, 0 - 5), " ", nyunatama(1, 2.5), " ", adhikatama(1, 2.5))
"#
        )
    };
    let expected = "e0=false\ne1=true text=[eka;dvi;]\ne2=false\ntrue true true true false false\n-1 1 1 -1\n-5 -2 1 2.5\n";

    let dir = workdir("stdlib_i");
    let src_file = dir.join("main.ram");
    let target = dir.join("data.txt");
    fs::write(&src_file, make_src(&target.to_string_lossy())).unwrap();
    let (ok, out, err) = run_file(&src_file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    assert!(!target.exists());

    let ndir = workdir("stdlib_n");
    let nsrc = ndir.join("main.ram");
    let ntarget = ndir.join("data.txt");
    fs::write(&nsrc, make_src(&ntarget.to_string_lossy())).unwrap();
    if let Some(exe) = build_exe("stdlib_helpers", &nsrc) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
        assert!(!ntarget.exists());
    }
}

#[test]
fn stdlib_iast_builtins_match_in_both_modes() {
    let src = r#"likh_pankti(pūrvapada("ram", "ra"), " ", uttarapada("ram", "am"), " ", patra_asti("examples/fib.ram"))
likh_pankti(bhūmi(2.9), " ", vitāna(2.1), " ", vṛtta(2.5), " ", nyūnatama(4, 9), " ", adhikatama(4, 9))
"#;
    let expected = "true true true\n2 3 3 4 9\n";
    let (ok, out, err) = run_src("stdlib_iast", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("stdlib_iast", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn stdlib_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 2] = [
        (
            "append_missing_dir",
            "sanyojay_patra(\"/nonexistent_ram_xyz/file\", \"x\")\n",
            "cannot append to file `/nonexistent_ram_xyz/file`",
        ),
        (
            "remove_missing",
            "apanay_patra(\"/nonexistent_ram_xyz/file\")\n",
            "cannot remove file `/nonexistent_ram_xyz/file`",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("stdlib_rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("stdlib_rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

#[test]
fn stdlib_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 12] = [
        (
            "starts_int",
            "likh_pankti(purvapada(\"a\", 1))\n",
            "`starts_with`/`purvapada` expects Str arguments",
        ),
        (
            "ends_int",
            "likh_pankti(uttarapada(1, \"a\"))\n",
            "`ends_with`/`uttarapada` expects Str arguments",
        ),
        (
            "exists_int",
            "likh_pankti(patra_asti(1))\n",
            "`file_exists`/`patra_asti` expects a Str path",
        ),
        (
            "append_text",
            "sanyojay_patra(\"x\", 1)\n",
            "`append_file`/`sanyojay_patra` expects Str text",
        ),
        (
            "remove_int",
            "apanay_patra(1)\n",
            "`remove_file`/`apanay_patra` expects a Str path",
        ),
        (
            "floor_int",
            "likh_pankti(bhumi(1))\n",
            "`floor`/`bhumi` expects a Float",
        ),
        (
            "ceil_str",
            "likh_pankti(vitana(\"x\"))\n",
            "`ceil`/`vitana` expects a Float",
        ),
        (
            "round_bool",
            "likh_pankti(vritta(satya))\n",
            "`round`/`vritta` expects a Float",
        ),
        (
            "min_str",
            "likh_pankti(nyunatama(\"a\", 2))\n",
            "`min`/`nyunatama` expects Int or Float values",
        ),
        (
            "max_str",
            "likh_pankti(adhikatama(1, \"b\"))\n",
            "`max`/`adhikatama` expects Int or Float values",
        ),
        (
            "starts_arity",
            "likh_pankti(purvapada(\"a\"))\n",
            "`starts_with`/`purvapada` expects 2 arguments",
        ),
        (
            "min_arity",
            "likh_pankti(nyunatama(1))\n",
            "`min`/`nyunatama` expects 2 arguments",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("stdlib_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("stdlib_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- Array helpers: sort / kramay and reverse / viparyay ----

const SORTING_OUT: &str = "nums   = [5, 2, 9, 1, 5, 6]\nsorted = [1, 2, 5, 5, 6, 9]\nrev    = [6, 5, 1, 9, 2, 5]\nstrs   = [eka, mata, pita, suta]\nfloats = [-1.5, 0, 2.5, 3.25]\nflags  = [false, true, false, true]\nempty  = [] []\n";

#[test]
fn sorting_examples_match_in_both_modes() {
    for name in ["sorting.ram", "sorting_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, SORTING_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("sorting_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, SORTING_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn sorting_edges_match_in_both_modes() {
    let src = r#"dhruva a = [3, 1, 2]
cara copy = kramay(a)
copy[0] = 99
likh_pankti(a, " ", copy)
dhruva s = ["नमस्ते", "राम", "abc", ""]
likh_pankti(kramay(s))
likh_pankti(kramay([4]), " ", viparyay([4]))
likh_pankti(kramay([2.5, 2.5, 0 - 0.5, 0.0]), " ", viparyay(["x", "y", "z"]))
likh_pankti(क्रमय([7, 5, 6]), " ", विपर्यय([true, false]))
dhruva nan = to_float("nan")
dhruva fs = kramay([nan, 2.0, 0.0 - 1.0, nan])
likh_pankti(fs[0], " ", fs[1], " ", fs[2] != fs[2], " ", fs[3] != fs[3])
"#;
    let expected = "[3, 1, 2] [99, 2, 3]\n[, abc, नमस्ते, राम]\n[4] [4]\n[-0.5, 0, 2.5, 2.5] [z, y, x]\n[5, 6, 7] [false, true]\n-1 2 true true\n";
    let (ok, out, err) = run_src("sorting_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("sorting_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn sorting_works_on_arrays_of_structs_in_both_modes() {
    let src = r#"rachana Bindu {
    x: purnanka
}
dhruva bs = [Bindu { x: 1 }, Bindu { x: 2 }, Bindu { x: 3 }]
likh_pankti(viparyay(bs))
"#;
    let (ok, out, err) = run_src("sorting_structs", src);
    assert!(ok, "interpreter failed: {}", err);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("sorting_structs", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, out);
    }
    assert!(
        out.contains("x: 3") || out.contains("3"),
        "unexpected struct print: {}",
        out
    );
}

#[test]
fn sorting_type_errors_are_rejected_in_both_modes() {
    let struct_case = "rachana Bindu {\n    x: purnanka\n}\ndhruva b = [Bindu { x: 1 }]\nlikh_pankti(kramay(b))\n";
    let cases: [(&str, &str, &str); 6] = [
        (
            "sort_bool",
            "likh_pankti(kramay([satya, asatya]))\n",
            "`sort`/`kramay` expects an array of Int, Float or Str, found [Bool]",
        ),
        (
            "sort_int",
            "likh_pankti(kramay(5))\n",
            "`sort`/`kramay` expects an array, found Int",
        ),
        (
            "reverse_str",
            "likh_pankti(viparyay(\"abc\"))\n",
            "`reverse`/`viparyay` expects an array, found Str",
        ),
        (
            "sort_arity",
            "likh_pankti(kramay())\n",
            "`sort`/`kramay` expects 1 argument (array), got 0",
        ),
        (
            "reverse_arity",
            "likh_pankti(viparyay([1], [2]))\n",
            "`reverse`/`viparyay` expects 1 argument (array), got 2",
        ),
        (
            "sort_structs",
            struct_case,
            "`sort`/`kramay` expects an array of Int, Float or Str, found [Bindu]",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("sorting_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("sorting_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- Input validation helpers and read_all ----

const VALIDATION_OUT: &str = "int   [42] -> 43\nint   [ -7 ] -> -6\nfloat [3.5] -> 7\nfloat [1e3] -> 2000\nbad   [abc]\nbad   []\nbig int ok? false, big float ok? true\n";

#[test]
fn validation_examples_match_in_both_modes() {
    for name in ["validation.ram", "validation_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, VALIDATION_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("validation_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, VALIDATION_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn validation_example_reads_rest_of_stdin_in_both_modes() {
    let expected = format!("{}stdin: [hello\n]\n", VALIDATION_OUT);
    let path = example("validation.ram");
    let (code, out, err) = run_io(
        {
            let mut c = Command::new(ram());
            c.arg("run").arg(&path);
            c
        },
        Some("hello\n"),
    );
    assert_eq!(code, Some(0), "interpreter stderr: {}", err);
    assert_eq!(out, expected);
    if let Some(exe) = build_exe("validation_stdin", &path) {
        let (code, nout, nerr) = run_io(Command::new(&exe), Some("hello\n"));
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn read_line_then_read_all_matches_in_both_modes() {
    let src = r#"likh_pankti("line=[", patha_pankti(), "]")
likh_pankti("rest=[", patha_sarvam(), "]")
"#;
    let expected = "line=[first]\nrest=[second\nthird\n]\n";
    let input = Some("first\r\nsecond\nthird\n");

    let dir = workdir("readall_i");
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let (code, out, err) = run_io(
        {
            let mut c = Command::new(ram());
            c.arg("run").arg(&file);
            c
        },
        input,
    );
    assert_eq!(code, Some(0), "interpreter stderr: {}", err);
    assert_eq!(out, expected);

    let ndir = workdir("readall_n");
    let nfile = ndir.join("main.ram");
    fs::write(&nfile, src).unwrap();
    if let Some(exe) = build_exe("readall", &nfile) {
        let (code, nout, nerr) = run_io(Command::new(&exe), input);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn read_all_with_empty_stdin_matches_in_both_modes() {
    let src = "likh_pankti(\"[\", read_all(), \"]\")\n";
    let (ok, out, err) = run_src("readall_empty", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, "[]\n");
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("readall_empty", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, "[]\n");
    }
}

#[test]
fn validation_edges_and_iast_builtins_match_in_both_modes() {
    let src = r#"likh_pankti(purnanka_asti("0"), " ", purnanka_asti("+12"), " ", purnanka_asti("-9223372036854775808"), " ", purnanka_asti("9223372036854775807"), " ", purnanka_asti("9223372036854775808"))
likh_pankti(purnanka_asti(" 42\n"), " ", purnanka_asti("1.5"), " ", purnanka_asti(""), " ", purnanka_asti("  "), " ", purnanka_asti("12x"), " ", purnanka_asti("0x10"))
likh_pankti(dashamsha_asti("1.5"), " ", dashamsha_asti(" -2.5 "), " ", dashamsha_asti("1e3"), " ", dashamsha_asti("inf"), " ", dashamsha_asti("nan"), " ", dashamsha_asti("abc"), " ", dashamsha_asti(""), " ", dashamsha_asti("1.5x"))
likh_pankti(pūrṇāṅka_asti("12"), " ", daśāṃśa_asti("1.5"))
likh_pankti(पूर्णाङ्क_अस्ति("12"), " ", दशांश_अस्ति("1.5"), " [", पठ_सर्वम्(), "]")
"#;
    let expected = "true true true true false\ntrue false false false false false\ntrue true true true true false false false\ntrue true\ntrue true []\n";
    let (ok, out, err) = run_src("validation_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("validation_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn validation_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "is_int_int",
            "likh_pankti(purnanka_asti(1))\n",
            "`is_int`/`purnanka_asti` expects a Str, found Int",
        ),
        (
            "is_float_bool",
            "likh_pankti(dashamsha_asti(satya))\n",
            "`is_float`/`dashamsha_asti` expects a Str, found Bool",
        ),
        (
            "is_int_arity0",
            "likh_pankti(purnanka_asti())\n",
            "`is_int`/`purnanka_asti` expects 1 argument (string), got 0",
        ),
        (
            "is_float_arity2",
            "likh_pankti(dashamsha_asti(\"1\", \"2\"))\n",
            "`is_float`/`dashamsha_asti` expects 1 argument (string), got 2",
        ),
        (
            "read_all_arity",
            "likh_pankti(patha_sarvam(1))\n",
            "`read_all`/`patha_sarvam` expects 0 arguments, got 1",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("validation_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("validation_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- read_lines and environment helpers ----

const FILES_ENV_OUT: &str = "0: [prathama pankti]\n1: [dvitīya pankti]\n2: []\n3: [tritiya pankti]\nmissing env is empty: true, exists: false\n";

#[test]
fn files_env_examples_match_in_both_modes() {
    for name in ["files_env.ram", "files_env_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, FILES_ENV_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("files_env_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, FILES_ENV_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn read_lines_edges_match_in_both_modes() {
    let src = r#"kriya show(path: vakya) {
    dhruva xs = patha_panktayah(path)
    likh_pankti("-- ", maap(xs))
    cara i = 0
    yavat i < maap(xs) {
        likh_pankti("[", xs[i], "]")
        i += 1
    }
}
dhruva files = yukti()
cara i = 0
yavat i < maap(files) {
    show(files[i])
    i += 1
}
"#;
    let dir = workdir("readlines_edges");
    let cases: [(&str, &str); 6] = [
        ("empty", ""),
        ("simple", "a\nb\n"),
        ("blank", "a\n\nb"),
        ("crlf", "a\r\nb\r\n"),
        ("lone_cr", "abc\r"),
        ("blank_lines", "\n\n"),
    ];
    let mut paths = Vec::new();
    for (name, content) in cases {
        let p = dir.join(format!("{}.txt", name));
        fs::write(&p, content).unwrap();
        paths.push(p);
    }
    let expected =
        "-- 0\n-- 2\n[a]\n[b]\n-- 3\n[a]\n[]\n[b]\n-- 2\n[a]\n[b]\n-- 1\n[abc]\n-- 2\n[]\n[]\n";

    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let mut cmd = Command::new(ram());
    cmd.arg("run").arg(&file);
    for p in &paths {
        cmd.arg(p);
    }
    let (code, out, err) = run_io(cmd, None);
    assert_eq!(code, Some(0), "interpreter stderr: {}", err);
    assert_eq!(out, expected);

    if let Some(exe) = build_exe("readlines_edges", &file) {
        let mut cmd = Command::new(&exe);
        for p in &paths {
            cmd.arg(p);
        }
        let (code, nout, nerr) = run_io(cmd, None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn read_lines_missing_file_errors_in_both_modes() {
    let src = "likh_pankti(patha_panktayah(\"/nonexistent_ram_xyz/file\"))\n";
    let needle = "cannot read file `/nonexistent_ram_xyz/file`";
    let (ok, _, err) = run_src("readlines_missing", src);
    assert!(!ok, "interpreter unexpectedly succeeded");
    assert!(err.contains(needle), "interpreter error was: {}", err);
    if let Some((n_ok, _, n_err)) = build_and_run_src("readlines_missing", src) {
        assert!(!n_ok, "native unexpectedly succeeded");
        assert!(n_err.contains(needle), "native error was: {}", n_err);
    }
}

#[test]
fn read_lines_iast_and_devanagari_aliases_match_in_both_modes() {
    let src = r#"dhruva xs = paṭha_paṅktayaḥ("examples/lines.txt")
likh_pankti(maap(xs), " ", xs[0], " ", xs[3])
dhruva ys = पठ_पङ्क्तयः("examples/lines.txt")
likh_pankti(माप(ys), " ", ys[1])
"#;
    let expected = "4 prathama pankti tritiya pankti\n4 dvitīya pankti\n";
    let (ok, out, err) = run_src("readlines_iast", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("readlines_iast", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn env_helpers_match_in_both_modes() {
    let src = r#"likh_pankti("[", paryavarana("RAM_TEST_VAR"), "] [", paryavarana("RAM_TEST_EMPTY"), "] [", paryavarana("RAM_TEST_MISSING_XYZ"), "]")
likh_pankti(paryavarana_asti("RAM_TEST_VAR"), " ", paryavarana_asti("RAM_TEST_EMPTY"), " ", paryavarana_asti("RAM_TEST_MISSING_XYZ"))
likh_pankti(paryāvaraṇa("RAM_TEST_VAR"), " ", paryāvaraṇa_asti("RAM_TEST_VAR"), " ", पर्यावरण("RAM_TEST_VAR"), " ", पर्यावरण_अस्ति("RAM_TEST_VAR"))
"#;
    let expected = "[namaste] [] []\ntrue true false\nnamaste true namaste true\n";
    let dir = workdir("env_helpers");
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let setup = |cmd: &mut Command| {
        cmd.env("RAM_TEST_VAR", "namaste")
            .env("RAM_TEST_EMPTY", "")
            .env_remove("RAM_TEST_MISSING_XYZ");
    };

    let mut cmd = Command::new(ram());
    cmd.arg("run").arg(&file);
    setup(&mut cmd);
    let (code, out, err) = run_io(cmd, None);
    assert_eq!(code, Some(0), "interpreter stderr: {}", err);
    assert_eq!(out, expected);

    if let Some(exe) = build_exe("env_helpers", &file) {
        let mut cmd = Command::new(&exe);
        setup(&mut cmd);
        let (code, nout, nerr) = run_io(cmd, None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn read_lines_and_env_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "read_lines_int",
            "likh_pankti(patha_panktayah(1))\n",
            "`read_lines`/`patha_panktayah` expects a Str path, found Int",
        ),
        (
            "read_lines_arity",
            "likh_pankti(patha_panktayah())\n",
            "`read_lines`/`patha_panktayah` expects 1 argument (path), got 0",
        ),
        (
            "env_int",
            "likh_pankti(paryavarana(1))\n",
            "`env`/`paryavarana` expects a Str name, found Int",
        ),
        (
            "env_exists_bool",
            "likh_pankti(paryavarana_asti(satya))\n",
            "`env_exists`/`paryavarana_asti` expects a Str name, found Bool",
        ),
        (
            "env_arity",
            "likh_pankti(paryavarana(\"A\", \"B\"))\n",
            "`env`/`paryavarana` expects 1 argument (name), got 2",
        ),
        (
            "env_exists_arity",
            "likh_pankti(paryavarana_asti())\n",
            "`env_exists`/`paryavarana_asti` expects 1 argument (name), got 0",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("files_env_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("files_env_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- for / prati over strings ----

const ITERATE_OUT: &str = "1: न\n2: म\n3: स\n4: ्\n5: त\n6: े\n7: R\n8: A\n9: M\nletters = 9\nfirst word = नमस्ते\nreversed = cba\n";

#[test]
fn iterate_examples_match_in_both_modes() {
    for name in ["iterate.ram", "iterate_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, ITERATE_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("iterate_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, ITERATE_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn string_iteration_edges_match_in_both_modes() {
    let src = r#"dhruva empty = ""
cara n = 0
prati ch madhye empty { n += 1 }
likh_pankti("n=", n)
dhruva s = "aé👍🏽"
prati ch madhye s { likh_pankti("[", ch, "] ", maap(ch)) }
cara out = ""
prati ch madhye "xyz" {
    prati d madhye "12" {
        out = out + ch + d
    }
}
likh_pankti(out)
cara dev = ""
प्रति ch मध्ये "कख" { dev = dev + ch }
likh_pankti(dev)
"#;
    let expected = "n=0\n[a] 1\n[é] 1\n[👍] 1\n[🏽] 1\nx1x2y1y2z1z2\nकख\n";
    let (ok, out, err) = run_src("iterate_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("iterate_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn for_over_non_iterable_is_rejected_in_both_modes() {
    let src = "prati x madhye 5 {\n    likh_pankti(x)\n}\n";
    let needle = "`for`/`prati` expects an array, a string, a Map or a range, found Int";
    let (ok, _, err) = run_src("iterate_type", src);
    assert!(!ok, "interpreter unexpectedly accepted");
    assert!(err.contains(needle), "interpreter error was: {}", err);
    let (cok, _, cerr) = check_src("iterate_type", src);
    assert!(!cok, "checker unexpectedly accepted");
    assert!(cerr.contains(needle), "checker error was: {}", cerr);
}

// ---- contains / index_of on arrays ----

const SEARCH_OUT: &str = "true 1 -1\ntrue 2 -1\ntrue 1\ntrue 2 2\n";

#[test]
fn search_examples_match_in_both_modes() {
    for name in ["search.ram", "search_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, SEARCH_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("search_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, SEARCH_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn array_search_edges_match_in_both_modes() {
    let src = r#"dhruva empty: [purnanka] = []
likh_pankti(antargata(empty, 1), " ", suchi(empty, 1))
likh_pankti(antargata([1, 2, 1], 1), " ", suchi([1, 2, 1], 1), " ", suchi([1, 2, 1], 3))
dhruva nan = to_float("nan")
likh_pankti(antargata([nan, 1.0], nan), " ", suchi([nan, 1.0], nan), " ", suchi([0.0, 1.0], 0.0 - 0.0))
likh_pankti(antargata(["नमस्ते", "राम"], "राम"), " ", suchi(["नमस्ते", "राम"], "राम"))
likh_pankti(suchi("नमस्ते", ""), " ", suchi("abc", "z"), " ", antargata("abc", ""))
"#;
    let expected = "false -1\ntrue 0 -1\nfalse -1 0\ntrue 1\n0 -1 true\n";
    let (ok, out, err) = run_src("search_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("search_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn array_search_type_errors_are_rejected_in_both_modes() {
    let struct_case = "rachana Bindu {\n    x: purnanka\n}\ndhruva bs = [Bindu { x: 1 }]\nlikh_pankti(antargata(bs, 1))\n";
    let cases: [(&str, &str, &str); 6] = [
        (
            "contains_elem_type",
            "likh_pankti(antargata([1, 2], \"2\"))\n",
            "`contains`/`antargata` expects an element of type Int for this array, found Str",
        ),
        (
            "index_elem_type",
            "likh_pankti(suchi([1.5], 1))\n",
            "`index_of`/`suchi` expects an element of type Float for this array, found Int",
        ),
        (
            "contains_first_int",
            "likh_pankti(antargata(5, 5))\n",
            "`contains`/`antargata` expects a Str or an array as its first argument, found Int",
        ),
        (
            "index_first_int",
            "likh_pankti(suchi(5, 5))\n",
            "`index_of`/`suchi` expects a Str or an array as its first argument, found Int",
        ),
        (
            "contains_structs",
            struct_case,
            "`contains`/`antargata` expects an element of type Bindu for this array, found Int",
        ),
        (
            "contains_arity",
            "likh_pankti(antargata([1]))\n",
            "`contains`/`antargata` expects 2 arguments",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("search_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("search_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- write_lines and ASCII case conversion ----

const TEXT_FILES_OUT: &str = "RAM 0.16 BETA!\nram 0.16 beta!\nनमस्ते ABC\nनमस्ते abc\n";

#[test]
fn text_files_examples_match_in_both_modes() {
    for name in ["text_files.ram", "text_files_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, TEXT_FILES_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("text_files_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, TEXT_FILES_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn write_lines_round_trip_matches_in_both_modes() {
    let make_src = |target: &str| {
        format!(
            r#"dhruva p = "{target}"
likh_panktayah(p, ["eka", "", "dvi"])
likh_pankti(parivartay(patha_patra(p), "\n", "|"))
dhruva back = patha_panktayah(p)
likh_pankti(maap(back), " ", sanyojay(back, ","))
dhruva none: [vakya] = []
likh_panktayah(p, none)
likh_pankti("[", patha_patra(p), "] ", maap(patha_panktayah(p)))
apanay_patra(p)
"#
        )
    };
    let expected = "eka||dvi|\n3 eka,,dvi\n[] 0\n";

    let dir = workdir("writelines_i");
    let file = dir.join("main.ram");
    let target = dir.join("out.txt");
    fs::write(&file, make_src(&target.to_string_lossy())).unwrap();
    let (ok, out, err) = run_file(&file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    assert!(!target.exists());

    let ndir = workdir("writelines_n");
    let nfile = ndir.join("main.ram");
    let ntarget = ndir.join("out.txt");
    fs::write(&nfile, make_src(&ntarget.to_string_lossy())).unwrap();
    if let Some(exe) = build_exe("writelines", &nfile) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
        assert!(!ntarget.exists());
    }
}

#[test]
fn text_files_iast_and_devanagari_aliases_match_in_both_modes() {
    let make_src = |target: &str| {
        format!(
            r#"dhruva p = "{target}"
likh_paṅktayaḥ(p, ["a"])
likh_pankti(mahā_akṣara("ab"), " ", laghu_akṣara("AB"), " ", patha_patra(p) == "a\n")
likh_pankti(महा_अक्षर("क"), " ", लघु_अक्षर("क"), " ", maap(पठ_पङ्क्तयः(p)))
लिख्_पङ्क्तयः(p, ["x"])
likh_pankti(parivartay(patha_patra(p), "\n", "|"))
apanay_patra(p)
"#
        )
    };
    let expected = "AB ab true\nक क 1\nx|\n";
    let dir = workdir("textfiles_iast_i");
    let file = dir.join("main.ram");
    let target = dir.join("out.txt");
    fs::write(&file, make_src(&target.to_string_lossy())).unwrap();
    let (ok, out, err) = run_file(&file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);

    let ndir = workdir("textfiles_iast_n");
    let nfile = ndir.join("main.ram");
    let ntarget = ndir.join("out.txt");
    fs::write(&nfile, make_src(&ntarget.to_string_lossy())).unwrap();
    if let Some(exe) = build_exe("textfiles_iast", &nfile) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn write_lines_missing_dir_errors_in_both_modes() {
    let src = "likh_panktayah(\"/nonexistent_ram_xyz/file\", [\"a\"])\n";
    let needle = "cannot write file `/nonexistent_ram_xyz/file`";
    let (ok, _, err) = run_src("writelines_bad", src);
    assert!(!ok, "interpreter unexpectedly succeeded");
    assert!(err.contains(needle), "interpreter error was: {}", err);
    if let Some((n_ok, _, n_err)) = build_and_run_src("writelines_bad", src) {
        assert!(!n_ok, "native unexpectedly succeeded");
        assert!(n_err.contains(needle), "native error was: {}", n_err);
    }
}

#[test]
fn text_files_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 7] = [
        (
            "upper_int",
            "likh_pankti(maha_akshara(1))\n",
            "`to_upper`/`maha_akshara` expects a Str, found Int",
        ),
        (
            "lower_bool",
            "likh_pankti(to_lower(satya))\n",
            "`to_lower`/`laghu_akshara` expects a Str, found Bool",
        ),
        (
            "upper_arity",
            "likh_pankti(maha_akshara())\n",
            "`to_upper`/`maha_akshara` expects 1 argument (string), got 0",
        ),
        (
            "write_lines_path",
            "likh_panktayah(1, [\"a\"])\n",
            "`write_lines`/`likh_panktayah` expects a Str path, found Int",
        ),
        (
            "write_lines_str",
            "likh_panktayah(\"x\", \"a\")\n",
            "`write_lines`/`likh_panktayah` expects a [Str] array of lines, found Str",
        ),
        (
            "write_lines_ints",
            "likh_panktayah(\"x\", [1, 2])\n",
            "`write_lines`/`likh_panktayah` expects a [Str] array of lines, found [Int]",
        ),
        (
            "write_lines_arity",
            "likh_panktayah(\"x\")\n",
            "`write_lines`/`likh_panktayah` expects 2 arguments (path, lines), got 1",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("textfiles_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("textfiles_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- labelled loops ----

const LABELS_OUT: &str = "first hit: 1,2\nsum: 66\nseen: 134\n";

#[test]
fn labels_examples_match_in_both_modes() {
    for name in ["labels.ram", "labels_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, LABELS_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("labels_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, LABELS_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn labelled_jumps_across_array_and_string_loops_match_in_both_modes() {
    let src = r#"cara log = ""
outer: prati i madhye 0..3 {
    prati ch madhye "abc" {
        yadi i == 1 && ch == "b" { viram outer }
        log = log + to_str(i) + ch + " "
    }
}
likh_pankti(log)

cara picked = ""
loop1: prati x madhye [1, 2, 3, 4] {
    prati x2 madhye [10, 20] {
        yadi x == 2 { punah loop1 }
        picked = picked + to_str(x) + ":" + to_str(x2) + " "
    }
}
likh_pankti(picked)

cara deep = ""
a: prati i madhye 0..3 {
    b: prati j madhye 0..3 {
        prati k madhye 0..3 {
            yadi i == 1 && j == 1 && k == 1 { viram a }
            deep = deep + to_str(i) + to_str(j) + to_str(k) + " "
        }
    }
}
likh_pankti(maap(deep))
"#;
    let expected = "0a 0b 0c 1a \n1:10 1:20 3:10 3:20 4:10 4:20 \n";
    let (ok, out, err) = run_src("labels_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert!(out.starts_with(expected), "interpreter output was: {}", out);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("labels_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, out);
    }
}

#[test]
fn bad_loop_jumps_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "break_outside",
            "likh_pankti(1)\nviram\n",
            "`break` outside of a loop",
        ),
        (
            "continue_outside",
            "likh_pankti(1)\npunah\n",
            "`continue` outside of a loop",
        ),
        (
            "break_unknown_label",
            "bahya: prati i madhye 0..2 {\n    viram nope\n}\n",
            "`break` target `nope` is not an enclosing loop",
        ),
        (
            "continue_unknown_label",
            "bahya: prati i madhye 0..2 {\n    punah nope\n}\n",
            "`continue` target `nope` is not an enclosing loop",
        ),
        (
            "break_through_function",
            "kriya f() {\n    viram top\n}\ntop: prati i madhye 0..2 {\n    f()\n}\n",
            "`break` target `top` is not an enclosing loop",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("labels_err_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("labels_err_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- trim_start / trim_end / repeat ----

const TEXT_HELPERS_OUT: &str = "[namaste  ]\n[  namaste]\n[राम राम राम ]\n[]\n";

#[test]
fn text_helpers_examples_match_in_both_modes() {
    for name in ["text_helpers.ram", "text_helpers_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, TEXT_HELPERS_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("text_helpers_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, TEXT_HELPERS_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn trim_and_repeat_edges_match_in_both_modes() {
    let src = r#"likh_pankti(maap(adi_shodhay(" \t\n x ")), " [", adi_shodhay(" \t\n x "), "]")
likh_pankti(maap(anta_shodhay(" x \t\n ")), " [", anta_shodhay(" x \t\n "), "]")
likh_pankti(adi_shodhay(""), "|", anta_shodhay("   "), "|")
likh_pankti(punaravritti("", 100), "|", punaravritti("ab", 3), "|", punaravritti("नम", 2))
likh_pankti("[", ādi_śodhay("  a  "), "] [", anta_śodhay("  a  "), "] [", punarāvṛtti("x", 3), "]")
likh_pankti("[", आदि_शोधय("  a  "), "] [", अन्त_शोधय("  a  "), "] [", पुनरावृत्ति("x", 3), "]")
"#;
    let expected = "2 [x ]\n2 [ x]\n||\n|ababab|नमनम\n[a  ] [  a] [xxx]\n[a  ] [  a] [xxx]\n";
    let (ok, out, err) = run_src("text_helpers_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("text_helpers_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn repeat_negative_count_errors_in_both_modes() {
    let src = "likh_pankti(punaravritti(\"a\", -1))\n";
    let needle = "repeat count must be non-negative, got -1";
    let (ok, _, err) = run_src("repeat_negative", src);
    assert!(!ok, "interpreter unexpectedly succeeded");
    assert!(err.contains(needle), "interpreter error was: {}", err);
    if let Some((n_ok, _, n_err)) = build_and_run_src("repeat_negative", src) {
        assert!(!n_ok, "native unexpectedly succeeded");
        assert!(n_err.contains(needle), "native error was: {}", n_err);
    }
}

#[test]
fn text_helper_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "trim_start_int",
            "likh_pankti(adi_shodhay(1))\n",
            "`trim_start`/`adi_shodhay` expects a Str, found Int",
        ),
        (
            "trim_end_arity",
            "likh_pankti(anta_shodhay())\n",
            "`trim_end`/`anta_shodhay` expects 1 argument (string), got 0",
        ),
        (
            "repeat_str",
            "likh_pankti(punaravritti(1, 2))\n",
            "`repeat`/`punaravritti` expects a Str, found Int",
        ),
        (
            "repeat_count",
            "likh_pankti(punaravritti(\"a\", \"2\"))\n",
            "`repeat`/`punaravritti` expects an Int count, found Str",
        ),
        (
            "repeat_arity",
            "likh_pankti(punaravritti(\"a\"))\n",
            "`repeat`/`punaravritti` expects 2 arguments (string, count), got 1",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("text_helpers_type_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("text_helpers_type_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- enums and pattern matching ----

const ENUMS_OUT: &str = "vritta 2.5 area = 19.625\nayata 3 x 4 area = 12\nbindu area = 0\n";

#[test]
fn enum_examples_match_in_both_modes() {
    for name in ["enums.ram", "enums_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, ENUMS_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("enums_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, ENUMS_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn pattern_examples_match_in_both_modes() {
    let expected = "dhana rina shunya\nushna shita shita\n";
    for name in ["patterns.ram", "patterns_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("patterns_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn literal_pattern_examples_match_in_both_modes() {
    let expected = "zero minus-one big int\nagree agree word\ntrue false pair-zero pair\ntrue false true true\n";
    for name in ["literals.ram", "literals_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("literals_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn nested_array_examples_match_in_both_modes() {
    let cases = [
        (
            "nested_arrays.ram",
            "[[1, 2], [3, 4], [5]]\n3 3\ntrue false\ntrue 2\ntrue true\ntrue 0\ntrue\npeti { grid: [[1, 2], [3, 4], [5]], b: [bindu { x: 1, naam: ram }, bindu { x: 2, naam: ram }] }\n",
        ),
        (
            "nested_arrays_en.ram",
            "[[1, 2], [3, 4], [5]]\n3 3\ntrue false\ntrue 2\ntrue true\ntrue 0\ntrue\nBox { grid: [[1, 2], [3, 4], [5]], points: [Point { x: 1, name: ram }, Point { x: 2, name: ram }] }\n",
        ),
    ];
    for (name, expected) in cases {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("nested_arrays_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn enum_array_examples_match_in_both_modes() {
    let cases = [
        (
            "enum_arrays.ram",
            "[chinha.rikta, chinha.sankhya(1), chinha.shabda(hi)]\n[chinha.shabda(hi), chinha.sankhya(1), chinha.rikta]\ntrue 2\n[chinha.rikta, chinha.sankhya(1), chinha.shabda(hi), chinha.sankhya(2)]\nchinha.sankhya(2)\nchinha.rikta\nchinha.sankhya(1)\nchinha.shabda(hi)\npeti { vastu: [chinha.rikta, chinha.shabda(s)] }\n",
        ),
        (
            "enum_arrays_en.ram",
            "[Mark.Empty, Mark.Number(1), Mark.Text(hi)]\n[Mark.Text(hi), Mark.Number(1), Mark.Empty]\ntrue 2\n[Mark.Empty, Mark.Number(1), Mark.Text(hi), Mark.Number(2)]\nMark.Number(2)\nMark.Empty\nMark.Number(1)\nMark.Text(hi)\nBox { items: [Mark.Empty, Mark.Text(s)] }\n",
        ),
    ];
    for (name, expected) in cases {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("enum_arrays_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn enum_match_edges_match_in_both_modes() {
    let src = r#"varga result {
    ok(purnanka)
    err(vakya)
    empty
}

varga mix {
    pair(purnanka, dashamsha)
    flag(tarka)
    text(vakya)
}

kriya show(r: result) -> vakya {
    phala milana r {
        result.ok(n) => "ok:" + to_str(n)
        result.err(m) => "err:" + m
        result.empty => "empty"
    }
}

kriya log_result(r: result) {
    milana r {
        ok(n) => likh_pankti("log ok ", n)
        err(_) => likh_pankti("log err")
        empty => likh_pankti("log empty")
    }
}

kriya classify(r: result, sign: result) -> purnanka {
    phala milana r {
        ok(n) => milana sign {
            ok(m) => n + m
            err(_) => n
            empty => -n
        }
        err(_) => 0
        empty => 1
    }
}

kriya make(ok: tarka) -> result {
    yadi ok { phala result.ok(1) }
    phala result.err("no")
}

rachana box {
    label: vakya
    value: result
}

cara x = 10
dhruva r = result.ok(5)
dhruva got = milana r { ok(x) => x, _ => -1 }
likh_pankti(got, " ", x)

likh_pankti(show(r))
likh_pankti(show(result.err("bad")))
likh_pankti(show(result.empty()))
log_result(r)
log_result(result.err("ignored"))
log_result(result.empty)

likh_pankti(classify(result.ok(4), result.ok(3)), " ", classify(result.ok(4), result.err("x")), " ", classify(result.ok(4), result.empty), " ", classify(result.err("x"), result.ok(1)), " ", classify(result.empty, result.ok(1)))
cara cur = result.ok(1)
cur = result.err("x")
likh_pankti(show(cur), " | ", show(make(satya)), " | ", show(make(asatya)))

dhruva b = box { label: "one", value: result.ok(7) }
likh_pankti(b)
cara b2 = box { label: "e", value: result.empty }
b2.value = result.err("bad")
likh_pankti(b2.value)

dhruva m1 = mix.pair(2, 1.5)
dhruva m2 = mix.flag(satya)
dhruva m3 = mix.text("नमस्ते")
likh_pankti(m1, " | ", m2, " | ", m3)

likh_pankti(milana result.ok(9) { ok(n) => n, _ => 99 })

वर्ग परिणाम {
    सफल(purnanka)
    असफल(vakya)
}

kriya दिखा(प: परिणाम) -> vakya {
    phala मिलन प {
        सफल(n) => "सफल " + to_str(n)
        असफल(m) => "असफल " + m
    }
}

dhruva फ1 = परिणाम.सफल(3)
dhruva फ2 = परिणाम.असफल("नहीं")
likh_pankti(दिखा(फ1), " | ", दिखा(फ2))
"#;
    let expected = "\
5 10
\
ok:5
\
err:bad
\
empty
\
log ok 5
\
log err
\
log empty
\
7 4 -4 0 1
\
err:x | ok:1 | err:no
\
box { label: one, value: result.ok(7) }
\
result.err(bad)
\
mix.pair(2, 1.5) | mix.flag(true) | mix.text(नमस्ते)
\
9
\
सफल 3 | असफल नहीं
";
    let (ok, out, err) = run_src("enum_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn enum_and_match_declaration_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "dup_enum",
            "varga A { x }\nvarga A { y }\n",
            "duplicate enum `A`",
        ),
        (
            "dup_variant",
            "varga A { x, x }\n",
            "duplicate variant `x` in enum `A`",
        ),
        (
            "empty_enum",
            "varga A { }\n",
            "enum `A` must have at least one variant",
        ),
        (
            "bad_payload",
            "varga A { x(shunya) }\n",
            "payload field cannot have type Unit",
        ),
        (
            "name_conflict",
            "rachana A { x: purnanka }\nvarga A { y }\n",
            "`A` is defined as both a struct and an enum",
        ),
        (
            "nested_enum",
            "{\n    varga A { x }\n}\n",
            "nested enum definition `A` is not supported",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_decl_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_decl_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn enum_construction_and_pattern_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "unknown_enum",
            "dhruva a = B.x(1)\n",
            "unknown enum `B`",
        ),
        (
            "unknown_variant",
            "varga A { x }\ndhruva a = A.y\n",
            "enum `A` has no variant `y`",
        ),
        (
            "missing_payload",
            "varga A { x(purnanka) }\ndhruva a = A.x\n",
            "variant `A.x` expects 1 value(s)",
        ),
        (
            "extra_payload",
            "varga A { x(purnanka) }\ndhruva a = A.x(1, 2)\n",
            "variant `A.x` expects 1 value(s), got 2",
        ),
        (
            "payload_type",
            "varga A { x(purnanka) }\ndhruva a = A.x(\"s\")\n",
            "value for `A.x` field 1 expects Int, found Str",
        ),
        (
            "match_non_enum",
            "likh_pankti(milana 1 { _ => 2 })\n",
            "`match`/`milana` expects an enum value, found Int",
        ),
        (
            "pattern_variant",
            "varga A { x }\ndhruva a = A.x\nlikh_pankti(milana a { y => 1 })\n",
            "enum `A` has no variant `y`",
        ),
        (
            "pattern_qualifier",
            "varga A { x }\nvarga B { y }\ndhruva a = A.x\nlikh_pankti(milana a { B.y => 1, _ => 2 })\n",
            "pattern enum `B` does not match value of enum `A`",
        ),
        (
            "pattern_arity",
            "varga A { x(purnanka) }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x => 1 })\n",
            "pattern `A.x` expects 1 binding(s), got 0",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_err_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_err_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn duplicate_pattern_binding_is_rejected_in_both_modes() {
    let src = "varga A { x(purnanka, purnanka) }\ndhruva a = A.x(1, 2)\nlikh_pankti(milana a { x(n, n) => n })\n";
    let needle = "duplicate binding `n` in pattern";
    let (ok, _, err) = run_src("enum_dup_binding", src);
    assert!(!ok, "interpreter unexpectedly succeeded");
    assert!(err.contains(needle), "interpreter error was: {}", err);
    let (cok, _, cerr) = check_src("enum_dup_binding", src);
    assert!(!cok, "checker unexpectedly succeeded");
    assert!(cerr.contains(needle), "checker error was: {}", cerr);
}

#[test]
fn non_exhaustive_match_is_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "missing_one",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { y => 1 })\n",
            "non-exhaustive `match`: missing `A.x`",
        ),
        (
            "missing_two",
            "varga A { x, y, z }\ndhruva a = A.x\nlikh_pankti(milana a { y => 1 })\n",
            "non-exhaustive `match`: missing `A.x`, `A.z`",
        ),
        (
            "unreachable_after_wildcard",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { _ => 1, x => 2 })\n",
            "unreachable match arm: wildcard `_` at line 3 already matches every value",
        ),
        (
            "duplicate_variant",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, x => 2, y => 3 })\n",
            "unreachable match arm: variant `A.x` is already covered",
        ),
        (
            "wildcard_after_all",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, y => 2, _ => 3 })\n",
            "unreachable match arm: all variants are already covered",
        ),
        (
            "unused_function",
            "varga A { x, y }\nkriya unused(a: A) -> purnanka { phala milana a { y => 1 } }\nlikh_pankti(0)\n",
            "non-exhaustive `match`: missing `A.x`",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_exh_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_exh_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn exhaustive_match_with_wildcard_and_qualified_variants_works_in_both_modes() {
    let src = "varga A { x, y, z }\ndhruva a = A.y\nlikh_pankti(milana a { A.x => 1, y => 2, _ => 3 })\nlikh_pankti(milana A.z { A.x => 1, A.y => 2, z => 3 })\n";
    let (ok, out, err) = run_src("enum_exh_ok", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, "2\n3\n");
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_exh_ok", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, "2\n3\n");
    }
}

#[test]
fn match_guards_and_or_patterns_work_in_both_modes() {
    let src = r#"varga sign {
    pos(purnanka)
    neg(purnanka)
    zero
}

varga color {
    red
    green
    blue
    other(purnanka)
}

kriya sign_name(s: sign) -> vakya {
    phala milana s {
        pos(n) if n > 0 => "pos"
        neg(n) if n < 0 => "neg"
        pos(_) => "zero-ish"
        neg(_) => "zero-ish"
        zero => "zero"
    }
}

kriya kind(c: color) -> vakya {
    phala milana c {
        red | green => "warm"
        color.blue | other(_) => "cool"
    }
}

kriya fallback(c: color) -> purnanka {
    phala milana c {
        _ if satya => 10
        red | green | blue | other(_) => 20
    }
}

likh_pankti(sign_name(sign.pos(5)), " ", sign_name(sign.neg(-3)), " ", sign_name(sign.pos(0)), " ", sign_name(sign.neg(0)), " ", sign_name(sign.zero))
likh_pankti(kind(color.red), " ", kind(color.green), " ", kind(color.blue), " ", kind(color.other(7)))
likh_pankti(fallback(color.red), " ", fallback(color.blue), " ", fallback(color.other(1)), " ", fallback(color.green))
"#;
    let expected = "pos neg zero-ish zero-ish zero\nwarm warm cool cool\n10 10 10 10\n";
    let (ok, out, err) = run_src("match_guard_or", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("match_guard_or", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn match_guard_and_or_pattern_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 7] = [
        (
            "guard_not_bool",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) if n => 1, _ => 2 })\n",
            "`match` guard must be Bool, found Int",
        ),
        (
            "guarded_not_exhaustive",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x if satya => 1, y => 2 })\n",
            "non-exhaustive `match`: missing `A.x` (guarded arms do not count toward coverage)",
        ),
        (
            "guarded_wildcard_not_exhaustive",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { _ if satya => 1 })\n",
            "non-exhaustive `match`: missing `A.x`, `A.y` (guarded arms do not count toward coverage)",
        ),
        (
            "or_wildcard",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { _ | x => 1, y => 2 })\n",
            "`_` cannot be combined with `|` in a pattern",
        ),
        (
            "or_bindings",
            "varga A { x(purnanka), y(purnanka) }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) | y(m) => 1 })\n",
            "or-pattern alternatives cannot bind names yet; use `_` for payload fields",
        ),
        (
            "or_duplicate",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x | x => 1, y => 2 })\n",
            "unreachable pattern alternative: variant `A.x` appears twice",
        ),
        (
            "or_already_covered",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, x | y => 2 })\n",
            "unreachable pattern alternative: variant `A.x` is already covered",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("guard_or_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("guard_or_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn literal_payload_patterns_work_in_both_modes() {
    let src = r#"varga token {
    num(purnanka)
    dec(dashamsha)
    flag(tarka)
    word(vakya)
    pair(purnanka, vakya)
}

kriya describe(t: token) -> vakya {
    phala milana t {
        num(0) => "zero"
        num(-1) => "minus-one"
        num(n) if n > 100 => "big"
        num(_) => "int"
        dec(-1.5) => "minus-half"
        dec(1.5) => "one-half"
        dec(_) => "float"
        flag(satya) => "true"
        flag(asatya) => "false"
        flag(_) => "bool"
        word("ok") | word("yes") => "agree"
        word(_) => "word"
        pair(0, "zero") => "pair-zero"
        pair(_, _) => "pair"
    }
}

likh_pankti(describe(token.num(0)), " ", describe(token.num(-1)), " ", describe(token.num(200)), " ", describe(token.num(5)))
likh_pankti(describe(token.dec(-1.5)), " ", describe(token.dec(1.5)), " ", describe(token.dec(2.0)), " ", describe(token.flag(satya)), " ", describe(token.flag(asatya)))
likh_pankti(describe(token.word("ok")), " ", describe(token.word("yes")), " ", describe(token.word("no")))
likh_pankti(describe(token.pair(0, "zero")), " ", describe(token.pair(1, "zero")), " ", describe(token.pair(0, "x")))
"#;
    let expected = "zero minus-one big int\nminus-half one-half float true false\nagree agree word\npair-zero pair pair\n";
    let (ok, out, err) = run_src("literal_patterns", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("literal_patterns", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn enum_equality_works_in_both_modes() {
    let src = r#"varga shape {
    bindu
    vritta(dashamsha)
    ayata(purnanka, purnanka)
    label(vakya)
    flag(tarka)
}

dhruva a = shape.vritta(2.5)
dhruva b = shape.vritta(2.5)
dhruva c = shape.vritta(3.0)
likh_pankti(a == b, " ", a != b, " ", a == c, " ", a != c, " ", shape.bindu == shape.bindu, " ", shape.bindu != shape.bindu)
likh_pankti(shape.ayata(2, 3) == shape.ayata(2, 3), " ", shape.ayata(2, 3) == shape.ayata(2, 4))
likh_pankti(shape.label("x") == shape.label("x"), " ", shape.label("x") == shape.label("y"), " ", shape.flag(satya) == shape.flag(satya), " ", shape.flag(satya) == shape.flag(asatya))
likh_pankti(shape.vritta(-0.0) == shape.vritta(0.0), " ", shape.vritta(1.0) != shape.vritta(1.0))
"#;
    let expected =
        "true false false true true false\ntrue false\ntrue false true false\ntrue false\n";
    let (ok, out, err) = run_src("enum_equality", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_equality", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn literal_pattern_and_enum_equality_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "literal_type_mismatch",
            "varga A { x(purnanka) }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(\"s\") => 1, _ => 2 })\n",
            "pattern `A.x` field 1 has type Int, found Str literal",
        ),
        (
            "literal_not_exhaustive",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(0) => 1, y => 2 })\n",
            "non-exhaustive `match`: missing `A.x` (literal patterns do not count toward coverage; add a binding or `_` arm)",
        ),
        (
            "bool_literals_not_exhaustive",
            "varga A { flag(tarka) }\ndhruva a = A.flag(satya)\nlikh_pankti(milana a { flag(satya) => 1, flag(asatya) => 2 })\n",
            "non-exhaustive `match`: missing `A.flag` (literal patterns do not count toward coverage; add a binding or `_` arm)",
        ),
        (
            "unreachable_literal_after_binding",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) => n, x(0) => 2, y => 3 })\n",
            "unreachable match arm: variant `A.x` is already covered",
        ),
        (
            "or_duplicate_literal",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(0) | x(0) => 1, x(_) => 2, y => 3 })\n",
            "unreachable pattern alternative: variant `A.x` appears twice",
        ),
        (
            "or_literal_after_irrefutable",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(_) | x(0) => 1, y => 3 })\n",
            "unreachable pattern alternative: variant `A.x` is already covered by an earlier alternative",
        ),
        (
            "enum_eq_different_types",
            "varga A { x }\nvarga B { x }\nlikh_pankti(A.x == B.x)\n",
            "cannot apply `==` to A and B",
        ),
        (
            "enum_eq_scalar",
            "varga A { x }\nlikh_pankti(A.x == 1)\n",
            "cannot apply `==` to A and Int",
        ),
        (
            "enum_ordering",
            "varga A { x }\nlikh_pankti(A.x < A.x)\n",
            "cannot apply `<` to A and A",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("lit_eq_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("lit_eq_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn enum_arrays_work_in_both_modes() {
    let src = r#"varga A { x, y(purnanka), z(vakya) }
rachana box { items: [A] }

cara xs: [A] = [A.x, A.y(1), A.z("hi")]
likh_pankti(len(xs), " ", xs[0], " ", xs[2])
likh_pankti(xs)
likh_pankti(reverse(xs))
likh_pankti(contains(xs, A.y(1)), " ", contains(xs, A.y(2)), " ", index_of(xs, A.z("hi")), " ", index_of(xs, A.z("no")))
push(xs, A.y(2))
cara last: A = pop(xs)
likh_pankti(len(xs), " ", last)
xs[0] = A.z("new")
likh_pankti(xs[0])
prati a madhye xs { likh_pankti(a) }
cara empty: [A] = []
push(empty, A.x)
likh_pankti(empty)
dhruva b = box { items: [A.x, A.z("s")] }
likh_pankti(b.items[1], " ", b)
kriya first_or(a: [A], fallback: A) -> A {
    yadi len(a) > 0 { phala a[0]; }
    phala fallback;
}
likh_pankti(first_or([A.x, A.y(3)], A.y(9)))
"#;
    let expected = "3 A.x A.z(hi)\n[A.x, A.y(1), A.z(hi)]\n[A.z(hi), A.y(1), A.x]\ntrue false 2 -1\n3 A.y(2)\nA.z(new)\nA.z(new)\nA.y(1)\nA.z(hi)\n[A.x]\nA.z(s) box { items: [A.x, A.z(s)] }\nA.x\n";
    let (ok, out, err) = run_src("enum_arrays", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_arrays", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn enum_array_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 4] = [
        (
            "contains_wrong_enum",
            "varga A { x }\nvarga B { x }\ndhruva xs: [A] = [A.x]\nlikh_pankti(contains(xs, B.x))\n",
            "`contains`/`antargata` expects an element of type A for this array, found B",
        ),
        (
            "contains_scalar",
            "varga A { x }\ndhruva xs: [A] = [A.x]\nlikh_pankti(contains(xs, 1))\n",
            "`contains`/`antargata` expects an element of type A for this array, found Int",
        ),
        (
            "index_of_wrong_enum",
            "varga A { x }\nvarga B { x }\ndhruva xs: [A] = [A.x]\nlikh_pankti(index_of(xs, B.x))\n",
            "`index_of`/`suchi` expects an element of type A for this array, found B",
        ),
        (
            "sort_enum_array",
            "varga A { x, y }\ndhruva xs: [A] = [A.x, A.y]\nlikh_pankti(sort(xs))\n",
            "`sort`/`kramay` expects an array of Int, Float or Str, found [A]",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_arr_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_arr_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn nested_arrays_work_in_both_modes() {
    let src = r#"dhruva grid: [[purnanka]] = [[1, 2], [3, 4], [5]]
likh_pankti(grid)
likh_pankti(len(grid), " ", len(grid[0]), " ", grid[1][0])
likh_pankti(grid == [[1, 2], [3, 4], [5]], " ", grid != [[1, 2], [3, 4]], " ", grid[0] == [1, 2], " ", grid[0] == [1, 3])
likh_pankti(contains(grid, [3, 4]), " ", index_of(grid, [5]), " ", index_of(grid, [9]))
cara g2: [[purnanka]] = []
push(g2, [7, 8])
push(g2, [9])
likh_pankti(g2, " ", reverse(g2), " ", g2[0][1])
prati row madhye g2 { prati n madhye row { likh_pankti(n); } }
cara poprow: [purnanka] = pop(g2)
likh_pankti(poprow, " ", g2)
cara slice: [[purnanka]] = grid[0..2]
likh_pankti(slice)
cara nested: [[[vakya]]] = [[["a", "b"]], [["c"]]]
likh_pankti(nested, " ", nested[0][0][1], " ", contains(nested, [["c"]]))
"#;
    let expected = "[[1, 2], [3, 4], [5]]\n3 2 3\ntrue true true false\ntrue 2 -1\n[[7, 8], [9]] [[9], [7, 8]] 8\n7\n8\n9\n[9] [[7, 8]]\n[[1, 2], [3, 4]]\n[[[a, b]], [[c]]] b true\n";
    let (ok, out, err) = run_src("nested_arrays", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("nested_arrays", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn struct_and_array_equality_and_search_work_in_both_modes() {
    let src = r#"varga rang { lal(purnanka), nil }
rachana bindu { x: purnanka, naam: vakya }
rachana peti { b: [bindu], grid: [[purnanka]], rang: rang }

dhruva b1 = bindu { x: 1, naam: "ram" }
dhruva b2 = bindu { x: 1, naam: "ram" }
dhruva b3 = bindu { x: 2, naam: "ram" }
likh_pankti(b1 == b2, " ", b1 != b3, " ", b1 == b3)
dhruva bs: [bindu] = [b1, b3]
likh_pankti(contains(bs, b2), " ", contains(bs, bindu { x: 2, naam: "ram" }), " ", index_of(bs, bindu { x: 2, naam: "ram" }), " ", index_of(bs, bindu { x: 9, naam: "x" }))
cara bs2 = [b1]
push(bs2, b2)
likh_pankti(bs2 == [b2, b1], " ", bs2 == [b1, b2])
dhruva p1 = peti { b: [b1, b3], grid: [[1, 2]], rang: rang.lal(7) }
dhruva p2 = peti { b: [b1, b3], grid: [[1, 2]], rang: rang.lal(7) }
dhruva p3 = peti { b: [b1, b3], grid: [[1, 3]], rang: rang.lal(7) }
dhruva p4 = peti { b: [b1, b3], grid: [[1, 2]], rang: rang.nil }
likh_pankti(p1 == p2, " ", p1 == p3, " ", p1 == p4)
likh_pankti(p1)
"#;
    let expected = "true true false\ntrue true 1 -1\ntrue true\ntrue false false\npeti { b: [bindu { x: 1, naam: ram }, bindu { x: 2, naam: ram }], grid: [[1, 2]], rang: rang.lal(7) }\n";
    let (ok, out, err) = run_src("struct_array_eq", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("struct_array_eq", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn equality_and_search_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "array_eq_mismatch",
            "dhruva a = [1, 2]\ndhruva b = [\"x\"]\nlikh_pankti(a == b)\n",
            "cannot apply `==` to [Int] and [Str]",
        ),
        (
            "array_ordering",
            "dhruva a = [1, 2]\nlikh_pankti(a < a)\n",
            "cannot apply `<` to [Int] and [Int]",
        ),
        (
            "struct_eq_mismatch",
            "rachana A { x: purnanka }\nrachana B { x: purnanka }\ndhruva a = A { x: 1 }\ndhruva b = B { x: 1 }\nlikh_pankti(a == b)\n",
            "cannot apply `==` to A and B",
        ),
        (
            "struct_ordering",
            "rachana A { x: purnanka }\ndhruva a = A { x: 1 }\nlikh_pankti(a < a)\n",
            "cannot apply `<` to A and A",
        ),
        (
            "search_nested_mismatch",
            "dhruva a: [[purnanka]] = [[1]]\nlikh_pankti(contains(a, 1))\n",
            "`contains`/`antargata` expects an element of type [Int] for this array, found Int",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("eq_err_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("eq_err_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn match_arm_type_mismatch_is_rejected_by_checker() {
    let src = "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) => n, _ => \"s\" })\n";
    let (cok, _, cerr) = check_src("enum_arm_types", src);
    assert!(!cok, "checker unexpectedly accepted mixed arm types");
    assert!(
        cerr.contains("`match` arms have different types: Int and Str"),
        "checker error was: {}",
        cerr
    );
}

// ---- 0.26.0: tuples and automatic memory management ----

#[test]
fn tuples_work_in_both_modes() {
    let src = r#"struct Point { x: Int, y: Int }
fn pair(n: Int, s: Str) -> (Int, Str) {
    return (n * 2, s + "!")
}
let p = pair(21, "ram")
println(p, " ", p.0, " ", p.1)
let q = (1, "a", true, 2.5)
println(q == (1, "a", true, 2.5), " ", q != (1, "a", false, 2.5))
let single = (42,)
println(single, " ", single.0)
let arr = [(1, "a"), (2, "b"), (3, "c")]
println(arr, " ", arr[1].1, " ", index_of(arr, (2, "b")), " ", contains(arr, (9, "z")))
let pt = Point { x: 3, y: 4 }
let mixed = (pt, "tag")
println(mixed, " ", mixed.0.x)
let mut stack: [(Int, Str)] = []
push(stack, (1, "a"))
push(stack, (2, "b"))
println(stack)
println(pop(stack), " ", stack)
stack[0] = (9, "z")
println(stack)
let inner = [(1, "a"), (2, "b")]
println((inner,) == ([(1, "a"), (2, "b")],))
let nested = ((1, "a"), (true, 4.5))
println(nested.0.1, " ", nested.1.0, " ", nested.0.0)
"#;
    let expected = "(42, ram!) 42 ram!\ntrue true\n(42,) 42\n[(1, a), (2, b), (3, c)] b 1 false\n(Point { x: 3, y: 4 }, tag) 3\n[(1, a), (2, b)]\n(2, b) [(1, a)]\n[(9, z)]\ntrue\na true 1\n";
    let (ok, out, err) = run_src("tuples", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("tuples", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn tuple_examples_match_in_both_modes() {
    for name in ["tuples.ram", "tuples_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            return;
        };
        assert!(n_ok, "native failed on {}: {}", name, n_err);
        assert_eq!(
            i_out, n_out,
            "interpreter/native output differed on {}",
            name
        );
        assert!(
            i_out.contains("(42, ram!)"),
            "missing tuple output in {}",
            name
        );
        assert!(
            i_out.contains("true"),
            "missing equality output in {}",
            name
        );
    }
}

#[test]
fn tuple_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "oob",
            "let t = (1, 2)\nprintln(t.2)\n",
            "tuple index .2 out of range for tuple of length 2",
        ),
        (
            "nontuple",
            "let x = 5\nprintln(x.0)\n",
            "cannot access tuple field .0 on a value of type Int",
        ),
        (
            "ordering",
            "let t = (1, 2)\nprintln(t < (1, 3))\n",
            "cannot apply `<` to (Int, Int) and (Int, Int)",
        ),
        (
            "arithmetic",
            "let t = (1, 2)\nprintln(t + (3, 4))\n",
            "cannot apply `+` to (Int, Int) and (Int, Int)",
        ),
        (
            "equality_mismatch",
            "println((1, 2) == (1, \"a\"))\n",
            "cannot apply `==` to (Int, Int) and (Int, Str)",
        ),
        (
            "annotation",
            "let t: (Int, Str) = (1, 2)\n",
            "`t` is annotated as (Int, Str) but the value has type (Int, Int)",
        ),
        (
            "unit",
            "fn f() {}\nlet t = (f(), 1)\n",
            "tuple elements cannot be Unit",
        ),
        (
            "search_mismatch",
            "let a = [(1, \"a\")]\nprintln(contains(a, 1))\n",
            "`contains`/`antargata` expects an element of type (Int, Str) for this array, found Int",
        ),
        (
            "push_mismatch",
            "let mut a = [(1, \"a\")]\npush(a, (2, 3))\n",
            "cannot push (Int, Int) into array of (Int, Str)",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("tuple_err_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("tuple_err_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn native_gc_collects_during_stress_and_preserves_values() {
    if find_cc().is_none() {
        eprintln!("note: skipping GC test (no C compiler found)");
        return;
    }
    let src = r#"struct Point { x: Int, name: Str }
enum Shape {
    Dot(Point),
    Boxed(Option<Point>),
    Values(Result<[Int], Str>)
}
fn pair(n: Int) -> (Int, Str) {
    return (n, "n=" + to_str(n))
}
fn first<T>(xs: [T]) -> Option<T> {
    if len(xs) == 0 { return Option.None }
    return Option.Some(xs[0])
}
let mut total = 0
let mut keep: [Point] = []
let mut shapes: [Shape] = []
let mut options: [Option<Point>] = []
let mut nested_options: [Option<Option<Int>>] = []
let mut i = 0
while i < 800 {
    let xs = [i, i + 1, i + 2]
    let p = Point { x: i, name: "x" + to_str(i) }
    let t = pair(i)
    let nested = [[xs, [i]], [xs]]
    let sh = Shape.Boxed(Option.Some(p))
    let rv = Shape.Values(Result<[Int], Str>.Ok([i, i + 1]))
    let opt: Option<Option<Int>> = Option.Some(Option.None)
    let got = match first(xs) {
        Option.Some(v) => v,
        Option.None => -1
    }
    total += len(xs) + len(nested) + t.0 + p.x + len(t.1) + nested[0][0][1] + got
    if i % 100 == 0 {
        push(keep, p)
    }
    if i % 50 == 0 {
        push(shapes, sh)
        push(shapes, rv)
        push(options, Option.Some(p))
        push(nested_options, opt)
    }
    i += 1
}
println(total)
println(keep)
for p in keep {
    println(p.x, ":", p.name)
}
for s in shapes {
    println(s)
}
for o in options {
    println(o)
}
for o in nested_options {
    println(o)
}
"#;
    let (i_ok, interp_out, i_err) = run_src("gc_stress_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    let dir = workdir("gc_stress");
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let exe = dir.join("prog");
    let built = Command::new(ram())
        .arg("build")
        .arg(&file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "ram build failed: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&exe)
        .env("RAM_GC_THRESHOLD", "2048")
        .env("RAM_GC_LOG", "1")
        .output()
        .unwrap();
    let native_out = String::from_utf8_lossy(&run.stdout).to_string();
    let native_err = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        run.status.success(),
        "native GC stress failed: {}",
        native_err
    );
    assert_eq!(native_out, interp_out);
    assert!(
        native_err.contains("gc: collecting"),
        "GC did not run under the low threshold:\n{}",
        native_err
    );
}

#[test]
fn option_result_generics_and_question_mark_work() {
    let src = r#"struct Point { x: Int, y: Int }
enum Shape {
    Dot(Point),
    Line([Int]),
    Pair((Int, Str))
}
fn safe_div(a: Int, b: Int) -> Result<Int, Str> {
    if b == 0 { return Result<Int, Str>.Err("division by zero") }
    return Result<Int, Str>.Ok(a / b)
}
fn add_one(r: Result<Int, Str>) -> Result<Int, Str> {
    let v = r?
    return Result.Ok(v + 1)
}
fn find(x: Int) -> Option<Int> {
    if x > 0 { return Option.Some(x * 2) }
    return Option.None
}
fn twice(x: Int) -> Option<Int> {
    let v = find(x)?
    return Option.Some(v + 10)
}
fn first<T>(xs: [T]) -> Option<T> {
    if len(xs) == 0 { return Option.None }
    return Option.Some(xs[0])
}
fn last_or<T>(xs: [T], d: T) -> T {
    if len(xs) == 0 { return d }
    return xs[len(xs) - 1]
}
fn id<T, U>(x: T, y: U) -> T { return x }
fn explicit_none() -> Option<Int> {
    let v = Option<Int>.None?
    return Option.Some(v)
}
fn passthrough_opt<T>(o: Option<T>) -> Option<T> {
    let v = o?
    return Option.Some(v)
}
fn passthrough_res<T>(r: Result<T, Str>) -> Result<T, Str> {
    let v = r?
    return Result.Ok(v)
}
fn fail(flag: Bool) -> Result<Int, Str> {
    if flag { return Result<Int, Str>.Err("no") }
    return Result<Int, Str>.Ok(1)
}
fn pass(flag: Bool) -> Result<Int, Str> {
    let v = fail(flag)?
    return Result.Ok(v + 1)
}
match add_one(safe_div(10, 2)) {
    Result.Ok(v) => println(fmt("ok {}", v)),
    Result.Err(e) => println("err ", e)
}
match add_one(safe_div(10, 0)) {
    Result.Ok(v) => println(fmt("ok {}", v)),
    Result.Err(e) => println("err ", e)
}
match twice(5) {
    Option.Some(v) => println(fmt("some {}", v)),
    Option.None => println("none")
}
match twice(-2) {
    Option.Some(v) => println(fmt("some {}", v)),
    Option.None => println("none")
}
let nums = [3, 4]
match first(nums) {
    Option.Some(v) => println(fmt("first {}", v)),
    Option.None => println("empty")
}
let empty: [Int] = []
match first(empty) {
    Option.Some(v) => println(fmt("first {}", v)),
    Option.None => println("empty")
}
println(fmt("{} {} {} {}", id(42, "x"), id("hi", 1), last_or(empty, 99), last_or(["a", "b"], "z")))
println(pass(false), " ", pass(true))
match explicit_none() {
    Option.Some(v) => println(fmt("unexpected {}", v)),
    Option.None => println("explicit none")
}
match passthrough_opt(Option.Some(8)) {
    Option.Some(v) => println(fmt("pass opt {}", v)),
    Option.None => println("pass opt none")
}
match passthrough_opt(Option<Int>.None) {
    Option.Some(v) => println(fmt("pass opt {}", v)),
    Option.None => println("pass opt none")
}
println(passthrough_res(Result<Int, Str>.Ok(3)), " ", passthrough_res(Result<Int, Str>.Err("e")))
let pair: (Result<Int, Str>, Option<Int>) = (Result.Ok(5), Option.None)
println(pair)
let nested: Option<Option<Int>> = Option.Some(Option.None)
println(nested)
let p = Point { x: 3, y: 4 }
let shapes = [Shape.Dot(p), Shape.Line([1, 2]), Shape.Pair((7, "seven"))]
for shape in shapes {
    println(shape)
}
println(Shape.Dot(p) == Shape.Dot(Point { x: 3, y: 4 }))
"#;
    let expected = "ok 6\nerr division by zero\nsome 20\nnone\nfirst 3\nempty\n42 hi 99 b\nResult.Ok(2) Result.Err(no)\nexplicit none\npass opt 8\npass opt none\nResult.Ok(3) Result.Err(e)\n(Result.Ok(5), Option.None)\nOption.Some(Option.None)\nShape.Dot(Point { x: 3, y: 4 })\nShape.Line([1, 2])\nShape.Pair((7, seven))\ntrue\n";
    let (i_ok, i_out, i_err) = run_src("option_result_generics", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("option_result_generics", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn option_result_examples_match_in_both_modes() {
    for (name, file) in [
        ("option_result", "option_result.ram"),
        ("option_result_en", "option_result_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert!(!i_out.is_empty());
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", file);
        }
    }
}

#[test]
fn generic_and_error_handling_mistakes_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 10] = [
        (
            "generic_clash",
            "fn same<T>(a: T, b: T) -> T { return a }\nlet x = same(1, \"a\")\n",
            "type parameter `T` cannot be both Int and Str",
        ),
        (
            "generic_missing",
            "fn make<T>() -> T { return 0 }\nlet x = make()\n",
            "cannot infer type parameter(s) `T`",
        ),
        (
            "reserved_enum",
            "enum Option { A }\n",
            "`Option` is reserved for the built-in enum",
        ),
        (
            "reserved_struct",
            "struct Result { x: Int }\n",
            "`Result` is reserved for the built-in type",
        ),
        (
            "option_exhaustive",
            "fn main() -> Int {\n    let x: Option<Int> = Option.Some(1)\n    return match x { Option.Some(v) => v }\n}\nprintln(main())\n",
            "non-exhaustive `match`: missing `Option.None`",
        ),
        (
            "try_outside_fn",
            "let x = Option.Some(1)?\n",
            "`?` can only be used inside a function",
        ),
        (
            "try_wrong_family",
            "fn f(x: Int) -> Option<Int> { return Option.Some(x) }\nfn g(x: Int) -> Result<Int, Str> { let v = f(x)?\n return Result.Ok(v) }\nprintln(g(1))\n",
            "Result<Int, Str>",
        ),
        (
            "result_needs_type",
            "fn main() -> Int {\n    let x = Result.Ok(1)\n    return 1\n}\nprintln(main())\n",
            "cannot infer the type of `Result.Ok`",
        ),
        (
            "option_payload_type",
            "let x: Option<Str> = Option.Some(1)\n",
            "value for `Option.Some` field 1 expects Str, found Int",
        ),
        (
            "result_payload_type",
            "let x: Result<Int, Str> = Result.Err(42)\n",
            "value for `Result.Err` field 1 expects Str, found Int",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("option_err_i_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("option_err_c_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

// ---- 0.28.0: Map collections and destructuring ----

const MAPS_OUT: &str = "2\nMap { ram: 15, sita: 20 }\ntrue\n[ram, sita]\n[15, 20]\n15\n-1\n2\n20\nfalse\nram\n0\nMap {  }\nMap { p: bindu { x: 3, y: 4 } }\nOption.Some(bindu { x: 3, y: 4 })\n";

const DESTRUCTURING_OUT: &str = "7\n3\n7 ram\n5 paanch\n1 2 5 6\n40\n11\n";

#[test]
fn map_examples_match_in_both_modes_and_languages() {
    let expected = MAPS_OUT;
    for (name, file) in [("maps", "maps.ram"), ("maps_en", "maps_en.ram")] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, expected, "interpreter output differs for {}", file);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, expected, "native output differs for {}", file);
        }
    }
}

#[test]
fn destructuring_examples_match_in_both_modes_and_languages() {
    let expected = DESTRUCTURING_OUT;
    for (name, file) in [
        ("destructuring", "destructuring.ram"),
        ("destructuring_en", "destructuring_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, expected, "interpreter output differs for {}", file);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, expected, "native output differs for {}", file);
        }
    }
}

#[test]
fn maps_nested_values_aliasing_and_generics_work_in_both_modes() {
    let src = r#"struct P { x: Int, y: Int }
fn count<V>(m: Map<V>) -> Int { return len(m) }
let p1 = P { x: 1, y: 2 }
let p2 = P { x: 3, y: 4 }
let mut ps: Map<P> = Map<P>()
map_set(ps, "one", p1)
map_set(ps, "two", p2)
println(ps)
println(map_get(ps, "one"))
let mut a: Map<Int> = Map()
map_set(a, "x", 1)
let mut b: Map<Int> = Map()
map_set(b, "x", 1)
println(a == b)
let mut nested: Map<Map<Int>> = Map<Map<Int>>()
map_set(nested, "in", a)
println(nested, " ", count(nested))
println(map_get(nested, "in"))
let mut arrv: Map<[Int]> = Map<[Int]>()
map_set(arrv, "xs", [4, 5, 6])
println(arrv)
let keys = map_keys(a)
for k in keys { println(k) }
for k in nested { println(k) }
let alias = a
map_set(a, "y", 2)
println(alias)
"#;
    let expected = "Map { one: P { x: 1, y: 2 }, two: P { x: 3, y: 4 } }\nOption.Some(P { x: 1, y: 2 })\ntrue\nMap { in: Map { x: 1 } } 1\nOption.Some(Map { x: 1 })\nMap { xs: [4, 5, 6] }\nx\nin\nMap { x: 1, y: 2 }\n";
    let (i_ok, i_out, i_err) = run_src("map_nested_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("map_nested", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn maps_inside_structs_tuples_and_enums_work_in_both_modes() {
    let src = r#"struct Holder { m: Map<Int> }
enum Boxed { M(Map<Int>) }
let mut m: Map<Int> = Map()
map_set(m, "a", 3)
let h = Holder { m: m }
println(map_get(h.m, "a"))
println(h)
let t = (m, 9)
println(map_get(t.0, "a"))
println(t)
let b = Boxed.M(m)
println(b)
let b2 = Boxed.M(Map<Int>())
println(b)
let mut e: Map<Int> = Map()
map_set(e, "a", 3)
println(b == Boxed.M(e))
map_set(m, "b", 4)
println(map_get(h.m, "b"))
for k in h.m { println(k) }
"#;
    let expected = "Option.Some(3)\nHolder { m: Map { a: 3 } }\nOption.Some(3)\n(Map { a: 3 }, 9)\nBoxed.M(Map { a: 3 })\nBoxed.M(Map { a: 3 })\ntrue\nOption.Some(4)\na\nb\n";
    let (ok, out, err) = run_src("map_shapes_i", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("map_shapes", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn destructuring_patterns_work_in_functions_and_nested_blocks() {
    let src = r#"struct P { x: Int, y: Int }
fn sum_pair(t: (Int, Int)) -> Int {
    let (a, b) = t
    return a + b
}
let outer = 100
{
    let (outer, inner) = (1, 2)
    println(outer + inner)
}
println(outer)
println(sum_pair((4, 5)))
let p = P { x: 3, y: 4 }
let P { x, y: y2 } = p
println(x + y2)
let mut P { x: mx, y: my } = p
mx = 10
println(mx + my)
"#;
    let expected = "3\n100\n9\n7\n14\n";
    let (ok, out, err) = run_src("destructure_blocks_i", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("destructure_blocks", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn map_and_destructuring_mistakes_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 12] = [
        (
            "map_missing_type",
            "let m = Map()\nprintln(m)\n",
            "cannot infer the Map value type",
        ),
        ("map_unit", "let m: Map<Unit> = Map<Unit>()\n", "Unit"),
        (
            "map_annot",
            "let m: Map<Int> = Map<Str>()\n",
            "annotated as Map<Int>",
        ),
        (
            "map_immutable",
            "let m: Map<Int> = Map()\nmap_set(m, \"a\", 1)\n",
            "needs a mutable Map variable",
        ),
        (
            "map_key_type",
            "let mut m: Map<Int> = Map()\nmap_set(m, 1, 2)\n",
            "key must be Str",
        ),
        (
            "map_value_type",
            "let mut m: Map<Int> = Map()\nmap_set(m, \"a\", \"x\")\n",
            "expects a value of type Int",
        ),
        (
            "map_get_key",
            "let m: Map<Int> = Map()\nprintln(map_get(m, 1))\n",
            "key must be Str",
        ),
        (
            "tuple_len",
            "let (a, b) = (1, 2, 3)\n",
            "tuple pattern has 2 element",
        ),
        (
            "tuple_type",
            "let (a, b) = 5\n",
            "tuple pattern cannot destructure value of type Int",
        ),
        (
            "struct_field",
            "struct P { x: Int }\nlet P { y } = P { x: 1 }\n",
            "has no field `y`",
        ),
        (
            "struct_wrong",
            "struct P { x: Int }\nstruct Q { x: Int }\nlet Q { x } = P { x: 1 }\n",
            "struct pattern `Q` cannot destructure value of type P",
        ),
        (
            "reserved_map",
            "struct Map { x: Int }\n",
            "`Map` is reserved for the built-in type",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("map_err_i_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("map_err_c_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn native_gc_collects_maps_under_stress() {
    if find_cc().is_none() {
        eprintln!("note: skipping map GC test (no C compiler found)");
        return;
    }
    let src = r#"struct P { x: Int, name: Str }
let mut keep: [Map<P>] = []
let mut total = 0
let mut i = 0
while i < 600 {
    let p = P { x: i, name: "p" + to_str(i) }
    let mut m: Map<P> = Map<P>()
    map_set(m, "k" + to_str(i % 7), p)
    map_set(m, "fixed", P { x: i + 1, name: "f" + to_str(i) })
    map_set(m, "drop", p)
    total += len(m) + maap(map_keys(m)) + maap(map_values(m))
    let got = map_get(m, "fixed")
    total += match got {
        Option.Some(v) => v.x,
        Option.None => -1,
    }
    map_remove(m, "drop")
    if i % 100 == 0 { push(keep, m) }
    i += 1
}
println(total)
for m in keep { println(len(m), ":", map_get(m, "fixed")) }
"#;
    let (i_ok, interp_out, i_err) = run_src("map_gc_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    let dir = workdir("map_gc");
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let exe = dir.join("prog");
    let out = Command::new(ram())
        .arg("build")
        .arg(&file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram build failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe)
        .env("RAM_GC_THRESHOLD", "2048")
        .env("RAM_GC_LOG", "1")
        .output()
        .unwrap();
    let native_out = String::from_utf8_lossy(&run.stdout).to_string();
    let native_err = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(run.status.success(), "native map GC failed: {}", native_err);
    assert_eq!(native_out, interp_out);
    assert!(
        native_err.contains("gc: collecting"),
        "GC did not run under the low threshold:\n{}",
        native_err
    );
}

// ---- 0.29.0: Named modules, visibility and selective imports ----

const NAMED_MODULES_OUT: &str = "geometry module loaded
duri = 7
vritta = 12.56
ayata = 12
sthana = 3, 4
";

#[test]
fn named_module_examples_match_in_both_modes_and_languages() {
    for (name, file) in [
        ("modules_named", "modules_named.ram"),
        ("modules_named_en", "modules_named_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, NAMED_MODULES_OUT, "interpreter output for {}", file);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, NAMED_MODULES_OUT, "native output for {}", file);
        }
    }
}

#[test]
fn named_modules_cover_visibility_use_generics_maps_and_patterns() {
    let dir = workdir("module_named_features");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/geometry.ram"),
        r#"pub struct Point {
    x: Int
    y: Int
}

pub enum Shape {
    Dot
    Box(Int)
}

fn private_helper(n: Int) -> Int {
    return n + 1;
}

pub fn add(a: Int, b: Int) -> Int {
    return a + b;
}

pub fn point(x: Int, y: Int) -> Point {
    return Point { x: x, y: y };
}

pub fn sum(p: Point) -> Int {
    return p.x + p.y;
}

pub fn box(n: Int) -> Shape {
    return Shape.Box(private_helper(n));
}

pub fn first<T>(xs: [T]) -> Option<T> {
    if len(xs) == 0 {
        return Option<T>.None;
    }
    return Option.Some(xs[0]);
}
"#,
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/geometry.ram" as geo
use geo.add as plus
use geo.Point
use geo.Shape
use geo as g

let p = Point { x: 2, y: 3 }
let q = geo.Point { x: 5, y: 7 }
let ps: [geo.Point] = [p, q]
let got = geo.first(ps)
println(plus(p.x, q.y))
println(geo.sum(q))
println(got)
println(geo.box(4))
let s = geo.Shape.Box(9)
match s {
    geo.Shape.Dot => println("dot")
    geo.Shape.Box(n) => println("box ", n)
}
let geo.Point { x, y } = q
println(x, " ", y)
let mut by_name: Map<geo.Point> = Map<geo.Point>()
map_set(by_name, "q", q)
println(by_name)
println(g.first(ps))
println(g.add(1, 2))
"#,
    )
    .unwrap();
    let expected = "9\n12\nOption.Some(Point { x: 2, y: 3 })\nShape.Box(5)\nbox 9\n5 7\nMap { q: Point { x: 5, y: 7 } }\nOption.Some(Point { x: 2, y: 3 })\n3\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    let (c_ok, cout, cerr) = check_file(&main);
    assert!(c_ok, "checker failed: {} {}", cout, cerr);
    if let Some(exe) = build_exe("module_named_features", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn private_and_missing_module_items_are_rejected() {
    let dir = workdir("module_visibility_errors");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib.ram"),
        r#"pub fn ok() -> Int { return 1; }
fn secret() -> Int { return 2; }
pub struct Point { x: Int, y: Int }
struct Secret { n: Int }
"#,
    )
    .unwrap();
    fs::write(
        dir.join("other.ram"),
        "pub fn other() -> Int { return 3; }\n",
    )
    .unwrap();
    let cases: [(&str, &str, &str); 15] = [
        (
            "private_call.ram",
            "import \"lib.ram\" as m\nm.secret()\n",
            "`secret` is private in module `m`",
        ),
        (
            "private_use.ram",
            "import \"lib.ram\" as m\nuse m.secret\n",
            "`secret` is private in module `m`",
        ),
        (
            "private_type.ram",
            "import \"lib.ram\" as m\nlet x: m.Secret = 1\n",
            "`Secret` is private in module `m`",
        ),
        (
            "private_realias.ram",
            "import \"lib.ram\" as m\nuse m as n\nn.secret()\n",
            "`secret` is private in module `n`",
        ),
        (
            "missing_call.ram",
            "import \"lib.ram\" as m\nm.missing()\n",
            "module `m` has no item named `missing`",
        ),
        (
            "use_module_without_alias.ram",
            "import \"lib.ram\" as m\nuse m\n",
            "needs `as <alias>` when naming a module",
        ),
        (
            "use_unknown_alias.ram",
            "import \"lib.ram\" as m\nuse m.ok as o\nuse xx.ok\n",
            "unknown module alias `xx` in `use`",
        ),
        (
            "use_nested_path.ram",
            "import \"lib.ram\" as m\nuse m.ok.extra\n",
            "nested `use` paths are not supported yet",
        ),
        (
            "duplicate_alias.ram",
            "import \"lib.ram\" as m\nimport \"other.ram\" as m\n",
            "module alias `m` is already used for another module",
        ),
        (
            "alias_hides_fn.ram",
            "import \"lib.ram\" as ok\nfn ok() -> Int { return 1; }\n",
            "duplicate function `ok`",
        ),
        (
            "nested_use.ram",
            "import \"lib.ram\" as m\nfn f() -> Int {\n    use m.ok\n    return 1\n}\n",
            "`use`/`upayoga` is only allowed at the top level",
        ),
        (
            "nested_pub.ram",
            "import \"lib.ram\" as m\nfn f() -> Int {\n    pub fn inner() -> Int { return 1; }\n    return 1\n}\n",
            "`pub`/`prakasha` is only allowed at the top level",
        ),
        (
            "pub_let.ram",
            "pub let x = 1\n",
            "`pub`/`prakasha` can only mark a function, struct or enum declaration",
        ),
        (
            "type_as_value.ram",
            "import \"lib.ram\" as m\nlet x = m.Point\n",
            "`m.Point` is a struct type, not a value; construct it with `{ ... }`",
        ),
        (
            "struct_as_fn.ram",
            "import \"lib.ram\" as m\nm.Point()\n",
            "`m.Point` is not a function and cannot be called",
        ),
    ];
    for (name, src, needle) in cases {
        let file = dir.join(name);
        fs::write(&file, src).unwrap();
        let (ok, _, err) = run_file(&file);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_file(&file);
        assert!(!cok, "checker accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn module_initializers_run_once_in_import_order_and_bindings_stay_private() {
    let dir = workdir("module_init_order");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/a.ram"),
        "let hidden = 10\nprintln(\"a init\")\nprintln(\"a=\", hidden)\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/b.ram"),
        "import \"a.ram\" as a\nlet hidden = 20\nprintln(\"b init\")\nprintln(\"b=\", hidden)\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/c.ram"),
        "let hidden = 30\nprintln(\"c init\")\nprintln(\"c=\", hidden)\n",
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/a.ram" as a
import "lib/b.ram" as b
import "lib/a.ram" as a2
import "lib/c.ram" as c
let hidden = 99
println("main")
println("main=", hidden)
"#,
    )
    .unwrap();
    let expected = "a init\na=10\nb init\nb=20\nc init\nc=30\nmain\nmain=99\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some(exe) = build_exe("module_init_order", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn module_keyword_spellings_and_contextual_as_work() {
    let dir = workdir("module_keyword_spellings");
    fs::create_dir_all(dir.join("lib")).unwrap();
    let pub_words = ["pub", "prakasha", "prakāśa", "प्रकाश"];
    let use_words = ["use", "upayoga", "उपयोग"];
    let main = dir.join("main.ram");
    for (i, pub_word) in pub_words.iter().enumerate() {
        fs::write(
            dir.join("lib.ram"),
            format!("{pub_word} fn answer() -> Int {{ return 41; }}\n"),
        )
        .unwrap();
        for (j, use_word) in use_words.iter().enumerate() {
            fs::write(
                &main,
                format!(
                    "import \"lib.ram\" as m\n{use_word} m.answer as reply\nprintln(reply() + 1)\n"
                ),
            )
            .unwrap();
            let (ok, out, err) = run_file(&main);
            assert!(ok, "{pub_word}/{use_word} failed: {}", err);
            assert_eq!(out, "42\n", "{pub_word}/{use_word}");
            let (cok, _, cerr) = check_file(&main);
            assert!(cok, "check {pub_word}/{use_word} failed: {}", cerr);
            if i == pub_words.len() - 1 && j == use_words.len() - 1 {
                if let Some(exe) = build_exe("module_keyword_spellings", &main) {
                    let (code, nout, nerr) = run_io(Command::new(&exe), None);
                    assert_eq!(code, Some(0), "native stderr: {}", nerr);
                    assert_eq!(nout, "42\n");
                }
            }
        }
    }
    let (ok, out, err) = run_src("contextual_as", "let as = 5\nprintln(as + 1)\n");
    assert!(ok, "contextual `as` failed: {}", err);
    assert_eq!(out, "6\n");
    let (cok, _, cerr) = check_src("contextual_as_check", "let as = 5\nprintln(as + 1)\n");
    assert!(cok, "contextual `as` check failed: {}", cerr);
}

#[test]
fn semantic_errors_in_imported_modules_show_the_imported_file_name() {
    let dir = workdir("module_error_filename");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/bad.ram"),
        "// line 1\n// line 2\npub fn broken() -> Int {\n    return ghost;\n}\n",
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        "import \"lib/bad.ram\" as bad\nprintln(bad.broken())\n",
    )
    .unwrap();
    let (ok, _, err) = check_file(&main);
    assert!(!ok, "checker accepted a bad imported function");
    assert!(
        err.contains("bad.ram:4: undefined variable `ghost`"),
        "error did not name the imported file and line: {}",
        err
    );
}

#[test]
fn generic_data_types_work_in_both_modes() {
    let dir = workdir("generic_data_types");
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"struct Box<T> {
    value: T
}

struct Pair<A, B> {
    first: A
    second: B
}

enum List<T> {
    Cons(T, List<T>)
    Nil
}

fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> {
    Pair { first: p.second, second: p.first }
}

fn wrap_twice<T>(x: T) -> Box<Box<T>> {
    Box { value: Box { value: x } }
}

fn sum(xs: List<Int>) -> Int {
    match xs {
        List.Cons(h, t) => h + sum(t)
        List.Nil => 0
    }
}

fn length<T>(xs: List<T>) -> Int {
    match xs {
        List.Cons(_, t) => 1 + length<T>(t)
        List.Nil => 0
    }
}

let p: Pair<Int, Str> = Pair { first: 1, second: "one" }
let q = swap<Int, Str>(p)
println(q)
let Pair<Str, Int> { first: label, second: id } = q
println(label, " ", id)
let bw = wrap_twice<Int>(9)
println(bw.value.value)
let arr = [Box<Int> { value: 2 }, Box<Int> { value: 3 }]
println(arr[1].value)
let mut m: Map<Pair<Str, Int>> = Map<Pair<Str, Int>>()
map_set(m, "x", Pair<Str, Int> { first: "x", second: 10 })
println(map_get(m, "x"))
let opt: Option<Box<Int>> = Option.Some(Box { value: 7 })
match opt {
    Option.Some(b) => println(b.value)
    Option.None => println(0)
}
let res: Result<Box<Int>, Str> = Result.Ok(Box { value: 8 })
match res {
    Result.Ok(b) => println(b.value)
    Result.Err(e) => println(e)
}
let a = Box<Int> { value: 4 }
let b = Box<Int> { value: 4 }
println(a == b)
let xs: List<Int> = List.Cons(1, List.Cons(2, List.Cons(3, List.Nil)))
println(sum(xs))
println(length<Int>(xs))
let ys = List<Str>.Cons("a", List<Str>.Cons("b", List<Str>.Nil))
println(length<Str>(ys))
"#,
    )
    .unwrap();
    let expected = "Pair { first: one, second: 1 }\none 1\n9\n3\nOption.Some(Pair { first: x, second: 10 })\n7\n8\ntrue\n6\n3\n2\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    let (c_ok, _, c_err) = check_file(&main);
    assert!(c_ok, "check failed: {}", c_err);
    if let Some(exe) = build_exe("generic_data_types", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn generic_types_work_across_named_modules_and_respect_visibility() {
    let dir = workdir("generic_modules");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/generic.ram"),
        r#"pub struct Box<T> {
    value: T
}

pub enum Maybe<T> {
    Just(T)
    Nothing
}

pub fn wrap<T>(x: T) -> Box<T> {
    Box { value: x }
}

pub fn value_or<T>(m: Maybe<T>, fallback: T) -> T {
    match m {
        Maybe.Just(v) => v
        Maybe.Nothing => fallback
    }
}

struct Secret<T> {
    value: T
}

fn hidden<T>(x: T) -> T {
    x
}
"#,
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/generic.ram" as lib
use lib.Box as Crate

let b: lib.Box<Int> = lib.Box { value: 5 }
println(b.value)
let c: Crate<Str> = Crate { value: "ok" }
println(c.value)
let w = lib.wrap<Int>(10)
println(w.value)
let m = lib.Maybe<Int>.Just(20)
println(lib.value_or<Int>(m, 0))
let n: lib.Maybe<Str> = lib.Maybe.Nothing
println(lib.value_or<Str>(n, "fallback"))
match m {
    lib.Maybe.Just(x) => println(x)
    lib.Maybe.Nothing => println(0)
}
"#,
    )
    .unwrap();
    let expected = "5\nok\n10\n20\nfallback\n20\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    let (c_ok, _, c_err) = check_file(&main);
    assert!(c_ok, "check failed: {}", c_err);
    if let Some(exe) = build_exe("generic_modules", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }

    for (label, src, needle) in [
        (
            "private generic struct",
            "import \"lib/generic.ram\" as lib\nlet s = lib.Secret<Int> { value: 1 }\n",
            "Secret",
        ),
        (
            "private generic function",
            "import \"lib/generic.ram\" as lib\nprintln(lib.hidden<Int>(1))\n",
            "hidden",
        ),
    ] {
        let bad = dir.join(format!("{}.ram", label.replace(' ', "_")));
        fs::write(&bad, src).unwrap();
        let (r_ok, _, r_err) = run_file(&bad);
        assert!(!r_ok, "interpreter accepted {}", label);
        assert!(
            r_err.contains(needle),
            "unexpected error for {}: {}",
            label,
            r_err
        );
        let (k_ok, _, k_err) = check_file(&bad);
        assert!(!k_ok, "checker accepted {}", label);
        assert!(
            k_err.contains(needle),
            "unexpected check error for {}: {}",
            label,
            k_err
        );
    }
}

#[test]
fn generic_data_type_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "arity_struct",
            "struct Box<T> { value: T }\nlet b = Box<Int, Str> { value: 1 }\n",
            "type argument",
        ),
        (
            "arity_enum",
            "enum Maybe<T> { Just(T), Nothing }\nlet m = Maybe<Int, Str>.Just(1)\n",
            "type argument",
        ),
        (
            "infer_missing",
            "struct Box<T> { value: T }\nlet b = Box { value: 1 }\n",
            "cannot infer type arguments",
        ),
        (
            "non_generic_args",
            "struct Point { x: Int }\nlet p = Point<Int> { x: 1 }\n",
            "does not take type arguments",
        ),
        (
            "recursive_generic_struct",
            "struct Node<T> { next: Node<T> }\nlet marker = 1\n",
            "recursive struct types are not supported",
        ),
        (
            "generic_fn_arity",
            "fn id<T>(x: T) -> T { x }\nlet y = id<Int, Str>(1)\n",
            "type argument",
        ),
        (
            "nonexhaustive_uncalled_generic_fn",
            "enum Maybe<T> { Just(T), Nothing }\nfn get<T>(m: Maybe<T>) -> T {\n    match m { Maybe.Just(x) => x }\n}\nlet y = 1\n",
            "non-exhaustive",
        ),
    ];
    for (name, src, needle) in cases {
        let (r_ok, _, r_err) = run_src(&format!("gdt_run_{}", name), src);
        assert!(!r_ok, "interpreter accepted {}", name);
        assert!(r_err.contains(needle), "{} run error: {}", name, r_err);
        let (c_ok, _, c_err) = check_src(&format!("gdt_check_{}", name), src);
        assert!(!c_ok, "checker accepted {}", name);
        assert!(c_err.contains(needle), "{} check error: {}", name, c_err);
    }
}

#[test]
fn generic_examples_match_interpreter_and_native() {
    for (file, expected) in [
        (
            "generics.ram",
            "Jodi { prathama: eka, dvitiya: 1 }\neka = 1\nRAM\n21\nyoga = 6\nganana = 3\nshabda = 2\nmila = 7\n",
        ),
        (
            "generics_en.ram",
            "Pair { first: one, second: 1 }\none = 1\nRAM\n21\nsum = 6\nlength = 3\nlength = 2\ngot = 7\n",
        ),
    ] {
        let src = example(file);
        let (ok, out, err) = run_file(&src);
        assert!(ok, "{file} interpreter failed: {err}");
        assert_eq!(out, expected, "{file} interpreter output");
        let (cok, cout, cerr) = check_file(&src);
        assert!(cok, "{file} check failed: {} {}", cout, cerr);
        if let Some((nok, nout, nerr)) = build_and_run(&format!("generic_example_{file}"), &src) {
            assert!(nok, "{file} native failed: {nerr}");
            assert_eq!(nout, expected, "{file} native output");
        }
    }
}

#[test]
fn first_class_functions_lambdas_and_closures_work_in_both_modes() {
    let src = r#"fn add(a: Int, b: Int) -> Int { return a + b; }
fn apply(f: fn(Int) -> Int, x: Int) -> Int { return f(x); }
fn make_adder(amount: Int) -> fn(Int) -> Int { fn(x: Int) -> Int { x + amount } }
fn make_chain(a: Int) -> fn(Int) -> fn(Int) -> Int {
    fn(b: Int) -> fn(Int) -> Int { fn(c: Int) -> Int { a + b + c } }
}
struct Job { f: fn(Int) -> Int, name: Str }
fn twice<T>(x: T, f: fn(T) -> T) -> T { return f(f(x)); }
let add_ref = add;
println(add_ref(2, 3));
println(apply(fn(x: Int) -> Int { x * 2 }, 7));
let add_five = make_adder(5);
println(add_five(8));
println(make_chain(1)(2)(3));
let mut value = 10;
let captured = fn(x: Int) -> Int { x + value };
value = 99;
println(captured(1));
let job = Job { f: add_five, name: "add" };
println(job.f(4));
println(twice<Str>("ra", fn(s: Str) -> Str { s + "ma" }));
let functions: [fn(Int) -> Int] = [add_five, fn(x: Int) -> Int { x * x }];
println(functions[1](6));
let mut arr = [1, 2];
let first = fn() -> Int { arr[0] };
push(arr, 3);
println(first());
let pick = fn(flag: Bool) -> fn(Int) -> Int { if flag { fn(x: Int) -> Int { x + 1 } } else { fn(x: Int) -> Int { x - 1 } } };
println(pick(true)(10));
let tuple = (add, "ok");
println(tuple.0(4, 5));
let mut fmap: Map<fn(Int) -> Int> = Map<fn(Int) -> Int>();
map_set(fmap, "add5", add_five);
let maybe_f = map_get(fmap, "add5");
match maybe_f {
    Option.Some(f) => println(f(3))
    Option.None => println(-1)
}
let opt_f: Option<fn(Int) -> Int> = Option.Some(add_five);
match opt_f {
    Option.Some(f) => println(f(4))
    Option.None => println(-1)
}
"#;
    let expected = "5\n14\n13\n6\n11\n9\nramama\n36\n1\n11\n9\n8\n9\n";
    let (ok, out, err) = run_src("fn_values", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("fn_values_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("fn_values", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn higher_order_array_helpers_work_in_both_modes() {
    let src = r#"fn is_odd(n: Int) -> Bool { return n % 2 == 1; }
fn add(a: Int, b: Int) -> Int { return a + b; }
fn desc(a: Int, b: Int) -> Int { return b - a; }
struct Item { score: Int, name: Str }
let nums = [1, 2, 3, 4, 5];
println(map(nums, fn(x: Int) -> Int { x * 2 }));
println(filter(nums, is_odd));
println(reduce(nums, 0, add));
println(reduce(nums, 100, fn(acc: Int, x: Int) -> Int { acc - x }));
println(sort_by([3, 1, 2], desc));
let items = [Item { score: 2, name: "b" }, Item { score: 1, name: "a" }, Item { score: 2, name: "c" }, Item { score: 2, name: "d" }];
let sorted = sort_by(items, fn(a: Item, b: Item) -> Int { a.score - b.score });
println(map(sorted, fn(it: Item) -> Str { it.name }));
println(map(items, fn(it: Item) -> Int { it.score }));
let rows = [[1, 2], [3, 4]];
println(map(rows, fn(row: [Int]) -> Int { reduce(row, 0, add) }));
let empty: [Int] = [];
println(map(empty, fn(x: Int) -> Int { x + 1 }));
println(filter(empty, fn(x: Int) -> Bool { x > 0 }));
println(reduce(empty, 42, add));
println(sort_by(empty, desc));
println(sankalan([1, 2, 3], 0, add));
println(pratyek_parivartay([4], fn(x: Int) -> Int { x + 1 }));
println(pratyek_chayana([1, 2, 3], fn(x: Int) -> Bool { x > 1 }));
println(kramay_anusar([2, 1, 3], fn(a: Int, b: Int) -> Int { a - b }));
"#;
    let expected = "[2, 4, 6, 8, 10]\n[1, 3, 5]\n15\n85\n[3, 2, 1]\n[a, b, c, d]\n[2, 1, 2, 2]\n[3, 7]\n[]\n[]\n42\n[]\n6\n[5]\n[2, 3]\n[1, 2, 3]\n";
    let (ok, out, err) = run_src("higher_order", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("higher_order_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("higher_order", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn function_values_work_across_named_modules() {
    let dir = workdir("function_modules");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/mathx.ram"),
        r#"pub fn add(a: Int, b: Int) -> Int { return a + b; }

pub fn choose(flag: Bool) -> fn(Int) -> Int {
    if flag {
        fn(x: Int) -> Int { x + 1 }
    } else {
        fn(x: Int) -> Int { x - 1 }
    }
}

fn hidden(x: Int) -> Int { return x; }
"#,
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/mathx.ram" as m
use m.add as plus
let f = m.add;
let g = plus;
println(f(2, 3));
println(g(4, 5));
println(m.choose(true)(10));
let h: fn(Int, Int) -> Int = plus;
println(h(6, 7));
"#,
    )
    .unwrap();
    let expected = "5\n9\n11\n13\n";
    let (ok, out, err) = run_file(&main);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_file(&main);
    assert!(cok, "check failed: {}", cerr);
    if let Some(exe) = build_exe("function_modules", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }

    let bad = dir.join("private_as_value.ram");
    fs::write(&bad, "import \"lib/mathx.ram\" as m\nlet f = m.hidden\n").unwrap();
    let (r_ok, _, r_err) = run_file(&bad);
    assert!(!r_ok, "interpreter accepted private function value");
    assert!(
        r_err.contains("hidden") && r_err.contains("private"),
        "unexpected run error: {}",
        r_err
    );
    let (k_ok, _, k_err) = check_file(&bad);
    assert!(!k_ok, "checker accepted private function value");
    assert!(
        k_err.contains("hidden") && k_err.contains("private"),
        "unexpected check error: {}",
        k_err
    );
}

#[test]
fn function_value_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "missing_annotation",
            "let f = fn(x) -> Int { 1 }\nprintln(f(1))\n",
            "lambda parameter `x` needs a type annotation",
        ),
        (
            "capture_assign",
            "let mut n = 1\nlet f = fn() -> Int { n = n + 1; return n; }\nprintln(f())\n",
            "cannot assign to immutable variable `n`",
        ),
        (
            "closure_arity",
            "let f = fn(x: Int) -> Int { x }\nprintln(f())\n",
            "function value expects 1 argument(s), got 0",
        ),
        (
            "duplicate_lambda_param",
            "let f = fn(x: Int, x: Int) -> Int { x }\nprintln(f(1, 2))\n",
            "duplicate parameter `x` in anonymous function",
        ),
        (
            "generic_function_as_value",
            "fn id<T>(x: T) -> T { return x }\nlet f = id\n",
            "generic function `id` cannot be used as a value",
        ),
        (
            "non_function_call",
            "let x = 1\nprintln(x(2))\n",
            "`x` has type Int and is not callable",
        ),
        (
            "map_non_function",
            "println(map([1, 2], 3))\n",
            "`map/pratyek_parivartay` expects a callback of type fn(Int) -> ?, found Int",
        ),
        (
            "map_non_array",
            "println(map(1, fn(x: Int) -> Int { x }))\n",
            "`map/pratyek_parivartay` expects an array as its first argument, found Int",
        ),
        (
            "filter_bad_param",
            "println(filter([1], fn(s: Str) -> Bool { s == \"a\" }))\n",
            "`filter/pratyek_chayana` expects a callback of type fn(Int) -> Bool, found fn(Str) -> Bool",
        ),
        (
            "filter_bad_return",
            "println(filter([1, 2], fn(x: Int) -> Int { x }))\n",
            "`filter/pratyek_chayana` expects a callback of type fn(Int) -> Bool, found fn(Int) -> Int",
        ),
        (
            "reduce_bad_return",
            "println(reduce([1], 0, fn(a: Int, b: Int) -> Str { \"x\" }))\n",
            "`reduce/sankalan` expects a callback of type fn(Int, Int) -> Int, found fn(Int, Int) -> Str",
        ),
        (
            "sort_by_bad_return",
            "println(sort_by([2, 1], fn(a: Int, b: Int) -> Str { \"x\" }))\n",
            "`sort_by/kramay_anusar` expects a callback of type fn(Int, Int) -> Int, found fn(Int, Int) -> Str",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("fverr_run_{}", name), src);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(err.contains(needle), "{} run error: {}", name, err);
        let (cok, _, cerr) = check_src(&format!("fverr_check_{}", name), src);
        assert!(!cok, "checker accepted {}", name);
        assert!(cerr.contains(needle), "{} check error: {}", name, cerr);
    }
}

#[test]
fn match_arm_and_guard_typing_checked_before_run() {
    let cases = [
        (
            "guard_not_bool",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x if 1 => 1, _ => 2 })\n",
            "`match` guard must be Bool, found Int",
        ),
        (
            "guard_binding_not_bool",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) if n => 1, _ => 2 })\n",
            "`match` guard must be Bool, found Int",
        ),
        (
            "arm_result_mismatch",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, y => \"no\" })\n",
            "`match` arms have different types: Int and Str",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("matchtype_run_{}", name), src);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(err.contains(needle), "{} run error: {}", name, err);
        let (cok, _, cerr) = check_src(&format!("matchtype_check_{}", name), src);
        assert!(!cok, "checker accepted {}", name);
        assert!(cerr.contains(needle), "{} check error: {}", name, cerr);
    }
}

#[test]
fn function_examples_match_interpreter_and_native() {
    for (file, expected) in [
        ("functions.ram", "5\n14\n13\n6\n11\n9\nramama\n36\n"),
        ("functions_en.ram", "5\n14\n13\n6\n11\n9\nramama\n36\n"),
        (
            "higher_order.ram",
            "[2, 4, 6, 8, 10]\n[1, 3, 5]\n15\n85\n[5, 4, 3, 2, 1]\n[a, cc, bbb]\n[3, 7]\n[]\n7\n",
        ),
        (
            "higher_order_en.ram",
            "[2, 4, 6, 8, 10]\n[1, 3, 5]\n15\n85\n[5, 4, 3, 2, 1]\n[a, cc, bbb]\n[3, 7]\n[]\n7\n",
        ),
    ] {
        let src = example(file);
        let (ok, out, err) = run_file(&src);
        assert!(ok, "{file} interpreter failed: {err}");
        assert_eq!(out, expected, "{file} interpreter output");
        let (cok, cout, cerr) = check_file(&src);
        assert!(cok, "{file} check failed: {} {}", cout, cerr);
        if let Some((nok, nout, nerr)) = build_and_run(&format!("function_example_{file}"), &src) {
            assert!(nok, "{file} native failed: {nerr}");
            assert_eq!(nout, expected, "{file} native output");
        }
    }
}
