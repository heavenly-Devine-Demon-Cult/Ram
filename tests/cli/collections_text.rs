use crate::common::*;

const COLLECTIONS_TEXT_OUT: &str = "len=2\nget=Option.Some(15) has=true nope=Option.None\nkeys=[ram, sita]\nvalues=[15, 20]\nentries=[(ram, 15), (sita, 20)]\nram -> 15\nsita -> 20\nremove=Option.Some(20)\nkeys=[ram, sita]\nclear_len=0\nchars=11 char_len=11 bytes=31\nchars_array=[न, म, स, ्, त, े,  , ज, ग, त, ्]\nsubstr=नमस्ते|जगत्\nindex=7 contains=true\njoin=rama-sita-lakshmana\nsplit=a+b+c\ntrim=rama|ABC|abc\nmixed=[😀, न, म]|10\npad=007|x..\n";

#[test]
fn collection_text_examples_match_in_both_modes_and_languages() {
    for (name, file) in [
        ("collections_text", "collections_text.ram"),
        ("collections_text_en", "collections_text_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(
            i_out, COLLECTIONS_TEXT_OUT,
            "interpreter output differs for {}",
            file
        );
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(
                n_out, COLLECTIONS_TEXT_OUT,
                "native output differs for {}",
                file
            );
        }
    }
}

