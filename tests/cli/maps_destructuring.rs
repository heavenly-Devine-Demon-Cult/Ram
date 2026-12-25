use crate::common::*;

// ---- 0.28.0: Map collections and destructuring ----

const MAPS_OUT: &str = "2\nMap { ram: 15, sita: 20 }\ntrue\n[ram, sita]\n[15, 20]\n15\n-1\n2\n20\nfalse\nram\n0\nMap {  }\nMap { p: bindu { x: 3, y: 4 } }\nOption.Some(bindu { x: 3, y: 4 })\n";

const DESTRUCTURING_OUT: &str = "7\n3\n7 ram\n5 paanch\n1 2 5 6\n40\n11\n";

#[test]
fn map_examples_match_in_both_modes_and_languages() {
    let expected = MAPS_OUT;
    for (name, file) in [("maps", "maps.ram"), ("maps_en", "maps_en.ram")] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, expected, "interpreter output differs for {}", file);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, expected, "native output differs for {}", file);
        }
    }
}

#[test]
fn destructuring_examples_match_in_both_modes_and_languages() {
    let expected = DESTRUCTURING_OUT;
    for (name, file) in [
        ("destructuring", "destructuring.ram"),
        ("destructuring_en", "destructuring_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, expected, "interpreter output differs for {}", file);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, expected, "native output differs for {}", file);
        }
    }
}

