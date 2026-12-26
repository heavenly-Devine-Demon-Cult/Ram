use crate::common::*;

fn assert_rejected_both(name: &str, src: &str, fragment: &str) {
    let (ok, _, err) = run_src(&format!("{}_interp", name), src);
    assert!(!ok, "`{}` unexpectedly ran in the interpreter", name);
    assert!(
        err.contains(fragment),
        "interpreter error for `{}` did not contain `{}`:\n{}",
        name,
        fragment,
        err
    );
    let (cok, _, cerr) = check_src(&format!("{}_check", name), src);
    assert!(!cok, "`{}` unexpectedly passed `ram check`", name);
    assert!(
        cerr.contains(fragment),
        "check error for `{}` did not contain `{}`:\n{}",
        name,
        fragment,
        cerr
    );
}

const OPERATOR_OUT: &str = "add=Point(4,6)\nsub=Point(2,2)\nmul=Point(3,8)\nneg=Point(-1,-2)\neq=true true\nord=true true\ncompound=Point(11,22)\nstructural=true\nprimitive=14 rama\n";

const DYN_OUT: &str = "param=Point(7)\nmethod=Label:hello\nfield=Point(7)\nbefore=Point(7)\nafter=Label:changed\nreturn=Point(7) Label:dynamic\nitem=Point(7)\nitem=Label:mixed\nitem=Point(9)\n";

