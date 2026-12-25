use crate::common::*;

const IO_OUT: &str = "arg count = 0\nstdin line = []\nfile starts with: // RAM \nn + 1 = -41, f * 2 = 5\nto_str: 123 | 2.5 | true | ok\n";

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

