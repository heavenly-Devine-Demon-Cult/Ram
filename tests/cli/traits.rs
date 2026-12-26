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
fn traits_bounds_generic_impls_and_static_dispatch_work_in_both_modes() {
    let src = r#"trait Show {
    fn show(self) -> Str
    fn tag(self) -> Str
}
trait Area {
    fn area(self) -> Float
}
struct Point { x: Int, y: Int }
struct Circle { r: Float }
struct Box<T> { value: T }
impl Show for Point {
    fn show(self) -> Str { return "Point(" + to_str(self.x) + ", " + to_str(self.y) + ")" }
    fn tag(self) -> Str { return "point" }
}
impl Area for Point {
    fn area(self) -> Float { return 0.0 }
}
impl Show for Circle {
    fn show(self) -> Str { return "Circle(" + to_str(self.r) + ")" }
    fn tag(self) -> Str { return "circle" }
}
impl Area for Circle {
    fn area(self) -> Float { return 3.0 * self.r * self.r }
}
impl<T: Show> Show for Box<T> {
    fn show(self) -> Str { return "Box(" + self.value.show() + ")" }
    fn tag(self) -> Str { return "box/" + self.value.tag() }
}
impl Show for Int {
    fn show(self) -> Str { return "int:" + to_str(self) }
    fn tag(self) -> Str { return "int" }
}
impl Show for Option<Int> {
    fn show(self) -> Str {
        return match self {
            Option.Some(v) => "Some(" + to_str(v) + ")"
            Option.None => "None"
        }
    }
    fn tag(self) -> Str { return "option" }
}
trait Copyable {
    fn copy(self) -> Self
}
impl Copyable for Point {
    fn copy(self) -> Self { return Point { x: self.x, y: self.y } }
}
fn describe<T: Show>(item: T) -> Str { return item.show() + ":" + item.tag() }
fn both<T: Show + Area>(item: T) -> Str {
    return item.show() + "|" + to_str(item.area()) + "|" + item.tag()
}
let p = Point { x: 3, y: 4 };
let c = Circle { r: 2.0 };
let box = Box<Point> { value: Point { x: 1, y: 2 } };
let none: Option<Int> = Option.None;
println(p.show());
println(Show.show(p));
println(describe(p));
println(both(c));
println(both<Circle>(c));
println(describe(box));
println(describe(5));
println(describe(Option<Int>.Some(9)));
println(describe(none));
println(Show.show(none));
let q = p.copy();
println(q.x + q.y);
"#;
    let expected = "Point(3, 4)\nPoint(3, 4)\nPoint(3, 4):point\nCircle(2)|12|circle\nCircle(2)|12|circle\nBox(Point(1, 2)):box/point\nint:5:int\nSome(9):option\nNone:option\nNone\n7\n";
    let (ok, out, err) = run_src("traits_basic", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("traits_basic_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("traits_basic", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn traits_work_across_named_modules_and_explicit_trait_calls_resolve_ambiguity() {
    let dir = workdir("trait_modules");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/shapes.ram"),
        r#"pub trait Show {
    fn show(self) -> Str
    fn tag(self) -> Str
}

pub struct Point { x: Int, y: Int }

impl Show for Point {
    fn show(self) -> Str { return "lib:" + to_str(self.x) }
    fn tag(self) -> Str { return "libpoint" }
}

trait Hidden {
    fn secret(self) -> Str
}

impl Hidden for Point {
    fn secret(self) -> Str { return "hidden" }
}
"#,
    )
    .unwrap();
    let file = dir.join("main.ram");
    fs::write(
        &file,
        r#"import "lib/shapes.ram" as geo
use geo.Show as Shown
use geo.Point

trait Show {
    fn show(self) -> Str
}

impl Show for Point {
    fn show(self) -> Str { return "root:" + to_str(self.y) }
}

fn reveal<T: Shown>(item: T) -> Str { return item.show() + "/" + item.tag() }
fn main() {
    let p = Point { x: 2, y: 7 }
    println(Show.show(p));
    println(Shown.show(p));
    println(geo.Show.show(p));
    println(reveal(p));
    let q = geo.Point { x: 5, y: 6 }
    println(Show.show(q));
    println(reveal(q));
}
main()
"#,
    )
    .unwrap();
    let expected = "root:7\nlib:2\nlib:2\nlib:2/libpoint\nroot:6\nlib:5/libpoint\n";
    let (ok, out, err) = run_file(&file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_file(&file);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run("trait_modules", &file) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }

    // A private trait stays inaccessible through a module alias.
    let hidden = dir.join("hidden.ram");
    fs::write(
        &hidden,
        r#"import "lib/shapes.ram" as geo
fn main() {
    let p = geo.Point { x: 1, y: 2 }
    println(geo.Hidden.secret(p))
}
main()
"#,
    )
    .unwrap();
    let (hok, _, herr) = run_file(&hidden);
    assert!(!hok, "private trait should not be reachable via alias");
    assert!(
        herr.contains("is private in module"),
        "unexpected error: {}",
        herr
    );
    let (hcok, _, hcerr) = check_file(&hidden);
    assert!(!hcok, "private trait should fail check");
    assert!(
        hcerr.contains("is private in module"),
        "unexpected check error: {}",
        hcerr
    );
}

