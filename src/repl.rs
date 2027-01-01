//! Interactive REPL for RAM (`ram repl`).
//!
//! Backed by `interp::ReplSession`: declarations accumulate across lines
//! (redefinitions replace the previous item), variables persist in the top-level
//! scope, and errors roll back cleanly without ending the session.

use std::io::{self, BufRead, IsTerminal, Write};

use crate::{interp, loader};

fn bracket_balance(src: &str) -> i32 {
    let mut depth: i32 = 0;
    let mut chars = src.chars().peekable();
    let mut in_str = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while let Some(c) = chars.next() {
        if in_line_comment {
            if c == '\n' {
                in_line_comment = false;
            }
            continue;
        }
        if in_block_comment {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block_comment = false;
            }
            continue;
        }
        if in_str {
            if c == '\\' {
                chars.next();
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '/' if chars.peek() == Some(&'/') => {
                chars.next();
                in_line_comment = true;
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                in_block_comment = true;
            }
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn print_help<W: Write>(out: &mut W) -> io::Result<()> {
    writeln!(out, "RAM REPL commands:")?;
    writeln!(out, "  :help, :h     Show this help")?;
    writeln!(out, "  :env          List defined variables and functions")?;
    writeln!(out, "  :reset        Clear all variables and declarations")?;
    writeln!(out, "  :quit, :q     Exit the REPL")?;
    writeln!(out, "Unclosed brackets ({{}}, (), []) continue onto the next line.")
}

fn print_env<W: Write>(session: &interp::ReplSession, out: &mut W) -> io::Result<()> {
    let fns = session.fn_names();
    let vars = session.var_summaries();
    if fns.is_empty() && vars.is_empty() {
        return writeln!(out, "(empty)");
    }
    if !fns.is_empty() {
        writeln!(out, "functions: {}", fns.join(", "))?;
    }
    if !vars.is_empty() {
        writeln!(out, "variables:")?;
        for (name, ty, mutable) in vars {
            let mut_tag = if mutable { "mut " } else { "" };
            writeln!(out, "  {mut_tag}{name}: {ty}")?;
        }
    }
    Ok(())
}

/// Evaluate a stream of REPL input lines. Split out from `run()` so unit tests
/// can drive the REPL in memory.
pub fn run_with_io<R: BufRead, W: Write, E: Write>(
    reader: &mut R,
    out: &mut W,
    err: &mut E,
    interactive: bool,
) -> i32 {
    let mut session = interp::ReplSession::new();
    let mut buffer = String::new();
    let mut line = String::new();

    if interactive {
        let _ = writeln!(
            out,
            "RAM {} REPL — type :help for commands, :quit to exit",
            env!("CARGO_PKG_VERSION")
        );
        let _ = out.flush();
    }

    loop {
        if interactive {
            let prompt = if buffer.is_empty() { "ram> " } else { "...  " };
            let _ = write!(out, "{}", prompt);
            let _ = out.flush();
        }

        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => {
                if !buffer.trim().is_empty() {
                    if let Err(msg) = eval_chunk(&mut session, &buffer, out) {
                        let _ = writeln!(err, "error: {}", loader::humanize_error(&msg));
                    }
                }
                break;
            }
            Ok(_) => {}
            Err(e) => {
                let _ = writeln!(err, "error: failed to read input: {}", e);
                return 1;
            }
        }

        if buffer.is_empty() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match trimmed {
                ":quit" | ":q" | ":exit" => break,
                ":help" | ":h" => {
                    let _ = print_help(out);
                    let _ = out.flush();
                    continue;
                }
                ":reset" => {
                    session.reset();
                    let _ = writeln!(out, "(session reset)");
                    let _ = out.flush();
                    continue;
                }
                ":env" => {
                    let _ = print_env(&session, out);
                    let _ = out.flush();
                    continue;
                }
                other if other.starts_with(':') => {
                    let _ = writeln!(err, "error: unknown REPL command `{other}` (try :help)");
                    let _ = err.flush();
                    continue;
                }
                _ => {}
            }
        }

        buffer.push_str(&line);
        if bracket_balance(&buffer) > 0 {
            continue;
        }

        let chunk = std::mem::take(&mut buffer);
        if let Err(msg) = eval_chunk(&mut session, &chunk, out) {
            let _ = writeln!(err, "error: {}", loader::humanize_error(&msg));
            let _ = err.flush();
        } else {
            let _ = out.flush();
        }
    }
    0
}

fn eval_chunk<W: Write>(
    session: &mut interp::ReplSession,
    src: &str,
    out: &mut W,
) -> Result<(), String> {
    let virtual_path = std::env::current_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join("__repl__.ram");
    let display = virtual_path.to_string_lossy().to_string();
    let stmts = loader::load_program_with_source(&display, src, None, None)?;
    if let Some(val) = session.eval(&stmts)? {
        let _ = writeln!(out, "{}", val.display());
    }
    Ok(())
}

/// Run the interactive `ram repl` command on stdio.
pub fn run() -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let stderr = io::stderr();
    let interactive = stdin.is_terminal() && stdout.is_terminal();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    run_with_io(&mut reader, &mut out, &mut err, interactive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_balance_ignores_strings_and_comments() {
        assert_eq!(bracket_balance("let x = \"{(\""), 0);
        assert_eq!(bracket_balance("fn f() { // }\n"), 1);
        assert_eq!(bracket_balance("fn f() {\n  return 1\n}"), 0);
    }

    #[test]
    fn repl_persists_state_and_recovers_from_errors() {
        let input = "\
let x = 10
fn double(n: Int) -> Int {
    return n * 2
}
double(x)
undefined_var
x + 5
:env
:reset
:env
:quit
";
        let mut reader = io::Cursor::new(input.as_bytes());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with_io(&mut reader, &mut out, &mut err, false);
        assert_eq!(code, 0);
        let stdout = String::from_utf8(out).unwrap();
        let stderr = String::from_utf8(err).unwrap();
        assert!(stdout.contains("20\n"), "stdout: {stdout}");
        assert!(stdout.contains("15\n"), "stdout: {stdout}");
        assert!(stdout.contains("functions: double"), "stdout: {stdout}");
        assert!(stdout.contains("(session reset)"), "stdout: {stdout}");
        assert!(stderr.contains("error:"), "stderr: {stderr}");
    }
}
