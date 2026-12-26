use crate::common::*;

#[test]
fn rich_pattern_examples_match_in_both_modes() {
    let cases = [
        (
            "rich_patterns.ram",
            "shunya-yugma aksha:4 samana:3 yugma:7\nlaghu sankhya:9 svikara shabda:ram rikta\n7 7 40 7\n7 12\n",
        ),
        (
            "rich_patterns_en.ram",
            "zero-pair axis:4 same:3 pair:7\nsmall number:9 agree word:ram empty\n7 7 40 7\n7 12\n",
        ),
    ];
    for (name, expected) in cases {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("rich_patterns_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn nested_tuple_struct_enum_and_generic_patterns_work_in_both_modes() {
    let src = r#"struct Box<T> { value: T }
enum List<T> { Nil, Cons(T, List<T>) }
struct Point { x: Int, y: Int }

fn unbox<T>(Box { value }: Box<T>) -> T {
    return value
}

fn length<T>(xs: List<T>) -> Int {
    return match xs {
        Nil => 0
        Cons(_, rest) => 1 + length(rest)
    }
}

fn classify_box(b: Box<Int>) -> Str {
    return match b {
        Box { value: 0 } => "zero"
        Box { value: n } if n > 10 => "big"
        Box { value: _ } => "small"
    }
}

fn tuple_kind(t: (Bool, Bool)) -> Int {
    return match t {
        (true, true) => 1
        (true, false) => 2
        (false, _) => 3
    }
}

fn add_pair((a, b): (Int, Int)) -> Int { return a + b }

fn nested_param(((a, b), Point { x, y }): ((Int, Int), Point)) -> Int {
    return a + b + x + y
}

let f: fn((Int, Int)) -> Int = add_pair

println(unbox(Box<Str> { value: "ram" }))
println(length(List<Int>.Cons(1, List<Int>.Cons(2, List<Int>.Nil))))
println(classify_box(Box<Int> { value: 0 }), " ", classify_box(Box<Int> { value: 20 }), " ", classify_box(Box<Int> { value: 5 }))
println(tuple_kind((true, true)), " ", tuple_kind((true, false)), " ", tuple_kind((false, true)))
println(f((4, 5)), " ", nested_param(((1, 2), Point { x: 3, y: 4 })))
"#;
    let expected = "ram\n2\nzero big small\n1 2 3\n9 10\n";
    let (ok, out, err) = run_src("rich_patterns_core", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("rich_patterns_core", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn scalar_str_int_bool_and_tuple_patterns_work_in_both_modes() {
    let src = r#"fn classify(n: Int) -> Str {
    return match n {
        0 => "zero"
        1 | 2 => "small"
        n if n < 0 => "negative"
        _ => "positive"
    }
}

fn truth(b: Bool) -> Int {
    return match b {
        true => 1
        false => 0
    }
}

fn tuple_truth(t: (Bool, Bool)) -> Str {
    return match t {
        (true, true) => "both"
        (true, false) | (false, true) => "one"
        (false, false) => "none"
    }
}

println(classify(0), " ", classify(2), " ", classify(-3), " ", classify(7))
println(truth(true), " ", truth(false))
println(tuple_truth((true, true)), " ", tuple_truth((true, false)), " ", tuple_truth((false, true)), " ", tuple_truth((false, false)))
"#;
    let expected = "zero small negative positive\n1 0\nboth one one none\n";
    let (ok, out, err) = run_src("scalar_patterns", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("scalar_patterns", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn rich_pattern_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "tuple_non_exhaustive",
            "fn f(t: (Bool, Bool)) -> Int { return match t { (true, _) => 1 } }\nprintln(f((false, false)))\n",
            "non-exhaustive `match`",
        ),
        (
            "struct_non_exhaustive",
            "struct Point { x: Int, y: Int }\nfn f(p: Point) -> Int { return match p { Point { x: 0, y: 0 } => 1 } }\nprintln(f(Point { x: 1, y: 2 }))\n",
            "non-exhaustive `match`",
        ),
        (
            "nested_enum_non_exhaustive",
            "fn f(o: Option<Int>) -> Int { return match o { Some(0) => 1, None => 2 } }\nprintln(f(Some(5)))\n",
            "non-exhaustive `match`: missing `Option.Some`",
        ),
        (
            "bool_non_exhaustive",
            "fn f(b: Bool) -> Int { return match b { true => 1 } }\nprintln(f(true))\n",
            "non-exhaustive `match`: missing `false`",
        ),
        (
            "nested_binding_covers_later_pattern",
            "fn f(t: (Int, Int)) -> Int { return match t { (a, b) => a + b, (0, 0) => 0 } }\nprintln(f((1, 2)))\n",
            "unreachable match arm",
        ),
        (
            "or_binding_mismatch",
            "fn f(o: Option<Int>) -> Int { return match o { Some(a) | Some(b) => a, None => 0 } }\nprintln(f(Some(1)))\n",
            "or-pattern alternatives must bind the same names with the same types",
        ),
        (
            "nested_literal_mismatch",
            "enum A { x(Option<Int>) }\nfn f(a: A) -> Int { return match a { A.x(Some(\"s\")) => 1, A.x(_) => 2 } }\nprintln(f(A.x(Some(1))))\n",
            "has type Int, found Str literal",
        ),
        (
            "tuple_arity_mismatch",
            "fn f(t: (Int, Int)) -> Int { return match t { (a, b, c) => 1 } }\nprintln(f((1, 2)))\n",
            "tuple pattern has 3 element(s)",
        ),
        (
            "struct_unknown_field",
            "struct Point { x: Int, y: Int }\nfn f(p: Point) -> Int { return match p { Point { x, z } => x } }\nprintln(f(Point { x: 1, y: 2 }))\n",
            "struct `Point` has no field `z` in pattern",
        ),
        (
            "struct_wrong_type",
            "struct Point { x: Int }\nstruct Other { y: Int }\nfn f(p: Point) -> Int { return match p { Other { y } => y } }\nprintln(f(Point { x: 1 }))\n",
            "struct pattern `Other` cannot match value of type Point",
        ),
        (
            "duplicate_nested_binding",
            "fn f(t: (Int, Int)) -> Int { return match t { (a, a) => a } }\nprintln(f((1, 2)))\n",
            "duplicate binding `a` in pattern",
        ),
        (
            "duplicate_param_binding",
            "fn f((a, a): (Int, Int)) -> Int { return a }\nprintln(f((1, 2)))\n",
            "duplicate binding `a` in parameter pattern",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("rich_pat_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("rich_pat_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}
