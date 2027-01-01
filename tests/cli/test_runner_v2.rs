use crate::common::*;

#[test]
fn stdlib_math_matches_across_interpreter_and_native() {
    let src = r#"agama "std:math" as math

println("gcd=", math.mas(48, 18), " lcm=", math.las(12, 18))
println("prime=", math.abhajya(97), " comp=", math.is_prime(91))
println("fact=", math.kramagunit(6), " fib=", math.fib(10), " pow=", math.pow_int(2, 10))
println("clamp=", math.sima(15, 0, 10), " lerp=", math.lerp(10.0, 20.0, 0.25))
println("hypot=", math.hypot(3.0, 4.0))
println("approx=", math.approx_eq(math.rad_to_deg(math.deg_to_rad(45.0)), 45.0, 0.0001))

let ints = [3, 1, 4, 1, 5, 9]
println("sum_i=", math.sum_int(ints))
println("min_i=", match math.min_int(ints) { Option.Some(v) => v, Option.None => -1 })
println("max_i=", match math.max_int(ints) { Option.Some(v) => v, Option.None => -1 })

let vals = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]
println("sum_f=", math.yog(vals))
println("mean=", match math.madhya(vals) { Option.Some(v) => v, Option.None => -1.0 })
println("std=", match math.std_dev(vals) { Option.Some(v) => v, Option.None => -1.0 })
"#;
    let expected = "\
gcd=6 lcm=36
prime=true comp=false
fact=720 fib=55 pow=1024
clamp=10 lerp=12.5
hypot=5
approx=true
sum_i=23
min_i=1
max_i=9
sum_f=40
mean=5
std=2
";
    let dir = workdir("stdlib_math");
    let file = dir.join("math_test.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp math failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("stdlib_math_n", &file) {
        assert!(nok, "native math failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn ram_test_supports_list_json_and_fail_fast() {
    let dir = workdir("test_runner_v2");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("ram.toml"),
        "[package]\nname = \"runner_demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.ram"), "println(\"hi\")\n").unwrap();
    fs::write(
        dir.join("tests/basic.ram"),
        r#"fn test_a_fail() {
    assert(false)
}
fn test_b_ok() {
    assert(true)
}
"#,
    )
    .unwrap();

    // --list
    let list = Command::new(ram())
        .current_dir(&dir)
        .args(["test", "--list"])
        .output()
        .unwrap();
    assert!(list.status.success(), "list failed: {}", String::from_utf8_lossy(&list.stderr));
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("test_a_fail"), "list_out: {list_out}");
    assert!(list_out.contains("test_b_ok"), "list_out: {list_out}");

    // --json --interp (failing suite)
    let json = Command::new(ram())
        .current_dir(&dir)
        .args(["test", "--interp", "--json"])
        .output()
        .unwrap();
    assert!(!json.status.success());
    let json_out = String::from_utf8_lossy(&json.stdout);
    assert!(json_out.contains(r#""passed":1"#), "json_out: {json_out}");
    assert!(json_out.contains(r#""failed":1"#), "json_out: {json_out}");
    assert!(json_out.contains(r#""duration_ms":"#), "json_out: {json_out}");
    assert!(json_out.contains(r#""tests":["#), "json_out: {json_out}");

    // --fail-fast --interp --json stops after first failure
    let ff = Command::new(ram())
        .current_dir(&dir)
        .args(["test", "--interp", "--json", "--fail-fast"])
        .output()
        .unwrap();
    assert!(!ff.status.success());
    let ff_out = String::from_utf8_lossy(&ff.stdout);
    assert!(ff_out.contains(r#""passed":0"#), "ff_out: {ff_out}");
    assert!(ff_out.contains(r#""failed":1"#), "ff_out: {ff_out}");
}
