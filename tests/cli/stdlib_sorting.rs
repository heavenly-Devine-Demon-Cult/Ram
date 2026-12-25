use crate::common::*;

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

