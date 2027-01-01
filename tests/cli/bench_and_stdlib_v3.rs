use crate::common::*;

#[test]
fn stdlib_uuid_and_semver_match_across_interpreter_and_native() {
    let src = r#"agama "std:uuid" as uuid
agama "std:semver" as sv

let u1 = uuid.nava_v4()
let u2 = uuid.v4()
println("valid=", uuid.manya_asti(u1), " diff=", u1 != u2)
println("ver=", match uuid.version(u1) { Option.Some(v) => v, Option.None => -1 })
println("nil=", uuid.rikta(), " bad=", uuid.is_valid("not-a-uuid"))
println("norm=", match uuid.normalize("550E8400-E29B-41D4-A716-446655440000") {
    Result.Ok(s) => s,
    Result.Err(e) => "ERR:" + e,
})

let zero = sv.Version { major: 0, minor: 0, patch: 0, pre: "" }
let v1 = match sv.vishleshan("v1.2.3") { Result.Ok(v) => v, Result.Err(_) => zero }
let v2 = match sv.parse("1.4.0-alpha.1+build.7") { Result.Ok(v) => v, Result.Err(_) => zero }
let v3 = sv.bump_minor(v1)
println("fmt=", sv.rachna(v1), " v2=", sv.format(v2), " bump=", sv.format(v3))
println("cmp=", sv.tulana(v1, v2), " lt=", sv.lt(v1, v3))

fn ok_sat(r: Result<Bool, Str>) -> Bool {
    return match r { Result.Ok(b) => b, Result.Err(_) => false }
}
println("caret=", ok_sat(sv.anukula(v3, "^1.2.0")), " caret_hi=", ok_sat(sv.satisfies(sv.bump_major(v1), "^1.2.0")))
println("tilde=", ok_sat(sv.satisfies(sv.bump_patch(v1), "~1.2.0")), " tilde_hi=", ok_sat(sv.satisfies(v3, "~1.2.0")))
println("gte=", ok_sat(sv.satisfies(v1, ">=1.2.3")), " star=", ok_sat(sv.satisfies(v1, "*")))
"#;
    let expected = "\
valid=true diff=true
ver=4
nil=00000000-0000-0000-0000-000000000000 bad=false
norm=550e8400-e29b-41d4-a716-446655440000
fmt=1.2.3 v2=1.4.0-alpha.1 bump=1.3.0
cmp=-1 lt=true
caret=true caret_hi=false
tilde=true tilde_hi=false
gte=true star=true
";
    let dir = workdir("stdlib_uuid_semver");
    let file = dir.join("uuid_semver.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp uuid/semver failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("stdlib_uuid_semver_n", &file) {
        assert!(nok, "native uuid/semver failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn ram_bench_runs_in_text_and_json_modes() {
    let dir = workdir("ram_bench_cli");
    let file = dir.join("work.ram");
    fs::write(
        &file,
        r#"let mut s = 0
let mut i = 0
while i < 2000 {
    s += i
    i += 1
}
"#,
    )
    .unwrap();

    let out = Command::new(ram())
        .args(["bench", file.to_str().unwrap(), "--runs", "2", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram bench failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(r#""runs":2"#), "stdout: {stdout}");
    assert!(stdout.contains(r#""interp":{"#), "stdout: {stdout}");
    if find_cc().is_some() {
        assert!(stdout.contains(r#""native":{"#), "stdout: {stdout}");
        assert!(stdout.contains(r#""speedup":"#), "stdout: {stdout}");
    }

    let text = Command::new(ram())
        .args(["bench", file.to_str().unwrap(), "--runs", "1", "--interp"])
        .output()
        .unwrap();
    assert!(text.status.success());
    let text_out = String::from_utf8_lossy(&text.stdout);
    assert!(text_out.contains("interp : min "), "text_out: {text_out}");
}