#[test]
fn trait_mistakes_are_rejected_in_both_modes() {
    assert_rejected_both(
        "trait_missing_method",
        r#"trait Show { fn show(self) -> Str; fn tag(self) -> Str }
struct P { x: Int }
impl Show for P { fn show(self) -> Str { return "p" } }
fn main() { println(P { x: 1 }.show()) }
main()
"#,
        "missing method `tag`",
    );
    assert_rejected_both(
        "trait_extra_method",
        r#"trait Show { fn show(self) -> Str }
struct P { x: Int }
impl Show for P {
    fn show(self) -> Str { return "p" }
    fn extra(self) -> Str { return "x" }
}
fn main() { println(P { x: 1 }.show()) }
main()
"#,
        "is not declared by trait",
    );
    assert_rejected_both(
        "trait_wrong_return",
        r#"trait Show { fn show(self) -> Str }
struct P { x: Int }
impl Show for P { fn show(self) -> Int { return self.x } }
fn main() { println(P { x: 1 }.show()) }
main()
"#,
        "returns Int, but trait `Show` requires Str",
    );
    assert_rejected_both(
        "trait_unknown_trait",
        r#"struct P { x: Int }
impl Missing for P { fn show(self) -> Str { return "p" } }
fn main() { println(P { x: 1 }.show()) }
main()
"#,
        "impl for unknown trait `Missing`",
    );
    assert_rejected_both(
        "trait_duplicate_impl",
        r#"trait Show { fn show(self) -> Str }
struct P { x: Int }
impl Show for P { fn show(self) -> Str { return "a" } }
impl Show for P { fn show(self) -> Str { return "b" } }
fn main() { println(P { x: 1 }.show()) }
main()
"#,
        "duplicate impl of trait `Show` for type P",
    );
    assert_rejected_both(
        "trait_unsatisfied_bound",
        r#"trait Show { fn show(self) -> Str }
struct P { x: Int }
fn render<T: Show>(item: T) -> Str { return item.show() }
fn main() { println(render(P { x: 1 })) }
main()
"#,
        "does not implement trait `Show` required by type parameter `T`",
    );
    assert_rejected_both(
        "trait_generic_impl_bound",
        r#"trait Show { fn show(self) -> Str }
struct Box<T> { value: T }
impl<T: Show> Show for Box<T> {
    fn show(self) -> Str { return self.value.show() }
}
fn main() {
    let b = Box<Bool> { value: true };
    println(b.show())
}
main()
"#,
        "no trait method `show` found for type Box<Bool>",
    );
    assert_rejected_both(
        "trait_ambiguous_method",
        r#"trait A { fn go(self) -> Int }
trait B { fn go(self) -> Int }
struct P { x: Int }
impl A for P { fn go(self) -> Int { return self.x } }
impl B for P { fn go(self) -> Int { return self.x + 1 } }
fn main() { let p = P { x: 1 }; println(p.go()) }
main()
"#,
        "method `go` is ambiguous for type P",
    );
    assert_rejected_both(
        "trait_unknown_method",
        r#"struct P { x: Int }
fn main() { println(P { x: 1 }.nope()) }
main()
"#,
        "no trait method `nope` found for type P",
    );
}

