use crate::common::*;

#[test]
fn stdlib_log_and_test_match_across_interpreter_and_native() {
    let src = r#"agama "std:log" as log
agama "std:test" as t

let lg = log.new("api", log.level_info())
let r_dbg = log.sukshma(lg, "hidden")
println("dbg=", r_dbg)
let r_inf = log.suchana(lg, "started")
println("inf=", r_inf)
let mut fields: Map<Str> = Map<Str>()
map_set(fields, "port", "8080")
let r_kv = log.info_kv(lg, "listening", fields)
println("kv=", r_kv)
let r_wrn = log.chetavani(lg, "slow")
println("wrn=", r_wrn)
let r_err = log.truti(lg, "boom")
println("err=", r_err)

fn res_label(r: Result<Bool, Str>) -> Str {
    return match r {
        Result.Ok(_) => "ok",
        Result.Err(e) => "ERR:" + e,
    }
}

println("t1=", res_label(t.eq_int(2 + 2, 4, "add")))
println("t2=", res_label(t.eq_int(2 + 2, 5, "add")))
println("t3=", res_label(t.sama_str("ram", "ram", "name")))
println("t4=", res_label(t.approx_eq(3.14, 3.141, 0.01, "pi")))
println("t5=", res_label(t.contains_str("namaste", "mas", "greet")))
println("t6=", res_label(t.is_some(Option<Int>.Some(7), "opt")))
println("t7=", res_label(t.is_none(Option<Int>.None, "opt")))
"#;
    let expected = "\
dbg=false
[INFO] [api] started
inf=true
[INFO] [api] listening port=8080
kv=true
[WARN] [api] slow
wrn=true
[ERROR] [api] boom
err=true
t1=ok
t2=ERR:add: expected 5, got 4
t3=ok
t4=ok
t5=ok
t6=ok
t7=ok
";
    let dir = workdir("stdlib_log_test");
    let file = dir.join("log_test.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp log/test failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("stdlib_log_test_n", &file) {
        assert!(nok, "native log/test failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn ram_clean_removes_cache_and_target() {
    let dir = workdir("ram_clean_cli");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join(".ram").join("cache")).unwrap();
    fs::create_dir_all(dir.join("target")).unwrap();
    fs::write(
        dir.join("ram.toml"),
        "[package]\nname = \"clean_demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.ram"), "println(\"hi\")\n").unwrap();
    fs::write(dir.join(".ram/cache/dummy.bin"), "123456").unwrap();
    fs::write(dir.join("target/clean_demo"), "abcdef").unwrap();

    // --cache removes only .ram/cache
    let cache_only = Command::new(ram())
        .current_dir(&dir)
        .args(["clean", "--cache"])
        .output()
        .unwrap();
    assert!(
        cache_only.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&cache_only.stderr)
    );
    assert!(!dir.join(".ram/cache").exists());
    assert!(dir.join("target").exists());

    // full clean removes target/
    let full = Command::new(ram())
        .current_dir(&dir)
        .arg("clean")
        .output()
        .unwrap();
    assert!(full.status.success());
    assert!(!dir.join("target").exists());
    let out = String::from_utf8_lossy(&full.stdout);
    assert!(out.contains("removed target"), "out: {out}");

    // running again reports nothing to remove
    let empty = Command::new(ram())
        .current_dir(&dir)
        .arg("clean")
        .output()
        .unwrap();
    assert!(empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stdout).contains("nothing to remove"));
}
