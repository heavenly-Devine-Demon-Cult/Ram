use crate::common::*;

#[test]
fn first_class_functions_lambdas_and_closures_work_in_both_modes() {
    let src = r#"fn add(a: Int, b: Int) -> Int { return a + b; }
fn apply(f: fn(Int) -> Int, x: Int) -> Int { return f(x); }
fn make_adder(amount: Int) -> fn(Int) -> Int { fn(x: Int) -> Int { x + amount } }
fn make_chain(a: Int) -> fn(Int) -> fn(Int) -> Int {
    fn(b: Int) -> fn(Int) -> Int { fn(c: Int) -> Int { a + b + c } }
}
struct Job { f: fn(Int) -> Int, name: Str }
fn twice<T>(x: T, f: fn(T) -> T) -> T { return f(f(x)); }
let add_ref = add;
println(add_ref(2, 3));
println(apply(fn(x: Int) -> Int { x * 2 }, 7));
let add_five = make_adder(5);
println(add_five(8));
println(make_chain(1)(2)(3));
let mut value = 10;
let captured = fn(x: Int) -> Int { x + value };
value = 99;
println(captured(1));
let job = Job { f: add_five, name: "add" };
println(job.f(4));
println(twice<Str>("ra", fn(s: Str) -> Str { s + "ma" }));
let functions: [fn(Int) -> Int] = [add_five, fn(x: Int) -> Int { x * x }];
println(functions[1](6));
let mut arr = [1, 2];
let first = fn() -> Int { arr[0] };
push(arr, 3);
println(first());
let pick = fn(flag: Bool) -> fn(Int) -> Int { if flag { fn(x: Int) -> Int { x + 1 } } else { fn(x: Int) -> Int { x - 1 } } };
println(pick(true)(10));
let tuple = (add, "ok");
println(tuple.0(4, 5));
let mut fmap: Map<fn(Int) -> Int> = Map<fn(Int) -> Int>();
map_set(fmap, "add5", add_five);
let maybe_f = map_get(fmap, "add5");
match maybe_f {
    Option.Some(f) => println(f(3))
    Option.None => println(-1)
}
let opt_f: Option<fn(Int) -> Int> = Option.Some(add_five);
match opt_f {
    Option.Some(f) => println(f(4))
    Option.None => println(-1)
}
"#;
    let expected = "5\n14\n13\n6\n11\n9\nramama\n36\n1\n11\n9\n8\n9\n";
    let (ok, out, err) = run_src("fn_values", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("fn_values_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("fn_values", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn higher_order_array_helpers_work_in_both_modes() {
    let src = r#"fn is_odd(n: Int) -> Bool { return n % 2 == 1; }
fn add(a: Int, b: Int) -> Int { return a + b; }
fn desc(a: Int, b: Int) -> Int { return b - a; }
struct Item { score: Int, name: Str }
let nums = [1, 2, 3, 4, 5];
println(map(nums, fn(x: Int) -> Int { x * 2 }));
println(filter(nums, is_odd));
println(reduce(nums, 0, add));
println(reduce(nums, 100, fn(acc: Int, x: Int) -> Int { acc - x }));
println(sort_by([3, 1, 2], desc));
let items = [Item { score: 2, name: "b" }, Item { score: 1, name: "a" }, Item { score: 2, name: "c" }, Item { score: 2, name: "d" }];
let sorted = sort_by(items, fn(a: Item, b: Item) -> Int { a.score - b.score });
println(map(sorted, fn(it: Item) -> Str { it.name }));
println(map(items, fn(it: Item) -> Int { it.score }));
let rows = [[1, 2], [3, 4]];
println(map(rows, fn(row: [Int]) -> Int { reduce(row, 0, add) }));
let empty: [Int] = [];
println(map(empty, fn(x: Int) -> Int { x + 1 }));
println(filter(empty, fn(x: Int) -> Bool { x > 0 }));
println(reduce(empty, 42, add));
println(sort_by(empty, desc));
println(sankalan([1, 2, 3], 0, add));
println(pratyek_parivartay([4], fn(x: Int) -> Int { x + 1 }));
println(pratyek_chayana([1, 2, 3], fn(x: Int) -> Bool { x > 1 }));
println(kramay_anusar([2, 1, 3], fn(a: Int, b: Int) -> Int { a - b }));
"#;
    let expected = "[2, 4, 6, 8, 10]\n[1, 3, 5]\n15\n85\n[3, 2, 1]\n[a, b, c, d]\n[2, 1, 2, 2]\n[3, 7]\n[]\n[]\n42\n[]\n6\n[5]\n[2, 3]\n[1, 2, 3]\n";
    let (ok, out, err) = run_src("higher_order", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("higher_order_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("higher_order", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn function_values_work_across_named_modules() {
    let dir = workdir("function_modules");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/mathx.ram"),
        r#"pub fn add(a: Int, b: Int) -> Int { return a + b; }

pub fn choose(flag: Bool) -> fn(Int) -> Int {
    if flag {
        fn(x: Int) -> Int { x + 1 }
    } else {
        fn(x: Int) -> Int { x - 1 }
    }
}

fn hidden(x: Int) -> Int { return x; }
"#,
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/mathx.ram" as m
use m.add as plus
let f = m.add;
let g = plus;
println(f(2, 3));
println(g(4, 5));
println(m.choose(true)(10));
let h: fn(Int, Int) -> Int = plus;
println(h(6, 7));
"#,
    )
    .unwrap();
    let expected = "5\n9\n11\n13\n";
    let (ok, out, err) = run_file(&main);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_file(&main);
    assert!(cok, "check failed: {}", cerr);
    if let Some(exe) = build_exe("function_modules", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }

    let bad = dir.join("private_as_value.ram");
    fs::write(&bad, "import \"lib/mathx.ram\" as m\nlet f = m.hidden\n").unwrap();
    let (r_ok, _, r_err) = run_file(&bad);
    assert!(!r_ok, "interpreter accepted private function value");
    assert!(
        r_err.contains("hidden") && r_err.contains("private"),
        "unexpected run error: {}",
        r_err
    );
    let (k_ok, _, k_err) = check_file(&bad);
    assert!(!k_ok, "checker accepted private function value");
    assert!(
        k_err.contains("hidden") && k_err.contains("private"),
        "unexpected check error: {}",
        k_err
    );
}

#[test]
fn function_value_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "missing_annotation",
            "let f = fn(x) -> Int { 1 }\nprintln(f(1))\n",
            "lambda parameter `x` needs a type annotation",
        ),
        (
            "capture_assign",
            "let mut n = 1\nlet f = fn() -> Int { n = n + 1; return n; }\nprintln(f())\n",
            "cannot assign to immutable variable `n`",
        ),
        (
            "closure_arity",
            "let f = fn(x: Int) -> Int { x }\nprintln(f())\n",
            "function value expects 1 argument(s), got 0",
        ),
        (
            "duplicate_lambda_param",
            "let f = fn(x: Int, x: Int) -> Int { x }\nprintln(f(1, 2))\n",
            "duplicate parameter `x` in anonymous function",
        ),
        (
            "generic_function_as_value",
            "fn id<T>(x: T) -> T { return x }\nlet f = id\n",
            "generic function `id` cannot be used as a value",
        ),
        (
            "non_function_call",
            "let x = 1\nprintln(x(2))\n",
            "`x` has type Int and is not callable",
        ),
        (
            "map_non_function",
            "println(map([1, 2], 3))\n",
            "`map/pratyek_parivartay` expects a callback of type fn(Int) -> ?, found Int",
        ),
        (
            "map_non_array",
            "println(map(1, fn(x: Int) -> Int { x }))\n",
            "`map/pratyek_parivartay` expects an array as its first argument, found Int",
        ),
        (
            "filter_bad_param",
            "println(filter([1], fn(s: Str) -> Bool { s == \"a\" }))\n",
            "`filter/pratyek_chayana` expects a callback of type fn(Int) -> Bool, found fn(Str) -> Bool",
        ),
        (
            "filter_bad_return",
            "println(filter([1, 2], fn(x: Int) -> Int { x }))\n",
            "`filter/pratyek_chayana` expects a callback of type fn(Int) -> Bool, found fn(Int) -> Int",
        ),
        (
            "reduce_bad_return",
            "println(reduce([1], 0, fn(a: Int, b: Int) -> Str { \"x\" }))\n",
            "`reduce/sankalan` expects a callback of type fn(Int, Int) -> Int, found fn(Int, Int) -> Str",
        ),
        (
            "sort_by_bad_return",
            "println(sort_by([2, 1], fn(a: Int, b: Int) -> Str { \"x\" }))\n",
            "`sort_by/kramay_anusar` expects a callback of type fn(Int, Int) -> Int, found fn(Int, Int) -> Str",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("fverr_run_{}", name), src);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(err.contains(needle), "{} run error: {}", name, err);
        let (cok, _, cerr) = check_src(&format!("fverr_check_{}", name), src);
        assert!(!cok, "checker accepted {}", name);
        assert!(cerr.contains(needle), "{} check error: {}", name, cerr);
    }
}

