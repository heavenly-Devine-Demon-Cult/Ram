use crate::common::*;

// ---- 0.29.0: Named modules, visibility and selective imports ----

const NAMED_MODULES_OUT: &str = "geometry module loaded
duri = 7
vritta = 12.56
ayata = 12
sthana = 3, 4
";

#[test]
fn named_module_examples_match_in_both_modes_and_languages() {
    for (name, file) in [
        ("modules_named", "modules_named.ram"),
        ("modules_named_en", "modules_named_en.ram"),
    ] {
        let path = example(file);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed on {}: {}", file, i_err);
        assert_eq!(i_out, NAMED_MODULES_OUT, "interpreter output for {}", file);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed on {}: {}", file, n_err);
            assert_eq!(n_out, NAMED_MODULES_OUT, "native output for {}", file);
        }
    }
}

#[test]
fn named_modules_cover_visibility_use_generics_maps_and_patterns() {
    let dir = workdir("module_named_features");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/geometry.ram"),
        r#"pub struct Point {
    x: Int
    y: Int
}

pub enum Shape {
    Dot
    Box(Int)
}

fn private_helper(n: Int) -> Int {
    return n + 1;
}

pub fn add(a: Int, b: Int) -> Int {
    return a + b;
}

pub fn point(x: Int, y: Int) -> Point {
    return Point { x: x, y: y };
}

pub fn sum(p: Point) -> Int {
    return p.x + p.y;
}

pub fn box(n: Int) -> Shape {
    return Shape.Box(private_helper(n));
}

pub fn first<T>(xs: [T]) -> Option<T> {
    if len(xs) == 0 {
        return Option<T>.None;
    }
    return Option.Some(xs[0]);
}
"#,
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/geometry.ram" as geo
use geo.add as plus
use geo.Point
use geo.Shape
use geo as g

let p = Point { x: 2, y: 3 }
let q = geo.Point { x: 5, y: 7 }
let ps: [geo.Point] = [p, q]
let got = geo.first(ps)
println(plus(p.x, q.y))
println(geo.sum(q))
println(got)
println(geo.box(4))
let s = geo.Shape.Box(9)
match s {
    geo.Shape.Dot => println("dot")
    geo.Shape.Box(n) => println("box ", n)
}
let geo.Point { x, y } = q
println(x, " ", y)
let mut by_name: Map<geo.Point> = Map<geo.Point>()
map_set(by_name, "q", q)
println(by_name)
println(g.first(ps))
println(g.add(1, 2))
"#,
    )
    .unwrap();
    let expected = "9\n12\nOption.Some(Point { x: 2, y: 3 })\nShape.Box(5)\nbox 9\n5 7\nMap { q: Point { x: 5, y: 7 } }\nOption.Some(Point { x: 2, y: 3 })\n3\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    let (c_ok, cout, cerr) = check_file(&main);
    assert!(c_ok, "checker failed: {} {}", cout, cerr);
    if let Some(exe) = build_exe("module_named_features", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn private_and_missing_module_items_are_rejected() {
    let dir = workdir("module_visibility_errors");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib.ram"),
        r#"pub fn ok() -> Int { return 1; }
fn secret() -> Int { return 2; }
pub struct Point { x: Int, y: Int }
struct Secret { n: Int }
"#,
    )
    .unwrap();
    fs::write(
        dir.join("other.ram"),
        "pub fn other() -> Int { return 3; }\n",
    )
    .unwrap();
    let cases: [(&str, &str, &str); 15] = [
        (
            "private_call.ram",
            "import \"lib.ram\" as m\nm.secret()\n",
            "`secret` is private in module `m`",
        ),
        (
            "private_use.ram",
            "import \"lib.ram\" as m\nuse m.secret\n",
            "`secret` is private in module `m`",
        ),
        (
            "private_type.ram",
            "import \"lib.ram\" as m\nlet x: m.Secret = 1\n",
            "`Secret` is private in module `m`",
        ),
        (
            "private_realias.ram",
            "import \"lib.ram\" as m\nuse m as n\nn.secret()\n",
            "`secret` is private in module `n`",
        ),
        (
            "missing_call.ram",
            "import \"lib.ram\" as m\nm.missing()\n",
            "module `m` has no item named `missing`",
        ),
        (
            "use_module_without_alias.ram",
            "import \"lib.ram\" as m\nuse m\n",
            "needs `as <alias>` when naming a module",
        ),
        (
            "use_unknown_alias.ram",
            "import \"lib.ram\" as m\nuse m.ok as o\nuse xx.ok\n",
            "unknown module alias `xx` in `use`",
        ),
        (
            "use_nested_path.ram",
            "import \"lib.ram\" as m\nuse m.ok.extra\n",
            "nested `use` paths are not supported yet",
        ),
        (
            "duplicate_alias.ram",
            "import \"lib.ram\" as m\nimport \"other.ram\" as m\n",
            "module alias `m` is already used for another module",
        ),
        (
            "alias_hides_fn.ram",
            "import \"lib.ram\" as ok\nfn ok() -> Int { return 1; }\n",
            "duplicate function `ok`",
        ),
        (
            "nested_use.ram",
            "import \"lib.ram\" as m\nfn f() -> Int {\n    use m.ok\n    return 1\n}\n",
            "`use`/`upayoga` is only allowed at the top level",
        ),
        (
            "nested_pub.ram",
            "import \"lib.ram\" as m\nfn f() -> Int {\n    pub fn inner() -> Int { return 1; }\n    return 1\n}\n",
            "`pub`/`prakasha` is only allowed at the top level",
        ),
        (
            "pub_let.ram",
            "pub let x = 1\n",
            "`pub`/`prakasha` can only mark a function, struct or enum declaration",
        ),
        (
            "type_as_value.ram",
            "import \"lib.ram\" as m\nlet x = m.Point\n",
            "`m.Point` is a struct type, not a value; construct it with `{ ... }`",
        ),
        (
            "struct_as_fn.ram",
            "import \"lib.ram\" as m\nm.Point()\n",
            "`m.Point` is not a function and cannot be called",
        ),
    ];
    for (name, src, needle) in cases {
        let file = dir.join(name);
        fs::write(&file, src).unwrap();
        let (ok, _, err) = run_file(&file);
        assert!(!ok, "interpreter accepted {}", name);
        assert!(
            err.contains(needle),
            "interpreter error for {} was: {}",
            name,
            err
        );
        let (cok, _, cerr) = check_file(&file);
        assert!(!cok, "checker accepted {}", name);
        assert!(
            cerr.contains(needle),
            "checker error for {} was: {}",
            name,
            cerr
        );
    }
}

