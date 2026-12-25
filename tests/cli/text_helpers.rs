use crate::common::*;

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

