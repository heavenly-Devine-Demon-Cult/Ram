use crate::common::*;

const CONCURRENCY_OUT: &str = "channel = 10 20 7\nclosed = -1\nworkers = 2000 atomic = 2000\nlocked_try = false\nfree_try = true\n";

#[test]
fn concurrency_examples_match_in_both_modes() {
    for name in ["concurrency", "concurrency_en"] {
        let path = example(&format!("{}.ram", name));
        let (cok, _, cerr) = check_file(&path);
        assert!(cok, "ram check failed for {}: {}", name, cerr);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed for {}: {}", name, i_err);
        assert_eq!(i_out, CONCURRENCY_OUT, "interpreter output for {}", name);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed for {}: {}", name, n_err);
            assert_eq!(n_out, i_out, "native output differs for {}", name);
        }
    }
}

#[test]
fn concurrency_sanskrit_aliases_work_in_both_modes() {
    let src = r#"kriya kaam(ch: Int) -> Int {
    vāhinī_preṣ(ch, 5);
    phala 3;
}
dhruva c = vāhinī_nava(1)
dhruva t = sūtra_ārambh(kaam, c)
milana vāhinī_grah(c) {
    Option.Some(v) => likh_pankti(v),
    Option.None => likh_pankti(-1),
}
likh_pankti(sūtra_milana(t))
dhruva a = aṇu_nirmāṇ(1)
likh_pankti(aṇu_vardh(a, 4))
likh_pankti(aṇu_paṭh(a))
aṇu_sthāp(a, 20)
likh_pankti(aṇu_parivart(a, 30))
likh_pankti(aṇu_tulya_parivart(a, 30, 40))
likh_pankti(aṇu_tulya_parivart(a, 30, 50))
likh_pankti(aṇu_paṭh(a))
dhruva m = argala_nava()
argala_grah(m)
likh_pankti(argala_prayatna_grah(m))
argala_mukt(m)
likh_pankti(argala_prayatna_grah(m))
argala_mukt(m)
"#;
    let expected = "5\n3\n1\n5\n20\ntrue\nfalse\n40\nfalse\ntrue\n";
    let (i_ok, i_out, i_err) = run_src("concurrency_aliases", src);
    assert!(i_ok, "interpreter aliases failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("concurrency_aliases", src) {
        assert!(n_ok, "native aliases failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn channel_close_wakes_receivers_and_mutex_atomic_edge_cases_match() {
    let src = r#"fn nikal(o: Option<Int>) -> Int {
    match o {
        Option.Some(v) => v,
        Option.None => -1,
    }
}
fn waiter(ch: Int) -> Int {
    let got = channel_recv(ch);
    match got {
        Option.Some(v) => v,
        Option.None => 5,
    }
}
fn work(ch: Int) -> Int {
    channel_send(ch, 77);
    return 0;
}
fn notify(ch: Int) {
    channel_send(ch, 66);
}
let ch = channel_new(1);
println(channel_try_send(ch, 11));
println(channel_try_send(ch, 12));
println(nikal(channel_try_recv(ch)));
println(nikal(channel_try_recv(ch)));

let t = thread_spawn(waiter, ch);
sleep_ms(25);
channel_close(ch);
println(channel_is_closed(ch));
println(nikal(channel_recv(ch)));
println(thread_join(t));

let ch2 = channel_new(2);
let t2 = thread_spawn(work, ch2);
println(nikal(channel_recv(ch2)));
channel_close(ch2);
println(thread_join(t2));

let ch3 = channel_new(1);
let t3 = thread_spawn(notify, ch3);
println(nikal(channel_recv(ch3)));
println(thread_join(t3));

let a = atomic_new(10);
atomic_store(a, 15);
println(atomic_load(a));
println(atomic_add(a, 5));
println(atomic_sub(a, 3));
println(atomic_exchange(a, 100));
println(atomic_compare_exchange(a, 100, 101));
println(atomic_compare_exchange(a, 100, 102));
println(atomic_load(a));

let m = mutex_new();
println(mutex_try_lock(m));
println(mutex_try_lock(m));
mutex_unlock(m);
println(mutex_try_lock(m));
mutex_unlock(m);
"#;
    let expected = "true\nfalse\n11\n-1\ntrue\n-1\n5\n77\n0\n66\n0\n15\n15\n20\n17\ntrue\nfalse\n101\ntrue\nfalse\ntrue\n";
    let (i_ok, i_out, i_err) = run_src("concurrency_edges", src);
    assert!(i_ok, "interpreter edge cases failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("concurrency_edges", src) {
        assert!(n_ok, "native edge cases failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

#[test]
fn concurrency_runtime_errors_are_controlled_in_both_modes() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "bad_thread_handle",
            "println(thread_join(999))\n",
            "thread handle",
        ),
        (
            "double_join",
            "fn w(x: Int) -> Int { return x; }\nlet t = thread_spawn(w, 1)\nprintln(thread_join(t))\nprintln(thread_join(t))\n",
            "already joined",
        ),
        (
            "send_closed",
            "let c = channel_new(1)\nchannel_close(c)\nchannel_send(c, 1)\n",
            "closed channel",
        ),
        (
            "bad_unlock",
            "let m = mutex_new()\nmutex_unlock(m)\n",
            "not owned",
        ),
        (
            "bad_capacity",
            "let c = channel_new(0)\n",
            "capacity",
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
fn thread_spawn_rejects_capturing_lambdas_and_bad_signatures() {
    let capturing = "let base = 1;\nlet t = thread_spawn(fn(x: Int) -> Int { x + base }, 2);\n";
    let (i_ok, _, i_err) = run_src("spawn_capture_interp", capturing);
    assert!(!i_ok, "interpreter should reject capturing lambda");
    assert!(
        i_err.contains("top-level non-capturing function"),
        "unexpected interpreter error: {}",
        i_err
    );
    if find_cc().is_some() {
        let dir = workdir("spawn_capture_native");
        let file = dir.join("main.ram");
        fs::write(&file, capturing).unwrap();
        let out = Command::new(ram())
            .arg("build")
            .arg(&file)
            .output()
            .unwrap();
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("top-level function name"),
            "unexpected native error: {}",
            err
        );
    }

    let bad_sig = "fn bad(a: Str) -> Int { return 1; }\nlet t = thread_spawn(bad, 1);\n";
    let (i_ok, _, i_err) = run_src("spawn_bad_sig_interp", bad_sig);
    assert!(!i_ok, "interpreter should reject bad worker signature");
    assert!(
        i_err.contains("fn(Int) -> Unit|Int"),
        "unexpected interpreter error: {}",
        i_err
    );
    if find_cc().is_some() {
        let dir = workdir("spawn_bad_sig_native");
        let file = dir.join("main.ram");
        fs::write(&file, bad_sig).unwrap();
        let out = Command::new(ram())
            .arg("build")
            .arg(&file)
            .output()
            .unwrap();
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("fn(Int) -> Unit|Int"),
            "unexpected native error: {}",
            err
        );
    }
}
