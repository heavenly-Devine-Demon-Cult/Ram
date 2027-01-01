use crate::common::*;

const PURE_SRC: &str = r#"
println("hex=", bytes_to_hex(str_to_bytes("hi")), " dec=", hex_to_bytes("6869"), " bad=", hex_to_bytes("zz"))
println("b64=", bytes_to_base64(str_to_bytes("hello")), " dec=", base64_to_bytes("aGVsbG8="), " bad=", base64_to_bytes("aGk"))
println("str=", bytes_to_str([104, 105]), " bad=", bytes_to_str([255]), " zero=", bytes_to_str([0]))
println("utf8=", utf8_valid("नमस्ते"), " ascii=", is_ascii("abc"), ",", is_ascii("राम"))
println("path=", path_join("a/", "b"), "|", path_join("a", "/b"), "|", path_basename("/a/b/c.tar.gz"), "|", path_dirname("/a/b/c.tar.gz"), "|", path_extension("/a/b/c.tar.gz"), "|", path_normalize("a/./b/../c"), "|", path_normalize("/a/../../b"))
println("time=", format_utc(0), "|", format_utc(951782400), "|", parse_utc("2000-02-29T00:00:00Z"), "|", parse_utc("1900-02-29T00:00:00Z"))
println("lines=", lines("a\r\nb\n"), " empty=", lines(""))
println("pad=[", pad_start("राम", 5, "०"), "][", pad_end("abc", 5, "."), "]")
println("sha=", sha256("abc"))
println("hmac=", hmac_sha256("key", "The quick brown fox jumps over the lazy dog"))
println("ct=", constant_time_eq("abc", "abc"), ",", constant_time_eq("abc", "abd"), ",", constant_time_eq("abc", "ab"))
println("rand=", len(random_bytes(16)))
"#;

const PURE_OUT: &str = "hex=6869 dec=Option.Some([104, 105]) bad=Option.None\nb64=aGVsbG8= dec=Option.Some([104, 101, 108, 108, 111]) bad=Option.None\nstr=Option.Some(hi) bad=Option.None zero=Option.None\nutf8=true ascii=true,false\npath=a/b|/b|c.tar.gz|/a/b|gz|a/c|/b\ntime=1970-01-01T00:00:00Z|2000-02-29T00:00:00Z|Option.Some(951782400)|Option.None\nlines=[a, b] empty=[]\npad=[००राम][abc..]\nsha=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\nhmac=f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8\nct=true,false,false\nrand=16\n";

#[test]
fn stdlib_data_path_time_text_crypto_match_in_both_modes() {
    let (ok, out, err) = run_src("stdlib41_pure_i", PURE_SRC);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, PURE_OUT);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("stdlib41_pure_n", PURE_SRC) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, PURE_OUT);
    }
}

#[test]
fn stdlib_system_fs_process_env_match_in_both_modes() {
    let make_src = |target: &str| {
        format!(
            r#"
let mut before = cwd()
make_dir_all("{target}/a/b")
make_dir("{target}/a/empty")
write_file("{target}/a/b/x.txt", "hello")
println("ls=", list_dir("{target}/a"), " dir=", is_dir("{target}/a"), " file=", is_file("{target}/a/b/x.txt"), " exists=", path_exists("{target}/a/b/x.txt"), " size=", file_size("{target}/a/b/x.txt"))
copy_file("{target}/a/b/x.txt", "{target}/a/b/y.txt")
rename_path("{target}/a/b/y.txt", "{target}/a/b/z.txt")
println("copy=", read_file("{target}/a/b/z.txt"), " y=", path_exists("{target}/a/b/y.txt"))
set_cwd("{target}/a")
println("cwd_base=", path_basename(cwd()))
set_cwd(before)
remove_dir("{target}/a/empty")
println("after_empty=", list_dir("{target}/a"))
remove_dir_all("{target}/a")
remove_dir("{target}")
println("gone=", path_exists("{target}/a"), ",", path_exists("{target}"))
set_env("RAM_STDLIB41", "ok")
println("env=", env("RAM_STDLIB41"))
unset_env("RAM_STDLIB41")
println("env_after=", env_exists("RAM_STDLIB41"))
println("code=", run_command("sh", ["-c", "exit 7"]), " out=", command_output("sh", ["-c", "printf hi"]))
"#
        )
    };
    let expected = "ls=[b, empty] dir=true file=true exists=true size=5\ncopy=hello y=false\ncwd_base=a\nafter_empty=[b]\ngone=false,false\nenv=ok\nenv_after=false\ncode=7 out=hi\n";
    let dir = workdir("stdlib41_fs_i");
    let target = dir.join("tree");
    let src_file = dir.join("main.ram");
    fs::write(&src_file, make_src(&target.to_string_lossy())).unwrap();
    let (ok, out, err) = run_file(&src_file);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    assert!(!target.exists());

    let ndir = workdir("stdlib41_fs_n");
    let ntarget = ndir.join("tree");
    let nsrc = ndir.join("main.ram");
    fs::write(&nsrc, make_src(&ntarget.to_string_lossy())).unwrap();
    if let Some(exe) = build_exe("stdlib41_fs", &nsrc) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
        assert!(!ntarget.exists());
    }
}

