//! Source loader: reads a RAM entry file and resolves `import "path.ram"`
//! (`agama "path.ram"`) statements before interpretation or code generation.
//!
//! Semantics:
//! - An import path is resolved relative to the directory of the importing file.
//! - An imported file is spliced in place, so its top-level statements run where
//!   the `import` appears, and its functions/structs become available to the
//!   whole program (definitions are hoisted by both backends).
//! - Each file is included at most once per program, even if several files
//!   import it. Later imports of the same canonical file are skipped.
//! - Import cycles are reported with the chain of files.
//! - `import` is only allowed at the top level.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::Stmt;
use crate::{lexer, parser};

/// Load and parse an entry file, expanding all imports.
pub fn load_program(path: &str) -> Result<Vec<Stmt>, String> {
    let entry = PathBuf::from(path);
    let canon = fs::canonicalize(&entry).map_err(|e| format!("cannot read `{}`: {}", path, e))?;
    let mut loader = Loader {
        loaded: HashSet::new(),
        stack: Vec::new(),
    };
    let stmts = loader.load_file(&canon, path)?;
    check_top_level_only(&stmts)?;
    Ok(stmts)
}

struct Loader {
    loaded: HashSet<PathBuf>,
    stack: Vec<PathBuf>,
}

impl Loader {
    fn load_file(&mut self, canon: &Path, display: &str) -> Result<Vec<Stmt>, String> {
        let src =
            fs::read_to_string(canon).map_err(|e| format!("cannot read `{}`: {}", display, e))?;
        let toks = lexer::lex(&src).map_err(|e| format!("{}:{}", display, e))?;
        let stmts = parser::parse(toks).map_err(|e| format!("{}:{}", display, e))?;
        self.stack.push(canon.to_path_buf());
        let result = self.expand(stmts, canon);
        self.stack.pop();
        let expanded = result?;
        self.loaded.insert(canon.to_path_buf());
        Ok(expanded)
    }

    fn expand(&mut self, stmts: Vec<Stmt>, current: &Path) -> Result<Vec<Stmt>, String> {
        let dir = current.parent().unwrap_or_else(|| Path::new("."));
        let cur_display = current.display().to_string();
        let mut out = Vec::new();
        for s in stmts {
            match s {
                Stmt::Import { path, line } => {
                    let target = dir.join(&path);
                    let canon = fs::canonicalize(&target).map_err(|e| {
                        format!("{}:{}: cannot import `{}`: {}", cur_display, line, path, e)
                    })?;
                    if let Some(pos) = self.stack.iter().position(|p| p == &canon) {
                        let mut chain: Vec<String> = self.stack[pos..]
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect();
                        chain.push(canon.display().to_string());
                        return Err(format!(
                            "{}:{}: import cycle: {}",
                            cur_display,
                            line,
                            chain.join(" -> ")
                        ));
                    }
                    if self.loaded.contains(&canon) {
                        continue;
                    }
                    let target_display = canon.display().to_string();
                    let mut included = self.load_file(&canon, &target_display)?;
                    out.append(&mut included);
                }
                other => out.push(other),
            }
        }
        Ok(out)
    }
}

fn check_top_level_only(stmts: &[Stmt]) -> Result<(), String> {
    for s in stmts {
        match s {
            Stmt::Fn(f) => check_body(&f.body)?,
            Stmt::StructDef(_) | Stmt::EnumDef(_) => {}
            Stmt::Import { line, .. } => {
                return Err(format!("{}: import is only allowed at the top level", line))
            }
            other => check_stmt(other)?,
        }
    }
    Ok(())
}

fn check_body(body: &[Stmt]) -> Result<(), String> {
    for s in body {
        check_stmt(s)?;
    }
    Ok(())
}

fn check_stmt(s: &Stmt) -> Result<(), String> {
    match s {
        Stmt::Import { line, .. } => {
            Err(format!("{}: import is only allowed at the top level", line))
        }
        Stmt::Fn(f) => check_body(&f.body),
        Stmt::StructDef(_)
        | Stmt::Let { .. }
        | Stmt::LetPat { .. }
        | Stmt::Expr { .. }
        | Stmt::Return(_)
        | Stmt::Break(_)
        | Stmt::Continue(_) => Ok(()),
        Stmt::EnumDef(ed) => Err(format!(
            "{}: nested enum definition `{}` is not supported (define enums at the top level)",
            ed.line, ed.name
        )),
        Stmt::While { body, .. } | Stmt::For { body, .. } | Stmt::Block(body) => check_body(body),
    }
}
