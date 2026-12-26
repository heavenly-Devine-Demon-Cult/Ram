use crate::common::*;

const LAZY_OUT: &str = "eager=[4, 8]\nlazy=[4, 8]\nwindow=[2, 3, 4]\nzip=[(a, 10), (b, 20)]\nenum=[0:x, 1:y]\nchain=[1, 2, 3, 4]\nflat=[1, 10, 2, 20, 3, 30]\nrange=[2, 4, 6, 8]\nmap_keys=[a, b]\nmap_double=Map { a: 2, b: 4 }\ncustom_next=Option.Some(3)\ncustom_rest=[2, 1]\n4 3 2 1 \n";

#[test]
fn lazy_iterator_examples_match_in_both_modes() {
    for name in ["iterators_lazy.ram", "iterators_lazy_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, LAZY_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("lazy_iterators_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, LAZY_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn lazy_adapters_terminals_unicode_and_labelled_loops_match_in_both_modes() {
    let src = r#"fn double(x: Int) -> Int { return x * 2 }
fn even(x: Int) -> Bool { return x % 2 == 0 }
let numbers = [1, 2, 3, 4, 5]
println(numbers.iter().filter(even).map(double).collect())
println(numbers.iter().skip(1).take(3).collect())
println(["a", "b", "c"].iter().zip([10, 20].iter()).collect())
println(["x", "y"].iter().enumerate().collect())
println([1, 2].iter().chain([3, 4].iter()).collect())
println([1, 2, 3].iter().flat_map(fn(n: Int) -> [Int] { return [n, n * 10] }).collect())
println(range(1, 5).map(double).collect())

let mut m: Map<Int> = Map<Int>()
map_set(m, "a", 1)
map_set(m, "b", 2)
println(m.iter().map(fn(p: (Str, Int)) -> Str { return p.0 }).collect())
println(m.iter().map(fn(p: (Str, Int)) -> (Str, Int) { return (p.0, p.1 * 2) }).collect_map())
for p in m.iter() {
    println(p.0, "=", p.1)
}

println("héllo".iter().skip(1).take(2).collect())
let mut it = range(0, 5).filter(even)
println(it.next())
println(it.collect())
println("again=", it.next())

let mut simple: [Int] = []
for x in range(0, 10) {
    if x % 2 == 0 {
        continue
    }
    if x > 7 {
        break
    }
    push(simple, x)
}
println(simple)

let mut kept: [Int] = []
next: for x in range(0, 4) {
    for y in [1, 2].iter() {
        if x == 1 && y == 2 {
            continue next
        }
        if x == 3 {
            break next
        }
        push(kept, x * 10 + y)
    }
}
println(kept)
"#;
    let expected = "[4, 8]\n[2, 3, 4]\n[(a, 10), (b, 20)]\n[(0, x), (1, y)]\n[1, 2, 3, 4]\n[1, 10, 2, 20, 3, 30]\n[2, 4, 6, 8]\n[a, b]\nMap { a: 2, b: 4 }\na=1\nb=2\n[é, l]\nOption.Some(0)\n[2, 4]\nagain=Option.None\n[1, 3, 5, 7]\n[1, 2, 11, 21, 22]\n";
    let (ok, out, err) = run_src("lazy_v2", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("lazy_v2", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn custom_iterator_and_into_iterator_protocol_work_in_both_modes() {
    let src = r#"struct Countdown { n: Int }

impl Iterator for Countdown {
    type Item = Int
    fn next(mut self) -> Option<Int> {
        if self.n <= 0 {
            return Option.None
        }
        let v = self.n
        self.n = self.n - 1
        return Option.Some(v)
    }
}

impl IntoIterator for Countdown {
    type Item = Int
    type IntoIter = Countdown
    fn into_iter(self) -> Countdown {
        return self
    }
}

let mut c = Countdown { n: 3 }
println("one=", c.next())
println("rest=", c.collect())
let c2 = Countdown { n: 2 }
println("explicit=", IntoIterator.into_iter(c2).collect())
for v in Countdown { n: 4 } {
    print(v, " ")
}
println("")

fn sum_three<I: Iterator<Item = Int>>(it: I) -> Int {
    let mut cur = it
    let mut total = 0
    let mut k = 0
    let mut done = false
    while k < 3 && !done {
        match cur.next() {
            Some(v) => { total = total + v; k = k + 1; }
            None => { done = true; }
        }
    }
    return total
}

println("sum=", sum_three(range(10, 20)))
println("sum2=", sum_three([5, 6, 7, 8].iter()))
println("explicit_iter=", Iterator.next(range(7, 9)))
"#;
    let expected = "one=Option.Some(3)\nrest=[2, 1]\nexplicit=[2, 1]\n4 3 2 1 \nsum=33\nsum2=18\nexplicit_iter=Option.Some(7)\n";
    let (ok, out, err) = run_src("custom_iter_v2", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run_src("custom_iter_v2", src) {
        assert!(nok, "native failed: {}", nerr);
        assert_eq!(nout, expected);
    }
}

fn build_source(name: &str, src: &str) -> (bool, String, PathBuf) {
    let dir = workdir(&format!("iter_v2_build_{}", name));
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let exe = dir.join("prog");
    let out = Command::new(ram())
        .arg("build")
        .arg(&file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        exe,
    )
}

#[test]
fn iterator_static_errors_match_in_interpreter_and_builder() {
    let cases = [
        (
            "immutable_next",
            "let it = range(0, 3)\nprintln(it.next())\n",
            "must be mutable for `next`",
        ),
        (
            "bad_map_callback",
            "println(range(0, 3).map(fn(n: Str) -> Int { return 1 }).collect())\n",
            "expects a callback",
        ),
        (
            "zip_not_iterator",
            "println(range(0, 2).zip([1, 2]).collect())\n",
            "expects an Iterator argument",
        ),
        (
            "chain_mismatch",
            "println([1, 2].iter().chain([\"a\"].iter()).collect())\n",
            "same item type",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("iter_v2_err_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(err.contains(needle), "interpreter `{}`: {}", name, err);
        let (built, berr, _) = build_source(&format!("err_{}", name), src);
        assert!(!built, "builder accepted `{}`", name);
        assert!(berr.contains(needle), "builder `{}`: {}", name, berr);
    }

    let negative_take = "println([1, 2].iter().take(-1).collect())\n";
    let (ok, _, err) = run_src("iter_v2_negative_take", negative_take);
    assert!(!ok);
    assert!(err.contains("count cannot be negative"), "{}", err);
    let (built, berr, exe) = build_source("negative_take", negative_take);
    assert!(built, "negative_take build failed: {}", berr);
    let (code, _, rerr) = run_io(Command::new(&exe), None);
    assert_ne!(code, Some(0));
    assert!(
        rerr.contains("count cannot be negative"),
        "native negative_take: {}",
        rerr
    );
}

#[test]
fn ram_doc_documents_iterator_protocol_and_user_impls() {
    let dir = workdir("iter_v2_doc");
    let file = dir.join("main.ram");
    let src = r#"struct Countdown { n: Int }
impl Iterator for Countdown {
    type Item = Int
    fn next(mut self) -> Option<Int> {
        if self.n <= 0 { return Option.None }
        let v = self.n
        self.n = self.n - 1
        return Option.Some(v)
    }
}
impl IntoIterator for Countdown {
    type Item = Int
    type IntoIter = Countdown
    fn into_iter(self) -> Countdown { return self }
}
"#;
    fs::write(&file, src).unwrap();
    let out = Command::new(ram()).arg("doc").arg(&file).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("## Standard Iterator Protocol"), "{}", text);
    assert!(text.contains("trait Iterator"), "{}", text);
    assert!(text.contains("trait IntoIterator"), "{}", text);
    assert!(text.contains("impl Iterator for Countdown"), "{}", text);
    assert!(text.contains("`collect()`"), "{}", text);
}