#[test]
fn stdlib_sanskrit_aliases_match_in_both_modes() {
    let src = r#"
assert(akṣara_aṅka("hi") == [104, 105])
assert(len(akṣara_aṅka("भा")) == 6)
assert_eq(ṣoḍaśāṅka_lekha(akṣara_aṅka("hi")), "6869")
assert_eq(mārga_yojay("a/", "b"), "a/b")
assert_eq(mārga_anta_nāma("/a/b/c.txt"), "c.txt")
assert_eq(mārga_ādi("/a/b/c.txt"), "/a/b")
assert_eq(mārga_uttara("a.tar.gz"), "gz")
assert_eq(mārga_śodhay("a/./b/../c"), "a/c")
assert_eq(paṅkti_vibhaj("a\nb\n")[1], "b")
assert_eq(ādi_pūrṇay("x", 3, "0"), "00x")
assert_eq(anta_pūrṇay("x", 3, "0"), "x00")
assert_eq(utc_lekha(0), "1970-01-01T00:00:00Z")
assert_eq(sāra_lekha("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
assert(samaya_samatā_parīkṣā("abc", "abc"))
pratijñā(!samaya_samatā_parīkṣā("abc", "abd"))
println("aliases ok")
"#;
    let (ok, out, err) = run_src("stdlib41_aliases_i", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, "aliases ok\n");
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("stdlib41_aliases_n", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, "aliases ok\n");
    }
}

#[test]
fn stdlib_system_errors_are_reported_in_both_modes() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "missing_dir",
            "list_dir(\"/nonexistent_ram_std41_dir\")\n",
            "cannot list directory `/nonexistent_ram_std41_dir`",
        ),
        (
            "missing_file_size",
            "file_size(\"/nonexistent_ram_std41_file\")\n",
            "cannot stat `/nonexistent_ram_std41_file`",
        ),
        (
            "negative_sleep",
            "sleep_ms(-1)\n",
            "sleep duration must be non-negative, found -1",
        ),
        (
            "bad_byte_range",
            "bytes_to_hex([256])\n",
            "byte at index 0 must be in 0..=255, found 256",
        ),
        (
            "bad_pad_fill",
            "pad_start(\"x\", 3, \"ab\")\n",
            "pad fill must be exactly one Unicode character",
        ),
        ("bad_utc_year", "format_utc(100000000000000)\n", "UTC year"),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("stdlib41_err_i_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(&format!("stdlib41_err_n_{}", name), src)
        {
            assert!(!n_ok, "native unexpectedly accepted `{}`", name);
            assert!(
                n_err.contains(needle),
                "native error for {} was: {}",
                name,
                n_err
            );
        }
    }
}

#[test]
fn stdlib_type_errors_are_rejected_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        ("str_to_bytes_type", "str_to_bytes(1)\n", "expects a Str"),
        (
            "path_join_arity",
            "path_join(\"a\")\n",
            "expects 2 argument(s)",
        ),
        ("sleep_type", "sleep_ms(\"x\")\n", "expects an Int"),
        (
            "run_args_type",
            "run_command(\"sh\", \"x\")\n",
            "expects a [Str] array",
        ),
        (
            "hmac_arity",
            "hmac_sha256(\"k\")\n",
            "expects 2 argument(s)",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = run_src(&format!("stdlib41_type_i_{}", name), src);
        assert!(!ok, "interpreter unexpectedly accepted `{}`", name);
        assert!(err.contains(needle), "interpreter error: {}", err);
        let (cok, _, cerr) = check_src(&format!("stdlib41_type_c_{}", name), src);
        assert!(!cok, "check unexpectedly accepted `{}`", name);
        assert!(cerr.contains(needle), "check error: {}", cerr);
    }
}

