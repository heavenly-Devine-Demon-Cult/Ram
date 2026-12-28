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

fn host_triple() -> String {
    let out = Command::new(ram()).arg("targets").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|line| line.strip_prefix("host: ").map(|s| s.trim().to_string()))
        .expect("ram targets prints a host triple")
}

fn write_project(dir: &Path, manifest_extra: &str, main_src: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("ram.toml"),
        format!(
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\n{}",
            manifest_extra
        ),
    )
    .unwrap();
    fs::write(dir.join("src").join("main.ram"), main_src).unwrap();
}

#[test]
fn targets_lists_profiles_and_emit_c_selects_platform_runtime_layer() {
    let out = Command::new(ram()).arg("targets").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("host: "));
    for triple in [
        "x86_64-unknown-linux-gnu",
        "x86_64-pc-windows-gnu",
        "aarch64-linux-android",
        "x86_64-linux-android",
        "aarch64-apple-ios",
        "aarch64-apple-ios-sim",
    ] {
        assert!(
            text.contains(triple),
            "ram targets missing {triple}:\n{text}"
        );
    }

    let fib = example("fib.ram");
    let posix = Command::new(ram())
        .args(["emit-c", "--target", "x86_64-unknown-linux-gnu"])
        .arg(&fib)
        .output()
        .unwrap();
    assert!(
        posix.status.success(),
        "{}",
        String::from_utf8_lossy(&posix.stderr)
    );
    let posix_c = String::from_utf8_lossy(&posix.stdout);
    assert!(posix_c.contains("RAM portable runtime core"));
    assert!(posix_c.contains("RAM platform runtime: POSIX"));
    assert!(!posix_c.contains("RAM platform runtime: Windows"));
    assert!(posix_c.contains("#include <pthread.h>"));

    let windows = Command::new(ram())
        .args(["emit-c", "--target", "x86_64-pc-windows-gnu"])
        .arg(&fib)
        .output()
        .unwrap();
    assert!(
        windows.status.success(),
        "{}",
        String::from_utf8_lossy(&windows.stderr)
    );
    let win_c = String::from_utf8_lossy(&windows.stdout);
    assert!(win_c.contains("RAM portable runtime core"));
    assert!(win_c.contains("RAM platform runtime: Windows"));
    assert!(!win_c.contains("RAM platform runtime: POSIX"));
    assert!(win_c.contains("#include <windows.h>"));
    assert!(!win_c.contains("#include <pthread.h>"));

    for ios_triple in ["aarch64-apple-ios", "aarch64-apple-ios-sim"] {
        let ios = Command::new(ram())
            .args(["emit-c", "--target", ios_triple])
            .arg(&fib)
            .output()
            .unwrap();
        assert!(
            ios.status.success(),
            "{}",
            String::from_utf8_lossy(&ios.stderr)
        );
        let ios_c = String::from_utf8_lossy(&ios.stdout);
        assert!(ios_c.contains("RAM portable runtime core"));
        assert!(ios_c.contains("RAM platform runtime: POSIX"));
        assert!(!ios_c.contains("RAM platform runtime: Windows"));
    }

    let bad = Command::new(ram())
        .args(["emit-c", "--target", "bogus-target"])
        .arg(&fib)
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unsupported target"));
}

#[test]
fn host_target_build_uses_target_output_dir_and_cache() {
    if find_cc().is_none() {
        eprintln!("note: skipping host target build test (no C compiler found)");
        return;
    }
    let dir = workdir("target_host_build");
    write_project(&dir, "", "likh_pankti(\"target ok\")\n");
    let (ok, _, err) = cmd_in(&dir, &["build"]);
    assert!(ok, "default build failed: {err}");
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    let default_bin = dir.join("target").join(format!("demo{suffix}"));
    assert!(default_bin.is_file());
    let run = Command::new(&default_bin).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "target ok\n"
    );

    let (ok, stdout, err) = cmd_in(&dir, &["build"]);
    assert!(ok, "cached build failed: {err}");
    assert!(stdout.contains("(cached)"), "stdout: {stdout}");

    let host = host_triple();
    let (ok, stdout, err) = cmd_in(&dir, &["build", "--target", &host]);
    assert!(ok, "explicit host-target build failed: {err}");
    assert!(
        stdout.contains(&format!("[target {host}]")),
        "stdout: {stdout}"
    );
    let target_bin = dir.join("target").join(&host).join(format!("demo{suffix}"));
    assert!(target_bin.is_file(), "missing {}", target_bin.display());
    let run = Command::new(&target_bin).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "target ok\n"
    );
    let (ok, stdout, err) = cmd_in(&dir, &["build", "--target", &host]);
    assert!(ok, "cached explicit target build failed: {err}");
    assert!(stdout.contains("(cached)"), "stdout: {stdout}");
}

