use crate::common::*;

const ARRAYS_OUT: &str = "nums = [3, 1, 4, 1, 5, 9, 2, 6]\nlen = 8\nsum = 31\nnums[2] = 4\nafter updates = [3, 10, 10, 1, 5, 9, 2, 6]\npush 7 -> [3, 10, 10, 1, 5, 9, 2, 6, 7]\npop -> 7, now [3, 10, 10, 1, 5, 9, 2, 6]\nname: ram\nname: sita\nname: lakshmana\n[Rama, sita, lakshmana]\nweights = [1.5, 2.25, 0.5] total = 4.25\nflags = [true, false, true, false]\npopped = false, now [true, false, true]\nsquares = [0, 1, 4, 9, 16]\n";

#[test]
fn arrays_sanskrit_and_english_programs_match() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("arrays.ram"));
    assert!(ok_sa, "arrays.ram failed: {}", err_sa);
    assert_eq!(out_sa, ARRAYS_OUT);

    let (ok_en, out_en, err_en) = run_file(&example("arrays_en.ram"));
    assert!(ok_en, "arrays_en.ram failed: {}", err_en);
    assert_eq!(out_en, ARRAYS_OUT);
    assert_eq!(
        out_sa, out_en,
        "Sanskrit and English array programs must agree"
    );
}

#[test]
fn arrays_native_build_matches_interpreter() {
    for name in ["arrays.ram", "arrays_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", name, n_err);
        assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", name);
    }
}

