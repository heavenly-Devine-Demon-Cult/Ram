use crate::common::*;

#[test]
fn open_ended_slices_match_across_interpreter_and_native() {
    let src = r#"let a = [10, 20, 30, 40, 50]
println("head=", a[..3])
println("tail=", a[2..])
println("all=", a[..])
println("mid=", a[1..4])
println("empty_hi=", a[5..])
println("empty_lo=", a[..0])

let s = "नमस्ते!"
println("s_head=", s[..3])
println("s_tail=", s[3..])
println("s_all=", s[..])
println("s_chain=", s[1..][..4])

// Target expression is evaluated exactly once for open-ended slices.
let calls = [0]
fn make_arr(c: [Int]) -> [Int] {
    let mut cc = c
    cc[0] = cc[0] + 1
    return [1, 2, 3, 4]
}
let sliced = make_arr(calls)[2..]
println("calls=", calls[0], " sliced=", sliced)
"#;
    let expected = "\
head=[10, 20, 30]
tail=[30, 40, 50]
all=[10, 20, 30, 40, 50]
mid=[20, 30, 40]
empty_hi=[]
empty_lo=[]
s_head=नमस
s_tail=्ते!
s_all=नमस्ते!
s_chain=मस्त
calls=1 sliced=[3, 4]
";
    let dir = workdir("open_slices");
    let file = dir.join("slices.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp open slices failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("open_slices_n", &file) {
        assert!(nok, "native open slices failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn open_ended_slice_bounds_errors_match_in_both_modes() {
    let cases = [
        ("arr_hi", "let a = [1, 2, 3]\nprintln(a[..4])\n"),
        ("arr_lo", "let a = [1, 2, 3]\nprintln(a[4..])\n"),
        ("str_hi", "let s = \"abc\"\nprintln(s[..5])\n"),
        ("str_lo", "let s = \"abc\"\nprintln(s[5..])\n"),
    ];
    for (name, src) in cases {
        let dir = workdir(&format!("open_slice_err_{name}"));
        let file = dir.join("err.ram");
        fs::write(&file, src).unwrap();
        let (ok, _, err) = run_file(&file);
        assert!(!ok, "interp accepted {name}");
        assert!(err.contains("slice range out of bounds"), "interp {name}: {err}");
        if let Some((nok, _, nerr)) = build_and_run(&format!("open_slice_err_n_{name}"), &file) {
            assert!(!nok, "native accepted {name}");
            assert!(nerr.contains("slice range out of bounds"), "native {name}: {nerr}");
        }
    }
}
