use super::*;
use crate::match_check::{pattern_line, MatchTypes, ScalarKind, TypeKind};

/// Backend type view used by the shared pattern checker.
pub(crate) struct MatchView<'a> {
    pub(crate) structs: &'a HashMap<String, StructInfo>,
    pub(crate) enums: &'a HashMap<String, EnumInfo>,
}

impl<'a> MatchTypes for MatchView<'a> {
    type Ty = CType;

    fn shape(&self, ty: &CType) -> TypeKind<CType> {
        match ty {
            CType::Int => TypeKind::Scalar(ScalarKind::Int),
            CType::Float => TypeKind::Scalar(ScalarKind::Float),
            CType::Bool => TypeKind::Scalar(ScalarKind::Bool),
            CType::Str => TypeKind::Scalar(ScalarKind::Str),
            CType::Tuple(elems) => TypeKind::Tuple(elems.to_vec()),
            CType::Struct(n) => match self.structs.get(*n) {
                Some(info) => TypeKind::Struct {
                    name: enum_base_name(n).to_string(),
                    fields: info.fields.clone(),
                },
                None => TypeKind::Scalar(ScalarKind::Other),
            },
            CType::Enum(n) => match self.enums.get(*n) {
                Some(info) => TypeKind::Enum {
                    name: enum_base_name(n).to_string(),
                    variants: info
                        .variants
                        .iter()
                        .map(|v| (v.name.clone(), v.fields.clone()))
                        .collect(),
                },
                None => TypeKind::Scalar(ScalarKind::Other),
            },
            _ => TypeKind::Scalar(ScalarKind::Other),
        }
    }

    fn type_name(&self, ty: &CType) -> String {
        ty.name()
    }
}

/// C identifier used for a function parameter in generated signatures/bodies.
pub(crate) fn cg_param_name(p: &Param, idx: usize) -> String {
    if p.pattern.is_some() {
        format!("__arg{}", idx)
    } else {
        p.name.clone()
    }
}

fn literal_cond(ty: CType, lit: &LiteralPattern, val: &str) -> Result<String, String> {
    Ok(match (ty, lit) {
        (CType::Int, LiteralPattern::Int(n)) => {
            format!("(({}) == {})", val, c_int_lit(*n))
        }
        (CType::Float, LiteralPattern::Float(f)) => {
            format!("(({}) == {})", val, c_float_lit(*f))
        }
        (CType::Bool, LiteralPattern::Bool(b)) => {
            format!("(({}) == {})", val, if *b { "true" } else { "false" })
        }
        (CType::Str, LiteralPattern::Str(s)) => {
            format!("(strcmp(({}), {}) == 0)", val, c_escape(s))
        }
        _ => {
            return Err(format!(
                "pattern literal does not match value of type {}",
                ty.name()
            ))
        }
    })
}