#[test]
fn maps_nested_values_aliasing_and_generics_work_in_both_modes() {
    let src = r#"struct P { x: Int, y: Int }
fn count<V>(m: Map<V>) -> Int { return len(m) }
let p1 = P { x: 1, y: 2 }
let p2 = P { x: 3, y: 4 }
let mut ps: Map<P> = Map<P>()
map_set(ps, "one", p1)
map_set(ps, "two", p2)
println(ps)
println(map_get(ps, "one"))
let mut a: Map<Int> = Map()
map_set(a, "x", 1)
let mut b: Map<Int> = Map()
map_set(b, "x", 1)
println(a == b)
let mut nested: Map<Map<Int>> = Map<Map<Int>>()
map_set(nested, "in", a)
println(nested, " ", count(nested))
println(map_get(nested, "in"))
let mut arrv: Map<[Int]> = Map<[Int]>()
map_set(arrv, "xs", [4, 5, 6])
println(arrv)
let keys = map_keys(a)
for k in keys { println(k) }
for k in nested { println(k) }
let alias = a
map_set(a, "y", 2)
println(alias)
"#;
    let expected = "Map { one: P { x: 1, y: 2 }, two: P { x: 3, y: 4 } }\nOption.Some(P { x: 1, y: 2 })\ntrue\nMap { in: Map { x: 1 } } 1\nOption.Some(Map { x: 1 })\nMap { xs: [4, 5, 6] }\nx\nin\nMap { x: 1, y: 2 }\n";
    let (i_ok, i_out, i_err) = run_src("map_nested_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("map_nested", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn maps_inside_structs_tuples_and_enums_work_in_both_modes() {
    let src = r#"struct Holder { m: Map<Int> }
enum Boxed { M(Map<Int>) }
let mut m: Map<Int> = Map()
map_set(m, "a", 3)
let h = Holder { m: m }
println(map_get(h.m, "a"))
println(h)
let t = (m, 9)
println(map_get(t.0, "a"))
println(t)
let b = Boxed.M(m)
println(b)
let b2 = Boxed.M(Map<Int>())
println(b)
let mut e: Map<Int> = Map()
map_set(e, "a", 3)
println(b == Boxed.M(e))
map_set(m, "b", 4)
println(map_get(h.m, "b"))
for k in h.m { println(k) }
"#;
    let expected = "Option.Some(3)\nHolder { m: Map { a: 3 } }\nOption.Some(3)\n(Map { a: 3 }, 9)\nBoxed.M(Map { a: 3 })\nBoxed.M(Map { a: 3 })\ntrue\nOption.Some(4)\na\nb\n";
    let (ok, out, err) = run_src("map_shapes_i", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("map_shapes", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn destructuring_patterns_work_in_functions_and_nested_blocks() {
    let src = r#"struct P { x: Int, y: Int }
fn sum_pair(t: (Int, Int)) -> Int {
    let (a, b) = t
    return a + b
}
let outer = 100
{
    let (outer, inner) = (1, 2)
    println(outer + inner)
}
println(outer)
println(sum_pair((4, 5)))
let p = P { x: 3, y: 4 }
let P { x, y: y2 } = p
println(x + y2)
let mut P { x: mx, y: my } = p
mx = 10
println(mx + my)
"#;
    let expected = "3\n100\n9\n7\n14\n";
    let (ok, out, err) = run_src("destructure_blocks_i", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("destructure_blocks", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn map_and_destructuring_mistakes_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 12] = [
        (
            "map_missing_type",
            "let m = Map()\nprintln(m)\n",
            "cannot infer the Map value type",
        ),
        ("map_unit", "let m: Map<Unit> = Map<Unit>()\n", "Unit"),
        (
            "map_annot",
            "let m: Map<Int> = Map<Str>()\n",
            "annotated as Map<Int>",
        ),
        (
            "map_immutable",
            "let m: Map<Int> = Map()\nmap_set(m, \"a\", 1)\n",
            "needs a mutable Map variable",
        ),
        (
            "map_key_type",
            "let mut m: Map<Int> = Map()\nmap_set(m, 1, 2)\n",
            "key must be Str",
        ),
        (
            "map_value_type",
            "let mut m: Map<Int> = Map()\nmap_set(m, \"a\", \"x\")\n",
            "expects a value of type Int",
        ),
        (
            "map_get_key",
            "let m: Map<Int> = Map()\nprintln(map_get(m, 1))\n",
            "key must be Str",
        ),
        (
            "tuple_len",
            "let (a, b) = (1, 2, 3)\n",
            "tuple pattern has 2 element",
        ),
        (
            "tuple_type",
            "let (a, b) = 5\n",
            "tuple pattern cannot destructure value of type Int",
        ),
        (
            "struct_field",
            "struct P { x: Int }\nlet P { y } = P { x: 1 }\n",
            "has no field `y`",
        ),
        (
            "struct_wrong",
            "struct P { x: Int }\nstruct Q { x: Int }\nlet Q { x } = P { x: 1 }\n",
            "struct pattern `Q` cannot destructure value of type P",
        ),
        (
            "reserved_map",
            "struct Map { x: Int }\n",
            "`Map` is reserved for the built-in type",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("map_err_i_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("map_err_c_{}", name), src);
        assert!(!cok, "checker unexpectedly accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn native_gc_collects_maps_under_stress() {
    if find_cc().is_none() {
        eprintln!("note: skipping map GC test (no C compiler found)");
        return;
    }
    let src = r#"struct P { x: Int, name: Str }
let mut keep: [Map<P>] = []
let mut total = 0
let mut i = 0
while i < 600 {
    let p = P { x: i, name: "p" + to_str(i) }
    let mut m: Map<P> = Map<P>()
    map_set(m, "k" + to_str(i % 7), p)
    map_set(m, "fixed", P { x: i + 1, name: "f" + to_str(i) })
    map_set(m, "drop", p)
    total += len(m) + maap(map_keys(m)) + maap(map_values(m))
    let got = map_get(m, "fixed")
    total += match got {
        Option.Some(v) => v.x,
        Option.None => -1,
    }
    map_remove(m, "drop")
    if i % 100 == 0 { push(keep, m) }
    i += 1
}
println(total)
for m in keep { println(len(m), ":", map_get(m, "fixed")) }
"#;
    let (i_ok, interp_out, i_err) = run_src("map_gc_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    let dir = workdir("map_gc");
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
    assert!(
        out.status.success(),
        "ram build failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe)
        .env("RAM_GC_THRESHOLD", "2048")
        .env("RAM_GC_LOG", "1")
        .output()
        .unwrap();
    let native_out = String::from_utf8_lossy(&run.stdout).to_string();
    let native_err = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(run.status.success(), "native map GC failed: {}", native_err);
    assert_eq!(native_out, interp_out);
    assert!(
        native_err.contains("gc: collecting"),
        "GC did not run under the low threshold:\n{}",
        native_err
    );
}

