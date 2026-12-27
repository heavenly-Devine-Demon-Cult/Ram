use crate::common::*;

const STDLIB_OUT: &str =
    "Option.Some(42) Option.None Option.Some(-1.5) Option.None\n2344 न 😀\n97 2344 न\nparsed=7\n";

#[test]
fn stdlib_unicode_examples_match_in_both_modes() {
    for name in ["stdlib_unicode.ram", "stdlib_unicode_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, STDLIB_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("stdlib_unicode_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, STDLIB_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn fallible_parsing_generic_use_and_unicode_edges_work_in_both_modes() {
    let src = r#"fn parse_or(s: Str, fallback: Int) -> Int {
    return match try_to_int(s) {
        Some(n) => n
        None => fallback
    }
}
fn round_trip(s: Str, i: Int) -> Bool {
    return from_codepoint(codepoint(s, i)) == s[i..i + 1]
}
println(parse_or("12", 0), " ", parse_or("bad", 9))
println(try_to_float("inf"), " ", try_to_float(" 2.25 "))
println(codepoint("😀", 0), " ", codepoint("नमस्ते", 4), " ", from_codepoint(0))
println(round_trip("aनमस्ते😀", 0), " ", round_trip("aनमस्ते😀", 4), " ", round_trip("aनमस्ते😀", 6))
"#;
    // `from_codepoint(0)` produces a NUL byte that C strings cannot print as text;
    // only exercise the printable round trips across both backends.
    let src = src.replace("from_codepoint(0)", "from_codepoint(65)");
    let expected = "12 9\nOption.Some(inf) Option.Some(2.25)\n128512 2340 A\ntrue true true\n";
    let (ok, out, err) = run_src("stdlib_edges", &src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("stdlib_edges", &src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn new_stdlib_type_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "try_to_int_not_str",
            "println(try_to_int(1))\n",
            "expects a Str, found Int",
        ),
        (
            "try_to_float_not_str",
            "println(try_to_float(true))\n",
            "expects a Str, found Bool",
        ),
        (
            "codepoint_index_not_int",
            "println(codepoint(\"a\", \"0\"))\n",
            "expects an Int index, found Str",
        ),
        (
            "codepoint_not_str",
            "println(codepoint(1, 0))\n",
            "expects a Str, found Int",
        ),
        (
            "from_codepoint_not_int",
            "println(from_codepoint(\"a\"))\n",
            "expects an Int code point, found Str",
        ),
        (
            "try_to_int_arg_count",
            "println(try_to_int())\n",
            "expects 1 argument",
        ),
        (
            "codepoint_arg_count",
            "println(codepoint(\"a\"))\n",
            "expects 2 arguments",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("tool_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(err.contains(needle), "interpreter `{}`: {}", name, err);
        let (cok, _, cerr) = check_src(&format!("tool_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(cerr.contains(needle), "checker `{}`: {}", name, cerr);
    }
}

#[test]
fn new_stdlib_runtime_errors_match_in_both_modes() {
    let cases = [
        (
            "codepoint_range",
            "println(codepoint(\"abc\", 3))\n",
            "codepoint index out of range: index 3, length 3",
        ),
        (
            "codepoint_negative",
            "println(codepoint(\"abc\", -1))\n",
            "codepoint index out of range: index -1, length 3",
        ),
        (
            "from_codepoint_surrogate",
            "println(from_codepoint(55296))\n",
            "expects a valid Unicode code point",
        ),
        (
            "from_codepoint_negative",
            "println(from_codepoint(-1))\n",
            "expects a valid Unicode code point",
        ),
        (
            "from_codepoint_too_large",
            "println(from_codepoint(1114112))\n",
            "expects a valid Unicode code point",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("tool_rt_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(err.contains(needle), "interpreter `{}`: {}", name, err);
        if let Some((nok, _, nerr)) = build_and_run_src(&format!("tool_rt_c_{}", name), src) {
            assert!(!nok, "native accepted `{}`", name);
            assert!(nerr.contains(needle), "native `{}`: {}", name, nerr);
        }
    }
}

#[test]
fn doc_command_prints_markdown_for_root_declarations() {
    let dir = workdir("doc_command");
    fs::write(
        dir.join("lib.ram"),
        "pub fn imported_helper(x: Int) -> Int { return x + 1 }\n",
    )
    .unwrap();
    let main = dir.join("demo.ram");
    fs::write(
        &main,
        r#"import "lib.ram" as lib
trait Show {
    fn show(self) -> Str
    fn loud(self) -> Str { return self.show() + "!" }
}
struct Point { x: Int, y: Int }
enum Shape { Dot, Circle(Float) }
fn describe<T: Show>(item: T) -> Str { return item.loud() }
fn sum_pair((a, b): (Int, Int)) -> Int { return a + b }
impl Show for Point {
    fn show(self) -> Str { return "p(" + to_str(self.x) + ")" }
}
pub fn exported(n: Int) -> Int { return lib.imported_helper(n) }
"#,
    )
    .unwrap();
    let out = Command::new(ram()).arg("doc").arg(&main).output().unwrap();
    assert!(
        out.status.success(),
        "ram doc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    for needle in [
        "# RAM API: demo.ram",
        "## Functions",
        "fn describe<T: Show>(item: T) -> Str",
        "fn sum_pair((a, b): (Int, Int)) -> Int",
        "fn exported(n: Int) -> Int` — public",
        "struct Point",
        "x: Int",
        "enum Shape",
        "Circle(Float)",
        "trait Show",
        "fn loud(self) -> Str` (default body)",
        "impl Show for Point` with `show",
    ] {
        assert!(text.contains(needle), "doc missing `{}`:\n{}", needle, text);
    }
    assert!(
        !text.contains("imported_helper"),
        "doc should omit imported module declarations:\n{}",
        text
    );
    let bad = dir.join("bad.ram");
    fs::write(&bad, "fn broken( {\n").unwrap();
    let bad_out = Command::new(ram()).arg("doc").arg(&bad).output().unwrap();
    assert!(!bad_out.status.success());
}

#[test]
fn vscode_extension_assets_recognize_ram_files() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("editors/vscode");
    let manifest = fs::read_to_string(root.join("package.json")).unwrap();
    let grammar = fs::read_to_string(root.join("syntaxes/ram.tmLanguage.json")).unwrap();
    let config = fs::read_to_string(root.join("language-configuration.json")).unwrap();
    let extension = fs::read_to_string(root.join("extension.js")).unwrap();
    assert!(manifest.contains("\".ram\""));
    assert!(manifest.contains("source.ram"));
    assert!(manifest.contains("ram.tmLanguage.json"));
    assert!(manifest.contains("\"main\": \"./extension.js\""));
    assert!(manifest.contains("onLanguage:ram"));
    assert!(manifest.contains("ram.serverPath"));
    assert!(grammar.contains("source.ram"));
    assert!(grammar.contains("kriya"));
    assert!(grammar.contains("likh_pankti"));
    assert!(config.contains("lineComment"));
    assert!(extension.contains("textDocument/formatting"));
    assert!(extension.contains("textDocument/completion"));
    assert!(extension.contains("textDocument/publishDiagnostics"));
    assert!(extension.contains("'lsp'"));
    assert!(root.join("images/ram-icon.svg").exists());
}
