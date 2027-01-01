use crate::common::*;
use std::io::Write;

#[test]
fn repl_evaluates_english_and_sanskrit_with_persistent_state() {
    let mut child = Command::new(ram())
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(
                b"\
kriya dviguna(n: purnanka) -> purnanka {
    phala n * 2
}
dhruva x = 6
dviguna(x)
let y = x + 4
y * 2
:env
:quit
",
            )
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("12\n"), "stdout: {stdout}");
    assert!(stdout.contains("20\n"), "stdout: {stdout}");
    assert!(stdout.contains("functions: dviguna"), "stdout: {stdout}");
}

#[test]
fn repl_rejects_extra_arguments() {
    let out = Command::new(ram())
        .arg("repl")
        .arg("extra")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage: ram repl"));
}