const JSON_SRC: &str = r#"
agama "std:json" as json

fn parse_text(text: Str) -> Str {
    milana json.parse(text) {
        Result.Ok(v) => json.stringify(v)
        Result.Err(e) => "ERR: " + e
    }
}
fn field_text(text: Str, key: Str) -> Str {
    milana json.parse(text) {
        Result.Ok(v) => {
            milana json.get(v, key) {
                Option.Some(x) => json.stringify(x)
                Option.None => "NONE"
            }
        }
        Result.Err(e) => "ERR: " + e
    }
}
println("obj=", parse_text("{\"name\":\"राम\",\"age\":30,\"ok\":true,\"items\":[1,2.5,null,\"x\\ny\"]}"))
println("arr=", parse_text("[true,false,null,\"\\u0928\\u092e\\u0938\\u094d\\u0924\\u0947\",\"\\uD83D\\uDE00\"]"))
println("order=", parse_text("{\"z\":1,\"a\":2,\"m\":{\"k\":[3,4]}}"))
println("field=", field_text("{\"m\":{\"k\":[3,4]}}", "m"), " missing=", field_text("{\"m\":1}", "x"))
println("bad_obj=", parse_text("{\"a\":1,}"))
println("bad_arr=", parse_text("[1, 2,]"))
println("bad_zero=", parse_text("01"))
println("bad_exp=", parse_text("1e"))
println("bad_esc=", parse_text("\"bad\\q\""))
println("trailing=", parse_text("{\"a\":1} trailing"))
println("kind=", json.kind(json.Json.Nothing), ",", json.kind(json.Json.Boolean(true)), ",", json.kind(json.Json.Integer(1)), ",", json.kind(json.Json.Real(1.5)), ",", json.kind(json.Json.Text("x")), ",", json.kind(json.Json.Array([json.Json.Integer(1)])), ",", json.kind(json.Json.Object(Map<json.Json>())))
"#;

const JSON_OUT: &str = "obj={\"name\":\"राम\",\"age\":30,\"ok\":true,\"items\":[1,2.5,null,\"x\\ny\"]}\narr=[true,false,null,\"नमस्ते\",\"😀\"]\norder={\"z\":1,\"a\":2,\"m\":{\"k\":[3,4]}}\nfield={\"k\":[3,4]} missing=NONE\nbad_obj=ERR: JSON error at character 8: trailing comma in object\nbad_arr=ERR: JSON error at character 7: trailing comma in array\nbad_zero=ERR: JSON error at character 2: leading zeros are not allowed\nbad_exp=ERR: JSON error at character 3: expected digit in exponent\nbad_esc=ERR: JSON error at character 6: unknown escape sequence\ntrailing=ERR: JSON error at character 9: unexpected trailing content\nkind=null,bool,int,float,string,array,object\n";

const JSON_ALIAS_OUT: &str = "aliases=[1,2]\nlarge=[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30]\n";

const JSON_ALIAS_SRC: &str = r#"
agama "std:json" as json

fn show(text: Str) -> Str {
    milana json.parse(text) {
        Result.Ok(v) => json.rachna(v)
        Result.Err(e) => "ERR: " + e
    }
}
println("aliases=", show("[1,2]"))
let mut parts: [Str] = []
for i in range(1, 31) {
    push(parts, to_str(i))
}
println("large=", show("[" + join(parts, ",") + "]"))
"#;

#[test]
fn stdlib_json_module_matches_in_both_modes() {
    let (ok, out, err) = run_src("stdlib41_json_i", JSON_SRC);
    assert!(ok, "interpreter failed: {}", err);
    assert!(
        out.starts_with(JSON_OUT),
        "interpreter JSON output was:\n{}",
        out
    );
    let (ok2, out2, err2) = run_src("stdlib41_json_alias_i", JSON_ALIAS_SRC);
    assert!(ok2, "interpreter failed: {}", err2);
    assert_eq!(out2, JSON_ALIAS_OUT);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("stdlib41_json_n", JSON_SRC) {
        assert!(n_ok, "native failed: {}", n_err);
        assert!(
            n_out.starts_with(JSON_OUT),
            "native JSON output was:\n{}",
            n_out
        );
    }
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("stdlib41_json_alias_n", JSON_ALIAS_SRC) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, JSON_ALIAS_OUT);
    }
}