#[test]
fn module_initializers_run_once_in_import_order_and_bindings_stay_private() {
    let dir = workdir("module_init_order");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/a.ram"),
        "let hidden = 10\nprintln(\"a init\")\nprintln(\"a=\", hidden)\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/b.ram"),
        "import \"a.ram\" as a\nlet hidden = 20\nprintln(\"b init\")\nprintln(\"b=\", hidden)\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/c.ram"),
        "let hidden = 30\nprintln(\"c init\")\nprintln(\"c=\", hidden)\n",
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        r#"import "lib/a.ram" as a
import "lib/b.ram" as b
import "lib/a.ram" as a2
import "lib/c.ram" as c
let hidden = 99
println("main")
println("main=", hidden)
"#,
    )
    .unwrap();
    let expected = "a init\na=10\nb init\nb=20\nc init\nc=30\nmain\nmain=99\n";
    let (i_ok, i_out, i_err) = run_file(&main);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some(exe) = build_exe("module_init_order", &main) {
        let (code, nout, nerr) = run_io(Command::new(&exe), None);
        assert_eq!(code, Some(0), "native stderr: {}", nerr);
        assert_eq!(nout, expected);
    }
}

#[test]
fn module_keyword_spellings_and_contextual_as_work() {
    let dir = workdir("module_keyword_spellings");
    fs::create_dir_all(dir.join("lib")).unwrap();
    let pub_words = ["pub", "prakasha", "prakāśa", "प्रकाश"];
    let use_words = ["use", "upayoga", "उपयोग"];
    let main = dir.join("main.ram");
    for (i, pub_word) in pub_words.iter().enumerate() {
        fs::write(
            dir.join("lib.ram"),
            format!("{pub_word} fn answer() -> Int {{ return 41; }}\n"),
        )
        .unwrap();
        for (j, use_word) in use_words.iter().enumerate() {
            fs::write(
                &main,
                format!(
                    "import \"lib.ram\" as m\n{use_word} m.answer as reply\nprintln(reply() + 1)\n"
                ),
            )
            .unwrap();
            let (ok, out, err) = run_file(&main);
            assert!(ok, "{pub_word}/{use_word} failed: {}", err);
            assert_eq!(out, "42\n", "{pub_word}/{use_word}");
            let (cok, _, cerr) = check_file(&main);
            assert!(cok, "check {pub_word}/{use_word} failed: {}", cerr);
            if i == pub_words.len() - 1 && j == use_words.len() - 1 {
                if let Some(exe) = build_exe("module_keyword_spellings", &main) {
                    let (code, nout, nerr) = run_io(Command::new(&exe), None);
                    assert_eq!(code, Some(0), "native stderr: {}", nerr);
                    assert_eq!(nout, "42\n");
                }
            }
        }
    }
    let (ok, out, err) = run_src("contextual_as", "let as = 5\nprintln(as + 1)\n");
    assert!(ok, "contextual `as` failed: {}", err);
    assert_eq!(out, "6\n");
    let (cok, _, cerr) = check_src("contextual_as_check", "let as = 5\nprintln(as + 1)\n");
    assert!(cok, "contextual `as` check failed: {}", cerr);
}

#[test]
fn semantic_errors_in_imported_modules_show_the_imported_file_name() {
    let dir = workdir("module_error_filename");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/bad.ram"),
        "// line 1\n// line 2\npub fn broken() -> Int {\n    return ghost;\n}\n",
    )
    .unwrap();
    let main = dir.join("main.ram");
    fs::write(
        &main,
        "import \"lib/bad.ram\" as bad\nprintln(bad.broken())\n",
    )
    .unwrap();
    let (ok, _, err) = check_file(&main);
    assert!(!ok, "checker accepted a bad imported function");
    assert!(
        err.contains("bad.ram:4: undefined variable `ghost`"),
        "error did not name the imported file and line: {}",
        err
    );
}