#[test]
fn match_arm_and_guard_typing_checked_before_run() {
    let cases = [
        (
            "guard_not_bool",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x if 1 => 1, _ => 2 })\n",
            "`match` guard must be Bool, found Int",
        ),
        (
            "guard_binding_not_bool",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) if n => 1, _ => 2 })\n",
            "`match` guard must be Bool, found Int",
        ),
        (
            "arm_result_mismatch",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, y => \"no\" })\n",
            "`match` arms have different types: Int and Str",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("matchtype_run_{}", name), src);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(err.contains(needle), "{} run error: {}", name, err);
        let (cok, _, cerr) = check_src(&format!("matchtype_check_{}", name), src);
        assert!(!cok, "checker accepted {}", name);
        assert!(cerr.contains(needle), "{} check error: {}", name, cerr);
    }
}

#[test]
fn function_examples_match_interpreter_and_native() {
    for (file, expected) in [
        ("functions.ram", "5\n14\n13\n6\n11\n9\nramama\n36\n"),
        ("functions_en.ram", "5\n14\n13\n6\n11\n9\nramama\n36\n"),
        (
            "higher_order.ram",
            "[2, 4, 6, 8, 10]\n[1, 3, 5]\n15\n85\n[5, 4, 3, 2, 1]\n[a, cc, bbb]\n[3, 7]\n[]\n7\n",
        ),
        (
            "higher_order_en.ram",
            "[2, 4, 6, 8, 10]\n[1, 3, 5]\n15\n85\n[5, 4, 3, 2, 1]\n[a, cc, bbb]\n[3, 7]\n[]\n7\n",
        ),
    ] {
        let src = example(file);
        let (ok, out, err) = run_file(&src);
        assert!(ok, "{file} interpreter failed: {err}");
        assert_eq!(out, expected, "{file} interpreter output");
        let (cok, cout, cerr) = check_file(&src);
        assert!(cok, "{file} check failed: {} {}", cout, cerr);
        if let Some((nok, nout, nerr)) = build_and_run(&format!("function_example_{file}"), &src) {
            assert!(nok, "{file} native failed: {nerr}");
            assert_eq!(nout, expected, "{file} native output");
        }
    }
}