#[test]
fn missing_cross_toolchains_report_clear_target_diagnostics() {
    let fib = example("fib.ram");
    let out_dir = workdir("target_errors");
    let out_exe = out_dir.join("fib_win");

    let bad_target = Command::new(ram())
        .args(["build", "--target", "not-a-target"])
        .arg(&fib)
        .arg("-o")
        .arg(&out_exe)
        .output()
        .unwrap();
    assert!(!bad_target.status.success());
    let err = String::from_utf8_lossy(&bad_target.stderr);
    assert!(err.contains("unsupported target"), "stderr: {err}");
    assert!(err.contains("x86_64-pc-windows-gnu"), "stderr: {err}");

    let win = Command::new(ram())
        .args(["build", "--target", "x86_64-pc-windows-gnu"])
        .arg(&fib)
        .arg("-o")
        .arg(&out_exe)
        .env("CC_X86_64_PC_WINDOWS_GNU", "/nonexistent/ram-mingw-cc")
        .output()
        .unwrap();
    assert!(!win.status.success());
    let err = String::from_utf8_lossy(&win.stderr);
    assert!(
        err.contains("cannot build for x86_64-pc-windows-gnu"),
        "stderr: {err}"
    );
    assert!(err.contains("CC_X86_64_PC_WINDOWS_GNU"), "stderr: {err}");
    let kept_c = out_exe.with_extension("c");
    assert!(kept_c.is_file(), "missing kept C file {}", kept_c.display());
    let kept = fs::read_to_string(&kept_c).unwrap();
    assert!(kept.contains("RAM platform runtime: Windows"));
    assert!(!kept.contains("RAM platform runtime: POSIX"));

    let host = host_triple();
    let android_target = if host == "x86_64-linux-android" {
        "aarch64-linux-android"
    } else {
        "x86_64-linux-android"
    };
    let android = Command::new(ram())
        .args(["build", "--target", android_target])
        .arg(&fib)
        .arg("-o")
        .arg(out_dir.join("fib_android"))
        .env_remove("ANDROID_NDK_HOME")
        .env_remove("ANDROID_NDK_ROOT")
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("CC_X86_64_LINUX_ANDROID")
        .env_remove("CC_AARCH64_LINUX_ANDROID")
        .env_remove("TARGET_CC")
        .output()
        .unwrap();
    assert!(!android.status.success());
    let err = String::from_utf8_lossy(&android.stderr);
    assert!(err.contains("Android NDK"), "stderr: {err}");
    assert!(err.contains("ANDROID_NDK_HOME"), "stderr: {err}");
    assert!(err.contains(android_target), "stderr: {err}");

    if !cfg!(target_os = "macos") {
        let ios = Command::new(ram())
            .args(["build", "--target", "aarch64-apple-ios-sim"])
            .arg(&fib)
            .arg("-o")
            .arg(out_dir.join("fib_ios"))
            .env_remove("IOS_CC")
            .env_remove("IOS_SDK")
            .env_remove("CC_AARCH64_APPLE_IOS_SIM")
            .env_remove("TARGET_CC")
            .output()
            .unwrap();
        assert!(!ios.status.success());
        let err = String::from_utf8_lossy(&ios.stderr);
        assert!(err.contains("aarch64-apple-ios-sim"), "stderr: {err}");
        assert!(
            err.contains("iOS") && (err.contains("macOS") || err.contains("xcrun")),
            "stderr: {err}"
        );
    }
}

#[test]
fn app_metadata_is_backward_compatible_and_validated() {
    let base = workdir("app_metadata");
    let plain = base.join("plain");
    write_project(&plain, "", "likh_pankti(\"plain\")\n");
    let (ok, stdout, err) = cmd_in(&plain, &["metadata"]);
    assert!(ok, "metadata failed: {err}");
    assert!(stdout.contains("name = demo"));
    assert!(stdout.contains("version = 0.1.0"));
    assert!(stdout.contains("id = org.ram.demo"));
    assert!(stdout.contains("display_name = demo"));

    let rich = base.join("rich");
    write_project(
        &rich,
        "\n[app]\nid = \"org.example.namaste\"\ndisplay_name = \"Namaste Studio\"\nicon = \"assets/icon.png\"\nassets = [\"assets/logo.txt\", \"data/names.txt\"]\n",
        "likh_pankti(\"rich\")\n",
    );
    let (ok, stdout, err) = cmd_in(&rich, &["metadata"]);
    assert!(ok, "rich metadata failed: {err}");
    assert!(stdout.contains("id = org.example.namaste"));
    assert!(stdout.contains("display_name = Namaste Studio"));
    assert!(stdout.contains("icon = assets/icon.png"));
    assert!(stdout.contains("assets = assets/logo.txt,data/names.txt"));
    let (ok, stdout, err) = cmd_in(&rich, &["run"]);
    assert!(ok, "run with [app] failed: {err}");
    assert_eq!(stdout.replace("\r\n", "\n"), "rich\n");
    let (ok, _, err) = cmd_in(&rich, &["check"]);
    assert!(ok, "check with [app] failed: {err}");

    let invalid = base.join("invalid");
    write_project(
        &invalid,
        "\n[app]\nid = \"Bad Id\"\n",
        "likh_pankti(\"x\")\n",
    );
    let (ok, _, err) = cmd_in(&invalid, &["check"]);
    assert!(!ok);
    assert!(err.contains("invalid [app] id"), "stderr: {err}");

    let unknown = base.join("unknown");
    write_project(
        &unknown,
        "\n[app]\nicon_color = \"red\"\n",
        "likh_pankti(\"x\")\n",
    );
    let (ok, _, err) = cmd_in(&unknown, &["check"]);
    assert!(!ok);
    assert!(err.contains("unknown [app] key"), "stderr: {err}");
}
