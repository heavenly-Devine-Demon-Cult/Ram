use crate::common::*;

// ---- enums and pattern matching ----

const ENUMS_OUT: &str = "vritta 2.5 area = 19.625\nayata 3 x 4 area = 12\nbindu area = 0\n";

#[test]
fn enum_examples_match_in_both_modes() {
    for name in ["enums.ram", "enums_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, ENUMS_OUT, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("enums_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, ENUMS_OUT, "native output for {}", name);
        }
    }
}

#[test]
fn pattern_examples_match_in_both_modes() {
    let expected = "dhana rina shunya\nushna shita shita\n";
    for name in ["patterns.ram", "patterns_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("patterns_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn literal_pattern_examples_match_in_both_modes() {
    let expected = "zero minus-one big int\nagree agree word\ntrue false pair-zero pair\ntrue false true true\n";
    for name in ["literals.ram", "literals_en.ram"] {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("literals_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn nested_array_examples_match_in_both_modes() {
    let cases = [
        (
            "nested_arrays.ram",
            "[[1, 2], [3, 4], [5]]\n3 3\ntrue false\ntrue 2\ntrue true\ntrue 0\ntrue\npeti { grid: [[1, 2], [3, 4], [5]], b: [bindu { x: 1, naam: ram }, bindu { x: 2, naam: ram }] }\n",
        ),
        (
            "nested_arrays_en.ram",
            "[[1, 2], [3, 4], [5]]\n3 3\ntrue false\ntrue 2\ntrue true\ntrue 0\ntrue\nBox { grid: [[1, 2], [3, 4], [5]], points: [Point { x: 1, name: ram }, Point { x: 2, name: ram }] }\n",
        ),
    ];
    for (name, expected) in cases {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("nested_arrays_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn enum_array_examples_match_in_both_modes() {
    let cases = [
        (
            "enum_arrays.ram",
            "[chinha.rikta, chinha.sankhya(1), chinha.shabda(hi)]\n[chinha.shabda(hi), chinha.sankhya(1), chinha.rikta]\ntrue 2\n[chinha.rikta, chinha.sankhya(1), chinha.shabda(hi), chinha.sankhya(2)]\nchinha.sankhya(2)\nchinha.rikta\nchinha.sankhya(1)\nchinha.shabda(hi)\npeti { vastu: [chinha.rikta, chinha.shabda(s)] }\n",
        ),
        (
            "enum_arrays_en.ram",
            "[Mark.Empty, Mark.Number(1), Mark.Text(hi)]\n[Mark.Text(hi), Mark.Number(1), Mark.Empty]\ntrue 2\n[Mark.Empty, Mark.Number(1), Mark.Text(hi), Mark.Number(2)]\nMark.Number(2)\nMark.Empty\nMark.Number(1)\nMark.Text(hi)\nBox { items: [Mark.Empty, Mark.Text(s)] }\n",
        ),
    ];
    for (name, expected) in cases {
        let path = example(name);
        let (ok, out, err) = run_file(&path);
        assert!(ok, "{} failed: {}", name, err);
        assert_eq!(out, expected, "interpreter output for {}", name);
        if let Some(exe) = build_exe(&format!("enum_arrays_{}", name), &path) {
            let (code, nout, nerr) = run_io(Command::new(&exe), None);
            assert_eq!(code, Some(0), "native {} stderr: {}", name, nerr);
            assert_eq!(nout, expected, "native output for {}", name);
        }
    }
}

#[test]
fn enum_match_edges_match_in_both_modes() {
    let src = r#"varga result {
    ok(purnanka)
    err(vakya)
    empty
}

varga mix {
    pair(purnanka, dashamsha)
    flag(tarka)
    text(vakya)
}

kriya show(r: result) -> vakya {
    phala milana r {
        result.ok(n) => "ok:" + to_str(n)
        result.err(m) => "err:" + m
        result.empty => "empty"
    }
}

kriya log_result(r: result) {
    milana r {
        ok(n) => likh_pankti("log ok ", n)
        err(_) => likh_pankti("log err")
        empty => likh_pankti("log empty")
    }
}

kriya classify(r: result, sign: result) -> purnanka {
    phala milana r {
        ok(n) => milana sign {
            ok(m) => n + m
            err(_) => n
            empty => -n
        }
        err(_) => 0
        empty => 1
    }
}

kriya make(ok: tarka) -> result {
    yadi ok { phala result.ok(1) }
    phala result.err("no")
}

rachana box {
    label: vakya
    value: result
}

cara x = 10
dhruva r = result.ok(5)
dhruva got = milana r { ok(x) => x, _ => -1 }
likh_pankti(got, " ", x)

likh_pankti(show(r))
likh_pankti(show(result.err("bad")))
likh_pankti(show(result.empty()))
log_result(r)
log_result(result.err("ignored"))
log_result(result.empty)

likh_pankti(classify(result.ok(4), result.ok(3)), " ", classify(result.ok(4), result.err("x")), " ", classify(result.ok(4), result.empty), " ", classify(result.err("x"), result.ok(1)), " ", classify(result.empty, result.ok(1)))
cara cur = result.ok(1)
cur = result.err("x")
likh_pankti(show(cur), " | ", show(make(satya)), " | ", show(make(asatya)))

dhruva b = box { label: "one", value: result.ok(7) }
likh_pankti(b)
cara b2 = box { label: "e", value: result.empty }
b2.value = result.err("bad")
likh_pankti(b2.value)

dhruva m1 = mix.pair(2, 1.5)
dhruva m2 = mix.flag(satya)
dhruva m3 = mix.text("नमस्ते")
likh_pankti(m1, " | ", m2, " | ", m3)

likh_pankti(milana result.ok(9) { ok(n) => n, _ => 99 })

वर्ग परिणाम {
    सफल(purnanka)
    असफल(vakya)
}

kriya दिखा(प: परिणाम) -> vakya {
    phala मिलन प {
        सफल(n) => "सफल " + to_str(n)
        असफल(m) => "असफल " + m
    }
}

dhruva फ1 = परिणाम.सफल(3)
dhruva फ2 = परिणाम.असफल("नहीं")
likh_pankti(दिखा(फ1), " | ", दिखा(फ2))
"#;
    let expected = "\
5 10
\
ok:5
\
err:bad
\
empty
\
log ok 5
\
log err
\
log empty
\
7 4 -4 0 1
\
err:x | ok:1 | err:no
\
box { label: one, value: result.ok(7) }
\
result.err(bad)
\
mix.pair(2, 1.5) | mix.flag(true) | mix.text(नमस्ते)
\
9
\
सफल 3 | असफल नहीं
";
    let (ok, out, err) = run_src("enum_edges", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_edges", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn enum_and_match_declaration_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "dup_enum",
            "varga A { x }\nvarga A { y }\n",
            "duplicate enum `A`",
        ),
        (
            "dup_variant",
            "varga A { x, x }\n",
            "duplicate variant `x` in enum `A`",
        ),
        (
            "empty_enum",
            "varga A { }\n",
            "enum `A` must have at least one variant",
        ),
        (
            "bad_payload",
            "varga A { x(shunya) }\n",
            "payload field cannot have type Unit",
        ),
        (
            "name_conflict",
            "rachana A { x: purnanka }\nvarga A { y }\n",
            "`A` is defined as both a struct and an enum",
        ),
        (
            "nested_enum",
            "{\n    varga A { x }\n}\n",
            "nested enum definition `A` is not supported",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_decl_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_decl_{}", name), src);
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
fn enum_construction_and_pattern_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "unknown_enum",
            "dhruva a = B.x(1)\n",
            "unknown enum `B`",
        ),
        (
            "unknown_variant",
            "varga A { x }\ndhruva a = A.y\n",
            "enum `A` has no variant `y`",
        ),
        (
            "missing_payload",
            "varga A { x(purnanka) }\ndhruva a = A.x\n",
            "variant `A.x` expects 1 value(s)",
        ),
        (
            "extra_payload",
            "varga A { x(purnanka) }\ndhruva a = A.x(1, 2)\n",
            "variant `A.x` expects 1 value(s), got 2",
        ),
        (
            "payload_type",
            "varga A { x(purnanka) }\ndhruva a = A.x(\"s\")\n",
            "value for `A.x` field 1 expects Int, found Str",
        ),
        (
            "match_non_enum",
            "likh_pankti(milana 1 { _ => 2 })\n",
            "`match`/`milana` expects an enum value, found Int",
        ),
        (
            "pattern_variant",
            "varga A { x }\ndhruva a = A.x\nlikh_pankti(milana a { y => 1 })\n",
            "enum `A` has no variant `y`",
        ),
        (
            "pattern_qualifier",
            "varga A { x }\nvarga B { y }\ndhruva a = A.x\nlikh_pankti(milana a { B.y => 1, _ => 2 })\n",
            "pattern enum `B` does not match value of enum `A`",
        ),
        (
            "pattern_arity",
            "varga A { x(purnanka) }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x => 1 })\n",
            "pattern `A.x` expects 1 binding(s), got 0",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_err_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_err_{}", name), src);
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
fn duplicate_pattern_binding_is_rejected_in_both_modes() {
    let src = "varga A { x(purnanka, purnanka) }\ndhruva a = A.x(1, 2)\nlikh_pankti(milana a { x(n, n) => n })\n";
    let needle = "duplicate binding `n` in pattern";
    let (ok, _, err) = run_src("enum_dup_binding", src);
    assert!(!ok, "interpreter unexpectedly succeeded");
    assert!(err.contains(needle), "interpreter error was: {}", err);
    let (cok, _, cerr) = check_src("enum_dup_binding", src);
    assert!(!cok, "checker unexpectedly succeeded");
    assert!(cerr.contains(needle), "checker error was: {}", cerr);
}

#[test]
fn non_exhaustive_match_is_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "missing_one",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { y => 1 })\n",
            "non-exhaustive `match`: missing `A.x`",
        ),
        (
            "missing_two",
            "varga A { x, y, z }\ndhruva a = A.x\nlikh_pankti(milana a { y => 1 })\n",
            "non-exhaustive `match`: missing `A.x`, `A.z`",
        ),
        (
            "unreachable_after_wildcard",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { _ => 1, x => 2 })\n",
            "unreachable match arm: wildcard `_` at line 3 already matches every value",
        ),
        (
            "duplicate_variant",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, x => 2, y => 3 })\n",
            "unreachable match arm: variant `A.x` is already covered",
        ),
        (
            "wildcard_after_all",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, y => 2, _ => 3 })\n",
            "unreachable match arm: all variants are already covered",
        ),
        (
            "unused_function",
            "varga A { x, y }\nkriya unused(a: A) -> purnanka { phala milana a { y => 1 } }\nlikh_pankti(0)\n",
            "non-exhaustive `match`: missing `A.x`",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_exh_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_exh_c_{}", name), src);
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
fn exhaustive_match_with_wildcard_and_qualified_variants_works_in_both_modes() {
    let src = "varga A { x, y, z }\ndhruva a = A.y\nlikh_pankti(milana a { A.x => 1, y => 2, _ => 3 })\nlikh_pankti(milana A.z { A.x => 1, A.y => 2, z => 3 })\n";
    let (ok, out, err) = run_src("enum_exh_ok", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, "2\n3\n");
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_exh_ok", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, "2\n3\n");
    }
}

