use crate::common::*;

fn cmd_in(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(ram())
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn make_lib(dir: &Path, name: &str, version: &str, files: &[(&str, &str)]) {
    write_file(
        &dir.join("ram.toml"),
        &format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n"),
    );
    for (rel, content) in files {
        write_file(&dir.join("src").join(rel), content);
    }
}

#[test]
fn ram_new_and_init_create_working_projects() {
    let base = workdir("new_init");
    let proj = base.join("demo_app");
    let out = Command::new(ram()).arg("new").arg(&proj).output().unwrap();
    assert!(
        out.status.success(),
        "ram new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(proj.join("ram.toml").is_file());
    assert!(proj.join("src/main.ram").is_file());
    assert!(proj.join("tests/basic_test.ram").is_file());
    assert!(proj.join("examples/hello.ram").is_file());
    assert!(proj.join(".gitignore").is_file());

    let (ok, stdout, stderr) = cmd_in(&proj, &["run"]);
    assert!(ok, "project run failed: {}", stderr);
    assert_eq!(stdout, "Namaste from RAM!\n");

    let (ok, stdout, stderr) = cmd_in(&proj, &["check", "--all"]);
    assert!(ok, "project check --all failed: {}", stderr);
    assert!(stdout.contains("ok: src/main.ram"));
    assert!(stdout.contains("ok: tests/basic_test.ram"));
    assert!(stdout.contains("ok: examples/hello.ram"));

    let (ok, stdout, stderr) = cmd_in(&proj, &["emit-c"]);
    assert!(ok, "project emit-c failed: {}", stderr);
    assert!(stdout.contains("int main(int argc, char** argv)"));
    let (ok, stdout, stderr) = cmd_in(&proj, &["doc"]);
    assert!(ok, "project doc failed: {}", stderr);
    assert!(stdout.contains("# RAM API: demo_app"), "{}", stdout);
    assert!(stdout.contains("## Project and Testing"), "{}", stdout);
    assert!(stdout.contains("## Standard Library"), "{}", stdout);
    assert!(stdout.contains("std:json"), "{}", stdout);

    if find_cc().is_some() {
        let (ok, stdout, stderr) = cmd_in(&proj, &["test"]);
        assert!(ok, "project test failed: {}\n{}", stdout, stderr);
        assert!(stdout.contains("interpreter + native"));
        assert!(stdout.contains("2 passed; 0 failed"));
        assert!(stdout.contains(&format!("running 2 tests across 1 file")));

        let (ok, stdout, stderr) = cmd_in(&proj, &["build"]);
        assert!(ok, "project build failed: {}", stderr);
        assert!(stdout.contains("built src/main.ram ->"));
        let exe = proj.join("target").join("demo_app");
        assert!(exe.is_file());
        let run = Command::new(&exe).output().unwrap();
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout), "Namaste from RAM!\n");

        let (ok, stdout, stderr) = cmd_in(&proj, &["build"]);
        assert!(ok, "second project build failed: {}", stderr);
        assert!(
            stdout.contains("(cached)"),
            "expected cache hit: {}",
            stdout
        );
        let lock1 = fs::read_to_string(proj.join("ram.lock")).unwrap();
        assert!(lock1.contains("lock_version = \"1\""));
        assert!(lock1.contains("name = \"demo_app\""));
        assert!(lock1.contains("source = \"root\""));
        let (ok, _, stderr) = cmd_in(&proj, &["build"]);
        assert!(ok, "third project build failed: {}", stderr);
        let lock2 = fs::read_to_string(proj.join("ram.lock")).unwrap();
        assert_eq!(lock1, lock2, "lockfile must be deterministic");
    } else {
        let (ok, stdout, stderr) = cmd_in(&proj, &["test", "--interp"]);
        assert!(ok, "project test failed: {}\n{}", stdout, stderr);
        assert!(stdout.contains("2 passed; 0 failed"));
    }

    // Project-aware run passes arguments after `--` to args()/yukti().
    write_file(&proj.join("src/main.ram"), "likh_pankti(len(args()))\n");
    let (ok, stdout, stderr) = cmd_in(&proj, &["run", "--", "alpha", "beta"]);
    assert!(ok, "project run with args failed: {}", stderr);
    assert_eq!(stdout, "2\n");
    let (ok, stdout, stderr) = cmd_in(&proj, &["run"]);
    assert!(ok, "project run with no args failed: {}", stderr);
    assert_eq!(stdout, "0\n");

    // `ram new` refuses to overwrite an existing destination.
    let again = Command::new(ram()).arg("new").arg(&proj).output().unwrap();
    assert!(!again.status.success());

    // `ram init` initializes an existing directory and refuses a second time.
    let existing = base.join("existing_dir");
    fs::create_dir_all(&existing).unwrap();
    let (ok, _, stderr) = cmd_in(&existing, &["init"]);
    assert!(ok, "ram init failed: {}", stderr);
    assert!(existing.join("ram.toml").is_file());
    let (ok, stdout, stderr) = cmd_in(&existing, &["run"]);
    assert!(ok, "initialized project run failed: {}", stderr);
    assert_eq!(stdout, "Namaste from RAM!\n");
    let (ok, _, stderr) = cmd_in(&existing, &["init"]);
    assert!(!ok, "ram init unexpectedly succeeded twice");
    assert!(stderr.contains("already contains a ram.toml project"));
}

