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
fn pipe_operator_matches_across_modes() {
    let src = r#"fn double(n: Int) -> Int {
    return n * 2
}

fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn wrap(s: Str, left: Str, right: Str) -> Str {
    return left + s + right
}

let a = 3 |> double |> add(4)
println(f"a={a}")

let b = 1 + 2 |> double |> add(10) |> double
println(f"b={b}")

let msg = "RAM" |> wrap("[", "]")
println(f"msg={msg}")

let nums = [1, 2, 3, 4]
let n = nums |> len
println(f"len={n}")

fn tag(x: Int) -> Str {
    return f"val:{x}"
}
let s = 5 |> double |> tag
println(f"s={s}")
"#;
    assert_dual_mode(
        "pipe_v71",
        src,
        "a=10\nb=32\nmsg=[RAM]\nlen=4\ns=val:10\n",
    );
}

#[test]
fn pipe_operator_rejects_non_callable_rhs() {
    let (ok, _, stderr) = run_src("pipe_bad_rhs_v71", "let x = 1 |> 2\nprintln(x)\n");
    assert!(!ok);
    assert!(
        stderr.contains("right-hand side of `|>` must be a function or call expression"),
        "got: {stderr}"
    );
}

#[test]
fn struct_field_shorthand_matches_across_modes() {
    let src = r#"struct Point {
    x: Int,
    y: Int,
    z: Int,
}

let x = 10
let y = 20
let z = 30
let p1 = Point { x, y, z }
let p2 = Point { x, y: 99, z }
let p3 = Point { y: 7, ..p1 }
let z2 = 42
let p4 = Point { z: z2, ..p1 }
let p5 = Point { x, ..p2 }

println(f"p1=({p1.x},{p1.y},{p1.z})")
println(f"p2=({p2.x},{p2.y},{p2.z})")
println(f"p3=({p3.x},{p3.y},{p3.z})")
println(f"p4=({p4.x},{p4.y},{p4.z})")
println(f"p5=({p5.x},{p5.y},{p5.z})")
"#;
    assert_dual_mode(
        "struct_shorthand_v71",
        src,
        "p1=(10,20,30)\np2=(10,99,30)\np3=(10,7,30)\np4=(10,20,42)\np5=(10,99,30)\n",
    );
}

#[test]
fn match_range_patterns_match_across_modes() {
    let src = r#"fn classify(n: Int) -> Str {
    return match n {
        -10..=-1 => "neg",
        0 => "zero",
        1..=9 => "digit",
        10..20 => "teen",
        20..=29 | 90..=99 => "bucket",
        _ => "other",
    }
}

fn temp_band(t: Float) -> Str {
    return match t {
        -50.0..0.0 => "freezing",
        0.0..=20.0 => "cool",
        20.0..=35.0 => "warm",
        _ => "hot",
    }
}

for x in [-5, 0, 1, 9, 10, 19, 20, 25, 95, 100] {
    println(f"{x}:{classify(x)}")
}

println(temp_band(-3.5))
println(temp_band(0.0))
println(temp_band(20.0))
println(temp_band(25.5))
println(temp_band(40.0))

let opt: Option<Int> = Option.Some(7)
let label = match opt {
    Option.Some(1..=5) => "low",
    Option.Some(6..=10) => "mid",
    _ => "other",
}
println(f"opt={label}")
"#;
    let expected = [
        "-5:neg",
        "0:zero",
        "1:digit",
        "9:digit",
        "10:teen",
        "19:teen",
        "20:bucket",
        "25:bucket",
        "95:bucket",
        "100:other",
        "freezing",
        "cool",
        "cool",
        "warm",
        "hot",
        "opt=mid",
    ]
    .join("\n")
        + "\n";
    assert_dual_mode("match_range_v71", src, &expected);
}

#[test]
fn match_range_rejects_mismatched_types() {
    let mixed = r#"let x = 5
let s = match x {
    1..=5.0 => "bad",
    _ => "other",
}
println(s)
"#;
    let (ok, _, err_i) = run_src("match_range_mixed_v71", mixed);
    assert!(!ok);
    assert!(
        err_i.contains("range pattern endpoints must both be Int or both be Float"),
        "got: {err_i}"
    );
    let (ok_c, _, err_c) = check_src("match_range_mixed_check_v71", mixed);
    assert!(!ok_c);
    assert!(
        err_c.contains("range pattern endpoints must both be Int or both be Float"),
        "got: {err_c}"
    );

    let wrong_scrut = r#"let s = "hi"
let r = match s {
    1..=5 => "bad",
    _ => "ok",
}
println(r)
"#;
    let (ok, _, err_i) = run_src("match_range_wrong_ty_v71", wrong_scrut);
    assert!(!ok);
    assert!(err_i.contains("range pattern"), "got: {err_i}");
}
