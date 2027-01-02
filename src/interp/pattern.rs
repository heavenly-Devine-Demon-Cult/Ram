use super::*;
use crate::match_check::{MatchTypes, ScalarKind, TypeKind};

impl<'a> MatchTypes for Interp<'a> {
    type Ty = Type;

    fn shape(&self, ty: &Type) -> TypeKind<Type> {
        match ty {
            Type::Int => TypeKind::Scalar(ScalarKind::Int),
            Type::Float => TypeKind::Scalar(ScalarKind::Float),
            Type::Bool => TypeKind::Scalar(ScalarKind::Bool),
            Type::Str => TypeKind::Scalar(ScalarKind::Str),
            Type::Tuple(elems) => TypeKind::Tuple(elems.clone()),
            Type::Option(inner) => TypeKind::Enum {
                name: "Option".to_string(),
                variants: vec![
                    ("Some".to_string(), vec![(**inner).clone()]),
                    ("None".to_string(), Vec::new()),
                ],
            },
            Type::Result(ok, err) => TypeKind::Enum {
                name: "Result".to_string(),
                variants: vec![
                    ("Ok".to_string(), vec![(**ok).clone()]),
                    ("Err".to_string(), vec![(**err).clone()]),
                ],
            },
            Type::Struct(n) => {
                if let Some(ed) = self.enums.get(n) {
                    TypeKind::Enum {
                        name: n.clone(),
                        variants: ed
                            .variants
                            .iter()
                            .map(|v| (v.name.clone(), v.fields.clone()))
                            .collect(),
                    }
                } else if let Some(sd) = self.structs.get(n) {
                    TypeKind::Struct {
                        name: n.clone(),
                        fields: sd.fields.clone(),
                    }
                } else {
                    TypeKind::Scalar(ScalarKind::Other)
                }
            }
            Type::Generic(n, args) => {
                if let Some(ed) = self.enum_for(n, args) {
                    TypeKind::Enum {
                        name: n.clone(),
                        variants: ed
                            .variants
                            .iter()
                            .map(|v| (v.name.clone(), v.fields.clone()))
                            .collect(),
                    }
                } else if let Some(sd) = self.struct_for(n, args) {
                    TypeKind::Struct {
                        name: n.clone(),
                        fields: sd.fields.clone(),
                    }
                } else {
                    TypeKind::Scalar(ScalarKind::Other)
                }
            }
            _ => TypeKind::Scalar(ScalarKind::Other),
        }
    }

    fn type_name(&self, ty: &Type) -> String {
        ty.display()
    }
}

fn literal_matches(lit: &LiteralPattern, val: &Value) -> bool {
    match (lit, val) {
        (LiteralPattern::Int(n), Value::Int(x)) => *n == *x,
        (LiteralPattern::Float(f), Value::Float(x)) => *f == *x,
        (LiteralPattern::Bool(b), Value::Bool(x)) => *b == *x,
        (LiteralPattern::Str(s), Value::Str(x)) => *s == *x,
        _ => false,
    }
}

impl<'a> Interp<'a> {
    /// Match one value against a validated pattern, appending bindings to
    /// `bound`. On failure `bound` is restored to its previous length.
    pub(crate) fn match_value_pattern(
        &self,
        pattern: &Pattern,
        val: &Value,
        ty: &Type,
        bound: &mut Vec<(String, Value, Type)>,
    ) -> bool {
        let before = bound.len();
        let ok = match pattern {
            Pattern::Wildcard { .. } => true,
            Pattern::Binding { name, .. } => {
                bound.push((name.clone(), val.clone(), ty.clone()));
                true
            }
            Pattern::Literal { value, .. } => literal_matches(value, val),
            Pattern::Range {
                start,
                end,
                inclusive,
                ..
            } => match (start, end, val) {
                (LiteralPattern::Int(a), LiteralPattern::Int(b), Value::Int(v)) => {
                    if *inclusive {
                        v >= a && v <= b
                    } else {
                        v >= a && v < b
                    }
                }
                (LiteralPattern::Float(a), LiteralPattern::Float(b), Value::Float(v)) => {
                    if *inclusive {
                        v >= a && v <= b
                    } else {
                        v >= a && v < b
                    }
                }
                _ => false,
            },
            Pattern::Tuple { elems, .. } => match (val, ty) {
                (Value::Tuple(vals), Type::Tuple(ts)) if vals.len() == elems.len() => {
                    let mut ok = true;
                    for (i, (p, v)) in elems.iter().zip(vals.iter()).enumerate() {
                        if !self.match_value_pattern(p, v, &ts[i], bound) {
                            ok = false;
                            break;
                        }
                    }
                    ok
                }
                _ => false,
            },
            Pattern::Struct { fields, .. } => match val {
                Value::Struct(sv) => {
                    let sd = match self.struct_for(&sv.name, &sv.type_args) {
                        Some(sd) => sd,
                        None => return false,
                    };
                    let mut ok = true;
                    for (fname, fp) in fields {
                        let idx = match sv.fields.iter().position(|(n, _)| n == fname) {
                            Some(i) => i,
                            None => {
                                ok = false;
                                break;
                            }
                        };
                        let fty = match sd.fields.iter().find(|(n, _)| n == fname) {
                            Some((_, t)) => t.clone(),
                            None => {
                                ok = false;
                                break;
                            }
                        };
                        let fv = &sv.fields[idx].1;
                        if !self.match_value_pattern(fp, fv, &fty, bound) {
                            ok = false;
                            break;
                        }
                    }
                    ok
                }
                _ => false,
            },
            Pattern::Variant {
                enum_name,
                variant,
                fields,
                ..
            } => {
                let shape = self.shape(ty);
                let variants = match shape {
                    TypeKind::Enum { variants, .. } => Some(variants),
                    _ => None,
                };
                let Some(variants) = variants else {
                    if enum_name.is_none() && fields.is_empty() {
                        bound.push((variant.clone(), val.clone(), ty.clone()));
                        return true;
                    }
                    return false;
                };
                match val {
                    Value::Enum(ev) if &ev.variant == variant => {
                        let field_tys = match variants.iter().find(|(n, _)| n == variant) {
                            Some((_, fs)) => fs,
                            None => return false,
                        };
                        if ev.fields.len() != fields.len() {
                            return false;
                        }
                        let mut ok = true;
                        for (i, fp) in fields.iter().enumerate() {
                            if !self.match_value_pattern(fp, &ev.fields[i], &field_tys[i], bound) {
                                ok = false;
                                break;
                            }
                        }
                        ok
                    }
                    _ => false,
                }
            }
            Pattern::Or { alternatives, .. } => {
                let mut matched = false;
                for alt in alternatives {
                    bound.truncate(before);
                    if self.match_value_pattern(alt, val, ty, bound) {
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    bound.truncate(before);
                }
                matched
            }
        };
        if !ok {
            bound.truncate(before);
        }
        ok
    }
}
