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

#[test]
fn generic_traits_associated_types_and_bounds_work_in_both_modes() {
    let src = r#"trait Show { fn show(self) -> Str }
trait Convert<T> { fn convert(self) -> T }
trait Emit<T: Show> { fn emit(self) -> Str }
trait Counter {
    type Item
    fn current(self) -> Self::Item
    fn bump(cara self) -> Unit
    fn snapshot(self) -> Self::Item { self.current() }
}
trait Sequence {
    type Item
    fn next(cara self) -> Option<Self::Item>
    fn first(cara self) -> Option<Self::Item> { self.next() }
}
struct Point { x: Int }
struct Acc { n: Int }
struct RangeIter { cur: Int, end: Int }
struct Wrap<T> { value: T }
impl Show for Point { fn show(self) -> Str { "Point(" + to_str(self.x) + ")" } }
impl Show for Int { fn show(self) -> Str { "Int(" + to_str(self) + ")" } }
impl Convert<Str> for Point { fn convert(self) -> Str { "s:" + to_str(self.x) } }
impl Convert<Int> for Point { fn convert(self) -> Int { self.x * 10 } }
impl<T: Show> Convert<Str> for Wrap<T> {
    fn convert(self) -> Str { "wrap:" + self.value.show() }
}
impl Emit<Point> for Acc { fn emit(self) -> Str { "emit:" + to_str(self.n) } }
impl Emit<Int> for Acc { fn emit(self) -> Str { "emit-int:" + to_str(self.n) } }
impl Counter for Acc {
    type Item = Int
    fn current(self) -> Self::Item { self.n }
    fn bump(cara self) { self.n += 1; }
}
impl Counter for Wrap<Int> {
    type Item = Int
    fn current(self) -> Int { self.value }
    fn bump(mut self) { self.value += 2; }
}
impl Sequence for RangeIter {
    type Item = Int
    fn next(cara self) -> Option<Int> {
        if self.cur >= self.end { return Option.None; }
        let v = self.cur;
        self.cur += 1;
        return Option<Int>.Some(v);
    }
}
fn render<X, T: Convert<X>>(value: T) -> X { return value.convert(); }
fn emit_show<T: Show, E: Emit<T>>(e: E) -> Str { return e.emit(); }
fn first_int<I: Sequence<Item = Int>>(it: I) -> Int {
    cara work = it;
    match work.first() {
        Option.Some(v) => v
        Option.None => -1
    }
}
fn add_item<I: Sequence<Item = Int>>(it: I, fallback: I::Item) -> Int {
    cara work = it;
    match work.next() {
        Option.Some(v) => v + fallback
        Option.None => fallback
    }
}
let p = Point { x: 7 };
println(p.show());
println(Convert<Str>.convert(p));
println(Convert<Int>.convert(p));
println(render<Str, Point>(p));
println(render<Int, Point>(p));
let wrapped = Wrap<Point> { value: p };
println(render<Str, Wrap<Point>>(wrapped));
println(emit_show<Point, Acc>(Acc { n: 4 }));
println(emit_show<Int, Acc>(Acc { n: 5 }));
cara acc = Acc { n: 2 };
println(acc.current());
acc.bump();
println(acc.snapshot());
cara wi = Wrap<Int> { value: 5 };
wi.bump();
println(wi.current());
cara ri = RangeIter { cur: 1, end: 4 };
println(first_int(ri));
println(add_item(ri, 100));
"#;
    let expected =
        "Point(7)\ns:7\n70\ns:7\n70\nwrap:Point(7)\nemit:4\nemit-int:5\n2\n3\n7\n1\n101\n";
    let (ok, out, err) = run_src("traits_v3_generic", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("traits_v3_generic_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("traits_v3_generic", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn mutable_receivers_update_places_with_english_sanskrit_and_devanagari_keywords() {
    let src = r#"trait Counter {
    type Item
    fn current(self) -> Self::Item
    fn bump(mut self) -> Unit
    fn bump_twice(cara self) -> Unit {
        self.bump();
        self.bump();
    }
    fn snapshot(self) -> Self::Item { self.current() }
}
trait Append { fn add(cara self, v: Int) -> Unit }
trait Inc { fn inc(mut self) -> Unit }
trait Toggle {
    fn flip(cara self) -> Unit
    fn is_on(self) -> Bool
}
trait Fill { fn fill(cara self) -> Unit }
enum Flag { Off, On }
struct Acc { n: Int }
struct Outer { inner: Acc }
impl Counter for Acc {
    type Item = Int
    fn current(self) -> Int { self.n }
    fn bump(चर self) { self.n += 1; }
}
impl Append for [Int] {
    fn add(cara self, v: Int) -> Unit { push(self, v); }
}
impl Inc for Int {
    fn inc(mut self) { self += 1; }
}
impl Toggle for Flag {
    fn flip(cara self) {
        self = if self == Flag.Off { Flag.On } else { Flag.Off };
    }
    fn is_on(self) -> Bool { return self == Flag.On; }
}
impl Fill for Map<Int> {
    fn fill(cara self) -> Unit {
        map_set(self, "a", 1);
        map_set(self, "b", 2);
    }
}
cara outer = Outer { inner: Acc { n: 5 } };
println(outer.inner.snapshot());
outer.inner.bump_twice();
println(outer.inner.current());
cara c = Acc { n: 2 };
Counter.bump(c);
Counter.bump_twice(c);
println(c.snapshot());
cara xs = [1, 2];
xs.add(3);
xs.add(4);
println(xs);
cara k = 10;
k.inc();
k.inc();
println(k);
cara flag = Flag.Off;
flag.flip();
println(flag.is_on());
flag.flip();
println(flag.is_on());
cara table: Map<Int> = Map<Int>();
table.fill();
println(map_get(table, "a"), " ", map_get(table, "b"));
"#;
    let expected = "5\n7\n5\n[1, 2, 3, 4]\n12\ntrue\nfalse\nOption.Some(1) Option.Some(2)\n";
    let (ok, out, err) = run_src("traits_v3_mut", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("traits_v3_mut_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("traits_v3_mut", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn traits_v3_mistakes_are_rejected_in_both_modes() {
    assert_rejected_both(
        "v3_immutable_receiver",
        r#"trait Counter { fn bump(cara self) -> Unit }
struct Acc { n: Int }
impl Counter for Acc { fn bump(cara self) { self.n += 1; } }
let a = Acc { n: 1 };
a.bump();
"#,
        "`a` is immutable",
    );
    assert_rejected_both(
        "v3_rvalue_receiver",
        r#"trait Counter { fn bump(cara self) -> Unit }
struct Acc { n: Int }
impl Counter for Acc { fn bump(cara self) { self.n += 1; } }
fn make() -> Acc { return Acc { n: 1 }; }
make().bump();
"#,
        "mutable receiver",
    );
    assert_rejected_both(
        "v3_captured_receiver",
        r#"trait Counter { fn bump(cara self) -> Unit }
struct Acc { n: Int }
impl Counter for Acc { fn bump(cara self) { self.n += 1; } }
let a = Acc { n: 1 };
let f = fn() -> Unit { a.bump(); };
f();
"#,
        "`a` is immutable",
    );
    assert_rejected_both(
        "v3_free_function_receiver",
        r#"fn bad(mut self) -> Unit { }
bad(1);
"#,
        "only valid in trait and impl methods",
    );
    assert_rejected_both(
        "v3_reader_mismatch",
        r#"trait Counter { fn bump(self) -> Unit }
struct Acc { n: Int }
impl Counter for Acc { fn bump(cara self) { self.n += 1; } }
let a = Acc { n: 1 };
"#,
        "receiver mutability does not match trait",
    );
    assert_rejected_both(
        "v3_missing_assoc",
        r#"trait Sequence { type Item; fn current(self) -> Self::Item }
struct X { n: Int }
impl Sequence for X { fn current(self) -> Int { self.n } }
"#,
        "missing associated type `Item`",
    );
    assert_rejected_both(
        "v3_unknown_assoc",
        r#"trait Sequence { type Item; fn current(self) -> Self::Item }
struct X { n: Int }
impl Sequence for X { type Nope = Int; type Item = Int; fn current(self) -> Int { self.n } }
"#,
        "has no associated type `Nope`",
    );
    assert_rejected_both(
        "v3_trait_arg_bound",
        r#"trait Show { fn show(self) -> Str }
trait Emit<T: Show> { fn emit(self) -> Str }
struct X { n: Int }
impl Emit<Int> for X { fn emit(self) -> Str { to_str(self.n) } }
"#,
        "type Int does not satisfy trait bound `Show` for trait `Emit`",
    );
    assert_rejected_both(
        "v3_generic_bound",
        r#"trait Convert<T> { fn convert(self) -> T }
struct P { x: Int }
fn use_conv<T: Convert<Str>>(v: T) -> Str { v.convert() }
use_conv(P { x: 1 });
"#,
        "does not implement trait `Convert<Str>` required by type parameter `T`",
    );
    assert_rejected_both(
        "v3_assoc_binding_bound",
        r#"trait Sequence { type Item; fn current(self) -> Self::Item }
struct P { n: Int }
impl Sequence for P { type Item = Int; fn current(self) -> Int { self.n } }
fn need_str<I: Sequence<Item = Str>>(v: I) -> Str { "x" }
need_str(P { n: 1 });
"#,
        "does not implement trait `Sequence<Item = Str>` required by type parameter `I`",
    );
    assert_rejected_both(
        "v3_ambiguous_generic",
        r#"trait Convert<T> { fn convert(self) -> T }
struct P { x: Int }
impl Convert<Str> for P { fn convert(self) -> Str { "s" } }
impl Convert<Int> for P { fn convert(self) -> Int { self.x } }
let p = P { x: 1 };
println(p.convert());
"#,
        "method `convert` is ambiguous for type P",
    );
}

#[test]
fn generic_trait_modules_docs_and_examples_work() {
    let dir = workdir("traits_v3_modules");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/conv.ram"),
        r#"pub trait Convert<T> {
    fn convert(self) -> T
}

pub struct Boxed { value: Int }

impl Convert<Str> for Boxed {
    fn convert(self) -> Str { return "box:" + to_str(self.value) }
}

impl Convert<Int> for Boxed {
    fn convert(self) -> Int { return self.value }
}
"#,
    )
    .unwrap();
    let main_file = dir.join("main.ram");
    fs::write(
        &main_file,
        r#"import "lib/conv.ram" as conv
fn convert_to_str<T: conv.Convert<Str>>(value: T) -> Str {
    return value.convert()
}
let b = conv.Boxed { value: 9 };
println(conv.Convert<Str>.convert(b));
println(conv.Convert<Int>.convert(b));
println(convert_to_str(b));
"#,
    )
    .unwrap();
    let expected = "box:9\n9\nbox:9\n";
    let (ok, out, err) = run_file(&main_file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_file(&main_file);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run("traits_v3_modules", &main_file) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }

    let doc = Command::new(ram())
        .arg("doc")
        .arg(example("traits_v3_en.ram"))
        .output()
        .unwrap();
    assert!(
        doc.status.success(),
        "ram doc failed: {}",
        String::from_utf8_lossy(&doc.stderr)
    );
    let text = String::from_utf8_lossy(&doc.stdout);
    for needle in [
        "trait Convert<T>",
        "trait Sequence",
        "type Avayava",
        "mut self",
        "impl Convert<Str> for Point",
        "impl Convert<Int> for Point",
        "type Avayava = Int",
    ] {
        assert!(
            text.contains(needle),
            "ram doc output missing `{}`:\n{}",
            needle,
            text
        );
    }

    let ram_file = example("traits_v3.ram");
    let en_file = example("traits_v3_en.ram");
    let (rok, rout, rerr) = run_file(&ram_file);
    assert!(rok, "Sanskrit example failed: {}", rerr);
    let (eok, eout, eerr) = run_file(&en_file);
    assert!(eok, "English example failed: {}", eerr);
    assert_eq!(rout, eout, "bilingual examples must print identical output");
    let (rcok, _, rcerr) = check_file(&ram_file);
    assert!(rcok, "Sanskrit example check failed: {}", rcerr);
    let (ecok, _, ecerr) = check_file(&en_file);
    assert!(ecok, "English example check failed: {}", ecerr);
}
