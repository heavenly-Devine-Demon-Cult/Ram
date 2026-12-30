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

fn rich_project(dir: &Path) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("assets/images")).unwrap();
    fs::create_dir_all(dir.join("data")).unwrap();
    fs::write(
        dir.join("ram.toml"),
        "[package]\nname = \"demo\"\nversion = \"1.2.3\"\n\n[app]\nid = \"org.example.demo\"\ndisplay_name = \"Demo & Studio\"\nicon = \"assets/icon.png\"\nassets = [\"assets/logo.txt\", \"assets/images\", \"data/names.txt\"]\n\n[dependencies]\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.ram"), "likh_pankti(\"packaged ok\")\n").unwrap();
    fs::write(dir.join("assets/icon.png"), b"fake-png\n").unwrap();
    fs::write(dir.join("assets/logo.txt"), "logo\n").unwrap();
    fs::write(dir.join("assets/images/mark.txt"), "mark\n").unwrap();
    fs::write(dir.join("data/names.txt"), "rama\n").unwrap();
}

#[test]
fn package_dry_run_generates_all_platform_manifests_and_assets() {
    let dir = workdir("package_dry_run");
    rich_project(&dir);

    let cases = [
        (
            "x86_64-unknown-linux-gnu",
            "target/x86_64-unknown-linux-gnu/demo-1.2.3-linux-x86_64",
        ),
        (
            "x86_64-pc-windows-gnu",
            "target/x86_64-pc-windows-gnu/demo-1.2.3-windows-x86_64",
        ),
        (
            "aarch64-linux-android",
            "target/aarch64-linux-android/demo-1.2.3-android-aarch64",
        ),
        (
            "aarch64-apple-ios",
            "target/aarch64-apple-ios/demo-1.2.3-ios-arm64.app",
        ),
    ];
    for (triple, rel_stage) in cases {
        let (ok, stdout, err) = cmd_in(
            &dir,
            &["package", "--target", triple, "--release", "--dry-run"],
        );
        assert!(ok, "dry-run package failed for {triple}: {err}");
        assert!(
            stdout.contains("dry-run package stage ->"),
            "stdout: {stdout}"
        );
        assert!(stdout.contains("dry-run:"), "stdout: {stdout}");
        let stage = dir.join(rel_stage);
        assert!(stage.is_dir(), "missing stage {}", stage.display());
        let meta = fs::read_to_string(stage.join("ram-app.json")).unwrap();
        assert!(meta.contains("\"package\": \"demo\""), "{meta}");
        assert!(meta.contains("\"version\": \"1.2.3\""), "{meta}");
        assert!(meta.contains("\"id\": \"org.example.demo\""), "{meta}");
        assert!(meta.contains("\"release\": true"), "{meta}");
        assert!(
            meta.contains(&format!("\"target\": \"{triple}\"")),
            "{meta}"
        );
        for asset in [
            "assets/logo.txt",
            "assets/images/mark.txt",
            "assets/data/names.txt",
        ] {
            assert!(
                stage.join(asset).is_file(),
                "missing asset {} for {triple}",
                stage.join(asset).display()
            );
        }
    }

    let linux = dir.join(cases[0].1);
    let desktop = fs::read_to_string(linux.join("share/applications/demo.desktop")).unwrap();
    assert!(desktop.contains("Name=Demo & Studio"), "{desktop}");
    assert!(desktop.contains("Exec=demo"), "{desktop}");
    assert!(desktop.contains("Icon=demo"), "{desktop}");
    assert!(
        desktop.contains("X-RAM-AppId=org.example.demo"),
        "{desktop}"
    );
    assert!(linux.join("share/icons/demo.png").is_file());

    let windows = dir.join(cases[1].1);
    let manifest = fs::read_to_string(windows.join("demo.manifest")).unwrap();
    assert!(manifest.contains("assemblyIdentity"), "{manifest}");
    assert!(manifest.contains("org.example.demo"), "{manifest}");
    assert!(manifest.contains("Demo &amp; Studio"), "{manifest}");
    assert!(manifest.contains("version=\"1.2.3.0\""), "{manifest}");
    assert!(windows.join("icons/demo.png").is_file());

    let android = dir.join(cases[2].1);
    let manifest = fs::read_to_string(android.join("AndroidManifest.xml")).unwrap();
    assert!(
        manifest.contains("package=\"org.example.demo\""),
        "{manifest}"
    );
    assert!(
        manifest.contains("android.app.NativeActivity"),
        "{manifest}"
    );
    assert!(
        manifest.contains("android:value=\"ram_demo\""),
        "{manifest}"
    );
    assert!(manifest.contains("android:hasCode=\"false\""), "{manifest}");
    assert!(manifest.contains("Demo &amp; Studio"), "{manifest}");
    assert!(android.join("assets/icon.png").is_file());
    assert!(android.join("assets/ram-app.json").is_file());
    assert!(!android.join("lib/arm64-v8a/libram_demo.so").exists());

    let ios = dir.join(cases[3].1);
    let plist = fs::read_to_string(ios.join("Info.plist")).unwrap();
    assert!(plist.contains("<key>CFBundleIdentifier</key>"), "{plist}");
    assert!(
        plist.contains("<string>org.example.demo</string>"),
        "{plist}"
    );
    assert!(plist.contains("<string>demo</string>"), "{plist}");
    assert!(plist.contains("<string>AppIcon.png</string>"), "{plist}");
    assert!(plist.contains("Demo &amp; Studio"), "{plist}");
    assert!(ios.join("AppIcon.png").is_file());

    let (ok, stdout, err) = cmd_in(
        &dir,
        &[
            "build",
            "--package",
            "--dry-run",
            "--target",
            "aarch64-apple-ios",
        ],
    );
    assert!(ok, "build --package alias failed: {err}");
    assert!(stdout.contains("dry-run package stage ->"), "{stdout}");
}

