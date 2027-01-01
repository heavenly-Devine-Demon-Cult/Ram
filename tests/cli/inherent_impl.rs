use crate::common::*;

#[test]
fn inherent_impl_and_self_literals_match_across_interpreter_and_native() {
    let src = r#"struct Point {
    x: Int,
    y: Int,
}

impl Point {
    fn sum(self) -> Int {
        return self.x + self.y
    }

    fn translate(self, dx: Int, dy: Int) -> Self {
        return Self { x: self.x + dx, y: self.y + dy }
    }

    fn scale(mut self, factor: Int) {
        self.x = self.x * factor
        self.y = self.y * factor
        return
    }
}

// Second inherent impl block on the same type.
impl Point {
    fn manhattan(self) -> Int {
        let mut ax = self.x
        let mut ay = self.y
        if ax < 0 { ax = -ax }
        if ay < 0 { ay = -ay }
        return ax + ay
    }
}

// Generic inherent impl with Self construction.
struct Pair<T> {
    a: T,
    b: T,
}

impl<T> Pair<T> {
    fn first(self) -> T {
        return self.a
    }

    fn swap(self) -> Self {
        return Self { a: self.b, b: self.a }
    }
}

// Self { ... } inside a trait impl.
trait Resettable {
    fn zeroed(self) -> Self
}

impl Resettable for Point {
    fn zeroed(self) -> Self {
        return Self { x: 0, y: 0 }
    }
}

let p = Point { x: 2, y: 3 }
let q = p.translate(4, -5)
println("sum=", p.sum(), " chained=", p.translate(10, 20).sum())
println("q=", q.x, ",", q.y, " manh=", q.manhattan())

let mut m = Point { x: 3, y: 5 }
m.scale(4)
println("scaled=", m.x, ",", m.y)

let z = m.zeroed()
println("zeroed=", z.x, ",", z.y)

let pr = Pair<Int> { a: 10, b: 99 }
let sw = pr.swap()
println("pair=", pr.first(), "->", sw.first())
"#;
    let expected = "\
sum=5 chained=35
q=6,-2 manh=8
scaled=12,20
zeroed=0,0
pair=10->99
";
    let dir = workdir("inherent_impl");
    let file = dir.join("inherent.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp inherent impl failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("inherent_impl_n", &file) {
        assert!(nok, "native inherent impl failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn inherent_impl_rejects_invalid_definitions() {
    let dir = workdir("inherent_impl_errs");

    let no_self = dir.join("no_self.ram");
    fs::write(
        &no_self,
        "struct S { x: Int }\nimpl S {\n    fn bad(x: Int) -> Int { return x }\n}\n",
    )
    .unwrap();
    let (ok, _, err) = run_file(&no_self);
    assert!(!ok);
    assert!(err.contains("must take `self`"), "err: {err}");

    let assoc_in_inherent = dir.join("assoc.ram");
    fs::write(
        &assoc_in_inherent,
        "struct S { x: Int }\nimpl S {\n    type Item = Int\n}\n",
    )
    .unwrap();
    let (ok2, _, err2) = run_file(&assoc_in_inherent);
    assert!(!ok2);
    assert!(
        err2.contains("only allowed in trait impl blocks"),
        "err2: {err2}"
    );
}
