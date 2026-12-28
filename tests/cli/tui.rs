use crate::common::*;

const TUI_EXAMPLE_OUT: &str =
    "┌──────────────────────────┐\n│ Namaste, RAM TUI!        │\n│ ────────────             │\n";

#[test]
fn tui_examples_match_in_both_modes() {
    for name in ["tui_screen", "tui_screen_en"] {
        let path = example(&format!("{}.ram", name));
        let (cok, _, cerr) = check_file(&path);
        assert!(cok, "ram check failed for {}: {}", name, cerr);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed for {}: {}", name, i_err);
        assert_eq!(i_out, TUI_EXAMPLE_OUT, "interpreter output for {}", name);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed for {}: {}", name, n_err);
            assert_eq!(n_out, i_out, "native output differs for {}", name);
        }
    }
}

#[test]
fn tui_screen_edge_cases_and_aliases_match_in_both_modes() {
    let src = r#"agama "std:tui" as tui

milana tui.patal_nav(0, 1) {
    Result.Ok(_) => likh_pankti("unexpected"),
    Result.Err(message) => likh_pankti(message)
}
milana tui.patal_nav(6, 2) {
    Result.Ok(s) => {
        tui.patal_sthap(s, -2, 0, "xxनम")
        tui.patal_sthap(s, 4, 0, "रम")
        tui.screen_put(s, 0, 1, "123456789")
        likh_pankti("[" + tui.patal_pankti(s, 0) + "]")
        likh_pankti("[" + tui.patal_pankti(s, 1) + "]")
        tui.patal_shodh(s)
        likh_pankti("[" + tui.screen_row(s, 0) + "]")
        tui.screen_fill(s, 1, 0, 3, 2, ".")
        likh_pankti("[" + tui.patal_pankti(s, 0) + "]")
        likh_pankti("[" + tui.screen_row(s, 1) + "]")
        tui.screen_box(s, 0, 0, 1, 1)
        likh_pankti("[" + tui.screen_row(s, 0) + "]")
        likh_pankti(tui.patal_vistar(s), "x", tui.patal_ucchray(s))
    }
    Result.Err(message) => likh_pankti(message)
}
likh_pankti(tui.kunjika_nam(tui.Key.Char("q")))
likh_pankti(tui.key_name(tui.Key.PageDown))
likh_pankti(tui.key_name(tui.Key.Ctrl(3)))
likh_pankti(tui.key_name(tui.Key.Interrupt))
"#;
    let expected = "screen dimensions must be positive\n[नम  रम]\n[123456]\n[      ]\n[ ...  ]\n[ ...  ]\n[ ...  ]\n6x2\nchar:q\npagedown\nctrl:3\ninterrupt\n";
    let (i_ok, i_out, i_err) = run_src("tui_edges", src);
    assert!(i_ok, "interpreter TUI edge cases failed: {}", i_err);
    assert_eq!(i_out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("tui_edges", src) {
        assert!(n_ok, "native TUI edge cases failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}

fn terminal_source() -> &'static str {
    r#"likh_pankti(term_is_tty())
likh_pankti(term_enter_raw())
likh_pankti(term_enter_raw())
term_leave_raw()
term_leave_raw()
dhruva dims = term_size()
likh_pankti(dims.0, "x", dims.1)
milana term_read_byte(0) {
    Option.Some(byte) => likh_pankti("byte ", byte),
    Option.None => likh_pankti("no byte")
}
term_write("raw")
term_write("-ok")
likh_pankti("")
"#
}

const TERMINAL_OUT: &str = "false\nfalse\nfalse\n123x45\nno byte\nraw-ok\n";

fn terminal_command_ok(mut cmd: Command) -> (bool, String, String) {
    cmd.env("COLUMNS", "123").env("LINES", "45");
    let (code, out, err) = run_io(cmd, None);
    (code == Some(0), out, err)
}

#[test]
fn terminal_builtins_fallbacks_and_aliases_match_in_both_modes() {
    let dir = workdir("tui_terminal");
    let file = dir.join("main.ram");
    fs::write(&file, terminal_source()).unwrap();

    let mut interp = Command::new(ram());
    interp.arg("run").arg(&file);
    let (ok, out, err) = terminal_command_ok(interp);
    assert!(ok, "interpreter terminal fallback failed: {}", err);
    assert_eq!(out, TERMINAL_OUT);

    let aliases = r#"likh_pankti(tty_asti())
likh_pankti(tty_raw_praveśa())
tty_raw_nirgama()
dhruva dims = tty_māp()
likh_pankti(dims.0, "x", dims.1)
milana tty_aṅka_paṭh(0) {
    Option.Some(byte) => likh_pankti("byte ", byte),
    Option.None => likh_pankti("no byte")
}
tty_lekha("ok")
likh_pankti("")
"#;
    let alias_file = dir.join("aliases.ram");
    fs::write(&alias_file, aliases).unwrap();
    let alias_expected = "false\nfalse\n123x45\nno byte\nok\n";
    let mut alias_interp = Command::new(ram());
    alias_interp.arg("run").arg(&alias_file);
    let (ok, out, err) = terminal_command_ok(alias_interp);
    assert!(ok, "interpreter terminal aliases failed: {}", err);
    assert_eq!(out, alias_expected);

    if let Some(exe) = build_exe("tui_terminal", &file) {
        let native = Command::new(exe);
        let (ok, nout, nerr) = terminal_command_ok(native);
        assert!(ok, "native terminal fallback failed: {}", nerr);
        assert_eq!(nout, TERMINAL_OUT);
    }
    if let Some(exe) = build_exe("tui_terminal_aliases", &alias_file) {
        let native = Command::new(exe);
        let (ok, nout, nerr) = terminal_command_ok(native);
        assert!(ok, "native terminal aliases failed: {}", nerr);
        assert_eq!(nout, alias_expected);
    }
}

#[test]
fn terminal_errors_are_controlled_in_both_modes() {
    let src = "term_read_byte(-2)\n";
    let (i_ok, _, i_err) = run_src("tui_bad_timeout", src);
    assert!(!i_ok);
    assert!(i_err.contains("timeout"), "interpreter error: {}", i_err);
    if let Some((n_ok, _, n_err)) = build_and_run_src("tui_bad_timeout", src) {
        assert!(!n_ok);
        assert!(n_err.contains("timeout"), "native error: {}", n_err);
    }

    let bad_write = "term_write(123)\n";
    let (cok, _, cerr) = check_src("tui_bad_write_check", bad_write);
    assert!(!cok);
    assert!(cerr.contains("Str"), "check error: {}", cerr);
    let (i_ok, _, i_err) = run_src("tui_bad_write_run", bad_write);
    assert!(!i_ok);
    assert!(i_err.contains("Str"), "interpreter error: {}", i_err);

    let bad_args = "term_size(1)\n";
    let (cok, _, cerr) = check_src("tui_bad_args", bad_args);
    assert!(!cok);
    assert!(cerr.contains("0 argument"), "check error: {}", cerr);

    let unknown = "agama \"std:tui\" as tui\nagama \"std:nope\" as nope\n";
    let (cok, _, cerr) = check_src("tui_unknown_std", unknown);
    assert!(!cok);
    assert!(
        cerr.contains("std:tui") && cerr.contains("std:gui"),
        "unknown std module error: {}",
        cerr
    );
}

fn project_run(root: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(ram())
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn tui_project_template_builds_and_tests_in_both_modes() {
    let parent = workdir("tui_project_parent");
    let target = parent.join("tui_app");
    let out = Command::new(ram())
        .arg("new")
        .arg(&target)
        .args(["--template", "tui"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram new --template tui failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("ram.toml").exists());
    assert!(target.join("src/main.ram").exists());
    assert!(target.join("tests/tui_test.ram").exists());
    assert!(target.join("examples/hello.ram").exists());
    let main_text = fs::read_to_string(target.join("src/main.ram")).unwrap();
    assert!(main_text.contains("std:tui"));
    assert!(main_text.contains("patal_chaturasra"));

    let (ok, _, err) = project_run(&target, &["check", "--all"]);
    assert!(ok, "tui project check failed: {}", err);

    let (ok, out, err) = project_run(&target, &["test"]);
    assert!(ok, "tui project tests failed: {}\n{}", out, err);
    assert!(
        out.contains("2 passed; 0 failed"),
        "unexpected test summary: {}",
        out
    );

    let hello_expected =
        "┌──────────────────────┐\n│ Namaste from TUI     │\n└──────────────────────┘\n";
    let (ok, out, err) = project_run(&target, &["run", "examples/hello.ram"]);
    assert!(ok, "tui project example failed: {}", err);
    assert_eq!(out, hello_expected);

    let (ok, _, err) = project_run(&target, &["build"]);
    assert!(ok, "tui project build failed: {}", err);
    let mut exe = target.join("target");
    exe.push(if cfg!(windows) {
        "tui_app.exe"
    } else {
        "tui_app"
    });
    assert!(exe.exists(), "missing built executable {}", exe.display());
    let (code, out, err) = run_io(Command::new(&exe), None);
    assert_eq!(code, Some(0), "native tui project run failed: {}", err);
    assert!(
        out.contains("needs an interactive terminal"),
        "output: {}",
        out
    );

    let bad_target = parent.join("bad_app");
    let out = Command::new(ram())
        .arg("new")
        .arg(&bad_target)
        .args(["--template", "nope"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("unknown project template"),
        "unexpected error: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !bad_target.exists(),
        "invalid template should not create a directory"
    );

    let inline_target = parent.join("inline_app");
    let out = Command::new(ram())
        .arg("new")
        .arg(&inline_target)
        .arg("--template=tui")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "--template=tui form failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
