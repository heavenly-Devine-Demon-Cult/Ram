//! Lightweight token-based lint rules for RAM.
//!
//! These rules are intentionally conservative and lexical: they look for clear,
//! low-risk issues without requiring type information. They are a starting point
//! for editor/CI feedback, not a proof of correctness.

use std::collections::HashMap;

use crate::lexer;
use crate::token::{Tok, Token};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintWarning {
    pub code: &'static str,
    pub line: usize,
    pub col: usize,
    pub message: String,
}

fn line_of(tokens: &[Token], index: usize) -> usize {
    tokens.get(index).map(|t| t.line).unwrap_or(0)
}

/// Lint one RAM source file. Invalid tokens are reported as an error.
pub fn lint_source(src: &str) -> Result<Vec<LintWarning>, String> {
    let tokens = lexer::lex(src)?;
    let mut warnings: Vec<LintWarning> = Vec::new();

    // Count identifier mentions for conservative unused-binding/import checks.
    let mut ident_counts: HashMap<String, usize> = HashMap::new();
    for t in &tokens {
        if let Tok::Ident(name) = &t.kind {
            *ident_counts.entry(name.clone()).or_insert(0) += 1;
        }
    }

    // Collect simple bindings: let [mut] x / dhruva x / cara x.
    let mut declarations: Vec<(String, usize, usize)> = Vec::new();
    let mut decl_counts: HashMap<String, usize> = HashMap::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let is_decl = matches!(tokens[i].kind, Tok::Let | Tok::Dhruva | Tok::Cara);
        if is_decl {
            let mut j = i + 1;
            if j < tokens.len() && matches!(tokens[j].kind, Tok::Mut) {
                j += 1;
            }
            if j < tokens.len() {
                if let Tok::Ident(name) = &tokens[j].kind {
                    let next_is_pattern = tokens
                        .get(j + 1)
                        .map(|t| {
                            matches!(
                                t.kind,
                                Tok::LParen | Tok::LBrace | Tok::LBracket | Tok::Dot | Tok::Lt
                            )
                        })
                        .unwrap_or(false);
                    if !next_is_pattern {
                        declarations.push((name.clone(), tokens[j].line, tokens[j].col));
                        *decl_counts.entry(name.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
        i += 1;
    }
    for (name, line, col) in &declarations {
        let total = ident_counts.get(name).copied().unwrap_or(0);
        let decls = decl_counts.get(name).copied().unwrap_or(0);
        if total <= decls && !name.starts_with('_') {
            warnings.push(LintWarning {
                code: "W001",
                line: *line,
                col: *col,
                message: format!("binding `{}` is never used", name),
            });
        }
    }

    i = 0;
    while i + 2 < tokens.len() {
        // Self assignment: x = x (not a field access, not continued by an operator).
        if let (Tok::Ident(a), Tok::Eq, Tok::Ident(b)) =
            (&tokens[i].kind, &tokens[i + 1].kind, &tokens[i + 2].kind)
        {
            if a == b {
                let prev_dot = i > 0 && matches!(tokens[i - 1].kind, Tok::Dot);
                let line = tokens[i + 1].line;
                let next = tokens.get(i + 3);
                let ends_here = match next {
                    None => true,
                    Some(t) if t.line > line => true,
                    Some(t) => matches!(t.kind, Tok::Semi | Tok::RBrace | Tok::Comma | Tok::Eof),
                };
                if !prev_dot && ends_here {
                    warnings.push(LintWarning {
                        code: "W002",
                        line,
                        col: tokens[i + 1].col,
                        message: format!("self-assignment to `{}` has no effect", a),
                    });
                }
            }
        }

        // Constant conditions: `if true`, `if false`, `while false`.
        if matches!(tokens[i].kind, Tok::If | Tok::While) {
            let literal = match tokens[i + 1].kind {
                Tok::True => Some(true),
                Tok::False => Some(false),
                _ => None,
            };
            if let Some(value) = literal {
                let skip_while_true = matches!(tokens[i].kind, Tok::While) && value;
                if !skip_while_true {
                    warnings.push(LintWarning {
                        code: "W003",
                        line: tokens[i + 1].line,
                        col: tokens[i + 1].col,
                        message: format!(
                            "condition is always {}",
                            if value { "true" } else { "false" }
                        ),
                    });
                }
            }
        }

        // Boolean literals in comparisons: x == true, x != false.
        if matches!(tokens[i].kind, Tok::EqEq | Tok::BangEq) {
            if let Tok::True | Tok::False = tokens[i + 1].kind {
                warnings.push(LintWarning {
                    code: "W006",
                    line: tokens[i + 1].line,
                    col: tokens[i + 1].col,
                    message: "comparison with a boolean literal is redundant".to_string(),
                });
            }
        }
        i += 1;
    }

    // Imports: duplicate module path and unused alias.
    let mut seen_imports: HashMap<String, (usize, usize)> = HashMap::new();
    i = 0;
    while i < tokens.len() {
        if matches!(tokens[i].kind, Tok::Import) {
            if let Some(Tok::Str(path)) = tokens.get(i + 1).map(|t| &t.kind) {
                if let Some((first_line, first_col)) = seen_imports.get(path) {
                    warnings.push(LintWarning {
                        code: "W005",
                        line: tokens[i].line,
                        col: tokens[i].col,
                        message: format!(
                            "module `{}` is already imported at line {}, column {}",
                            path, first_line, first_col
                        ),
                    });
                } else {
                    seen_imports.insert(path.clone(), (tokens[i].line, tokens[i].col));
                }
                let has_as = tokens
                    .get(i + 2)
                    .map(|t| matches!(&t.kind, Tok::Ident(word) if word == "as"))
                    .unwrap_or(false);
                if has_as {
                    if let Some(Tok::Ident(alias)) = tokens.get(i + 3).map(|t| &t.kind) {
                        let uses = ident_counts.get(alias).copied().unwrap_or(0);
                        if uses <= 1 && !alias.starts_with('_') {
                            warnings.push(LintWarning {
                                code: "W004",
                                line: tokens[i + 3].line,
                                col: tokens[i + 3].col,
                                message: format!("import alias `{}` is never used", alias),
                            });
                        }
                    }
                }
            }
        }
        i += 1;
    }

    // Keep line_of referenced for future rules and stable diagnostics.
    let _ = line_of;

    warnings.sort_by(|a, b| (a.line, a.col, a.code).cmp(&(b.line, b.col, b.code)));
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_core_rules_and_stays_clean_on_good_code() {
        let src = "import \"std:json\" as json\nimport \"std:json\" as again\nfn f() {\n    let unused = 1\n    let used = 2\n    used = used\n    if true {\n        println(used)\n    }\n    if used == true {\n        println(0)\n    }\n    while true {\n        break\n    }\n}\n";
        let warnings = lint_source(src).unwrap();
        let codes: Vec<&str> = warnings.iter().map(|w| w.code).collect();
        assert!(codes.contains(&"W001"));
        assert!(codes.contains(&"W002"));
        assert!(codes.contains(&"W003"));
        assert!(codes.contains(&"W004"));
        assert!(codes.contains(&"W005"));
        assert!(codes.contains(&"W006"));
        assert!(!warnings
            .iter()
            .any(|w| w.message.contains("`used` is never used")));

        let clean = "fn f(x: Int) -> Int {\n    let mut y = x\n    y = y + 1\n    return y\n}\n";
        assert!(lint_source(clean).unwrap().is_empty());
    }
}
