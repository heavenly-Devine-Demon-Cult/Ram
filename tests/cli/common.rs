//! End-to-end tests for the `ram` CLI: interpreter, static checking and the
//! native C backend. Every feature claimed in the README is exercised here.

pub(crate) use std::fs;
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::process::{Command, Stdio};

pub(crate) fn ram() -> &'static str {
    env!("CARGO_BIN_EXE_ram")
}

pub(crate) fn workdir(name: &str) -> PathBuf {
    let mut d = std::env::temp_dir();
    d.push(format!("ram_cli_{}_{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

pub(crate) fn run_file(file: &Path) -> (bool, String, String) {
    let out = Command::new(ram()).arg("run").arg(file).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

pub(crate) fn run_src(name: &str, src: &str) -> (bool, String, String) {
    let dir = workdir(name);
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    run_file(&file)
}

pub(crate) fn check_file(file: &Path) -> (bool, String, String) {
    let out = Command::new(ram()).arg("check").arg(file).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

pub(crate) fn check_src(name: &str, src: &str) -> (bool, String, String) {
    let dir = workdir(name);
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    check_file(&file)
}

pub(crate) fn find_cc() -> Option<&'static str> {
    for cc in ["clang", "gcc", "cc"] {
        let ok = Command::new(cc)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Some(cc);
        }
    }
    None
}

/// Compile a RAM file natively with `ram build` and execute the binary.
/// Returns None when no C compiler is available on this machine.
pub(crate) fn build_and_run(name: &str, file: &Path) -> Option<(bool, String, String)> {
    if find_cc().is_none() {
        eprintln!(
            "note: skipping native test `{}` (no C compiler found)",
            name
        );
        return None;
    }
    let dir = workdir(&format!("build_{}", name));
    let exe = dir.join("prog");
    let out = Command::new(ram())
        .arg("build")
        .arg(file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram build failed for {}:\nstdout: {}\nstderr: {}",
        name,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    Some((
        run.status.success(),
        String::from_utf8_lossy(&run.stdout).to_string(),
        String::from_utf8_lossy(&run.stderr).to_string(),
    ))
}

pub(crate) fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name)
}

pub(crate) const FIB_OUT: &str = "0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n";

pub(crate) fn build_and_run_src(name: &str, src: &str) -> Option<(bool, String, String)> {
    let dir = workdir(&format!("bsrc_{}", name));
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    build_and_run(name, &file)
}


pub(crate) fn run_io(mut cmd: Command, input: Option<&str>) -> (Option<i32>, String, String) {
    use std::io::Write;
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    if let Some(inp) = input {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(inp.as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

pub(crate) fn build_exe(name: &str, file: &Path) -> Option<PathBuf> {
    if find_cc().is_none() {
        eprintln!(
            "note: skipping native test `{}` (no C compiler found)",
            name
        );
        return None;
    }
    let dir = workdir(&format!("exe_{}", name));
    let exe = dir.join("prog");
    let out = Command::new(ram())
        .arg("build")
        .arg(file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram build failed for {}:\nstdout: {}\nstderr: {}",
        name,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Some(exe)
}