#[test]
fn arrays_reference_semantics_aliasing_and_live_iteration() {
    // Arrays are shared reference values: passing or aliasing an array variable
    // lets the callee mutate the same storage; push inside a `for` loop extends
    // the live iteration exactly the same way in both modes.
    let src = r#"
kriya add_all(xs: [purnanka], v: purnanka) -> purnanka {
    // Parameters are immutable bindings; alias into a mutable local to mutate
    // the shared array storage.
    cara ys = xs
    cara i = 0
    yavat i < maap(ys) {
        ys[i] += v
        i = i + 1
    }
    phala maap(ys)
}

cara a = [1, 2, 3]
dhruva b = a
dhruva n = add_all(a, 10)
likh_pankti("n = ", n, " a = ", a, " b = ", b)

cara grow = [1, 2]
prati x madhye grow {
    yadi maap(grow) < 4 {
        yojay(grow, x + 10)
    }
    likh_pankti("item ", x)
}
likh_pankti("grow = ", grow)
"#;
    // Note: `cara i` inside a function is fine; `i = i + 1` requires mutability.
    let expected = "n = 3 a = [11, 12, 13] b = [11, 12, 13]\nitem 1\nitem 2\nitem 11\nitem 12\ngrow = [1, 2, 11, 12]\n";
    let (ok, out, err) = run_src("arrays_alias", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("arrays_alias", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native semantics differ");
    }
}

#[test]
fn iast_keywords_and_builtins_run() {
    let src = r#"
kriyā total(xs: [pūrṇāṅka]) -> pūrṇāṅka {
    cara t = 0
    prati x madhye xs {
        t = t + x
    }
    phala t
}

cara nums = [1, 2, 3]
yojay(nums, 4)
likh_paṅkti("māp = ", māp(nums), " total = ", total(nums))
dhruva last = apanay(nums)
yadi last == 4 {
    likh_paṅkti("popped 4, now ", nums)
} anyathā {
    likh_paṅkti("unexpected")
}
kriyā half(x: daśāṃśa) -> daśāṃśa { phala x / 2.0 }
likh_paṅkti(half(5.0))
"#;
    let expected = "māp = 4 total = 10\npopped 4, now [1, 2, 3]\n2.5\n";
    let (ok, out, err) = run_src("iast", src);
    assert!(ok, "IAST program failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("iast", src) {
        assert!(n_ok, "IAST native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn array_static_errors_are_rejected() {
    // Index assignment to an immutable binding.
    let (ok, _, err) = check_src("arr_imm", "dhruva a = [1, 2]\na[0] = 5\n");
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Compound index assignment also needs mutability.
    let (ok, _, err) = check_src("arr_imm_cmp", "dhruva a = [1, 2]\na[0] += 5\n");
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // push/pop on an immutable array variable.
    let (ok, _, err) = check_src("arr_push_imm", "dhruva a = [1, 2]\nyojay(a, 3)\n");
    assert!(!ok);
    assert!(err.contains("mutable"), "unexpected error: {}", err);

    // push of the wrong element type.
    let (ok, _, err) = check_src("arr_push_ty", "cara a = [1, 2]\nyojay(a, \"x\")\n");
    assert!(!ok);
    assert!(err.contains("cannot push"), "unexpected error: {}", err);

    // Index assignment of the wrong element type.
    let (ok, _, err) = check_src("arr_set_ty", "cara a = [1, 2]\na[0] = 2.5\n");
    assert!(!ok);
    assert!(err.contains("cannot store"), "unexpected error: {}", err);

    // Mixed element types in a literal.
    let (ok, _, err) = check_src("arr_mixed", "dhruva a = [1, \"two\"]\n");
    assert!(!ok);
    assert!(err.contains("same type"), "unexpected error: {}", err);

    // Empty literal without an annotation.
    let (ok, _, err) = check_src("arr_empty", "cara a = []\n");
    assert!(!ok);
    assert!(err.contains("type annotation"), "unexpected error: {}", err);

    // Indexing a non-array.
    let (ok, _, err) = check_src("arr_index_non", "dhruva x = 5\nlikh_pankti(x[0])\n");
    assert!(!ok);
    assert!(err.contains("cannot index"), "unexpected error: {}", err);

    // Non-Int index.
    let (ok, _, err) = check_src(
        "arr_index_float",
        "dhruva a = [1, 2]\nlikh_pankti(a[0.5])\n",
    );
    assert!(!ok);
    assert!(
        err.contains("index must be Int"),
        "unexpected error: {}",
        err
    );

    // Nested array literals still have to agree on their element type.
    let (ok, _, err) = check_src(
        "arr_nested_mismatch",
        "dhruva a = [[1, 2], [\"x\"]]\nlikh_pankti(a)\n",
    );
    assert!(!ok);
    assert!(err.contains("same type"), "unexpected error: {}", err);
}

const STRUCTS_OUT: &str = "a = Bindu { x: 3, y: 4 }\ndurnam(a) = 5\na (unchanged) = Bindu { x: 3, y: 4 }\nb (copy) = Bindu { x: 12, y: 5 }\nc = Bindu { x: 12, y: 5 }\ns = Vidyarthi { nama: Sita, ayu: 20, sthana: Bindu { x: 1.5, y: 2.5 }, sakriya: true }\ns.nama = Sita, s.sthana.x = 1.5\ns updated = Vidyarthi { nama: Sita, ayu: 21, sthana: Bindu { x: 3, y: 5 }, sakriya: true }\nactive? true\ny = Yatra { naam: yatra, padani: [1, 2, 3, 4] }\nfirst step = 1, steps = 4\nstep 1 step 2 step 3 step 4 \n";

#[test]
fn structs_sanskrit_and_english_programs_match() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("structs.ram"));
    assert!(ok_sa, "structs.ram failed: {}", err_sa);
    assert_eq!(out_sa, STRUCTS_OUT);

    let (ok_en, out_en, err_en) = run_file(&example("structs_en.ram"));
    assert!(ok_en, "structs_en.ram failed: {}", err_en);
    assert_eq!(out_en, STRUCTS_OUT);
    assert_eq!(
        out_sa, out_en,
        "Sanskrit and English struct programs must agree"
    );
}

#[test]
fn structs_native_build_matches_interpreter() {
    for name in ["structs.ram", "structs_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", name, n_err);
        assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", name);
    }
}