#[test]
fn match_guards_and_or_patterns_work_in_both_modes() {
    let src = r#"varga sign {
    pos(purnanka)
    neg(purnanka)
    zero
}

varga color {
    red
    green
    blue
    other(purnanka)
}

kriya sign_name(s: sign) -> vakya {
    phala milana s {
        pos(n) if n > 0 => "pos"
        neg(n) if n < 0 => "neg"
        pos(_) => "zero-ish"
        neg(_) => "zero-ish"
        zero => "zero"
    }
}

kriya kind(c: color) -> vakya {
    phala milana c {
        red | green => "warm"
        color.blue | other(_) => "cool"
    }
}

kriya fallback(c: color) -> purnanka {
    phala milana c {
        _ if satya => 10
        red | green | blue | other(_) => 20
    }
}

likh_pankti(sign_name(sign.pos(5)), " ", sign_name(sign.neg(-3)), " ", sign_name(sign.pos(0)), " ", sign_name(sign.neg(0)), " ", sign_name(sign.zero))
likh_pankti(kind(color.red), " ", kind(color.green), " ", kind(color.blue), " ", kind(color.other(7)))
likh_pankti(fallback(color.red), " ", fallback(color.blue), " ", fallback(color.other(1)), " ", fallback(color.green))
"#;
    let expected = "pos neg zero-ish zero-ish zero\nwarm warm cool cool\n10 10 10 10\n";
    let (ok, out, err) = run_src("match_guard_or", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("match_guard_or", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn match_guard_and_or_pattern_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 7] = [
        (
            "guard_not_bool",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) if n => 1, _ => 2 })\n",
            "`match` guard must be Bool, found Int",
        ),
        (
            "guarded_not_exhaustive",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x if satya => 1, y => 2 })\n",
            "non-exhaustive `match`: missing `A.x` (guarded arms do not count toward coverage)",
        ),
        (
            "guarded_wildcard_not_exhaustive",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { _ if satya => 1 })\n",
            "non-exhaustive `match`: missing `A.x`, `A.y` (guarded arms do not count toward coverage)",
        ),
        (
            "or_wildcard",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { _ | x => 1, y => 2 })\n",
            "`_` cannot be combined with `|` in a pattern",
        ),
        (
            "or_bindings",
            "varga A { x(purnanka), y(purnanka) }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) | y(m) => 1 })\n",
            "or-pattern alternatives cannot bind names yet; use `_` for payload fields",
        ),
        (
            "or_duplicate",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x | x => 1, y => 2 })\n",
            "unreachable pattern alternative: variant `A.x` appears twice",
        ),
        (
            "or_already_covered",
            "varga A { x, y }\ndhruva a = A.x\nlikh_pankti(milana a { x => 1, x | y => 2 })\n",
            "unreachable pattern alternative: variant `A.x` is already covered",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("guard_or_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("guard_or_c_{}", name), src);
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
fn literal_payload_patterns_work_in_both_modes() {
    let src = r#"varga token {
    num(purnanka)
    dec(dashamsha)
    flag(tarka)
    word(vakya)
    pair(purnanka, vakya)
}

kriya describe(t: token) -> vakya {
    phala milana t {
        num(0) => "zero"
        num(-1) => "minus-one"
        num(n) if n > 100 => "big"
        num(_) => "int"
        dec(-1.5) => "minus-half"
        dec(1.5) => "one-half"
        dec(_) => "float"
        flag(satya) => "true"
        flag(asatya) => "false"
        flag(_) => "bool"
        word("ok") | word("yes") => "agree"
        word(_) => "word"
        pair(0, "zero") => "pair-zero"
        pair(_, _) => "pair"
    }
}

likh_pankti(describe(token.num(0)), " ", describe(token.num(-1)), " ", describe(token.num(200)), " ", describe(token.num(5)))
likh_pankti(describe(token.dec(-1.5)), " ", describe(token.dec(1.5)), " ", describe(token.dec(2.0)), " ", describe(token.flag(satya)), " ", describe(token.flag(asatya)))
likh_pankti(describe(token.word("ok")), " ", describe(token.word("yes")), " ", describe(token.word("no")))
likh_pankti(describe(token.pair(0, "zero")), " ", describe(token.pair(1, "zero")), " ", describe(token.pair(0, "x")))
"#;
    let expected = "zero minus-one big int\nminus-half one-half float true false\nagree agree word\npair-zero pair pair\n";
    let (ok, out, err) = run_src("literal_patterns", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("literal_patterns", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn enum_equality_works_in_both_modes() {
    let src = r#"varga shape {
    bindu
    vritta(dashamsha)
    ayata(purnanka, purnanka)
    label(vakya)
    flag(tarka)
}

dhruva a = shape.vritta(2.5)
dhruva b = shape.vritta(2.5)
dhruva c = shape.vritta(3.0)
likh_pankti(a == b, " ", a != b, " ", a == c, " ", a != c, " ", shape.bindu == shape.bindu, " ", shape.bindu != shape.bindu)
likh_pankti(shape.ayata(2, 3) == shape.ayata(2, 3), " ", shape.ayata(2, 3) == shape.ayata(2, 4))
likh_pankti(shape.label("x") == shape.label("x"), " ", shape.label("x") == shape.label("y"), " ", shape.flag(satya) == shape.flag(satya), " ", shape.flag(satya) == shape.flag(asatya))
likh_pankti(shape.vritta(-0.0) == shape.vritta(0.0), " ", shape.vritta(1.0) != shape.vritta(1.0))
"#;
    let expected =
        "true false false true true false\ntrue false\ntrue false true false\ntrue false\n";
    let (ok, out, err) = run_src("enum_equality", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_equality", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn literal_pattern_and_enum_equality_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "literal_type_mismatch",
            "varga A { x(purnanka) }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(\"s\") => 1, _ => 2 })\n",
            "pattern `A.x` field 1 has type Int, found Str literal",
        ),
        (
            "literal_not_exhaustive",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(0) => 1, y => 2 })\n",
            "non-exhaustive `match`: missing `A.x` (literal patterns do not count toward coverage; add a binding or `_` arm)",
        ),
        (
            "bool_literals_not_exhaustive",
            "varga A { flag(tarka) }\ndhruva a = A.flag(satya)\nlikh_pankti(milana a { flag(satya) => 1, flag(asatya) => 2 })\n",
            "non-exhaustive `match`: missing `A.flag` (literal patterns do not count toward coverage; add a binding or `_` arm)",
        ),
        (
            "unreachable_literal_after_binding",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) => n, x(0) => 2, y => 3 })\n",
            "unreachable match arm: variant `A.x` is already covered",
        ),
        (
            "or_duplicate_literal",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(0) | x(0) => 1, x(_) => 2, y => 3 })\n",
            "unreachable pattern alternative: variant `A.x` appears twice",
        ),
        (
            "or_literal_after_irrefutable",
            "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(_) | x(0) => 1, y => 3 })\n",
            "unreachable pattern alternative: variant `A.x` is already covered by an earlier alternative",
        ),
        (
            "enum_eq_different_types",
            "varga A { x }\nvarga B { x }\nlikh_pankti(A.x == B.x)\n",
            "cannot apply `==` to A and B",
        ),
        (
            "enum_eq_scalar",
            "varga A { x }\nlikh_pankti(A.x == 1)\n",
            "cannot apply `==` to A and Int",
        ),
        (
            "enum_ordering",
            "varga A { x }\nlikh_pankti(A.x < A.x)\n",
            "cannot apply `<` to A and A",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("lit_eq_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("lit_eq_c_{}", name), src);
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
fn enum_arrays_work_in_both_modes() {
    let src = r#"varga A { x, y(purnanka), z(vakya) }
rachana box { items: [A] }

cara xs: [A] = [A.x, A.y(1), A.z("hi")]
likh_pankti(len(xs), " ", xs[0], " ", xs[2])
likh_pankti(xs)
likh_pankti(reverse(xs))
likh_pankti(contains(xs, A.y(1)), " ", contains(xs, A.y(2)), " ", index_of(xs, A.z("hi")), " ", index_of(xs, A.z("no")))
push(xs, A.y(2))
cara last: A = pop(xs)
likh_pankti(len(xs), " ", last)
xs[0] = A.z("new")
likh_pankti(xs[0])
prati a madhye xs { likh_pankti(a) }
cara empty: [A] = []
push(empty, A.x)
likh_pankti(empty)
dhruva b = box { items: [A.x, A.z("s")] }
likh_pankti(b.items[1], " ", b)
kriya first_or(a: [A], fallback: A) -> A {
    yadi len(a) > 0 { phala a[0]; }
    phala fallback;
}
likh_pankti(first_or([A.x, A.y(3)], A.y(9)))
"#;
    let expected = "3 A.x A.z(hi)\n[A.x, A.y(1), A.z(hi)]\n[A.z(hi), A.y(1), A.x]\ntrue false 2 -1\n3 A.y(2)\nA.z(new)\nA.z(new)\nA.y(1)\nA.z(hi)\n[A.x]\nA.z(s) box { items: [A.x, A.z(s)] }\nA.x\n";
    let (ok, out, err) = run_src("enum_arrays", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("enum_arrays", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn enum_array_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 4] = [
        (
            "contains_wrong_enum",
            "varga A { x }\nvarga B { x }\ndhruva xs: [A] = [A.x]\nlikh_pankti(contains(xs, B.x))\n",
            "`contains`/`antargata` expects an element of type A for this array, found B",
        ),
        (
            "contains_scalar",
            "varga A { x }\ndhruva xs: [A] = [A.x]\nlikh_pankti(contains(xs, 1))\n",
            "`contains`/`antargata` expects an element of type A for this array, found Int",
        ),
        (
            "index_of_wrong_enum",
            "varga A { x }\nvarga B { x }\ndhruva xs: [A] = [A.x]\nlikh_pankti(index_of(xs, B.x))\n",
            "`index_of`/`suchi` expects an element of type A for this array, found B",
        ),
        (
            "sort_enum_array",
            "varga A { x, y }\ndhruva xs: [A] = [A.x, A.y]\nlikh_pankti(sort(xs))\n",
            "`sort`/`kramay` expects an array of Int, Float or Str, found [A]",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("enum_arr_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("enum_arr_c_{}", name), src);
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
fn nested_arrays_work_in_both_modes() {
    let src = r#"dhruva grid: [[purnanka]] = [[1, 2], [3, 4], [5]]
likh_pankti(grid)
likh_pankti(len(grid), " ", len(grid[0]), " ", grid[1][0])
likh_pankti(grid == [[1, 2], [3, 4], [5]], " ", grid != [[1, 2], [3, 4]], " ", grid[0] == [1, 2], " ", grid[0] == [1, 3])
likh_pankti(contains(grid, [3, 4]), " ", index_of(grid, [5]), " ", index_of(grid, [9]))
cara g2: [[purnanka]] = []
push(g2, [7, 8])
push(g2, [9])
likh_pankti(g2, " ", reverse(g2), " ", g2[0][1])
prati row madhye g2 { prati n madhye row { likh_pankti(n); } }
cara poprow: [purnanka] = pop(g2)
likh_pankti(poprow, " ", g2)
cara slice: [[purnanka]] = grid[0..2]
likh_pankti(slice)
cara nested: [[[vakya]]] = [[["a", "b"]], [["c"]]]
likh_pankti(nested, " ", nested[0][0][1], " ", contains(nested, [["c"]]))
"#;
    let expected = "[[1, 2], [3, 4], [5]]\n3 2 3\ntrue true true false\ntrue 2 -1\n[[7, 8], [9]] [[9], [7, 8]] 8\n7\n8\n9\n[9] [[7, 8]]\n[[1, 2], [3, 4]]\n[[[a, b]], [[c]]] b true\n";
    let (ok, out, err) = run_src("nested_arrays", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("nested_arrays", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn struct_and_array_equality_and_search_work_in_both_modes() {
    let src = r#"varga rang { lal(purnanka), nil }
rachana bindu { x: purnanka, naam: vakya }
rachana peti { b: [bindu], grid: [[purnanka]], rang: rang }

dhruva b1 = bindu { x: 1, naam: "ram" }
dhruva b2 = bindu { x: 1, naam: "ram" }
dhruva b3 = bindu { x: 2, naam: "ram" }
likh_pankti(b1 == b2, " ", b1 != b3, " ", b1 == b3)
dhruva bs: [bindu] = [b1, b3]
likh_pankti(contains(bs, b2), " ", contains(bs, bindu { x: 2, naam: "ram" }), " ", index_of(bs, bindu { x: 2, naam: "ram" }), " ", index_of(bs, bindu { x: 9, naam: "x" }))
cara bs2 = [b1]
push(bs2, b2)
likh_pankti(bs2 == [b2, b1], " ", bs2 == [b1, b2])
dhruva p1 = peti { b: [b1, b3], grid: [[1, 2]], rang: rang.lal(7) }
dhruva p2 = peti { b: [b1, b3], grid: [[1, 2]], rang: rang.lal(7) }
dhruva p3 = peti { b: [b1, b3], grid: [[1, 3]], rang: rang.lal(7) }
dhruva p4 = peti { b: [b1, b3], grid: [[1, 2]], rang: rang.nil }
likh_pankti(p1 == p2, " ", p1 == p3, " ", p1 == p4)
likh_pankti(p1)
"#;
    let expected = "true true false\ntrue true 1 -1\ntrue true\ntrue false false\npeti { b: [bindu { x: 1, naam: ram }, bindu { x: 2, naam: ram }], grid: [[1, 2]], rang: rang.lal(7) }\n";
    let (ok, out, err) = run_src("struct_array_eq", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("struct_array_eq", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn equality_and_search_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "array_eq_mismatch",
            "dhruva a = [1, 2]\ndhruva b = [\"x\"]\nlikh_pankti(a == b)\n",
            "cannot apply `==` to [Int] and [Str]",
        ),
        (
            "array_ordering",
            "dhruva a = [1, 2]\nlikh_pankti(a < a)\n",
            "cannot apply `<` to [Int] and [Int]",
        ),
        (
            "struct_eq_mismatch",
            "rachana A { x: purnanka }\nrachana B { x: purnanka }\ndhruva a = A { x: 1 }\ndhruva b = B { x: 1 }\nlikh_pankti(a == b)\n",
            "cannot apply `==` to A and B",
        ),
        (
            "struct_ordering",
            "rachana A { x: purnanka }\ndhruva a = A { x: 1 }\nlikh_pankti(a < a)\n",
            "cannot apply `<` to A and A",
        ),
        (
            "search_nested_mismatch",
            "dhruva a: [[purnanka]] = [[1]]\nlikh_pankti(contains(a, 1))\n",
            "`contains`/`antargata` expects an element of type [Int] for this array, found Int",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("eq_err_i_{}", name), src);
        assert!(!ok, "interpreter accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for `{}` was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_src(&format!("eq_err_c_{}", name), src);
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
fn match_arm_type_mismatch_is_rejected_by_checker() {
    let src = "varga A { x(purnanka), y }\ndhruva a = A.x(1)\nlikh_pankti(milana a { x(n) => n, _ => \"s\" })\n";
    let (cok, _, cerr) = check_src("enum_arm_types", src);
    assert!(!cok, "checker unexpectedly accepted mixed arm types");
    assert!(
        cerr.contains("`match` arms have different types: Int and Str"),
        "checker error was: {}",
        cerr
    );
}

