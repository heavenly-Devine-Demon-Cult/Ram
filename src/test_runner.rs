//! Project test discovery and dual-mode runner (`ram test`).
//!
//! Tests live in `tests/**/*.ram` and are top-level functions whose names
//! start with `test_`, take no parameters and return either Unit or
//! `Result<T, Str>` (Ok passes, Err reports the message). Each test runs in a
//! fresh interpreter and, unless disabled, in a separate native process built
//! from a generated argv-dispatch harness.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ast::{Stmt, Type};
use crate::codegen;
use crate::interp;
use crate::loader;
use crate::project::{self, Project};

pub struct TestOptions {
    pub filter: Option<String>,
    pub interp: bool,
    pub native: bool,
}

struct TestFile {
    display: String,
    prog: Vec<Stmt>,
    tests: Vec<TestCase>,
}

struct TestCase {
    name: String,
}

struct PendingTest {
    id: String,
    interp_result: Option<Result<(), String>>,
    native_result: Option<Result<(), String>>,
}

fn discover(project: &Project, opts: &TestOptions) -> Result<Vec<TestFile>, String> {
    let tests_dir = project.root.join("tests");
    let files = project::collect_ram_files(&tests_dir);
    if files.is_empty() {
        return Err(format!(
            "no tests found: create `{}` with top-level `fn test_*()` functions",
            tests_dir.display()
        ));
    }
    let mut found = Vec::new();
    let mut total_selected = 0usize;
    for path in files {
        let display = path
            .strip_prefix(&project.root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let path_str = path.to_string_lossy().to_string();
        let prog =
            loader::load_program_with_packages(&path_str, Some(&project.env), Some(&project.name))
                .map_err(|e| format!("{}: {}", display, e))?;
        interp::static_validate(&prog).map_err(|e| format!("{}: {}", display, e))?;
        let mut tests = Vec::new();
        for s in &prog {
            let Stmt::Fn(f) = s else { continue };
            if !f.name.starts_with("test_") {
                continue;
            }
            let id = format!("{}::{}", display, f.name);
            if let Some(filter) = &opts.filter {
                if !id.contains(filter) && !f.name.contains(filter) {
                    continue;
                }
            }
            if !f.params.is_empty() {
                return Err(format!(
                    "{}:{}: test function `{}` must take no parameters",
                    display, f.line, f.name
                ));
            }
            if !f.type_params.is_empty() {
                return Err(format!(
                    "{}:{}: test function `{}` cannot be generic",
                    display, f.line, f.name
                ));
            }
            match &f.ret {
                None | Some(Type::Unit) => {}
                Some(Type::Result(_, err)) if matches!(err.as_ref(), Type::Str) => {}
                Some(other) => {
                    return Err(format!(
                        "{}:{}: test function `{}` must return Unit or Result<_, Str>, found `{}`",
                        display,
                        f.line,
                        f.name,
                        other.display()
                    ))
                }
            }
            tests.push(TestCase {
                name: f.name.clone(),
            });
            total_selected += 1;
        }
        if !tests.is_empty() {
            found.push(TestFile {
                display,
                prog,
                tests,
            });
        }
    }
    if total_selected == 0 {
        return Err(match &opts.filter {
            Some(f) => format!("no tests matched filter `{}`", f),
            None => {
                "no tests found: define top-level functions named `test_*` in tests/".to_string()
            }
        });
    }
    Ok(found)
}

fn compile_native_tests(project: &Project, file: &TestFile) -> Result<PathBuf, String> {
    let names: Vec<String> = file.tests.iter().map(|t| t.name.clone()).collect();
    let c_code = codegen::generate_test_harness(&file.prog, &names)
        .map_err(|e| format!("{}: {}", file.display, e))?;
    let selected = crate::target::select_target(None)?;
    let cache_dir = project.root.join(".ram").join("cache").join("tests");
    let key = project::build_cache_key(
        "test",
        selected.spec.triple,
        &project.opt,
        &c_code,
        &project.link,
    );
    let exe = cache_dir.join(format!("{}{}", key, selected.spec.exe_suffix));
    if !exe.is_file() {
        let c_path = cache_dir.join(format!("{}.c", key));
        project::compile_c_code(&c_code, &c_path, &exe, &project.opt, &project.link)
            .map_err(|e| format!("{}: {}", file.display, e))?;
        let _ = fs::remove_file(&c_path);
    }
    Ok(exe)
}

fn run_native_one(exe: &Path, name: &str) -> Result<(), String> {
    let out = Command::new(exe).arg(name).output().map_err(|e| {
        format!(
            "failed to run native test binary `{}`: {}",
            exe.display(),
            e
        )
    })?;
    if out.status.success() {
        return Ok(());
    }
    let mut detail = String::new();
    if !out.stdout.is_empty() {
        detail.push_str(&String::from_utf8_lossy(&out.stdout));
        if !detail.ends_with('\n') {
            detail.push('\n');
        }
    }
    if !out.stderr.is_empty() {
        detail.push_str(&String::from_utf8_lossy(&out.stderr));
        if !detail.ends_with('\n') {
            detail.push('\n');
        }
    }
    if detail.trim().is_empty() {
        detail = format!("native test exited with {}\n", out.status);
    }
    Err(format!("native test failed:\n{}", detail.trim_end()))
}

pub fn run_tests(project: &Project, opts: &TestOptions) -> Result<bool, String> {
    if !opts.interp && !opts.native {
        return Err("test mode needs at least one of --interp or --native".to_string());
    }
    let files = discover(project, opts)?;
    let total: usize = files.iter().map(|f| f.tests.len()).sum();
    let mut mode_names = Vec::new();
    if opts.interp {
        mode_names.push("interpreter");
    }
    if opts.native {
        mode_names.push("native");
    }
    println!(
        "running {} test{} across {} {} ({})",
        total,
        if total == 1 { "" } else { "s" },
        files.len(),
        if files.len() == 1 { "file" } else { "files" },
        mode_names.join(" + ")
    );

    let mut failures: Vec<(String, String)> = Vec::new();
    let mut passed = 0usize;
    let mut failed = 0usize;

    for file in &files {
        let mut pending: Vec<PendingTest> = file
            .tests
            .iter()
            .map(|t| PendingTest {
                id: format!("{}::{}", file.display, t.name),
                interp_result: None,
                native_result: None,
            })
            .collect();

        let has_ffi = file
            .prog
            .iter()
            .any(|s| matches!(s, Stmt::Fn(f) if f.extern_abi.is_some()));
        if opts.interp && has_ffi && opts.native {
            println!(
                "note: {} declares extern \"C\" functions; interpreter skipped for this file",
                file.display
            );
        } else if opts.interp {
            for (i, t) in file.tests.iter().enumerate() {
                pending[i].interp_result = Some(interp::run_test(&file.prog, &t.name));
            }
        }

        if opts.native {
            let exe = compile_native_tests(project, file)?;
            for (i, t) in file.tests.iter().enumerate() {
                pending[i].native_result = Some(run_native_one(&exe, &t.name));
            }
        }

        for t in pending {
            let mut ok = true;
            if let Some(Err(e)) = &t.interp_result {
                ok = false;
                failures.push((format!("{} (interpreter)", t.id), e.clone()));
            }
            if let Some(Err(e)) = &t.native_result {
                ok = false;
                failures.push((format!("{} (native)", t.id), e.clone()));
            }
            if ok {
                passed += 1;
                println!("test {} ... ok", t.id);
            } else {
                failed += 1;
                println!("test {} ... FAILED", t.id);
            }
        }
    }

    if !failures.is_empty() {
        println!("\nfailures:");
        for (id, detail) in &failures {
            println!("\n---- {} ----", id);
            println!("{}", detail);
        }
    }
    if failed == 0 {
        println!("\ntest result: ok. {} passed; 0 failed", passed);
        Ok(true)
    } else {
        println!(
            "\ntest result: FAILED. {} passed; {} failed",
            passed, failed
        );
        Ok(false)
    }
}