#[test]
fn structs_value_semantics_and_if_expression() {
    let src = r#"
rachana Kosh {
    v: purnanka
}

kriya bump(b: Kosh) -> Kosh {
    phala Kosh { v: b.v + 1 }
}

kriya classify(b: Kosh) -> vakya {
    yadi b.v > 5 { "bada" } anyatha { "chota" }
}

cara x = Kosh { v: 1 }
cara y = bump(x)
x.v += 10
likh_pankti(x, " ", y)
cara z = yadi x.v > 5 { Kosh { v: x.v * 2 } } anyatha { Kosh { v: 0 } }
likh_pankti(z, " ", classify(z), " ", classify(y))
likh_pankti(Kosh { v: 3 }.v)
"#;
    let expected = "Kosh { v: 11 } Kosh { v: 2 }\nKosh { v: 22 } bada chota\n3\n";
    let (ok, out, err) = run_src("struct_value", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("struct_value", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native semantics differ");
    }
}

#[test]
fn iast_and_devanagari_struct_keyword_run() {
    let src = "racanā Bindu { x: pūrṇāṅka, y: pūrṇāṅka }\ncara b = Bindu { x: 1, y: 2 }\nlikh_paṅkti(b.x + b.y, \" \", b)\n";
    let (ok, out, err) = run_src("iast_struct", src);
    assert!(ok, "IAST struct failed: {}", err);
    assert_eq!(out, "3 Bindu { x: 1, y: 2 }\n");

    let src =
        "रचना बिन्दु { x: पूर्णाङ्क, y: पूर्णाङ्क }\nचर ब = बिन्दु { x: २, y: ३ }\nलिख्_पङ्क्ति(ब.x * ब.y)\n";
    let (ok, out, err) = run_src("deva_struct", src);
    assert!(ok, "Devanagari struct failed: {}", err);
    assert_eq!(out, "6\n");
}

#[test]
fn struct_static_errors_are_rejected() {
    // Immutable field assignment.
    let (ok, _, err) = check_src(
        "st_imm",
        "rachana P { x: purnanka }\ndhruva p = P { x: 1 }\np.x = 2\n",
    );
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Compound field assignment also needs mutability.
    let (ok, _, err) = check_src(
        "st_imm_cmp",
        "rachana P { x: purnanka }\ndhruva p = P { x: 1 }\np.x += 2\n",
    );
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Wrong field type in a literal.
    let (ok, _, err) = check_src(
        "st_lit_ty",
        "rachana P { x: purnanka }\ncara p = P { x: \"no\" }\n",
    );
    assert!(!ok);
    assert!(err.contains("expects Int"), "unexpected error: {}", err);

    // Wrong field type in an assignment.
    let (ok, _, err) = check_src(
        "st_set_ty",
        "rachana P { x: purnanka }\ncara p = P { x: 1 }\np.x = 2.5\n",
    );
    assert!(!ok);
    assert!(err.contains("cannot store"), "unexpected error: {}", err);

    // Unknown / missing / duplicate fields.
    let (ok, _, err) = check_src(
        "st_unknown_f",
        "rachana P { x: purnanka }\ncara p = P { x: 1, y: 2 }\n",
    );
    assert!(!ok);
    assert!(err.contains("has no field"), "unexpected error: {}", err);

    let (ok, _, err) = check_src(
        "st_missing_f",
        "rachana P { x: purnanka, y: purnanka }\ncara p = P { x: 1 }\n",
    );
    assert!(!ok);
    assert!(err.contains("missing field"), "unexpected error: {}", err);

    let (ok, _, err) = check_src("st_dup_f", "rachana P { x: purnanka, x: purnanka }\n");
    assert!(!ok);
    assert!(err.contains("duplicate field"), "unexpected error: {}", err);

    let (ok, _, err) = check_src(
        "st_dup_lit",
        "rachana P { x: purnanka }\ncara p = P { x: 1, x: 2 }\n",
    );
    assert!(!ok);
    assert!(err.contains("more than once"), "unexpected error: {}", err);

    // Unknown struct in literal / annotation.
    let (ok, _, err) = check_src("st_unknown", "cara p = Ghost { x: 1 }\n");
    assert!(!ok);
    assert!(err.contains("unknown struct"), "unexpected error: {}", err);

    let (ok, _, err) = check_src("st_unknown_ann", "cara p: Ghost = 1\n");
    assert!(!ok);
    assert!(
        err.contains("unknown struct type"),
        "unexpected error: {}",
        err
    );

    // Unknown field type in a struct definition.
    let (ok, _, err) = check_src("st_bad_field_ty", "rachana P { x: Ghost }\n");
    assert!(!ok);
    assert!(
        err.contains("unknown struct type"),
        "unexpected error: {}",
        err
    );

    // Recursive by-value structs.
    let (ok, _, err) = check_src("st_recursive", "rachana P { q: Q }\nrachana Q { p: P }\n");
    assert!(!ok);
    assert!(
        err.contains("recursive struct"),
        "unexpected error: {}",
        err
    );

    // Empty struct.
    let (ok, _, err) = check_src("st_empty", "rachana P { }\n");
    assert!(!ok);
    assert!(
        err.contains("at least one field"),
        "unexpected error: {}",
        err
    );

    // Unit field.
    let (ok, _, err) = check_src("st_unit_field", "rachana P { x: shunya }\n");
    assert!(!ok);
    assert!(
        err.contains("cannot have type Unit"),
        "unexpected error: {}",
        err
    );

    // Field access / assignment on a non-struct.
    let (ok, _, err) = check_src("st_field_non", "cara n = 1\ncara m = n.x\n");
    assert!(!ok);
    assert!(
        err.contains("cannot access field"),
        "unexpected error: {}",
        err
    );

    let (ok, _, err) = check_src("st_set_non", "cara n = 1\nn.x = 2\n");
    assert!(!ok);
    assert!(
        err.contains("cannot assign a field"),
        "unexpected error: {}",
        err
    );

    // Nested field assignment through a non-struct intermediate field.
    let (ok, _, err) = check_src(
        "st_nested_bad",
        "rachana A { x: purnanka }\nrachana B { a: A }\ncara b = B { a: A { x: 1 } }\nb.a.x.y = 2\n",
    );
    assert!(!ok);
    assert!(
        err.contains("cannot assign field"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn arrays_of_structs_work_in_both_modes() {
    let src = r#"
rachana Bindu { x: purnanka, y: purnanka }
rachana Kosh { naam: vakya, pts: [Bindu] }

kriya sum_x(ps: [Bindu]) -> purnanka {
    cara t = 0
    prati p madhye ps {
        t = t + p.x
    }
    phala t
}

cara pts = [Bindu { x: 1, y: 2 }, Bindu { x: 3, y: 4 }]
yojay(pts, Bindu { x: 5, y: 6 })
likh_pankti("pts = ", pts)
likh_pankti("len = ", maap(pts), " sum_x = ", sum_x(pts))
pts[1] = Bindu { x: pts[1].x + 10, y: pts[1].y }
likh_pankti("pts after update = ", pts)

cara copy = pts[0]
copy.x = 99
likh_pankti("copy = ", copy, " first = ", pts[0])

dhruva popped = apanay(pts)
likh_pankti("popped = ", popped, " remaining = ", pts)
prati p madhye pts {
    likh_pankti(p.x, "-", p.y)
}

dhruva k = Kosh { naam: "k", pts: pts }
likh_pankti("k = ", k)

cara fresh: [Bindu] = []
yojay(fresh, Bindu { x: 7, y: 8 })
likh_pankti("fresh = ", fresh)
"#;
    let expected = "pts = [Bindu { x: 1, y: 2 }, Bindu { x: 3, y: 4 }, Bindu { x: 5, y: 6 }]\nlen = 3 sum_x = 9\npts after update = [Bindu { x: 1, y: 2 }, Bindu { x: 13, y: 4 }, Bindu { x: 5, y: 6 }]\ncopy = Bindu { x: 99, y: 2 } first = Bindu { x: 1, y: 2 }\npopped = Bindu { x: 5, y: 6 } remaining = [Bindu { x: 1, y: 2 }, Bindu { x: 13, y: 4 }]\n1-2\n13-4\nk = Kosh { naam: k, pts: [Bindu { x: 1, y: 2 }, Bindu { x: 13, y: 4 }] }\nfresh = [Bindu { x: 7, y: 8 }]\n";
    let (ok, out, err) = run_src("arr_struct", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("arr_struct", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native semantics differ");
    }
}

#[test]
fn nested_field_assignment_works_in_both_modes() {
    let src = r#"
rachana Bindu { x: purnanka, y: purnanka }
rachana Kosh { a: Bindu, b: Bindu }
cara k = Kosh { a: Bindu { x: 1, y: 2 }, b: Bindu { x: 10, y: 20 } }
k.a.x += 4
k.b.y *= 3
k.a.y = 99
likh_pankti(k)
"#;
    let expected = "Kosh { a: Bindu { x: 5, y: 99 }, b: Bindu { x: 10, y: 60 } }\n";
    let (ok, out, err) = run_src("nested_field", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("nested_field", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }

    // Immutable root rejects nested field assignment in both modes.
    let bad = "rachana Bindu { x: purnanka }\nrachana Kosh { a: Bindu }\ndhruva k = Kosh { a: Bindu { x: 1 } }\nk.a.x = 2\n";
    let (ok, _, err) = run_src("nested_field_imm", bad);
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);
    let (ok, _, err) = check_src("nested_field_imm_chk", bad);
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Intermediate non-struct rejected in interpreter too.
    let bad2 = "rachana Bindu { x: purnanka }\nrachana Kosh { a: Bindu }\ncara k = Kosh { a: Bindu { x: 1 } }\nk.a.x.y = 2\n";
    let (ok, _, err) = run_src("nested_field_bad", bad2);
    assert!(!ok);
    assert!(
        err.contains("cannot assign field"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn struct_errors_match_in_interpreter() {
    // Immutable field assignment in interpreter.
    let (ok, _, err) = run_src(
        "st_imm_run",
        "rachana P { x: purnanka }\ndhruva p = P { x: 1 }\np.x = 2\n",
    );
    assert!(!ok);
    assert!(err.contains("immutable"), "unexpected error: {}", err);

    // Wrong field type in interpreter.
    let (ok, _, err) = run_src(
        "st_ty_run",
        "rachana P { x: purnanka }\ncara p = P { x: 1 }\np.x = \"no\"\n",
    );
    assert!(!ok);
    assert!(err.contains("cannot store"), "unexpected error: {}", err);

    // Missing field in interpreter.
    let (ok, _, err) = run_src(
        "st_missing_run",
        "rachana P { x: purnanka, y: purnanka }\ncara p = P { x: 1 }\n",
    );
    assert!(!ok);
    assert!(err.contains("missing field"), "unexpected error: {}", err);

    // Recursive struct rejected by interpreter too.
    let (ok, _, err) = run_src("st_rec_run", "rachana P { p: P }\n");
    assert!(!ok);
    assert!(
        err.contains("recursive struct"),
        "unexpected error: {}",
        err
    );

    // Arrays of structs work in the interpreter too (native parity is tested separately).
    let (ok, out, err) = run_src("st_arr_run", "rachana P { x: purnanka }\ndhruva a = [P { x: 1 }, P { x: 2 }]\nprati p madhye a { likh_pankti(p.x) }\n");
    assert!(ok, "interpreter array of structs failed: {}", err);
    assert_eq!(out, "1\n2\n");
}

#[test]
fn array_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "oob",
            "cara a = [1, 2, 3]\nlikh_pankti(a[3])\n",
            "index out of bounds",
        ),
        (
            "neg_index",
            "cara a = [1, 2, 3]\nlikh_pankti(a[0 - 1])\n",
            "index out of bounds",
        ),
        (
            "pop_empty",
            "cara a: [purnanka] = []\nlikh_pankti(apanay(a))\n",
            "empty array",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );

        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

const SLICES_OUT: &str = "length = 11\nfirst = न, last = ्\ngreeting = नमस्\nmiddle = ते\nramaa\nnums = [10, 99, 30, 40, 50]\ntail = [30, 40, 50] copy = [20, 30, 40]\n";

#[test]
fn slices_sanskrit_and_english_programs_match() {
    let (ok_sa, out_sa, err_sa) = run_file(&example("slices.ram"));
    assert!(ok_sa, "slices.ram failed: {}", err_sa);
    assert_eq!(out_sa, SLICES_OUT);
    let (ok_en, out_en, err_en) = run_file(&example("slices_en.ram"));
    assert!(ok_en, "slices_en.ram failed: {}", err_en);
    assert_eq!(out_en, SLICES_OUT);
}

#[test]
fn slices_native_build_matches_interpreter() {
    for name in ["slices.ram", "slices_en.ram"] {
        let path = example(name);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", name, i_err);
        let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) else {
            continue;
        };
        assert!(n_ok, "native binary failed on {}: {}", name, n_err);
        assert_eq!(n_out, i_out, "native/interpreter mismatch for {}", name);
    }
}

#[test]
fn string_index_and_slice_unicode_and_arrays_slice_copy() {
    let src = r#"
dhruva s = "नमस्ते जगत्"
likh_pankti(maap(s), " ", s[0], s[1], s[6], s[7])
likh_pankti(s[0..4], "|", s[4..6], "|", s[0..0], "|", s[0..maap(s)])
likh_pankti("hello"[1..4], " ", "hello"[4])
likh_pankti(("ab" + "cd")[1..3])

cara a = [10, 20, 30, 40, 50]
dhruva b = a[1..4]
yojay(a, 60)
likh_pankti(a, " ", b, " len=", maap(b))

rachana P { x: purnanka }
cara ps = [P { x: 1 }, P { x: 2 }, P { x: 3 }]
cara q = ps[0..2]
cara p0 = q[0]
p0.x = 9
q[0] = p0
likh_pankti(ps, " ", q)
"#;
    let expected = "11 नम ज\nनमस्|ते||नमस्ते जगत्\nell o\nbc\n[10, 20, 30, 40, 50, 60] [20, 30, 40] len=3\n[P { x: 1 }, P { x: 2 }, P { x: 3 }] [P { x: 9 }, P { x: 2 }]\n";
    let (ok, out, err) = run_src("slice_ok", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("slice_ok", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected, "native slice semantics differ");
    }
}

#[test]
fn slice_static_errors_are_rejected() {
    for (name, src, needle) in [
        (
            "slice_int",
            "cara n = 5\nlikh_pankti(n[0..1])\n",
            "cannot slice",
        ),
        (
            "slice_idx_int",
            "cara n = 5\nlikh_pankti(n[0])\n",
            "cannot index",
        ),
        (
            "slice_float_idx",
            "dhruva s = \"abc\"\nlikh_pankti(s[1.5])\n",
            "index must be Int",
        ),
        (
            "slice_float_bound",
            "dhruva s = \"abc\"\nlikh_pankti(s[0..1.5])\n",
            "slice bounds must be Int",
        ),
        (
            "slice_str_bound",
            "dhruva s = \"abc\"\nlikh_pankti(s[\"a\"..1])\n",
            "slice bounds must be Int",
        ),
        (
            "slice_assign",
            "dhruva s = \"abc\"\ns[0..1] = \"x\"\n",
            "invalid assignment target",
        ),
    ] {
        let (ok, _, err) = check_src(&format!("st_{}", name), src);
        assert!(!ok, "`{}` unexpectedly accepted", name);
        assert!(err.contains(needle), "error for {} was: {}", name, err);
        let (ok, _, err) = run_src(&format!("st_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interp error for {} was: {}",
            name,
            err
        );
    }
}

#[test]
fn slice_runtime_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "str_oob",
            "dhruva s = \"abc\"\nlikh_pankti(s[3])\n",
            "index out of bounds",
        ),
        (
            "str_neg",
            "dhruva s = \"abc\"\nlikh_pankti(s[0 - 1])\n",
            "index out of bounds",
        ),
        (
            "uni_oob",
            "dhruva s = \"नमस्ते\"\nlikh_pankti(s[6])\n",
            "index out of bounds",
        ),
        (
            "str_slice_hi",
            "dhruva s = \"abc\"\nlikh_pankti(s[0..4])\n",
            "slice range out of bounds",
        ),
        (
            "str_slice_rev",
            "dhruva s = \"abc\"\nlikh_pankti(s[2..1])\n",
            "slice range out of bounds",
        ),
        (
            "str_slice_neg",
            "dhruva s = \"abc\"\nlikh_pankti(s[0 - 1..2])\n",
            "slice range out of bounds",
        ),
        (
            "arr_slice_hi",
            "dhruva a = [1, 2, 3]\nlikh_pankti(a[1..4])\n",
            "slice range out of bounds",
        ),
        (
            "arr_slice_lo",
            "dhruva a = [1, 2, 3]\nlikh_pankti(a[0 - 2..2])\n",
            "slice range out of bounds",
        ),
        (
            "arr_slice_rev",
            "dhruva a = [1, 2, 3]\nlikh_pankti(a[2..0])\n",
            "slice range out of bounds",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("rt_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("rt_{}", name), src) {
            assert!(!n_ok, "native binary unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

