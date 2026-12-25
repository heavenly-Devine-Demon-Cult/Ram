//! Shared `match`/`milana` checks used by both the interpreter and the C
//! backend: pattern validity, unreachable arms, and exhaustiveness.

use crate::ast::{MatchArm, Pattern, PayloadPattern};

/// Scalar payload types allowed in enum variants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldKind {
    Int,
    Float,
    Bool,
    Str,
    /// A struct, enum, array, tuple or another non-scalar payload type.
    NonScalar,
}

impl FieldKind {
    pub fn name(self) -> &'static str {
        match self {
            FieldKind::Int => "Int",
            FieldKind::Float => "Float",
            FieldKind::Bool => "Bool",
            FieldKind::Str => "Str",
            FieldKind::NonScalar => "a non-scalar type",
        }
    }
}

/// Minimal view of an enum variant needed for pattern checking.
pub struct VariantShape<'a> {
    pub name: &'a str,
    pub fields: Vec<FieldKind>,
}

pub fn pattern_line(pattern: &Pattern) -> usize {
    match pattern {
        Pattern::Wildcard { line } => *line,
        Pattern::Variant { line, .. } => *line,
        Pattern::Or { line, .. } => *line,
    }
}

fn literal_kind(pattern: &PayloadPattern) -> Option<FieldKind> {
    match pattern {
        PayloadPattern::Int(_) => Some(FieldKind::Int),
        PayloadPattern::Float(_) => Some(FieldKind::Float),
        PayloadPattern::Bool(_) => Some(FieldKind::Bool),
        PayloadPattern::Str(_) => Some(FieldKind::Str),
        PayloadPattern::Wildcard | PayloadPattern::Binding(_) => None,
    }
}

fn is_irrefutable(fields: &[PayloadPattern]) -> bool {
    fields
        .iter()
        .all(|p| matches!(p, PayloadPattern::Wildcard | PayloadPattern::Binding(_)))
}

fn pattern_has_literal(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Wildcard { .. } => false,
        Pattern::Variant { fields, .. } => fields.iter().any(|p| literal_kind(p).is_some()),
        Pattern::Or { alternatives, .. } => alternatives.iter().any(pattern_has_literal),
    }
}

struct OrSeen {
    variant: String,
    fields: Vec<PayloadPattern>,
    irrefutable: bool,
}

fn validate_pattern(
    enum_name: &str,
    variants: &[VariantShape<'_>],
    pattern: &Pattern,
    in_or: bool,
    covered: &[String],
    seen_in_or: &mut Vec<OrSeen>,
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
            fields,
            line,
        } => {
            if let Some(q) = qualifier {
                let base = match enum_name.find('<') {
                    Some(i) => &enum_name[..i],
                    None => enum_name,
                };
                if q != enum_name && q != base {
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
            if fields.len() != shape.fields.len() {
                return Err(format!(
                    "{}: pattern `{}.{}` expects {} binding(s), got {}",
                    line,
                    enum_name,
                    variant,
                    shape.fields.len(),
                    fields.len()
                ));
            }
            for (i, fp) in fields.iter().enumerate() {
                if let Some(found) = literal_kind(fp) {
                    let expected = shape.fields[i];
                    if found != expected {
                        return Err(format!(
                            "{}: pattern `{}.{}` field {} has type {}, found {} literal",
                            line,
                            enum_name,
                            variant,
                            i + 1,
                            expected.name(),
                            found.name()
                        ));
                    }
                }
            }
            let mut seen: Vec<&str> = Vec::new();
            for b in fields.iter().filter_map(|p| match p {
                PayloadPattern::Binding(name) => Some(name.as_str()),
                _ => None,
            }) {
                if seen.contains(&b) {
                    return Err(format!("{}: duplicate binding `{}` in pattern", line, b));
                }
                seen.push(b);
            }
            let irrefutable = is_irrefutable(fields);
            if in_or {
                if fields
                    .iter()
                    .any(|p| matches!(p, PayloadPattern::Binding(_)))
                {
                    return Err(format!(
                        "{}: or-pattern alternatives cannot bind names yet; use `_` for payload fields",
                        line
                    ));
                }
                if let Some(prev) = seen_in_or.iter().find(|s| s.variant == *variant) {
                    if prev.fields == *fields {
                        return Err(format!(
                            "{}: unreachable pattern alternative: variant `{}.{}` appears twice",
                            line, enum_name, variant
                        ));
                    }
                    if prev.irrefutable {
                        return Err(format!(
                            "{}: unreachable pattern alternative: variant `{}.{}` is already covered by an earlier alternative",
                            line, enum_name, variant
                        ));
                    }
                }
                if covered.iter().any(|v| v == variant) {
                    return Err(format!(
                        "{}: unreachable pattern alternative: variant `{}.{}` is already covered",
                        line, enum_name, variant
                    ));
                }
                seen_in_or.push(OrSeen {
                    variant: variant.clone(),
                    fields: fields.clone(),
                    irrefutable,
                });
            } else if covered.iter().any(|v| v == variant) {
                return Err(format!(
                    "{}: unreachable match arm: variant `{}.{}` is already covered",
                    line, enum_name, variant
                ));
            }
            if irrefutable {
                out.push(variant.clone());
            }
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
/// Guarded arms and patterns with literal payloads are checked, but do not
/// count toward coverage: a guard can fail and a literal only matches some
/// payload values. `line` is the line of the `match` expression itself;
/// pattern diagnostics use the offending pattern's line.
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
                    for name in names {
                        if !covered.iter().any(|c| c == &name) {
                            covered.push(name);
                        }
                    }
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
            let mut notes = Vec::new();
            if arms.iter().any(|a| a.guard.is_some()) {
                notes.push("guarded arms do not count toward coverage".to_string());
            }
            if arms.iter().any(|a| pattern_has_literal(&a.pattern)) {
                notes.push(
                    "literal patterns do not count toward coverage; add a binding or `_` arm"
                        .to_string(),
                );
            }
            if !notes.is_empty() {
                msg.push_str(&format!(" ({})", notes.join("; ")));
            }
            return Err(msg);
        }
    }
    Ok(())
}
