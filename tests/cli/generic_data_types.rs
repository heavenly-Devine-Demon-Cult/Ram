use crate::common::*;


#[test]
fn generic_data_types_work_in_both_modes() {
    let dir = workdir("generic_data_types");
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"struct Box<T> {
    value: T
}

struct Pair<A, B> {
    first: A
    second: B
}

enum List<T> {
    Cons(T, List<T>)
    Nil
}

fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> {
    Pair { first: p.second, second: p.first }
}

fn wrap_twice<T>(x: T) -> Box<Box<T>> {
    Box { value: Box { value: x } }
}

fn sum(xs: List<Int>) -> Int {
    match xs {
        List.Cons(h, t) => h + sum(t)
        List.Nil => 0
    }
}

fn length<T>(xs: List<T>) -> Int {
    match xs {
        List.Cons(_, t) => 1 + length<T>(t)
        List.Nil => 0
    }
}

let p: Pair<Int, Str> = Pair { first: 1, second: "one" }
let q = swap<Int, Str>(p)
println(q)
let Pair<Str, Int> { first: label, second: id } = q
println(label, " ", id)
let bw = wrap_twice<Int>(9)
println(bw.value.value)
let arr = [Box<Int> { value: 2 }, Box<Int> { value: 3 }]
println(arr[1].value)
let mut m: Map<Pair<Str, Int>> = Map<Pair<Str, Int>>()
map_set(m, "x", Pair<Str, Int> { first: "x", second: 10 })
println(map_get(m, "x"))
let opt: Option<Box<Int>> = Option.Some(Box { value: 7 })
match opt {
    Option.Some(b) => println(b.value)
    Option.None => println(0)
}
let res: Result<Box<Int>, Str> = Result.Ok(Box { value: 8 })
match res {
    Result.Ok(b) => println(b.value)
    Result.Err(e) => println(e)
}
let a = Box<Int> { value: 4 }
let b = Box<Int> { value: 4 }
println(a == b)
let xs: List<Int> = List.Cons(1, List.Cons(2, List.Cons(3, List.Nil)))
println(sum(xs))
println(length<Int>(xs))
let ys = List<Str>.Cons("a", List<Str>.Cons("b", List<Str>.Nil))
println(length<Str>(ys))
"#,
    )
    .unwrap();
    let expected = "Pair { first: one, second: 1 }\none 1\n9\n3\nOption.Some(Pair { first: x, second: 10 })\n7\n8\ntrue\n6\n3\n2\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    let (c_ok, _, c_err) = check_file(&main);
    assert!(c_ok, "check failed: {}", c_err);
    if let Some(exe) = build_exe("generic_data_types", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn generic_types_work_across_named_modules_and_respect_visibility() {
    let dir = workdir("generic_modules");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/generic.ram"),
        r#"pub struct Box<T> {
    value: T
}

pub enum Maybe<T> {
    Just(T)
    Nothing
}

pub fn wrap<T>(x: T) -> Box<T> {
    Box { value: x }
}

pub fn value_or<T>(m: Maybe<T>, fallback: T) -> T {
    match m {
        Maybe.Just(v) => v
        Maybe.Nothing => fallback
    }
}

struct Secret<T> {
    value: T
}

fn hidden<T>(x: T) -> T {
    x
}
"#,
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/generic.ram" as lib
use lib.Box as Crate

let b: lib.Box<Int> = lib.Box { value: 5 }
println(b.value)
let c: Crate<Str> = Crate { value: "ok" }
println(c.value)
let w = lib.wrap<Int>(10)
println(w.value)
let m = lib.Maybe<Int>.Just(20)
println(lib.value_or<Int>(m, 0))
let n: lib.Maybe<Str> = lib.Maybe.Nothing
println(lib.value_or<Str>(n, "fallback"))
match m {
    lib.Maybe.Just(x) => println(x)
    lib.Maybe.Nothing => println(0)
}
"#,
    )
    .unwrap();
    let expected = "5\nok\n10\n20\nfallback\n20\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    let (c_ok, _, c_err) = check_file(&main);
    assert!(c_ok, "check failed: {}", c_err);
    if let Some(exe) = build_exe("generic_modules", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }

    for (label, src, needle) in [
        (
            "private generic struct",
            "import \"lib/generic.ram\" as lib\nlet s = lib.Secret<Int> { value: 1 }\n",
            "Secret",
        ),
        (
            "private generic function",
            "import \"lib/generic.ram\" as lib\nprintln(lib.hidden<Int>(1))\n",
            "hidden",
        ),
    ] {
        let bad = dir.join(format!("{}.ram", label.replace(' ', "_")));
        fs::write(&bad, src).unwrap();
        let (r_ok, _, r_err) = run_file(&bad);
        assert!(!r_ok, "interpreter accepted {}", label);
        assert!(
            r_err.contains(needle),
            "unexpected error for {}: {}",
            label,
            r_err
        );
        let (k_ok, _, k_err) = check_file(&bad);
        assert!(!k_ok, "checker accepted {}", label);
        assert!(
            k_err.contains(needle),
            "unexpected check error for {}: {}",
            label,
            k_err
        );
    }
}