#[test]
fn trait_examples_match_interpreter_and_native() {
    for name in [
        "traits.ram",
        "traits_en.ram",
        "traits_default.ram",
        "traits_default_en.ram",
    ] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} interpreter failed: {}", name, err);
        let (cok, _, cerr) = check_file(&path);
        assert!(cok, "{} check failed: {}", name, cerr);
        if let Some((nok, nout, nerr)) = build_and_run(&format!("example_{}", name), &path) {
            assert!(nok, "{} native failed: {}", name, nerr);
            assert_eq!(nout, out, "{} interpreter/native mismatch", name);
        }
    }
}

#[test]
fn trait_and_impl_keywords_accept_iast_and_devanagari() {
    let src = r#"lakṣaṇa Pradarshaka {
    kriya pradarshay(self) -> vakya
}
लक्षण Darshaka {
    kriya naam(self) -> vakya
}
rachana Bindu { x: purnanka }
anuṣṭhāna Pradarshaka for Bindu {
    kriya pradarshay(self) -> vakya { phala "P" + to_str(self.x) }
}
अनुष्ठान Darshaka for Bindu {
    kriya naam(self) -> vakya { phala "bindu" }
}
kriya dikhao<T: Pradarshaka + Darshaka>(v: T) -> vakya {
    phala v.pradarshay() + "/" + v.naam()
}
dhruva b = Bindu { x: 4 }
likh_pankti(Pradarshaka.pradarshay(b))
likh_pankti(Darshaka.naam(b))
likh_pankti(dikhao(b))
"#;
    let expected = "P4\nbindu\nP4/bindu\n";
    let (ok, out, err) = run_src("trait_iast_devanagari", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    let (cok, _, cerr) = check_src("trait_iast_devanagari_check", src);
    assert!(cok, "checker failed: {}", cerr);
    if let Some((nok, nout, nerr)) = build_and_run_src("trait_iast_devanagari", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn trait_default_methods_bounds_and_overrides_work_in_both_modes() {
    let src = r#"trait Show {
    fn show(self) -> Str
    fn shout(self) -> Str {
        return self.show() + "!"
    }
    fn twice(self) -> Str {
        let me: Self = self
        return me.show() + " " + me.show()
    }
}
trait Tag {
    fn tag(self) -> Str { return "tag" }
}
struct P { x: Int }
impl Show for P {
    fn show(self) -> Str { return "P(" + to_str(self.x) + ")" }
}
struct Q { name: Str }
impl Show for Q {
    fn show(self) -> Str { return self.name }
    fn shout(self) -> Str { return self.name + "!!" }
}
impl Tag for Q {}
struct Box<T> { value: T }
impl<T: Show> Show for Box<T> {
    fn show(self) -> Str { return "Box(" + self.value.show() + ")" }
}
fn render<T: Show>(x: T) -> Str { return x.shout() + " / " + x.twice() }
let p = P { x: 3 };
let q = Q { name: "ram" };
let b = Box<P> { value: p };
println(p.show(), " ", p.shout(), " ", p.twice());
println(q.show(), " ", q.shout(), " ", q.tag());
println(b.show(), " ", b.shout());
println(render(p));
println(Show.shout(q));
"#;
    let expected =
        "P(3) P(3)! P(3) P(3)\nram ram!! tag\nBox(P(3)) Box(P(3))!\nP(3)! / P(3) P(3)\nram!!\n";
    let (ok, out, err) = run_src("trait_defaults", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("trait_defaults", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}
