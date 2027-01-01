use crate::common::*;

#[test]
fn sort_by_merge_sort_is_stable_and_fast_in_both_modes() {
    let src = r#"struct Item {
    key: Int,
    tag: Str,
}

let items = [
    Item { key: 3, tag: "a" },
    Item { key: 1, tag: "b" },
    Item { key: 3, tag: "c" },
    Item { key: 2, tag: "d" },
    Item { key: 1, tag: "e" },
    Item { key: 2, tag: "f" },
]
let sorted = sort_by(items, fn(x: Item, y: Item) -> Int { return x.key - y.key })
let mut tags: [Str] = []
for it in sorted {
    push(tags, to_str(it.key) + it.tag)
}
println("stable=", join(tags, ","))

// Reverse-sorted larger array (exercises multiple merge passes)
let mut nums: [Int] = []
let mut k = 400
while k > 0 {
    push(nums, k)
    k -= 1
}
let asc = sort_by(nums, fn(a: Int, b: Int) -> Int { return a - b })
println("len=", len(asc), " first=", asc[0], " mid=", asc[199], " last=", asc[399])
"#;
    let expected = "stable=1b,1e,2d,2f,3a,3c\nlen=400 first=1 mid=200 last=400\n";
    let dir = workdir("sort_by_merge");
    let file = dir.join("sort.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp sort_by failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("sort_by_merge_n", &file) {
        assert!(nok, "native sort_by failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn stdlib_args_and_ini_match_across_interpreter_and_native() {
    let src = r#"agama "std:args" as cli
agama "std:ini" as ini

let parsed = cli.vishleshan(["-vq", "--port=8080", "--host", "localhost", "--debug", "--", "input.ram", "--not-a-flag"])
println("v=", cli.dhwaj_asti(parsed, "v"), " q=", cli.has_flag(parsed, "q"), " debug=", cli.get_bool(parsed, "debug"))
println("host=", cli.get_or(parsed, "host", "none"))
println("port=", match cli.ank_grah(parsed, "port") { Option.Some(p) => p, Option.None => -1 })
println("pos=", join(cli.positionals(parsed), "|"))

let cfg_text = "; global\napp = Ram\n[server]\nhost = 127.0.0.1\nport = 9000\ntls = yes\nnote = \"hello; world\"\n"
let cfg = match ini.vishleshan(cfg_text) {
    Result.Ok(c) => c,
    Result.Err(_) => ini.empty(),
}
println("app=", match ini.get(cfg, "", "app") { Option.Some(v) => v, Option.None => "" })
println("sport=", match ini.get_int(cfg, "server", "port") { Option.Some(v) => v, Option.None => -1 })
println("tls=", match ini.get_bool(cfg, "server", "tls") { Option.Some(v) => v, Option.None => false })
println("note=", match ini.get(cfg, "server", "note") { Option.Some(v) => v, Option.None => "" })
println("sections=", join(ini.section_names(cfg), ","))

let rt = match ini.parse(ini.rachna(cfg)) {
    Result.Ok(c) => match ini.get(c, "server", "note") { Option.Some(v) => v, Option.None => "" },
    Result.Err(e) => "ERR:" + e,
}
println("rt_note=", rt)
"#;
    let expected = "\
v=true q=true debug=true
host=localhost
port=8080
pos=input.ram|--not-a-flag
app=Ram
sport=9000
tls=true
note=hello; world
sections=,server
rt_note=hello; world
";
    let dir = workdir("stdlib_args_ini");
    let file = dir.join("args_ini.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp args/ini failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("stdlib_args_ini_n", &file) {
        assert!(nok, "native args/ini failed: {nerr}");
        assert_eq!(nout, expected);
    }
}