#[test]
fn generic_data_type_errors_are_rejected_in_both_modes() {
    let cases = [
        (
            "arity_struct",
            "struct Box<T> { value: T }\nlet b = Box<Int, Str> { value: 1 }\n",
            "type argument",
        ),
        (
            "arity_enum",
            "enum Maybe<T> { Just(T), Nothing }\nlet m = Maybe<Int, Str>.Just(1)\n",
            "type argument",
        ),
        (
            "infer_missing",
            "struct Box<T> { value: T }\nlet b = Box { value: 1 }\n",
            "cannot infer type arguments",
        ),
        (
            "non_generic_args",
            "struct Point { x: Int }\nlet p = Point<Int> { x: 1 }\n",
            "does not take type arguments",
        ),
        (
            "recursive_generic_struct",
            "struct Node<T> { next: Node<T> }\nlet marker = 1\n",
            "recursive struct types are not supported",
        ),
        (
            "generic_fn_arity",
            "fn id<T>(x: T) -> T { x }\nlet y = id<Int, Str>(1)\n",
            "type argument",
        ),
        (
            "nonexhaustive_uncalled_generic_fn",
            "enum Maybe<T> { Just(T), Nothing }\nfn get<T>(m: Maybe<T>) -> T {\n    match m { Maybe.Just(x) => x }\n}\nlet y = 1\n",
            "non-exhaustive",
        ),
    ];
    for (name, src, needle) in cases {
        let (r_ok, _, r_err) = run_src(&format!("gdt_run_{}", name), src);
        assert!(!r_ok, "interpreter accepted {}", name);
        assert!(r_err.contains(needle), "{} run error: {}", name, r_err);
        let (c_ok, _, c_err) = check_src(&format!("gdt_check_{}", name), src);
        assert!(!c_ok, "checker accepted {}", name);
        assert!(c_err.contains(needle), "{} check error: {}", name, c_err);
    }
}

#[test]
fn generic_examples_match_interpreter_and_native() {
    for (file, expected) in [
        (
            "generics.ram",
            "Jodi { prathama: eka, dvitiya: 1 }\neka = 1\nRAM\n21\nyoga = 6\nganana = 3\nshabda = 2\nmila = 7\n",
        ),
        (
            "generics_en.ram",
            "Pair { first: one, second: 1 }\none = 1\nRAM\n21\nsum = 6\nlength = 3\nlength = 2\ngot = 7\n",
        ),
    ] {
        let src = example(file);
        let (ok, out, err) = run_file(&src);
        assert!(ok, "{file} interpreter failed: {err}");
        assert_eq!(out, expected, "{file} interpreter output");
        let (cok, cout, cerr) = check_file(&src);
        assert!(cok, "{file} check failed: {} {}", cout, cerr);
        if let Some((nok, nout, nerr)) = build_and_run(&format!("generic_example_{file}"), &src) {
            assert!(nok, "{file} native failed: {nerr}");
            assert_eq!(nout, expected, "{file} native output");
        }
    }
}