#[test]
fn path_dependencies_package_imports_and_transitive_lockfile() {
    let base = workdir("path_deps");
    let core = base.join("corelib");
    let mid = base.join("midlib");
    let app = base.join("app");

    make_lib(
        &core,
        "corelib",
        "1.2.3",
        &[(
            "core.ram",
            "prakasha kriya inc(x: purnanka) -> purnanka { phala x + 1 }\n",
        )],
    );
    write_file(
        &mid.join("ram.toml"),
        "[package]\nname = \"midlib\"\nversion = \"0.4.0\"\n\n[dependencies]\ncore = { path = \"../corelib\" }\n",
    );
    write_file(
        &mid.join("src/mid.ram"),
        "agama \"pkg:core/core.ram\" as core\nprakasha kriya twice_inc(x: purnanka) -> purnanka { phala core.inc(core.inc(x)) }\n",
    );
    write_file(
        &app.join("ram.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nmid = { path = \"../midlib\" }\n",
    );
    write_file(
        &app.join("src/main.ram"),
        "agama \"pkg:mid/mid.ram\" as m\nlikh_pankti(m.twice_inc(40))\n",
    );
    write_file(
        &app.join("src/util.ram"),
        "prakasha kriya local_add(a: purnanka, b: purnanka) -> purnanka { phala a + b }\n",
    );
    write_file(
        &app.join("tests/pkg_test.ram"),
        "agama \"pkg:app/util.ram\" as util\nagama \"pkg:mid/mid.ram\" as m\nkriya test_local_and_dep() {\n    samata_pariksha(util.local_add(2, 3), 5)\n    samata_pariksha(m.twice_inc(8), 10)\n}\n",
    );

    let (ok, stdout, stderr) = cmd_in(&app, &["run"]);
    assert!(ok, "project run failed: {}", stderr);
    assert_eq!(stdout, "42\n");

    // Explicit file arguments inside the project also get package context.
    let (ok, stdout, stderr) = cmd_in(&app, &["run", "src/main.ram"]);
    assert!(ok, "explicit project file run failed: {}", stderr);
    assert_eq!(stdout, "42\n");
    let (ok, _, stderr) = cmd_in(&app, &["check", "src/main.ram"]);
    assert!(ok, "explicit project file check failed: {}", stderr);

    let lock = fs::read_to_string(app.join("ram.lock")).unwrap();
    let i_core = lock.find("name = \"corelib\"").unwrap();
    let i_mid = lock.find("name = \"midlib\"").unwrap();
    let i_app = lock.find("name = \"app\"").unwrap();
    assert!(
        i_app < i_core && i_core < i_mid,
        "lock entries not sorted:\n{}",
        lock
    );
    assert!(lock.contains("version = \"1.2.3\""));
    assert!(lock.contains("source = \"path:../corelib\""));
    assert!(lock.contains("source = \"path:../midlib\""));

    if find_cc().is_some() {
        let (ok, stdout, stderr) = cmd_in(&app, &["test"]);
        assert!(ok, "project test failed: {}\n{}", stdout, stderr);
        assert!(stdout.contains("1 passed; 0 failed"));
        let (ok, stdout, stderr) = cmd_in(&app, &["build"]);
        assert!(ok, "project build failed: {}", stderr);
        assert!(stdout.contains("built src/main.ram"));
        let exe = app.join("target").join("app");
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n");
    }
}

#[test]
fn git_dependencies_resolve_to_locked_commit() {
    if !git_available() {
        eprintln!("note: skipping git dependency test (git not found)");
        return;
    }
    let base = workdir("git_deps");
    let dep = base.join("remote");
    make_lib(
        &dep,
        "remote",
        "0.3.0",
        &[(
            "lib.ram",
            "prakasha kriya triple(x: purnanka) -> purnanka { phala x * 3 }\n",
        )],
    );
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Ram Test",
            "-c",
            "user.email=ram@example.com",
            "commit",
            "-qm",
            "init",
        ],
    ] {
        let status = Command::new("git")
            .args(&args)
            .current_dir(&dep)
            .status()
            .unwrap();
        assert!(status.success(), "git {:?} failed", args);
    }
    let commit = String::from_utf8(
        Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&dep)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();
    let url = format!("file://{}", dep.display());
    let app = base.join("app");
    write_file(
        &app.join("ram.toml"),
        &format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nremote = {{ git = \"{}\", rev = \"{}\" }}\n",
            url, commit
        ),
    );
    write_file(
        &app.join("src/main.ram"),
        "agama \"pkg:remote/lib.ram\" as rem\nlikh_pankti(rem.triple(7))\n",
    );
    let (ok, stdout, stderr) = cmd_in(&app, &["run"]);
    assert!(ok, "git project run failed: {}", stderr);
    assert_eq!(stdout, "21\n");
    let lock = fs::read_to_string(app.join("ram.lock")).unwrap();
    assert!(lock.contains("name = \"remote\""));
    assert!(lock.contains(&format!("commit = \"{}\"", commit)));
    assert!(lock.contains("source = \"git:"));
    // A second run reuses the lock and cached checkout deterministically.
    let (ok, _, stderr) = cmd_in(&app, &["run"]);
    assert!(ok, "second git project run failed: {}", stderr);
    assert_eq!(lock, fs::read_to_string(app.join("ram.lock")).unwrap());
    if find_cc().is_some() {
        let (ok, stdout, stderr) = cmd_in(&app, &["build"]);
        assert!(ok, "git project build failed: {}\n{}", stdout, stderr);
        let exe = app.join("target").join("app");
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout), "21\n");
    }
}

