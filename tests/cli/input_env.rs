use crate::common::*;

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

