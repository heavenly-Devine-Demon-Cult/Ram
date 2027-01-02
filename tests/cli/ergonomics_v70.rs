use crate::common::*;

fn assert_dual_mode(name: &str, src: &str, expected: &str) {
    let (ok, stdout, stderr) = run_src(name, src);
    assert!(ok, "interpreter failed for {name}:\nstdout={stdout}\nstderr={stderr}");
    assert_eq!(stdout, expected, "interpreter stdout mismatch for {name}");
    if let Some((nok, nout, nerr)) = build_and_run_src(name, src) {
        assert!(nok, "native failed for {name}:\nstdout={nout}\nstderr={nerr}");
        assert_eq!(nout, expected, "native stdout mismatch for {name}");
    }
}

#[test]
fn fstrings_match_across_modes() {
    let src = r#"fn double(n: Int) -> Int {
    return n * 2
}

fn greet(who: Str) -> Str {
    return "Hello, " + who
}

let name = "RAM"
let x = 7
let ok = true
let nums = [10, 20, 30]

println(f"")
println(f"plain text")
println(f"name={name}, x={x}, ok={ok}")
println(f"sum={x + 5}, dbl={double(x)}, item={nums[1]}")
println(f"braces: {{literal}} and {{{x}}}")
println(f"nested={greet("world")}")
println(f"ifexpr={if ok { "yes" } else { "no" }}")
println(f"esc=\t\"quoted\"\\")
let नाम = "देव"
println(f"नमस्ते {नाम}!")
"#;
    let expected = [
        "",
        "plain text",
        "name=RAM, x=7, ok=true",
        "sum=12, dbl=14, item=20",
        "braces: {literal} and {7}",
        "nested=Hello, world",
        "ifexpr=yes",
        "esc=\t\"quoted\"\\",
        "नमस्ते देव!",
    ]
    .join("\n")
        + "\n";
    assert_dual_mode("fstrings_v70", src, &expected);
}

#[test]
fn fstring_errors_are_rejected() {
    let (ok, _, stderr) = run_src("fstr_empty_v70", "let s = f\"value={}\"\nprintln(s)\n");
    assert!(!ok);
    assert!(stderr.contains("empty interpolation"), "got: {stderr}");

    let (ok, _, stderr) = run_src("fstr_stray_v70", "let s = f\"bad } brace\"\nprintln(s)\n");
    assert!(!ok);
    assert!(stderr.contains("unmatched `}`"), "got: {stderr}");

    let (ok, _, stderr) = run_src("fstr_bad_expr_v70", "let s = f\"bad {1 +}\"\nprintln(s)\n");
    assert!(!ok);
    assert!(stderr.contains("invalid f-string expression"), "got: {stderr}");
}

#[test]
fn inclusive_ranges_match_across_modes() {
    let src = r##"let mut s = 0
for i in 1..=5 {
    s += i
}
println("sum1_5=", s)

let mut single = 0
for i in 4..=4 {
    single += i
}
println("single=", single)

let mut empty = 0
for i in 5..=3 {
    empty += 1
}
println("empty=", empty)

let start = 2
let mut expr_sum = 0
for i in start..=(start + 2) {
    expr_sum += i
}
println("expr_sum=", expr_sum)

let mut parts: [Str] = []
for i in 1..=3 {
    push(parts, f"#{i}")
}
println(join(parts, ","))
"##;
    assert_dual_mode(
        "inclusive_ranges_v70",
        src,
        "sum1_5=15\nsingle=4\nempty=0\nexpr_sum=9\n#1,#2,#3\n",
    );
}

#[test]
fn struct_update_syntax_matches_across_modes() {
    let src = r#"struct Point {
    x: Int,
    y: Int,
    z: Int,
}

struct Pair<A, B> {
    first: A,
    second: B,
}

fn make_base(calls: [Int]) -> Point {
    let mut c = calls
    c[0] = c[0] + 1
    return Point { x: 10, y: 20, z: 30 }
}

let base = Point { x: 1, y: 2, z: 3 }
let p1 = Point { x: 99, ..base }
let p2 = Point { y: 42, z: 55, ..base }
let p3 = Point { ..base }
let p4 = Point { x: 7, y: 8, z: 9, ..base }

println(f"base=({base.x},{base.y},{base.z})")
println(f"p1=({p1.x},{p1.y},{p1.z})")
println(f"p2=({p2.x},{p2.y},{p2.z})")
println(f"p3=({p3.x},{p3.y},{p3.z})")
println(f"p4=({p4.x},{p4.y},{p4.z})")

let pair_base: Pair<Int, Str> = Pair<Int, Str> { first: 1, second: "old" }
let pair_upd = Pair<Int, Str> { second: "new", ..pair_base }
println(f"pair=({pair_upd.first},{pair_upd.second})")

let calls = [0]
let once = Point { z: 999, ..make_base(calls) }
println(f"once=({once.x},{once.y},{once.z}) calls={calls[0]}")
"#;
    assert_dual_mode(
        "struct_update_v70",
        src,
        "base=(1,2,3)\np1=(99,2,3)\np2=(1,42,55)\np3=(1,2,3)\np4=(7,8,9)\npair=(1,new)\nonce=(10,20,999) calls=1\n",
    );
}

#[test]
fn struct_update_rejects_invalid_base_and_fields() {
    let wrong_base = r#"struct A { x: Int }
struct B { x: Int }
let b = B { x: 1 }
let a = A { ..b }
println(a.x)
"#;
    let (ok, _, err_i) = run_src("struct_update_wrong_base_v70", wrong_base);
    assert!(!ok);
    assert!(err_i.contains("struct update `..` expects"), "got: {err_i}");
    let (ok_c, _, err_c) = check_src("struct_update_wrong_base_check_v70", wrong_base);
    assert!(!ok_c);
    assert!(err_c.contains("struct update `..` expects"), "got: {err_c}");

    let unknown_field = r#"struct A { x: Int, y: Int }
let a0 = A { x: 1, y: 2 }
let a1 = A { nope: 3, ..a0 }
println(a1.x)
"#;
    let (ok, _, err_i) = run_src("struct_update_unknown_v70", unknown_field);
    assert!(!ok);
    assert!(err_i.contains("no field `nope`"), "got: {err_i}");
    let (ok_c, _, err_c) = check_src("struct_update_unknown_check_v70", unknown_field);
    assert!(!ok_c);
    assert!(err_c.contains("no field `nope`"), "got: {err_c}");
}