impl Cg {
    pub(crate) fn match_view(&self) -> MatchView<'_> {
        MatchView {
            structs: &self.structs,
            enums: &self.enums,
        }
    }

    /// Build a C boolean expression that checks `pattern` against `val_expr`.
    /// Bindings are assigned in-place inside the expression (and only when the
    /// corresponding subpattern matches), so the caller declares binding
    /// variables before evaluating the condition.
    pub(crate) fn emit_pattern_condition(
        &self,
        pattern: &Pattern,
        val_expr: &str,
        ty: CType,
    ) -> Result<String, String> {
        let line = pattern_line(pattern);
        match pattern {
            Pattern::Wildcard { .. } => Ok("1".to_string()),
            Pattern::Binding { name, .. } => Ok(format!("(({}) = ({}), 1)", c_var(name), val_expr)),
            Pattern::Literal { value, .. } => literal_cond(ty, value, val_expr),
            Pattern::Range {
                start,
                end,
                inclusive,
                line,
            } => {
                let cmp = if *inclusive { "<=" } else { "<" };
                match (ty, start, end) {
                    (CType::Int, LiteralPattern::Int(a), LiteralPattern::Int(b)) => Ok(format!(
                        "((({}) >= INT64_C({})) && (({}) {} INT64_C({})))",
                        val_expr, a, val_expr, cmp, b
                    )),
                    (CType::Float, LiteralPattern::Float(a), LiteralPattern::Float(b)) => {
                        Ok(format!(
                            "((({}) >= ({:?})) && (({}) {} ({:?})))",
                            val_expr, a, val_expr, cmp, b
                        ))
                    }
                    _ => Err(format!(
                        "{}: range pattern does not match value of type {}",
                        line,
                        ty.name()
                    )),
                }
            }
            Pattern::Tuple { elems, .. } => {
                let elem_tys = match ty {
                    CType::Tuple(ts) => ts,
                    other => {
                        return Err(format!(
                            "{}: tuple pattern cannot match value of type {}",
                            line,
                            other.name()
                        ))
                    }
                };
                if elem_tys.len() != elems.len() {
                    return Err(format!(
                        "{}: tuple pattern has {} element(s), but tuple type {} has {}",
                        line,
                        elems.len(),
                        ty.name(),
                        elem_tys.len()
                    ));
                }
                let mut conds = Vec::new();
                for (i, (fp, ft)) in elems.iter().zip(elem_tys.iter()).enumerate() {
                    let raw = format!("ram_tuple_get(({}), {})", val_expr, i);
                    let val = decode_u64(*ft, &raw);
                    conds.push(self.emit_pattern_condition(fp, &val, *ft)?);
                }
                Ok(if conds.is_empty() {
                    "1".to_string()
                } else {
                    format!("({})", conds.join(" && "))
                })
            }
            Pattern::Struct {
                name, fields, line, ..
            } => {
                let sname = match ty {
                    CType::Struct(n) => n,
                    other => {
                        return Err(format!(
                            "{}: struct pattern `{}` cannot match value of type {}",
                            line,
                            display_source_name(name),
                            other.name()
                        ))
                    }
                };
                let info = self
                    .structs
                    .get(sname)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line, name))?;
                let mut conds = Vec::new();
                for (fname, fp) in fields {
                    let fty = match info.fields.iter().find(|(n, _)| n == fname) {
                        Some((_, t)) => *t,
                        None => {
                            return Err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line,
                                display_source_name(name),
                                fname
                            ))
                        }
                    };
                    let fexpr = c_field(&format!("({})", val_expr), fname);
                    conds.push(self.emit_pattern_condition(fp, &fexpr, fty)?);
                }
                Ok(if conds.is_empty() {
                    "1".to_string()
                } else {
                    format!("({})", conds.join(" && "))
                })
            }
            Pattern::Variant {
                enum_name,
                variant,
                fields,
                line,
            } => {
                if !matches!(ty, CType::Enum(_)) && enum_name.is_none() && fields.is_empty() {
                    return Ok(format!("(({}) = ({}), 1)", c_var(variant), val_expr));
                }
                let ename = match ty {
                    CType::Enum(n) => n,
                    other => {
                        return Err(format!(
                            "{}: enum pattern `{}` cannot match value of type {}",
                            line,
                            variant,
                            other.name()
                        ))
                    }
                };
                let info =
                    self.enums.get(ename).cloned().ok_or_else(|| {
                        format!("{}: unknown enum `{}`", line, enum_base_name(ename))
                    })?;
                let (tag, vinfo) = match info
                    .variants
                    .iter()
                    .enumerate()
                    .find(|(_, v)| &v.name == variant)
                {
                    Some(x) => x,
                    None => {
                        return Err(format!(
                            "{}: enum `{}` has no variant `{}`",
                            line,
                            display_source_name(enum_base_name(ename)),
                            variant
                        ))
                    }
                };
                if fields.len() != vinfo.fields.len() {
                    return Err(format!(
                        "{}: pattern `{}.{}` expects {} binding(s), got {}",
                        line,
                        display_source_name(enum_base_name(ename)),
                        variant,
                        vinfo.fields.len(),
                        fields.len()
                    ));
                }
                let base = format!("({})", val_expr);
                let mut cond = format!("({}.tag == {})", base, tag);
                for (i, (fp, ft)) in fields.iter().zip(vinfo.fields.iter()).enumerate() {
                    let raw = format!("{}.p{}", base, i);
                    let val = decode_u64(*ft, &raw);
                    let child = self.emit_pattern_condition(fp, &val, *ft)?;
                    cond = format!("({} && {})", cond, child);
                }
                Ok(cond)
            }
            Pattern::Or { alternatives, .. } => {
                let mut conds = Vec::new();
                for alt in alternatives {
                    conds.push(format!(
                        "({})",
                        self.emit_pattern_condition(alt, val_expr, ty)?
                    ));
                }
                Ok(if conds.is_empty() {
                    "0".to_string()
                } else {
                    format!("({})", conds.join(" || "))
                })
            }
        }
    }
}