#[test]
fn project_diagnostics_cover_missing_cycles_conflicts_and_manifest_errors() {
    let base = workdir("proj_diag");

    // Missing path dependency and unknown package import.
    let missing = base.join("missing");
    write_file(
        &missing.join("ram.toml"),
        "[package]\nname = \"missing\"\nversion = \"0.1.0\"\n\n[dependencies]\nnope = { path = \"../does_not_exist\" }\n",
    );
    write_file(&missing.join("src/main.ram"), "likh_pankti(1)\n");
    let (ok, _, stderr) = cmd_in(&missing, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("does not exist"),
        "unexpected error: {}",
        stderr
    );

    let unknown = base.join("unknown");
    write_file(
        &unknown.join("ram.toml"),
        "[package]\nname = \"unknown\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        &unknown.join("src/main.ram"),
        "agama \"pkg:ghost/x.ram\" as g\nlikh_pankti(1)\n",
    );
    let (ok, _, stderr) = cmd_in(&unknown, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("unknown package `ghost`"),
        "unexpected error: {}",
        stderr
    );

    // Package dependency cycle a -> b -> a.
    let a = base.join("cycle_a");
    let b = base.join("cycle_b");
    write_file(
        &a.join("ram.toml"),
        "[package]\nname = \"cycle_a\"\nversion = \"0.1.0\"\n\n[dependencies]\nb = { path = \"../cycle_b\" }\n",
    );
    write_file(&a.join("src/main.ram"), "likh_pankti(1)\n");
    write_file(
        &b.join("ram.toml"),
        "[package]\nname = \"cycle_b\"\nversion = \"0.1.0\"\n\n[dependencies]\na = { path = \"../cycle_a\" }\n",
    );
    write_file(&b.join("src/main.ram"), "likh_pankti(1)\n");
    let (ok, _, stderr) = cmd_in(&a, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("dependency cycle"),
        "unexpected error: {}",
        stderr
    );

    // Same package name required from two different paths.
    let c1 = base.join("conflict1");
    let c2 = base.join("conflict2");
    let app = base.join("conflict_app");
    make_lib(
        &c1,
        "same",
        "0.1.0",
        &[("lib.ram", "prakasha kriya f() -> purnanka { phala 1 }\n")],
    );
    make_lib(
        &c2,
        "same",
        "0.2.0",
        &[("lib.ram", "prakasha kriya f() -> purnanka { phala 2 }\n")],
    );
    write_file(
        &app.join("ram.toml"),
        &format!(
            "[package]\nname = \"conflict_app\"\nversion = \"0.1.0\"\n\n[dependencies]\na = {{ path = \"{}\" }}\nb = {{ path = \"{}\" }}\n",
            c1.display(),
            c2.display()
        ),
    );
    write_file(&app.join("src/main.ram"), "likh_pankti(1)\n");
    let (ok, _, stderr) = cmd_in(&app, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("package conflict"),
        "unexpected error: {}",
        stderr
    );

    // Package import paths may not escape their package source directory.
    let escape = base.join("escape_app");
    write_file(
        &escape.join("ram.toml"),
        "[package]\nname = \"escape_app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        &escape.join("src/main.ram"),
        "agama \"pkg:escape_app/../main.ram\" as x\nlikh_pankti(1)\n",
    );
    let (ok, _, stderr) = cmd_in(&escape, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("must stay inside the package source directory"),
        "unexpected error: {}",
        stderr
    );

    // Manifest errors: unsupported version constraints and bad build opt.
    let bad = base.join("bad_manifest");
    write_file(
        &bad.join("ram.toml"),
        "[package]\nname = \"bad\"\nversion = \"0.1.0\"\n\n[dependencies]\nx = { version = \"1\" }\n",
    );
    write_file(&bad.join("src/main.ram"), "likh_pankti(1)\n");
    let (ok, _, stderr) = cmd_in(&bad, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("version constraints are not supported"),
        "unexpected error: {}",
        stderr
    );

    write_file(
        &bad.join("ram.toml"),
        "[package]\nname = \"bad\"\nversion = \"0.1.0\"\n\n[build]\nopt = \"fast\"\n",
    );
    let (ok, _, stderr) = cmd_in(&bad, &["check"]);
    assert!(!ok);
    assert!(
        stderr.contains("unsupported build opt"),
        "unexpected error: {}",
        stderr
    );
}

