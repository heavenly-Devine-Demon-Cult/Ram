//! Shared `match`/`milana` checks used by both the interpreter and the C
//! backend: pattern validity, unreachable arms, and exhaustiveness.

use crate::ast::{MatchArm, Pattern};

/// Minimal view of an enum variant needed for pattern checking.
pub struct VariantShape<'a> {
    pub name: &'a str,
    pub arity: usize,
}

pub fn pattern_line(pattern: &Pattern) -> usize {
    match pattern {
        Pattern::Wildcard { line } => *line,
        Pattern::Variant { line, .. } => *line,
        Pattern::Or { line, .. } => *line,
    }
}

fn validate_pattern(
    enum_name: &str,
    variants: &[VariantShape<'_>],
    pattern: &Pattern,
    in_or: bool,
    covered: &[String],
    seen_in_or: &mut Vec<String>,
    out: &mut Vec<String>,
) -> Result<(), String> {
    match pattern {
        Pattern::Wildcard { line } => Err(format!(
            "{}: `_` cannot be combined with `|` in a pattern",
            line
        )),
        Pattern::Variant {
            enum_name: qualifier,
            variant,
            bindings,
            line,
        } => {
            if let Some(q) = qualifier {
                if q != enum_name {
                    return Err(format!(
                        "{}: pattern enum `{}` does not match value of enum `{}`",
                        line, q, enum_name
                    ));
                }
            }
            let shape = match variants.iter().find(|v| v.name == variant) {
                Some(s) => s,
                None => {
                    return Err(format!(
                        "{}: enum `{}` has no variant `{}`",
                        line, enum_name, variant
                    ))
                }
            };
            if bindings.len() != shape.arity {
                return Err(format!(
                    "{}: pattern `{}.{}` expects {} binding(s), got {}",
                    line,
                    enum_name,
                    variant,
                    shape.arity,
                    bindings.len()
                ));
            }
            let mut seen: Vec<&str> = Vec::new();
            for b in bindings.iter().flatten() {
                if seen.contains(&b.as_str()) {
                    return Err(format!("{}: duplicate binding `{}` in pattern", line, b));
                }
                seen.push(b.as_str());
            }
            if in_or {
                if bindings.iter().any(|b| b.is_some()) {
                    return Err(format!(
                        "{}: or-pattern alternatives cannot bind names yet; use `_` for payload fields",
                        line
                    ));
                }
                if seen_in_or.iter().any(|v| v == variant) {
                    return Err(format!(
                        "{}: unreachable pattern alternative: variant `{}.{}` appears twice",
                        line, enum_name, variant
                    ));
                }
                if covered.iter().any(|v| v == variant) {
                    return Err(format!(
                        "{}: unreachable pattern alternative: variant `{}.{}` is already covered",
                        line, enum_name, variant
                    ));
                }
                seen_in_or.push(variant.clone());
            } else if covered.iter().any(|v| v == variant) {
                return Err(format!(
                    "{}: unreachable match arm: variant `{}.{}` is already covered",
                    line, enum_name, variant
                ));
            }
            out.push(variant.clone());
            Ok(())
        }
        Pattern::Or { alternatives, .. } => {
            for alt in alternatives {
                validate_pattern(enum_name, variants, alt, true, covered, seen_in_or, out)?;
            }
            Ok(())
        }
    }
}

/// Validates every arm and checks that the match covers all variants.
///
/// Guarded arms are checked, but do not count toward coverage: a guard can
/// fail, so a later arm may still be needed. `line` is the line of the `match`
/// expression itself; pattern diagnostics use the offending pattern's line.
pub fn check_match(
    enum_name: &str,
    variants: &[VariantShape<'_>],
    arms: &[MatchArm],
    line: usize,
) -> Result<(), String> {
    let mut covered: Vec<String> = Vec::new();
    let mut unguarded_wildcard: Option<usize> = None;

    for arm in arms {
        if let Some(wline) = unguarded_wildcard {
            return Err(format!(
                "{}: unreachable match arm: wildcard `_` at line {} already matches every value",
                pattern_line(&arm.pattern),
                wline
            ));
        }
        match &arm.pattern {
            Pattern::Wildcard { line: pline } => {
                if covered.len() == variants.len() {
                    return Err(format!(
                        "{}: unreachable match arm: all variants are already covered",
                        pline
                    ));
                }
                if arm.guard.is_none() {
                    unguarded_wildcard = Some(*pline);
                }
            }
            other => {
                let mut names = Vec::new();
                let mut seen = Vec::new();
                validate_pattern(
                    enum_name, variants, other, false, &covered, &mut seen, &mut names,
                )?;
                if arm.guard.is_none() {
                    covered.extend(names);
                }
            }
        }
    }

    if unguarded_wildcard.is_none() {
        let missing: Vec<String> = variants
            .iter()
            .filter(|v| !covered.iter().any(|c| c == v.name))
            .map(|v| format!("`{}.{}`", enum_name, v.name))
            .collect();
        if !missing.is_empty() {
            let mut msg = format!(
                "{}: non-exhaustive `match`: missing {}",
                line,
                missing.join(", ")
            );
            if arms.iter().any(|a| a.guard.is_some()) {
                msg.push_str(" (guarded arms do not count toward coverage)");
            }
            return Err(msg);
        }
    }
    Ok(())
}
