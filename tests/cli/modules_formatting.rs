use crate::common::*;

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

