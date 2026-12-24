//! Shared `match`/`milana` checks used by both the interpreter and the C
//! backend: pattern validity, unreachable arms, and exhaustiveness.

use crate::ast::{MatchArm, Pattern};

/// Minimal view of an enum variant needed for pattern checking.
pub struct VariantShape<'a> {
    pub name: &'a str,
    pub arity: usize,
}

/// Validates every arm and checks that the match covers all variants.
///
/// `line` is the line of the `match` expression itself; pattern diagnostics
/// use the line of the offending pattern.
pub fn check_match(
    enum_name: &str,
    variants: &[VariantShape<'_>],
    arms: &[MatchArm],
    line: usize,
) -> Result<(), String> {
    let mut covered: Vec<String> = Vec::new();
    let mut wildcard_line: Option<usize> = None;

    for arm in arms {
        match &arm.pattern {
            Pattern::Wildcard { line: pline } => {
                if let Some(wline) = wildcard_line {
                    return Err(format!(
                        "{}: unreachable match arm: wildcard `_` at line {} already matches every value",
                        pline, wline
                    ));
                }
                if covered.len() == variants.len() {
                    return Err(format!(
                        "{}: unreachable match arm: all variants are already covered",
                        pline
                    ));
                }
                wildcard_line = Some(*pline);
            }
            Pattern::Variant {
                enum_name: qualifier,
                variant,
                bindings,
                line: pline,
            } => {
                if let Some(q) = qualifier {
                    if q != enum_name {
                        return Err(format!(
                            "{}: pattern enum `{}` does not match value of enum `{}`",
                            pline, q, enum_name
                        ));
                    }
                }
                let shape = match variants.iter().find(|v| v.name == variant) {
                    Some(s) => s,
                    None => {
                        return Err(format!(
                            "{}: enum `{}` has no variant `{}`",
                            pline, enum_name, variant
                        ))
                    }
                };
                if bindings.len() != shape.arity {
                    return Err(format!(
                        "{}: pattern `{}.{}` expects {} binding(s), got {}",
                        pline,
                        enum_name,
                        variant,
                        shape.arity,
                        bindings.len()
                    ));
                }
                let mut seen: Vec<&str> = Vec::new();
                for b in bindings.iter().flatten() {
                    if seen.contains(&b.as_str()) {
                        return Err(format!("{}: duplicate binding `{}` in pattern", pline, b));
                    }
                    seen.push(b.as_str());
                }
                if let Some(wline) = wildcard_line {
                    return Err(format!(
                        "{}: unreachable match arm: wildcard `_` at line {} already matches every value",
                        pline, wline
                    ));
                }
                if covered.iter().any(|v| v == variant) {
                    return Err(format!(
                        "{}: unreachable match arm: variant `{}.{}` is already covered",
                        pline, enum_name, variant
                    ));
                }
                covered.push(variant.clone());
            }
        }
    }

    if wildcard_line.is_none() {
        let missing: Vec<String> = variants
            .iter()
            .filter(|v| !covered.iter().any(|c| c == v.name))
            .map(|v| format!("`{}.{}`", enum_name, v.name))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "{}: non-exhaustive `match`: missing {}",
                line,
                missing.join(", ")
            ));
        }
    }
    Ok(())
}