#[test]
fn map_order_methods_and_key_value_iteration_match_in_both_modes() {
    let src = r#"let mut m: Map<Int> = Map()
map_set(m, "a", 1)
m.set("b", 2)
m.nikshep("a", 3)
println(m.len(), "|", m.keys(), "|", m.values(), "|", m.entries())
println(map_entries(m))
println(kosh_yugm(m))
println(m.get("a"), "|", m.praap("b"), "|", m.asti("c"), "|", map_has(m, "b"))
for k in m { println("key=", k) }
for p in m.iter() { println("iter=", p.0, ":", p.1) }
println(m.iter().map(fn(p: (Str, Int)) -> (Str, Int) { return (p.0, p.1 * 10) }).collect_map())
let dup = [("x", 1), ("y", 2), ("x", 3)].iter().collect_map()
println(dup)
match m.apanay("a") {
    Option.Some(v) => println("removed=", v),
    Option.None => println("missing"),
}
println(m.keys(), "|", m.entries())
m.nikshep("a", 9)
println(m.keys(), "|", m.entries())
m.rikt()
println(m.len(), "|", m)
"#;
    let expected = "2|[a, b]|[3, 2]|[(a, 3), (b, 2)]\n[(a, 3), (b, 2)]\n[(a, 3), (b, 2)]\nOption.Some(3)|Option.Some(2)|false|true\nkey=a\nkey=b\niter=a:3\niter=b:2\nMap { a: 30, b: 20 }\nMap { x: 3, y: 2 }\nremoved=3\n[b]|[(b, 2)]\n[b, a]|[(b, 2), (a, 9)]\n0|Map {  }\n";
    let (i_ok, i_out, i_err) = run_src("map_methods_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("map_methods", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn map_hash_resize_remove_reinsert_stress_matches_in_both_modes() {
    let src = r#"let mut m: Map<Int> = Map()
for i in range(0, 300) {
    m.nikshep("key-" + to_str(i), i * 3)
}
println(m.len(), "|", m.praap("key-0"), "|", m.praap("key-149"), "|", m.praap("missing"))
let mut sum = 0
for v in m.mulya() {
    sum = sum + v
}
println("sum=", sum)
for i in range(0, 300) {
    if i % 3 == 0 {
        m.apanay("key-" + to_str(i))
    }
}
for i in range(0, 300) {
    if i % 3 == 0 {
        m.nikshep("key-" + to_str(i), i * 5)
    }
}
println(m.len(), "|", m.kunjikah().len(), "|", m.mulya().len())
let keys = m.kunjikah()
let entries = m.yugm()
println(keys[0], "|", keys[m.len() - 1])
println(entries[0], "|", entries[m.len() - 1])
println(m.asti("key-3"), "|", m.praap("key-3"))
sum = 0
for v in m.mulya() {
    sum = sum + v
}
println("sum=", sum)
"#;
    let expected = "300|Option.Some(0)|Option.Some(447)|Option.None\nsum=134550\n300|300|300\nkey-1|key-297\n(key-1, 3)|(key-297, 1485)\ntrue|Option.Some(15)\nsum=164250\n";
    let (i_ok, i_out, i_err) = run_src("map_stress_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("map_stress", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn unicode_code_point_helpers_and_method_sugar_match_in_both_modes() {
    let src = r#"let text = "नमस्ते जगत्"
let mixed = "😀é"
println(text.len(), "|", text.char_len(), "|", text.byte_len())
println(text.maap(), "|", text.varna_sankhya(), "|", text.akshara_ank_maap())
println(mixed.len(), "|", mixed.byte_len(), "|", mixed.chars())
println(mixed.substr(0, 1), "|", mixed.substr(1, 2))
println(text.chars())
println(text.varna_suchi())
println(text.split("") == text.chars())
println(text.substr(0, 6), "|", vakya_ansha(text, 7, 4), "|", text.vakya_ansha(7, 4))
println(text.index_of("जगत्"), "|", text.suchi("स्ते"), "|", text.antargata("स्ते"))
println("  hi  ".shodhay(), "|", "abc".maha_akshara(), "|", "ABC".laghu_akshara(), "|", "7".adi_purnay(3, "0"))
println(["x", "y"].sanyojay("+"), "|", "a-b".vibhaj("-").sanyojay("+"), "|", "x".anta_purnay(3, "."))
let xs = [10, 20, 30]
println(xs.len(), "|", xs.contains(20), "|", xs.index_of(30), "|", xs.index_of(99), "|", ["a", "b"].join("-"))
println(map_entries(Map<Int>()))
"#;
    let expected = "11|11|31\n11|11|31\n3|7|[😀, e, ́]\n😀|é\n[न, म, स, ्, त, े,  , ज, ग, त, ्]\n[न, म, स, ्, त, े,  , ज, ग, त, ्]\ntrue\nनमस्ते|जगत्|जगत्\n7|2|true\nhi|ABC|abc|007\nx+y|a+b|x..\n3|true|2|-1|a-b\n[]\n";
    let (i_ok, i_out, i_err) = run_src("unicode_helpers_interp", src);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("unicode_helpers", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn collection_text_mistakes_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 7] = [
        (
            "substr_negative_start",
            "println(\"abc\".substr(-1, 1))\n",
            "substr start must be non-negative",
        ),
        (
            "substr_negative_length",
            "println(\"abc\".substr(0, -1))\n",
            "substr length must be non-negative",
        ),
        (
            "substr_out_of_bounds",
            "println(\"नमस्ते\".substr(4, 3))\n",
            "substr range out of bounds",
        ),
        ("substr_arity", "println(\"abc\".substr(0))\n", "expects 3"),
        ("chars_bad_type", "println(chars(1))\n", "expects a Str"),
        (
            "map_immutable_method",
            "let m: Map<Int> = Map()\nm.set(\"a\", 1)\n",
            "needs a mutable Map variable",
        ),
        (
            "map_entries_bad_type",
            "println(map_entries([1]))\n",
            "expects a Map",
        ),
    ];
    for (name, src, needle) in cases {
        let (i_ok, _i_out, i_err) = run_src(&format!("{}_i", name), src);
        assert!(!i_ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            i_err.contains(needle),
            "interpreter error for {} missing `{}`: {}",
            name,
            needle,
            i_err
        );
        // Static mistakes fail during `ram build`; runtime mistakes build a
        // binary that must fail when executed. Handle both without assuming
        // which phase reports the error.
        let dir = workdir(&format!("reject_{}", name));
        let file = dir.join("main.ram");
        let exe = dir.join("prog");
        fs::write(&file, src).unwrap();
        let build = Command::new(ram())
            .arg("build")
            .arg(&file)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        if build.status.success() {
            let run = Command::new(&exe).output().unwrap();
            assert!(
                !run.status.success(),
                "native unexpectedly accepted {}",
                name
            );
            let n_err = String::from_utf8_lossy(&run.stderr).to_string();
            assert!(
                n_err.contains(needle),
                "native runtime error for {} missing `{}`: {}",
                name,
                needle,
                n_err
            );
        } else {
            let n_err = String::from_utf8_lossy(&build.stderr).to_string();
            assert!(
                n_err.contains(needle),
                "native build error for {} missing `{}`: {}",
                name,
                needle,
                n_err
            );
        }
    }
}
