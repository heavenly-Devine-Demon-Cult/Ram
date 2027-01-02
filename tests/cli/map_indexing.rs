use crate::common::*;

#[test]
fn map_index_read_write_and_compound_match_across_modes() {
    let src = r#"let mut scores: Map<Int> = Map<Int>()
scores["ram"] = 10
scores["sita"] = 20
scores["ram"] = 15
scores["sita"] += 5

fn unwrap_or(opt: Option<Int>, fallback: Int) -> Int {
    return match opt {
        Option.Some(v) => v,
        Option.None => fallback,
    }
}

println("ram=", unwrap_or(scores["ram"], -1))
println("sita=", unwrap_or(scores["sita"], -1))
println("miss=", unwrap_or(scores["missing"], -1))

let mut labels: Map<Str> = Map<Str>()
labels["greeting"] = "namaste"
labels["greeting"] += "!"
let g = match labels["greeting"] {
    Option.Some(s) => s,
    Option.None => "",
}
println("g=", g)
println("len=", len(map_keys(scores)))
"#;
    let expected = "\
ram=15
sita=25
miss=-1
g=namaste!
len=2
";
    let dir = workdir("map_index");
    let file = dir.join("map_idx.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp map indexing failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("map_index_n", &file) {
        assert!(nok, "native map indexing failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn map_index_errors_match_in_both_modes() {
    let static_cases = [
        (
            "non_str_get",
            "let m: Map<Int> = Map<Int>()\nprintln(m[0])\n",
            "map key must be Str",
        ),
        (
            "non_str_set",
            "let mut m: Map<Int> = Map<Int>()\nm[0] = 1\n",
            "map key must be Str",
        ),
        (
            "immut_set",
            "let m: Map<Int> = Map<Int>()\nm[\"a\"] = 1\n",
            "cannot assign to immutable variable",
        ),
    ];
    for (name, src, needle) in static_cases {
        let (ok, _, err) = run_src(&format!("map_idx_err_{name}"), src);
        assert!(!ok, "interp accepted {name}");
        assert!(err.contains(needle), "interp {name}: {err}");
        let (cok, _, cerr) = check_src(&format!("map_idx_err_c_{name}"), src);
        assert!(!cok, "check accepted {name}");
        assert!(cerr.contains(needle), "check {name}: {cerr}");
    }

    let rt_src = "let mut m: Map<Int> = Map<Int>()\nm[\"a\"] += 1\n";
    let dir = workdir("map_idx_err_missing_compound");
    let file = dir.join("err.ram");
    fs::write(&file, rt_src).unwrap();
    let (ok, _, err) = run_file(&file);
    assert!(!ok, "interp accepted missing_compound");
    assert!(
        err.contains("not found for compound assignment"),
        "interp missing_compound: {err}"
    );
    if let Some((nok, _, nerr)) = build_and_run("map_idx_err_n_missing_compound", &file) {
        assert!(!nok, "native accepted missing_compound");
        assert!(
            nerr.contains("not found for compound assignment"),
            "native missing_compound: {nerr}"
        );
    }
}