#[test]
fn package_validates_resources_and_reports_toolchain_errors() {
    let dir = workdir("package_errors");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("ram.toml"),
        "[package]\nname = \"bad\"\nversion = \"0.1.0\"\n\n[app]\nicon = \"../outside.png\"\n\n[dependencies]\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.ram"), "likh_pankti(\"x\")\n").unwrap();
    let (ok, _, err) = cmd_in(
        &dir,
        &[
            "package",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--dry-run",
        ],
    );
    assert!(!ok);
    assert!(err.contains("[app] icon"), "stderr: {err}");
    assert!(err.contains(".."), "stderr: {err}");

    let dir2 = workdir("package_missing_asset");
    fs::create_dir_all(dir2.join("src")).unwrap();
    fs::write(
        dir2.join("ram.toml"),
        "[package]\nname = \"bad2\"\nversion = \"0.1.0\"\n\n[app]\nassets = [\"assets/missing.txt\"]\n\n[dependencies]\n",
    )
    .unwrap();
    fs::write(dir2.join("src/main.ram"), "likh_pankti(\"x\")\n").unwrap();
    let (ok, _, err) = cmd_in(
        &dir2,
        &["package", "--target", "aarch64-linux-android", "--dry-run"],
    );
    assert!(!ok);
    assert!(err.contains("cannot read [app] asset"), "stderr: {err}");
    assert!(err.contains("assets/missing.txt"), "stderr: {err}");

    let (ok, _, err) = cmd_in(
        &dir2,
        &["package", "--target", "aarch64-apple-darwin", "--dry-run"],
    );
    assert!(!ok);
    assert!(
        err.contains("packaging for `aarch64-apple-darwin`"),
        "stderr: {err}"
    );

    let dir3 = workdir("package_toolchain_diag");
    fs::create_dir_all(dir3.join("src")).unwrap();
    fs::write(
        dir3.join("ram.toml"),
        "[package]\nname = \"diag\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
    )
    .unwrap();
    fs::write(dir3.join("src/main.ram"), "likh_pankti(\"x\")\n").unwrap();
    let (ok, stdout, err) = cmd_in(&dir3, &["package", "--target", "aarch64-linux-android"]);
    if !ok {
        let android_tools = err.contains("aapt2")
            || err.contains("android.jar")
            || err.contains("Android NDK")
            || err.contains("C compiler");
        assert!(android_tools, "expected toolchain diagnostic, got: {err}");
    } else {
        assert!(
            stdout.contains("packaged aarch64-linux-android ->"),
            "{stdout}"
        );
    }

    let dir4 = workdir("package_android_id");
    fs::create_dir_all(dir4.join("src")).unwrap();
    fs::write(
        dir4.join("ram.toml"),
        "[package]\nname = \"my-demo\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
    )
    .unwrap();
    fs::write(dir4.join("src/main.ram"), "likh_pankti(\"x\")\n").unwrap();
    let (ok, _, err) = cmd_in(
        &dir4,
        &["package", "--target", "aarch64-linux-android", "--dry-run"],
    );
    assert!(ok, "Android dry-run failed: {err}");
    let manifest = fs::read_to_string(
        dir4.join("target/aarch64-linux-android/my-demo-0.1.0-android-aarch64/AndroidManifest.xml"),
    )
    .unwrap();
    assert!(
        manifest.contains("package=\"org.ram.my_demo\""),
        "{manifest}"
    );
}

#[test]
fn package_host_bundle_builds_and_runs() {
    if find_cc().is_none() {
        eprintln!("note: skipping host packaging test (no C compiler found)");
        return;
    }
    let host = host_triple();
    let (family, arch, exe_rel) = match host.as_str() {
        "x86_64-unknown-linux-gnu" => ("linux", "x86_64", "bin/demo"),
        "aarch64-unknown-linux-gnu" => ("linux", "aarch64", "bin/demo"),
        "x86_64-pc-windows-gnu" => ("windows", "x86_64", "demo.exe"),
        _ => {
            eprintln!("note: skipping host package build on {host} (Android/macOS host packaging is covered by platform CI or dry-run tests)");
            return;
        }
    };
    let dir = workdir("package_host");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("ram.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.ram"), "likh_pankti(\"packaged ok\")\n").unwrap();
    let (ok, stdout, err) = cmd_in(&dir, &["package", "--target", &host, "--release"]);
    assert!(ok, "host package failed: {err}");
    assert!(stdout.contains(&format!("packaged {host} ->")), "{stdout}");
    let stem = format!("demo-0.1.0-{family}-{arch}");
    let stage = dir.join("target").join(&host).join(&stem);
    let archive = dir.join("target").join(&host).join(format!("{stem}.zip"));
    assert!(
        stage.join(exe_rel).is_file(),
        "missing {}",
        stage.join(exe_rel).display()
    );
    assert!(stage.join("ram-app.json").is_file());
    let zip = fs::read(&archive).unwrap();
    assert!(zip.len() > 100);
    assert_eq!(&zip[0..4], b"PK\x03\x04");
    let run = Command::new(stage.join(exe_rel)).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "packaged ok\n"
    );

    let (ok, stdout, err) = cmd_in(
        &dir,
        &["build", "--package", "--target", &host, "--release"],
    );
    assert!(ok, "build --package alias failed: {err}");
    assert!(stdout.contains(&format!("packaged {host} ->")), "{stdout}");
}