#[test]
fn stdlib_json_unknown_module_is_clear() {
    let src = "agama \"std:missing\" as x\n";
    let (ok, _, err) = run_src("stdlib41_badstd_i", src);
    assert!(!ok);
    assert!(
        err.contains("unknown standard module `std:missing`"),
        "error was: {}",
        err
    );
    let (cok, _, cerr) = check_src("stdlib41_badstd_c", src);
    assert!(!cok);
    assert!(
        cerr.contains("unknown standard module `std:missing`"),
        "check error was: {}",
        cerr
    );
}

#[test]
fn stdlib_json_stringify_pretty_matches_native() {
    let src = r#"agama "std:json" as json
let v = match json.parse("{\"name\":\"Ram\",\"nums\":[1,2],\"empty\":{},\"arr\":[]}") {
    Result.Ok(x) => x,
    Result.Err(e) => json.Json.Nothing
}
println(json.stringify_pretty(v, 2))
println(json.rachna_sundar(v, 0))
"#;
    let expected = "{\n  \"name\": \"Ram\",\n  \"nums\": [\n    1,\n    2\n  ],\n  \"empty\": {},\n  \"arr\": []\n}\n{\"name\":\"Ram\",\"nums\":[1,2],\"empty\":{},\"arr\":[]}\n";
    let dir = workdir("stdlib_json_pretty");
    let file = dir.join("pretty.ram");
    fs::write(&file, src).unwrap();
    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp failed: {err}");
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run("stdlib_json_pretty_n", &file) {
        assert!(nok, "native failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn stdlib_csv_roundtrip_and_errors_match_native() {
    let src = r#"agama "std:csv" as csv
let sample = "name,city,note\nRam,\"Ayodhya, IN\",\"said \"\"hi\"\"\"\nSita,Mithila,\"line1\nline2\"\n"
let empty_rows: [[Str]] = []
let rows = match csv.parse(sample) {
    Result.Ok(r) => r,
    Result.Err(e) => empty_rows
}
println("rows=", len(rows))
println("r1=", rows[1][0], "|", rows[1][1], "|", rows[1][2])
println("r2_nl=", contains(rows[2][2], "\n"))
let encoded = csv.rachna(rows)
let reparsed = match csv.vishleshan(encoded) {
    Result.Ok(r) => r,
    Result.Err(e) => empty_rows
}
println("roundtrip=", len(reparsed))

let tsv = match csv.parse_delim("a\tb\n1\t2", "\t") {
    Result.Ok(r) => r,
    Result.Err(e) => empty_rows
}
println("tsv=", tsv[1][0], ":", tsv[1][1])

let empty_recs: [Map<Str>] = []
let recs = match csv.abhisuchan("id,name\n1,Asha\n2,Dev\n") {
    Result.Ok(r) => r,
    Result.Err(e) => empty_recs
}
println("rec_len=", len(recs))
let name0 = match map_get(recs[0], "name") {
    Option.Some(v) => v,
    Option.None => ""
}
println("rec0=", name0)
println("rec_csv=", csv.abhisuchan_rachna(["id", "name"], recs))

let bad = match csv.parse("a,\"unterminated") {
    Result.Ok(_) => "ok",
    Result.Err(e) => e
}
println("bad=", bad)
"#;
    let expected = "rows=3\nr1=Ram|Ayodhya, IN|said \"hi\"\nr2_nl=true\nroundtrip=3\ntsv=1:2\nrec_len=2\nrec0=Asha\nrec_csv=id,name\n1,Asha\n2,Dev\nbad=unterminated quoted field at line 1\n";
    let dir = workdir("stdlib_csv");
    let file = dir.join("csv_test.ram");
    fs::write(&file, src).unwrap();
    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp failed: {err}");
    assert_eq!(out, expected);
    if let Some((nok, nout, nerr)) = build_and_run("stdlib_csv_n", &file) {
        assert!(nok, "native failed: {nerr}");
        assert_eq!(nout, expected);
    }
}


