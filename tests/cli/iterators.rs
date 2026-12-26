use crate::common::*;

const ITER_OUT: &str = "true false false true\nOption.Some(2) Option.Some(4) Option.None\n[1, 10, 2, 20, 3, 30, 4, 40] [1, 2, 2, 3]\nfound=2\n";

#[test]
fn iterator_helper_examples_match_in_both_modes() {
    for name in ["iterators.ram", "iterators_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, ITER_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("iterators_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, ITER_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn iterator_aliases_generic_elements_and_iast_work_in_both_modes() {
    let src = r#"struct Point { x: Int, y: Int }
enum Shape { Dot, Line(Int) }
fn is_origin(p: Point) -> Bool { return p.x == 0 && p.y == 0 }
fn is_long(s: Shape) -> Bool {
    return match s {
        Dot => false
        Line(n) => n > 2
    }
}
fn expand(p: Point) -> [Int] { return [p.x, p.y] }
let pts = [Point { x: 0, y: 0 }, Point { x: 3, y: 4 }]
let shapes = [Shape.Dot, Shape.Line(1), Shape.Line(5)]
let none: [Point] = []
println(kaścit(pts, is_origin), " ", sakala(pts, is_origin), " ", anveṣay(shapes, is_long))
println(find(none, is_origin))
println(pratyeka_vistāra(pts, expand))
println(any(shapes, fn(s: Shape) -> Bool {
    return match s {
        Dot => false
        Line(n) => n == 1
    }
}))
"#;
    let expected = "true false Option.Some(Shape.Line(5))\nOption.None\n[0, 0, 3, 4]\ntrue\n";
    let (ok, out, err) = run_src("iterator_aliases", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("iterator_aliases", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn iterator_helper_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "any_not_array",
            "println(any(1, fn(x: Int) -> Bool { x > 0 }))\n",
            "expects an array as its first argument",
        ),
        (
            "any_wrong_callback",
            "println(any([1, 2], fn(x: Int) -> Int { x }))\n",
            "expects a callback",
        ),
        (
            "find_not_bool",
            "println(find([1, 2], fn(x: Int) -> Int { x }))\n",
            "expects a callback",
        ),
        (
            "flat_map_not_array",
            "println(flat_map([1, 2], fn(x: Int) -> Int { x }))\n",
            "callback must return an array",
        ),
        (
            "flat_map_wrong_input",
            "println(flat_map([1, 2], fn(s: Str) -> [Int] { [1] }))\n",
            "expects a callback",
        ),
        (
            "all_wrong_arg_count",
            "println(all([1, 2]))\n",
            "expects 2 arguments",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("iter_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(err.contains(needle), "interpreter `{}`: {}", name, err);
        let (cok, _, cerr) = check_src(&format!("iter_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(cerr.contains(needle), "checker `{}`: {}", name, cerr);
    }
}
