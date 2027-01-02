use crate::common::*;

// ---- 0.26.0: tuples and automatic memory management ----

#[test]
fn tuples_work_in_both_modes() {
    let src = r#"struct Point { x: Int, y: Int }
fn pair(n: Int, s: Str) -> (Int, Str) {
    return (n * 2, s + "!")
}
let p = pair(21, "ram")
println(p, " ", p.0, " ", p.1)
let q = (1, "a", true, 2.5)
println(q == (1, "a", true, 2.5), " ", q != (1, "a", false, 2.5))
let single = (42,)
println(single, " ", single.0)
let arr = [(1, "a"), (2, "b"), (3, "c")]
println(arr, " ", arr[1].1, " ", index_of(arr, (2, "b")), " ", contains(arr, (9, "z")))
let pt = Point { x: 3, y: 4 }
let mixed = (pt, "tag")
println(mixed, " ", mixed.0.x)
let mut stack: [(Int, Str)] = []
push(stack, (1, "a"))
push(stack, (2, "b"))
println(stack)
println(pop(stack), " ", stack)
stack[0] = (9, "z")
println(stack)
let inner = [(1, "a"), (2, "b")]
println((inner,) == ([(1, "a"), (2, "b")],))
let nested = ((1, "a"), (true, 4.5))
println(nested.0.1, " ", nested.1.0, " ", nested.0.0)
"#;
    let expected = "(42, ram!) 42 ram!\ntrue true\n(42,) 42\n[(1, a), (2, b), (3, c)] b 1 false\n(Point { x: 3, y: 4 }, tag) 3\n[(1, a), (2, b)]\n(2, b) [(1, a)]\n[(9, z)]\ntrue\na true 1\n";
    let (ok, out, err) = run_src("tuples", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("tuples", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn tuple_examples_match_in_both_modes() {
    for name in ["tuples.ram", "tuples_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            return;
        };
        assert!(n_ok, "native failed on {}: {}", name, n_err);
        assert_eq!(
            i_out, n_out,
            "interpreter/native output differed on {}",
            name
        );
        assert!(
            i_out.contains("(42, ram!)"),
            "missing tuple output in {}",
            name
        );
        assert!(
            i_out.contains("true"),
            "missing equality output in {}",
            name
        );
    }
}

#[test]
fn tuple_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "oob",
            "let t = (1, 2)\nprintln(t.2)\n",
            "tuple index .2 out of range for tuple of length 2",
        ),
        (
            "nontuple",
            "let x = 5\nprintln(x.0)\n",
            "cannot access tuple field .0 on a value of type Int",
        ),
        (
            "ordering",
            "let t = (1, 2)\nprintln(t < (1, \"a\"))\n",
            "cannot apply `<` to (Int, Int) and (Int, Str)",
        ),
        (
            "arithmetic",
            "let t = (1, 2)\nprintln(t + (3, 4))\n",
            "cannot apply `+` to (Int, Int) and (Int, Int)",
        ),
        (
            "equality_mismatch",
            "println((1, 2) == (1, \"a\"))\n",
            "cannot apply `==` to (Int, Int) and (Int, Str)",
        ),
        (
            "annotation",
            "let t: (Int, Str) = (1, 2)\n",
            "`t` is annotated as (Int, Str) but the value has type (Int, Int)",
        ),
        (
            "unit",
            "fn f() {}\nlet t = (f(), 1)\n",
            "tuple elements cannot be Unit",
        ),
        (
            "search_mismatch",
            "let a = [(1, \"a\")]\nprintln(contains(a, 1))\n",
            "`contains`/`antargata` expects an element of type (Int, Str) for this array, found Int",
        ),
        (
            "push_mismatch",
            "let mut a = [(1, \"a\")]\npush(a, (2, 3))\n",
            "cannot push (Int, Int) into array of (Int, Str)",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("tuple_err_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("tuple_err_c_{}", name), src);
        assert!(!cok, "checker accepted `{}`", name);
        assert!(
            cerr.contains(needle),
            "checker error for `{}` was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn native_gc_collects_during_stress_and_preserves_values() {
    if find_cc().is_none() {
        eprintln!("note: skipping GC test (no C compiler found)");
        return;
    }
    let src = r#"struct Point { x: Int, name: Str }
enum Shape {
    Dot(Point),
    Boxed(Option<Point>),
    Values(Result<[Int], Str>)
}
fn pair(n: Int) -> (Int, Str) {
    return (n, "n=" + to_str(n))
}
fn first<T>(xs: [T]) -> Option<T> {
    if len(xs) == 0 { return Option.None }
    return Option.Some(xs[0])
}
let mut total = 0
let mut keep: [Point] = []
let mut shapes: [Shape] = []
let mut options: [Option<Point>] = []
let mut nested_options: [Option<Option<Int>>] = []
let mut i = 0
while i < 800 {
    let xs = [i, i + 1, i + 2]
    let p = Point { x: i, name: "x" + to_str(i) }
    let t = pair(i)
    let nested = [[xs, [i]], [xs]]
    let sh = Shape.Boxed(Option.Some(p))
    let rv = Shape.Values(Result<[Int], Str>.Ok([i, i + 1]))
    let opt: Option<Option<Int>> = Option.Some(Option.None)
    let got = match first(xs) {
        Option.Some(v) => v,
        Option.None => -1
    }
    total += len(xs) + len(nested) + t.0 + p.x + len(t.1) + nested[0][0][1] + got
    if i % 100 == 0 {
        push(keep, p)
    }
    if i % 50 == 0 {
        push(shapes, sh)
        push(shapes, rv)
        push(options, Option.Some(p))
        push(nested_options, opt)
    }
    i += 1
}
println(total)
println(keep)
for p in keep {
    println(p.x, ":", p.name)
}
for s in shapes {
    println(s)
}
for o in options {
    println(o)
}
for o in nested_options {
    println(o)
}
"#;
    let (i_ok, interp_out, i_err) = run_src("gc_stress_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    let dir = workdir("gc_stress");
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let exe = dir.join("prog");
    let built = Command::new(ram())
        .arg("build")
        .arg(&file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "ram build failed: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&exe)
        .env("RAM_GC_THRESHOLD", "2048")
        .env("RAM_GC_LOG", "1")
        .output()
        .unwrap();
    let native_out = String::from_utf8_lossy(&run.stdout).to_string();
    let native_err = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        run.status.success(),
        "native GC stress failed: {}",
        native_err
    );
    assert_eq!(native_out, interp_out);
    assert!(
        native_err.contains("gc: collecting"),
        "GC did not run under the low threshold:\n{}",
        native_err
    );
}

#[test]
fn option_result_generics_and_question_mark_work() {
    let src = r#"struct Point { x: Int, y: Int }
enum Shape {
    Dot(Point),
    Line([Int]),
    Pair((Int, Str))
}
fn safe_div(a: Int, b: Int) -> Result<Int, Str> {
    if b == 0 { return Result<Int, Str>.Err("division by zero") }
    return Result<Int, Str>.Ok(a / b)
}
fn add_one(r: Result<Int, Str>) -> Result<Int, Str> {
    let v = r?
    return Result.Ok(v + 1)
}
fn find(x: Int) -> Option<Int> {
    if x > 0 { return Option.Some(x * 2) }
    return Option.None
}
fn twice(x: Int) -> Option<Int> {
    let v = find(x)?
    return Option.Some(v + 10)
}
fn first<T>(xs: [T]) -> Option<T> {
    if len(xs) == 0 { return Option.None }
    return Option.Some(xs[0])
}
fn last_or<T>(xs: [T], d: T) -> T {
    if len(xs) == 0 { return d }
    return xs[len(xs) - 1]
}
fn id<T, U>(x: T, y: U) -> T { return x }
fn explicit_none() -> Option<Int> {
    let v = Option<Int>.None?
    return Option.Some(v)
}
fn passthrough_opt<T>(o: Option<T>) -> Option<T> {
    let v = o?
    return Option.Some(v)
}
fn passthrough_res<T>(r: Result<T, Str>) -> Result<T, Str> {
    let v = r?
    return Result.Ok(v)
}
fn fail(flag: Bool) -> Result<Int, Str> {
    if flag { return Result<Int, Str>.Err("no") }
    return Result<Int, Str>.Ok(1)
}
fn pass(flag: Bool) -> Result<Int, Str> {
    let v = fail(flag)?
    return Result.Ok(v + 1)
}
match add_one(safe_div(10, 2)) {
    Result.Ok(v) => println(fmt("ok {}", v)),
    Result.Err(e) => println("err ", e)
}
match add_one(safe_div(10, 0)) {
    Result.Ok(v) => println(fmt("ok {}", v)),
    Result.Err(e) => println("err ", e)
}
match twice(5) {
    Option.Some(v) => println(fmt("some {}", v)),
    Option.None => println("none")
}
match twice(-2) {
    Option.Some(v) => println(fmt("some {}", v)),
    Option.None => println("none")
}
let nums = [3, 4]
match first(nums) {
    Option.Some(v) => println(fmt("first {}", v)),
    Option.None => println("empty")
}
let empty: [Int] = []
match first(empty) {
    Option.Some(v) => println(fmt("first {}", v)),
    Option.None => println("empty")
}
println(fmt("{} {} {} {}", id(42, "x"), id("hi", 1), last_or(empty, 99), last_or(["a", "b"], "z")))
println(pass(false), " ", pass(true))
match explicit_none() {
    Option.Some(v) => println(fmt("unexpected {}", v)),
    Option.None => println("explicit none")
}
match passthrough_opt(Option.Some(8)) {
    Option.Some(v) => println(fmt("pass opt {}", v)),
    Option.None => println("pass opt none")
}
match passthrough_opt(Option<Int>.None) {
    Option.Some(v) => println(fmt("pass opt {}", v)),
    Option.None => println("pass opt none")
}
println(passthrough_res(Result<Int, Str>.Ok(3)), " ", passthrough_res(Result<Int, Str>.Err("e")))
let pair: (Result<Int, Str>, Option<Int>) = (Result.Ok(5), Option.None)
println(pair)
let nested: Option<Option<Int>> = Option.Some(Option.None)
println(nested)
let p = Point { x: 3, y: 4 }
let shapes = [Shape.Dot(p), Shape.Line([1, 2]), Shape.Pair((7, "seven"))]
for shape in shapes {
    println(shape)
}
println(Shape.Dot(p) == Shape.Dot(Point { x: 3, y: 4 }))
"#;
    let expected = "ok 6\nerr division by zero\nsome 20\nnone\nfirst 3\nempty\n42 hi 99 b\nResult.Ok(2) Result.Err(no)\nexplicit none\npass opt 8\npass opt none\nResult.Ok(3) Result.Err(e)\n(Result.Ok(5), Option.None)\nOption.Some(Option.None)\nShape.Dot(Point { x: 3, y: 4 })\nShape.Line([1, 2])\nShape.Pair((7, seven))\ntrue\n";
    let (i_ok, i_out, i_err) = run_src("option_result_generics", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("option_result_generics", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn option_result_examples_match_in_both_modes() {
    for (name, file) in [
        ("option_result", "option_result.ram"),
        ("option_result_en", "option_result_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert!(!i_out.is_empty());
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", file);
        }
    }
}

#[test]
fn generic_and_error_handling_mistakes_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 10] = [
        (
            "generic_clash",
            "fn same<T>(a: T, b: T) -> T { return a }\nlet x = same(1, \"a\")\n",
            "type parameter `T` cannot be both Int and Str",
        ),
        (
            "generic_missing",
            "fn make<T>() -> T { return 0 }\nlet x = make()\n",
            "cannot infer type parameter(s) `T`",
        ),
        (
            "reserved_enum",
            "enum Option { A }\n",
            "`Option` is reserved for the built-in enum",
        ),
        (
            "reserved_struct",
            "struct Result { x: Int }\n",
            "`Result` is reserved for the built-in type",
        ),
        (
            "option_exhaustive",
            "fn main() -> Int {\n    let x: Option<Int> = Option.Some(1)\n    return match x { Option.Some(v) => v }\n}\nprintln(main())\n",
            "non-exhaustive `match`: missing `Option.None`",
        ),
        (
            "try_outside_fn",
            "let x = Option.Some(1)?\n",
            "`?` can only be used inside a function",
        ),
        (
            "try_wrong_family",
            "fn f(x: Int) -> Option<Int> { return Option.Some(x) }\nfn g(x: Int) -> Result<Int, Str> { let v = f(x)?\n return Result.Ok(v) }\nprintln(g(1))\n",
            "Result<Int, Str>",
        ),
        (
            "result_needs_type",
            "fn main() -> Int {\n    let x = Result.Ok(1)\n    return 1\n}\nprintln(main())\n",
            "cannot infer the type of `Result.Ok`",
        ),
        (
            "option_payload_type",
            "let x: Option<Str> = Option.Some(1)\n",
            "value for `Option.Some` field 1 expects Str, found Int",
        ),
        (
            "result_payload_type",
            "let x: Result<Int, Str> = Result.Err(42)\n",
            "value for `Result.Err` field 1 expects Str, found Int",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("option_err_i_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("option_err_c_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}
