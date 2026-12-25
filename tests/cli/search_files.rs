use crate::common::*;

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

