use crate::common::*;

fn run_cmd(mut cmd: Command) -> (Option<i32>, String, String) {
    let out = cmd.output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn fmt_preserves_comments_strings_unicode_and_is_idempotent() {
    let dir = workdir("fmt_basic");
    let file = dir.join("sample.ram");
    let messy = "// top comment\nfn  greet( name:Str )->Str{\n// inner comment\nlet msg=\"a // b /* c */ नमस्ते\"\nreturn msg+name // trailing\n}\n";
    fs::write(&file, messy).unwrap();
    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("fmt").arg(&file);
        c
    });
    assert_eq!(code, Some(0), "fmt failed: {}", err);
    assert!(out.contains("formatted:"), "fmt stdout: {}", out);
    let formatted = fs::read_to_string(&file).unwrap();
    let expected = "// top comment\nfn greet(name: Str) -> Str {\n    // inner comment\n    let msg = \"a // b /* c */ नमस्ते\"\n    return msg + name // trailing\n}\n";
    assert_eq!(formatted, expected);

    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("fmt").arg(&file).arg("--check");
        c
    });
    assert_eq!(code, Some(0), "fmt --check failed: {}", err);
    assert!(out.contains("ok:"), "fmt --check stdout: {}", out);

    fs::write(&file, format!("{}\nlet   z=1   \n", formatted)).unwrap();
    let before = fs::read_to_string(&file).unwrap();
    let (code, out, _) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("fmt").arg(&file).arg("--check");
        c
    });
    assert_ne!(code, Some(0), "fmt --check should fail for messy source");
    assert!(
        out.contains("needs formatting:"),
        "fmt --check stdout: {}",
        out
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        before,
        "--check must not modify the file"
    );

    let (code, _, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("fmt").arg(&file);
        c
    });
    assert_eq!(code, Some(0), "second fmt failed: {}", err);
    let formatted = fs::read_to_string(&file).unwrap();
    assert_eq!(formatted, format!("{}\nlet z = 1\n", expected));

    let (code, _, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("fmt").arg(&file).arg("--bad-option");
        c
    });
    assert_ne!(code, Some(0));
    assert!(err.contains("usage:"), "bad option stderr: {}", err);
}

#[test]
fn fmt_project_all_check_and_formatted_examples_keep_behavior() {
    let dir = workdir("fmt_project");
    let project = dir.join("app");
    let (code, _, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("new").arg(&project);
        c
    });
    assert_eq!(code, Some(0), "ram new failed: {}", err);
    fs::write(
        project.join("src/main.ram"),
        "let   value:Int=40+2   \nlikh_pankti( value )\n",
    )
    .unwrap();
    fs::write(
        project.join("examples/helper.ram"),
        "fn  inc( n:Int )->Int{return n+1}\n",
    )
    .unwrap();
    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.current_dir(&project).arg("fmt").arg("--all");
        c
    });
    assert_eq!(code, Some(0), "fmt --all failed: {}", err);
    assert!(out.contains("formatted: src/main.ram"), "stdout: {}", out);
    assert!(
        out.contains("formatted: examples/helper.ram"),
        "stdout: {}",
        out
    );
    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.current_dir(&project)
            .arg("fmt")
            .arg("--all")
            .arg("--check");
        c
    });
    assert_eq!(code, Some(0), "fmt --all --check failed: {}", err);
    assert!(out.contains("ok: src/main.ram"), "stdout: {}", out);
    let (code, _, err) = run_cmd({
        let mut c = Command::new(ram());
        c.current_dir(&project).arg("check").arg("--all");
        c
    });
    assert_eq!(code, Some(0), "formatted project did not check: {}", err);
    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.current_dir(&project).arg("lint").arg("--all");
        c
    });
    assert_eq!(code, Some(0), "lint --all failed: {}", err);
    assert!(out.contains("no lint warnings"), "lint stdout: {}", out);

    for name in ["tui_widgets.ram", "async_tasks.ram"] {
        let source = example(name);
        let copy = dir.join(name);
        fs::copy(&source, &copy).unwrap();
        let (before_ok, before_out, before_err) = run_file(&copy);
        assert!(before_ok, "{} before fmt failed: {}", name, before_err);
        let (code, _, err) = run_cmd({
            let mut c = Command::new(ram());
            c.arg("fmt").arg(&copy);
            c
        });
        assert_eq!(code, Some(0), "fmt {} failed: {}", name, err);
        let (after_ok, after_out, after_err) = run_file(&copy);
        assert!(after_ok, "{} after fmt failed: {}", name, after_err);
        assert_eq!(before_out, after_out, "fmt changed behavior of {}", name);
        let (code, _, err) = run_cmd({
            let mut c = Command::new(ram());
            c.arg("fmt").arg(&copy).arg("--check");
            c
        });
        assert_eq!(
            code,
            Some(0),
            "{} is not idempotently formatted: {}",
            name,
            err
        );
    }
}

#[test]
fn lint_reports_rules_bilingually_and_deny_warnings_controls_exit() {
    let dir = workdir("lint_rules");
    let file = dir.join("lint_me.ram");
    let src = r#"import "std:json" as unused_mod
import "std:json" as again
dhruva unused = 1
fn check(flag: Bool) -> Int {
    let mut x = 2
    x = x
    if true {
        likh_pankti("yes")
    }
    if flag == true {
        return x
    }
    while true {
        break
    }
    return 0
}
"#;
    fs::write(&file, src).unwrap();
    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("lint").arg(&file);
        c
    });
    assert_eq!(code, Some(0), "lint failed: {}", err);
    for needle in [
        "warning[W001]: binding `unused` is never used",
        "warning[W002]: self-assignment",
        "warning[W003]: condition is always true",
        "warning[W004]: import alias `unused_mod` is never used",
        "warning[W005]: module `std:json` is already imported",
        "warning[W006]: comparison with a boolean literal",
        "lint: ",
    ] {
        assert!(
            out.contains(needle),
            "missing `{}` in lint output:\n{}",
            needle,
            out
        );
    }
    assert_eq!(
        out.matches("warning[W003]").count(),
        1,
        "while true should not be flagged: {}",
        out
    );

    let (code, out, _err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("lint").arg(&file).arg("--deny-warnings");
        c
    });
    assert_ne!(
        code,
        Some(0),
        "lint --deny-warnings should fail on warnings"
    );
    assert!(out.contains("warning[W001]"), "stdout: {}", out);

    let clean = dir.join("clean.ram");
    fs::write(
        &clean,
        "fn ok(x: Int) -> Int {\n    let mut y = x\n    y = y + 1\n    return y\n}\n",
    )
    .unwrap();
    let (code, out, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("lint").arg(&clean).arg("--deny-warnings");
        c
    });
    assert_eq!(code, Some(0), "clean lint failed: {}", err);
    assert!(out.contains("no lint warnings"), "stdout: {}", out);

    let (code, _, err) = run_cmd({
        let mut c = Command::new(ram());
        c.arg("lint").arg("--nope");
        c
    });
    assert_ne!(code, Some(0));
    assert!(err.contains("usage:"), "bad lint option stderr: {}", err);
}