#[test]
fn test_runner_discovers_filters_reports_failures_and_checks_signatures() {
    let base = workdir("test_runner");
    let proj = base.join("testproj");
    write_file(
        &proj.join("ram.toml"),
        "[package]\nname = \"testproj\"\nversion = \"0.1.0\"\n",
    );
    write_file(&proj.join("src/main.ram"), "kriya main() {}\n");
    write_file(
        &proj.join("tests/pass_test.ram"),
        r#"kriya test_ok_assert() {
    pratijna(2 + 2 == 4)
    samata_pariksha("ra" + "ma", "rama")
    samata_pariksha(3, 3, "three equals three")
    assert_eq("a", "a")
}
kriya test_ok_result() -> Result<purnanka, vakya> {
    phala Result.Ok(0)
}
kriya helper() -> purnanka { phala 1 }

rachana Bindu { x: purnanka, y: purnanka }
anushthana Eq for Bindu {
    kriya eq(self, other: Bindu) -> tarka { phala self.x == other.x && self.y == other.y }
}
kriya test_custom_eq() {
    samata_pariksha(Bindu { x: 1, y: 2 }, Bindu { x: 1, y: 2 })
}
"#,
    );
    write_file(
        &proj.join("tests/nested/fail_test.ram"),
        r#"kriya test_bad_result() -> Result<purnanka, vakya> {
    phala Result.Err("bad result message")
}
kriya test_bad_assert() {
    samata_pariksha(2 + 2, 5, "math broke")
}
kriya test_bad_bool() {
    pratijna(false, "bool broke")
}
"#,
    );

    if find_cc().is_some() {
        let (ok, stdout, stderr) = cmd_in(&proj, &["test"]);
        assert!(!ok, "failing tests should exit nonzero");
        assert!(
            stdout.contains("test tests/pass_test.ram::test_ok_assert ... ok"),
            "{}",
            stdout
        );
        assert!(
            stdout.contains("test tests/pass_test.ram::test_ok_result ... ok"),
            "{}",
            stdout
        );
        assert!(
            stdout.contains("test tests/pass_test.ram::test_custom_eq ... ok"),
            "{}",
            stdout
        );
        assert!(
            stdout.contains("test tests/nested/fail_test.ram::test_bad_assert ... FAILED"),
            "{}",
            stdout
        );
        assert!(stdout.contains("3 passed; 3 failed"), "{}", stdout);
        assert!(stdout.contains("math broke"), "{}", stdout);
        assert!(stdout.contains("left:  4"), "{}", stdout);
        assert!(stdout.contains("right: 5"), "{}", stdout);
        assert!(stdout.contains("bad result message"), "{}", stdout);
        assert!(stdout.contains("bool broke"), "{}", stdout);
        assert!(stdout.contains("(interpreter)"), "{}", stdout);
        assert!(stdout.contains("(native)"), "{}", stdout);
        assert!(
            stderr.is_empty(),
            "test failures should be reported on stdout: {}",
            stderr
        );

        let (ok, stdout, stderr) = cmd_in(&proj, &["test", "--filter", "pass_test"]);
        assert!(ok, "filtered passing tests failed: {}\n{}", stdout, stderr);
        assert!(stdout.contains("running 3 tests across 1 file"));
        assert!(stdout.contains("3 passed; 0 failed"));
        assert!(!stdout.contains("fail_test"));

        let (ok, stdout, _) = cmd_in(&proj, &["test", "--interp", "--filter", "pass_test"]);
        assert!(ok);
        assert!(stdout.contains("(interpreter)"));
        assert!(!stdout.contains("native"));

        let (ok, stdout, _) = cmd_in(&proj, &["test", "--native", "--filter", "pass_test"]);
        assert!(ok);
        assert!(stdout.contains("(native)"));
        assert!(!stdout.contains("interpreter"));
    } else {
        let (ok, stdout, stderr) = cmd_in(&proj, &["test", "--interp"]);
        assert!(!ok);
        assert!(
            stdout.contains("3 passed; 3 failed"),
            "{}\n{}",
            stdout,
            stderr
        );
    }

    // A filter that selects nothing is an error, not a silent pass.
    let (ok, _, stderr) = cmd_in(&proj, &["test", "--interp", "--filter", "no_such_test"]);
    assert!(!ok);
    assert!(stderr.contains("no tests matched filter"), "{}", stderr);

    // Invalid test signatures are diagnosed clearly.
    let bad = base.join("bad_test_proj");
    write_file(
        &bad.join("ram.toml"),
        "[package]\nname = \"bad_test_proj\"\nversion = \"0.1.0\"\n",
    );
    write_file(&bad.join("src/main.ram"), "kriya main() {}\n");
    write_file(
        &bad.join("tests/bad_test.ram"),
        "kriya test_with_param(x: purnanka) { pratijna(x == x) }\n",
    );
    let (ok, _, stderr) = cmd_in(&bad, &["test", "--interp"]);
    assert!(!ok);
    assert!(stderr.contains("must take no parameters"), "{}", stderr);
    write_file(
        &bad.join("tests/bad_test.ram"),
        "kriya test_bad_ret() -> purnanka { phala 1 }\n",
    );
    let (ok, _, stderr) = cmd_in(&bad, &["test", "--interp"]);
    assert!(!ok);
    assert!(
        stderr.contains("must return Unit or Result<_, Str>"),
        "{}",
        stderr
    );
}