#[test]
fn operator_trait_examples_match_in_both_modes() {
    for name in ["operator_traits.ram", "operator_traits_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, OPERATOR_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("operator_traits_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, OPERATOR_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn dynamic_trait_object_examples_match_in_both_modes() {
    for name in ["traits_dyn.ram", "traits_dyn_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, DYN_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("traits_dyn_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, DYN_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn operator_traits_work_with_generics_and_structural_fallback() {
    let src = r#"struct Num { n: Int }
impl Display for Num { fn show(self) -> Str { return "Num(" + to_str(self.n) + ")" } }
impl Add for Num { fn add(self, other: Num) -> Num { return Num { n: self.n + other.n } } }
fn plus<T: Add>(a: T, b: T) -> T { return a + b }
fn show_num<T: Display>(v: T) -> Str { return Display.show(v) }
let a = Num { n: 3 }
let b = Num { n: 4 }
println(show_num(plus(a, b)))
println(7 + 5)
println("a" + "b")
println(a == Num { n: 3 })
println(3 < 4)
"#;
    let expected = "Num(7)\n12\nab\ntrue\ntrue\n";
    let (ok, out, err) = run_src("operator_generic", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("operator_generic", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn dynamic_trait_objects_work_in_maps_tuples_and_nested_collections() {
    let src = r#"struct A { n: Int }
struct B { text: Str }
impl Display for A { fn show(self) -> Str { return "A" + to_str(self.n) } }
impl Display for B { fn show(self) -> Str { return "B" + self.text } }
let pair: (dyn Display, dyn Display) = (A { n: 1 }, B { text: "x" })
println(pair.0.show(), pair.1.show())
let mut m: Map<dyn Display> = Map<dyn Display>()
map_set(m, "a", A { n: 2 })
map_set(m, "b", B { text: "y" })
match map_get(m, "a") {
    Option.Some(v) => println(v.show())
    Option.None => println("missing-a")
}
match map_get(m, "b") {
    Option.Some(v) => println(v.show())
    Option.None => println("missing-b")
}
let grid: [[dyn Display]] = [[A { n: 3 }], [B { text: "z" }]]
println(grid[0][0].show(), grid[1][0].show())
let items: [dyn Display] = [A { n: 4 }, B { text: "w" }]
println(items)
"#;
    let expected = "A1Bx\nA2\nBy\nA3Bz\n[<dyn Display>, <dyn Display>]\n";
    let (ok, out, err) = run_src("dyn_nested", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("dyn_nested", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn dynamic_trait_objects_support_arguments_returns_and_identity_equality() {
    let src = r##"trait Fmt {
    fn render(self, prefix: Str, n: Int) -> Str
    fn score(self) -> Int
}
struct A { base: Int }
struct B { word: Str }
impl Fmt for A {
    fn render(self, prefix: Str, n: Int) -> Str { return prefix + to_str(self.base + n) }
    fn score(self) -> Int { return self.base * 2 }
}
impl Fmt for B {
    fn render(self, prefix: Str, n: Int) -> Str { return prefix + self.word + to_str(n) }
    fn score(self) -> Int { return len(self.word) }
}
fn use_it(x: dyn Fmt) -> Str { return x.render(">", 5) + ":" + to_str(x.score()) }
let xs: [dyn Fmt] = [A { base: 10 }, B { word: "hi" }]
for x in xs { println(use_it(x)) }
println(Fmt.render(xs[0], "#", 2))
println(Fmt.score(xs[1]))
let a: dyn Fmt = A { base: 1 }
let b: dyn Fmt = A { base: 1 }
println(a == a, a == b, a != b)
"##;
    let expected = ">15:20\n>hi5:2\n#12\n2\ntruefalsetrue\n";
    let (ok, out, err) = run_src("dyn_args", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("dyn_args", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn dynamic_trait_objects_survive_gc_stress() {
    let src = r#"struct Item { name: Str, nums: [Int] }
impl Display for Item {
    fn show(self) -> Str { return self.name + ":" + to_str(self.nums[0]) }
}
let mut items: [dyn Display] = [
    Item { name: "alpha", nums: [1, 2, 3] },
    Item { name: "beta", nums: [4, 5, 6] }
]
let mut i = 0
while i < 2000 {
    let mut junk = [i, i + 1, i + 2, i + 3]
    i = i + 1
}
let mut j = 0
while j < 2 {
    println(items[j].show())
    j = j + 1
}
"#;
    let expected = "alpha:1\nbeta:4\n";
    let (ok, out, err) = run_src("dyn_gc_interp", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if find_cc().is_none() {
        eprintln!("note: skipping dyn GC test (no C compiler found)");
        return;
    }
    let dir = workdir("dyn_gc");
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
    assert_eq!(native_out, expected);
    assert!(
        native_err.contains("gc: collecting"),
        "GC did not run under the low threshold:\n{}",
        native_err
    );
}

#[test]
fn dynamic_trait_objects_work_across_modules() {
    let dir = workdir("dyn_module");
    fs::write(
        dir.join("lib.ram"),
        r#"pub trait Show { fn show(self) -> Str }
pub struct Item { n: Int }
impl Show for Item { fn show(self) -> Str { return "I" + to_str(self.n) } }
pub fn make(n: Int) -> Item { return Item { n: n } }
"#,
    )
    .unwrap();
    let file = dir.join("main.ram");
    fs::write(
        &file,
        r#"import "lib.ram" as lib
fn desc(x: dyn lib.Show) -> Str { return x.show() }
let a: dyn lib.Show = lib.make(4)
println(desc(a))
println(lib.Show.show(a))
"#,
    )
    .unwrap();
    let expected = "I4\nI4\n";
    let (ok, out, err) = run_file(&file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some(exe) = build_exe("dyn_module", &file) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn dynamic_trait_object_safety_and_unknown_traits_are_rejected() {
    let cases = [
        (
            "dyn_iterator",
            "fn f(x: dyn Iterator) -> Int { return 0 }\nprintln(\"no\")\n",
            "not object-safe",
        ),
        (
            "dyn_generic_bound",
            "fn f(x: dyn Add) -> Int { return 0 }\nprintln(\"no\")\n",
            "not object-safe",
        ),
        (
            "dyn_unknown_trait",
            "fn f(x: dyn Missing) -> Int { return 0 }\nprintln(\"no\")\n",
            "unknown trait",
        ),
        (
            "dyn_associated_syntax",
            "fn f(x: dyn Iterator<Item = Int>) -> Int { return 0 }\nprintln(\"no\")\n",
            "generic or associated-type trait objects",
        ),
        (
            "dyn_mut_receiver",
            "trait Bump { fn bump(mut self) -> Int }\nfn f(x: dyn Bump) -> Int { return 1 }\nprintln(\"no\")\n",
            "mutable receiver",
        ),
    ];
    for (name, src, fragment) in cases {
        assert_rejected_both(name, src, fragment);
    }
}

#[test]
fn operator_trait_contracts_are_enforced() {
    let bad_return = r#"struct P { x: Int }
impl Add for P { fn add(self, rhs: P) -> Int { return rhs.x } }
println("no")
"#;
    assert_rejected_both("bad_add_return", bad_return, "trait `Add` requires P");

    let missing = r#"struct P { x: Int }
let a = P { x: 1 }
let b = P { x: 2 }
println(a + b)
"#;
    assert_rejected_both("missing_add_impl", missing, "cannot apply `+` to P and P");

    let mut_receiver = r#"struct P { x: Int }
impl Display for P {
    fn show(mut self) -> Str { return to_str(self.x) }
}
println("no")
"#;
    assert_rejected_both("display_mut_receiver", mut_receiver, "receiver");

    let primitive_override = r#"impl Add for Int { fn add(self, other: Int) -> Int { return self + other + 100 } }
println(7 + 5)
"#;
    assert_rejected_both(
        "primitive_operator_override",
        primitive_override,
        "can only be implemented for user-defined struct or enum types",
    );

    let reserved = r#"trait Display { fn show(self) -> Str }
println("no")
"#;
    assert_rejected_both("reserved_display", reserved, "reserved");
}
