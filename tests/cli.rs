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
        eprintln!("note: skipping native test `{}` (no C compiler found)", name);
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
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples").join(name)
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
    assert_eq!(out_sa, out_en, "English and Sanskrit programs must produce identical output");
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
        assert_eq!(n_out, i_out, "native and interpreter outputs differ for {}", file);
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
    assert!(err.contains("annotated as Int"), "unexpected error: {}", err);

    // Wrong argument type.
    let (ok, _, err) = check_src("arg_type", "kriya f(a: purnanka) -> purnanka { phala a }\nf(\"x\")\n");
    assert!(!ok);
    assert!(err.contains("argument of type"), "unexpected error: {}", err);

    // Float remainder is rejected.
    let (ok, _, err) = check_src("float_mod", "likh_pankti(5.0 % 2.0)\n");
    assert!(!ok);
    assert!(err.contains("requires Int"), "unexpected error: {}", err);

    // Undefined variable.
    let (ok, _, err) = check_src("undef", "likh_pankti(ghost)\n");
    assert!(!ok);
    assert!(err.contains("undefined variable"), "unexpected error: {}", err);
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
    assert!(err.contains("division by zero"), "unexpected error: {}", err);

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
        assert!(b.status.success(), "build failed: {}", String::from_utf8_lossy(&b.stderr));
        let r = Command::new(&exe).output().unwrap();
        assert!(!r.status.success());
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(err.contains("division by zero"), "unexpected stderr: {}", err);
    }
}

#[test]
fn syntax_errors_are_clear_english_diagnostics() {
    let (ok, _, err) = run_src("syntax", "kriya f( -> {\n");
    assert!(!ok);
    assert!(err.contains("expected"), "unexpected error: {}", err);
    assert!(err.contains("main.ram"), "error should name the file: {}", err);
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