#[test]
fn project_build_options_cache_invalidation_and_keep_c() {
    if find_cc().is_none() {
        eprintln!("note: skipping project build options test (no C compiler found)");
        return;
    }
    let base = workdir("build_opts");
    let proj = base.join("optproj");
    write_file(
        &proj.join("ram.toml"),
        "[package]\nname = \"optproj\"\nversion = \"0.1.0\"\n\n[build]\nopt = \"O0\"\nkeep_c = true\n",
    );
    write_file(&proj.join("src/main.ram"), "likh_pankti(1)\n");

    let (ok, stdout, stderr) = cmd_in(&proj, &["build"]);
    assert!(ok, "build failed: {}\n{}", stdout, stderr);
    assert!(!stdout.contains("(cached)"));
    let exe = proj.join("target/optproj");
    let c_path = exe.with_extension("c");
    assert!(c_path.is_file(), "keep_c=true should keep generated C");
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n");

    // Second build is served from the cache, and keep_c still writes C.
    fs::remove_file(&c_path).unwrap();
    let (ok, stdout, stderr) = cmd_in(&proj, &["build"]);
    assert!(ok, "cached build failed: {}", stderr);
    assert!(stdout.contains("(cached)"), "{}", stdout);
    assert!(
        c_path.is_file(),
        "cached build with keep_c should still write C"
    );

    // Changing a source invalidates the cache and changes the binary.
    write_file(&proj.join("src/main.ram"), "likh_pankti(2)\n");
    let (ok, stdout, stderr) = cmd_in(&proj, &["build"]);
    assert!(ok, "rebuilt build failed: {}", stderr);
    assert!(
        !stdout.contains("(cached)"),
        "source change should bust cache: {}",
        stdout
    );
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "2\n");

    // Explicit output and --keep-c still work in project mode.
    let custom = base.join("custom_out");
    let (ok, stdout, stderr) = cmd_in(
        &proj,
        &["build", "-o", custom.to_str().unwrap(), "--keep-c"],
    );
    assert!(ok, "project build -o failed: {}", stderr);
    assert!(stdout.contains("built src/main.ram ->"));
    assert!(custom.is_file());
    assert!(custom.with_extension("c").is_file());
    let out = Command::new(&custom).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "2\n");
}
