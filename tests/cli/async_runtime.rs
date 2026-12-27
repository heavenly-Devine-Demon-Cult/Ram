use crate::common::*;

const ASYNC_OUT: &str =
    "double = 42\nchannel = 11 5\ntry = Option.None\ntimeout\nreleased = 33\ncancelled = true 99\n";

#[test]
fn async_examples_match_in_both_modes() {
    for name in ["async_tasks", "async_tasks_en"] {
        let path = example(&format!("{}.ram", name));
        let (cok, _, cerr) = check_file(&path);
        assert!(cok, "ram check failed for {}: {}", name, cerr);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed for {}: {}", name, i_err);
        assert_eq!(i_out, ASYNC_OUT, "interpreter output for {}", name);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed for {}: {}", name, n_err);
            assert_eq!(n_out, i_out, "native output differs for {}", name);
        }
    }
}

#[test]
fn async_sanskrit_aliases_work_in_both_modes() {
    let src = r#"asamakalik kriya dvari(ch: Int) -> Int {
    milana vāhinī_grah(ch) {
        Option.Some(v) => v,
        Option.None => -1,
    }
}

asamakalik kriya ann_kar(ready: Int) -> Int {
    vāhinī_preṣ(ready, 1);
    yāvat !kārya_nirodhita() {
        kṣaṇa_vilamb(1);
    }
    77
}

dhruva release = vāhinī_nava(1)
dhruva g = dvari(release)
likh_pankti(karya_prayatna_pratiksha(g))
milana kārya_pratīkṣā_avadhi(g, 5) {
    Option.Some(v) => likh_pankti("released = ", v),
    Option.None => likh_pankti("timeout"),
}
vāhinī_preṣ(release, 44)
likh_pankti("released = ", pratīkṣā g)

dhruva ready = vāhinī_nava(1)
dhruva c = ann_kar(ready)
vāhinī_grah(ready)
likh_pankti("cancelled = ", kārya_nirodha(c), " ", pratīkṣā c)
"#;
    let expected = "Option.None\ntimeout\nreleased = 44\ncancelled = true 77\n";
    let (i_ok, i_out, i_err) = run_src("async_aliases", src);
    assert!(i_ok, "interpreter aliases failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("async_aliases", src) {
        assert!(n_ok, "native aliases failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn async_static_errors_are_reported_before_running() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "async_bad_param",
            "async fn bad(x: Str) -> Int { 1 }\nprintln(await bad(\"x\"))\n",
            "must have type Int",
        ),
        (
            "async_bad_return",
            "async fn bad(x: Int) { x }\n",
            "must declare return type `Int`",
        ),
        (
            "async_generic",
            "async fn bad<T>(x: T) -> Int { 1 }\n",
            "cannot be generic",
        ),
        (
            "async_pattern_param",
            "async fn bad((a, b): (Int, Int)) -> Int { a + b }\n",
            "plain named parameter",
        ),
        (
            "await_non_int",
            "let x = \"not a task\";\nprintln(await x)\n",
            "expects an Int async task handle",
        ),
    ];
    for (name, src, needle) in cases {
        let (ok, _, err) = check_src(name, src);
        assert!(!ok, "ram check should reject {}", name);
        assert!(
            err.contains(needle),
            "error for {} missing `{}`: {}",
            name,
            needle,
            err
        );
        let (i_ok, _, i_err) = run_src(name, src);
        assert!(!i_ok, "interpreter should reject {}", name);
        assert!(
            i_err.contains(needle),
            "interpreter error for {} missing `{}`: {}",
            name,
            needle,
            i_err
        );
    }
}

#[test]
fn async_runtime_errors_are_controlled_in_both_modes() {
    let cases: [(&str, &str, &str); 4] = [
        ("bad_task_handle", "println(await 999)\n", "task handle"),
        (
            "double_task_await",
            "async fn f(x: Int) -> Int { x }\nlet t = f(1)\nprintln(await t)\nprintln(await t)\n",
            "task handle",
        ),
        (
            "bad_task_timeout",
            "println(task_await_timeout(999, -2))\n",
            "timeout",
        ),
        (
            "bad_task_cancel",
            "println(task_cancel(999))\n",
            "task handle",
        ),
    ];
    for (name, src, needle) in cases {
        let (i_ok, _, i_err) = run_src(name, src);
        assert!(!i_ok, "interpreter should reject {}", name);
        assert!(
            i_err.contains(needle),
            "interpreter error for {} missing `{}`: {}",
            name,
            needle,
            i_err
        );
        if let Some((n_ok, _, n_err)) = build_and_run_src(name, src) {
            assert!(!n_ok, "native should reject {}", name);
            assert!(
                n_err.contains(needle),
                "native error for {} missing `{}`: {}",
                name,
                needle,
                n_err
            );
        }
    }
}

#[test]
fn async_doc_lists_signatures_and_runtime_section() {
    let out = Command::new(ram())
        .arg("doc")
        .arg(example("async_tasks_en.ram"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram doc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("async fn add("),
        "missing async signature: {}",
        text
    );
    assert!(
        text.contains("## Async Runtime Foundations (0.46.0)"),
        "missing async runtime doc section"
    );
}
