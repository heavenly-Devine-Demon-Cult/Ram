//! Shared `match`/`milana` checks used by both the interpreter and the C
//! backend: pattern shape/type validation, binding rules, unreachable arms and
//! exhaustiveness. The checker is generic over the backend's type view so both
//! modes produce aligned diagnostics for enums, structs, tuples and literals.

use crate::ast::{display_source_name, LiteralPattern, MatchArm, Pattern};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScalarKind {
    Int,
    Float,
    Bool,
    Str,
    /// Arrays, maps, functions, Unit and other types matched only by bindings.
    Other,
}

/// Backend-neutral view of the type being matched.
pub enum TypeKind<T> {
    Enum {
        /// Canonical enum base name (used to validate qualifiers).
        name: String,
        variants: Vec<(String, Vec<T>)>,
    },
    Tuple(Vec<T>),
    Struct {
        /// Canonical struct base name.
        name: String,
        fields: Vec<(String, T)>,
    },
    Scalar(ScalarKind),
}

pub trait MatchTypes {
    type Ty: Clone + PartialEq;
    fn shape(&self, ty: &Self::Ty) -> TypeKind<Self::Ty>;
    /// User-facing type name for diagnostics.
    fn type_name(&self, ty: &Self::Ty) -> String;
}

pub fn pattern_line(pattern: &Pattern) -> usize {
    match pattern {
        Pattern::Wildcard { line }
        | Pattern::Binding { line, .. }
        | Pattern::Literal { line, .. }
        | Pattern::Range { line, .. }
        | Pattern::Tuple { line, .. }
        | Pattern::Struct { line, .. }
        | Pattern::Variant { line, .. }
        | Pattern::Or { line, .. } => *line,
    }
}

fn literal_name(lit: &LiteralPattern) -> &'static str {
    match lit {
        LiteralPattern::Int(_) => "Int",
        LiteralPattern::Float(_) => "Float",
        LiteralPattern::Bool(_) => "Bool",
        LiteralPattern::Str(_) => "Str",
    }
}

fn pattern_scalar_kind(lit: &LiteralPattern) -> ScalarKind {
    match lit {
        LiteralPattern::Int(_) => ScalarKind::Int,
        LiteralPattern::Float(_) => ScalarKind::Float,
        LiteralPattern::Bool(_) => ScalarKind::Bool,
        LiteralPattern::Str(_) => ScalarKind::Str,
    }
}

fn pattern_has_literal(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Literal { .. } | Pattern::Range { .. } => true,
        Pattern::Wildcard { .. } | Pattern::Binding { .. } => false,
        Pattern::Tuple { elems, .. } => elems.iter().any(pattern_has_literal),
        Pattern::Struct { fields, .. } => fields.iter().any(|(_, p)| pattern_has_literal(p)),
        Pattern::Variant { fields, .. } => fields.iter().any(pattern_has_literal),
        Pattern::Or { alternatives, .. } => alternatives.iter().any(pattern_has_literal),
    }
}

/// Normalized pattern used for coverage checking. Or-patterns are expanded
/// into multiple rows; bindings are treated as wildcards.
#[derive(Clone, Debug)]
enum NPat {
    Wild,
    Bind,
    Ctor(CtorKind, Vec<NPat>),
}

#[derive(Clone, Debug)]
enum CtorKind {
    Enum(usize),
    Tuple,
    Struct,
    Bool(bool),
    Int(i64),
    Float(f64),
    IntRange(i64, i64, bool),
    FloatRange(f64, f64, bool),
    Str(String),
}

impl PartialEq for CtorKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (CtorKind::Enum(a), CtorKind::Enum(b)) => a == b,
            (CtorKind::Tuple, CtorKind::Tuple) => true,
            (CtorKind::Struct, CtorKind::Struct) => true,
            (CtorKind::Bool(a), CtorKind::Bool(b)) => a == b,
            (CtorKind::Int(a), CtorKind::Int(b)) => a == b,
            (CtorKind::Float(a), CtorKind::Float(b)) => a == b,
            (CtorKind::IntRange(a1, b1, i1), CtorKind::IntRange(a2, b2, i2)) => {
                a1 == a2 && b1 == b2 && i1 == i2
            }
            (CtorKind::FloatRange(a1, b1, i1), CtorKind::FloatRange(a2, b2, i2)) => {
                a1 == a2 && b1 == b2 && i1 == i2
            }
            (CtorKind::Str(a), CtorKind::Str(b)) => a == b,
            _ => false,
        }
    }
}

fn merge_bindings<T: Clone + PartialEq>(
    dest: &mut Vec<(String, T)>,
    src: Vec<(String, T)>,
    line: usize,
) -> Result<(), String> {
    for (name, ty) in src {
        if dest.iter().any(|(n, _)| n == &name) {
            return Err(format!("{}: duplicate binding `{}` in pattern", line, name));
        }
        dest.push((name, ty));
    }
    Ok(())
}

fn same_bindings<T: PartialEq>(a: &[(String, T)], b: &[(String, T)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(n, t)| b.iter().any(|(m, u)| m == n && u == t))
}

fn cross_products(fields: &[Vec<NPat>]) -> Vec<Vec<NPat>> {
    let mut acc: Vec<Vec<NPat>> = vec![Vec::new()];
    for opts in fields {
        let mut next = Vec::with_capacity(acc.len() * opts.len());
        for prefix in &acc {
            for opt in opts {
                let mut v = prefix.clone();
                v.push(opt.clone());
                next.push(v);
            }
        }
        acc = next;
    }
    acc
}

fn wrap_ctor(ctor: CtorKind, fields: Vec<Vec<NPat>>) -> Vec<NPat> {
    cross_products(&fields)
        .into_iter()
        .map(|args| NPat::Ctor(ctor.clone(), args))
        .collect()
}

fn normalize_pattern<V: MatchTypes>(
    view: &V,
    ty: &V::Ty,
    pattern: &Pattern,
    ctx: Option<&str>,
) -> Result<(Vec<NPat>, Vec<(String, V::Ty)>), String> {
    match pattern {
        Pattern::Wildcard { .. } => Ok((vec![NPat::Wild], Vec::new())),
        Pattern::Binding { name, .. } => Ok((vec![NPat::Bind], vec![(name.clone(), ty.clone())])),
        Pattern::Literal { value, line } => {
            let expected = match view.shape(ty) {
                TypeKind::Scalar(kind) => kind,
                _ => ScalarKind::Other,
            };
            let found = pattern_scalar_kind(value);
            if expected != found || expected == ScalarKind::Other {
                let where_ctx = ctx.unwrap_or("pattern");
                return Err(format!(
                    "{}: {} has type {}, found {} literal",
                    line,
                    where_ctx,
                    view.type_name(ty),
                    literal_name(value)
                ));
            }
            let ctor = match value {
                LiteralPattern::Int(n) => CtorKind::Int(*n),
                LiteralPattern::Float(f) => CtorKind::Float(*f),
                LiteralPattern::Bool(b) => CtorKind::Bool(*b),
                LiteralPattern::Str(s) => CtorKind::Str(s.clone()),
            };
            Ok((vec![NPat::Ctor(ctor, Vec::new())], Vec::new()))
        }
        Pattern::Range {
            start,
            end,
            inclusive,
            line,
        } => {
            let expected = match view.shape(ty) {
                TypeKind::Scalar(kind) => kind,
                _ => ScalarKind::Other,
            };
            let sk = pattern_scalar_kind(start);
            let ek = pattern_scalar_kind(end);
            if sk != ek || !matches!(sk, ScalarKind::Int | ScalarKind::Float) {
                return Err(format!(
                    "{}: range pattern endpoints must both be Int or both be Float",
                    line
                ));
            }
            if expected != sk {
                let where_ctx = ctx.unwrap_or("pattern");
                return Err(format!(
                    "{}: {} has type {}, found {} range pattern",
                    line,
                    where_ctx,
                    view.type_name(ty),
                    literal_name(start)
                ));
            }
            let ctor = match (start, end) {
                (LiteralPattern::Int(a), LiteralPattern::Int(b)) => {
                    CtorKind::IntRange(*a, *b, *inclusive)
                }
                (LiteralPattern::Float(a), LiteralPattern::Float(b)) => {
                    CtorKind::FloatRange(*a, *b, *inclusive)
                }
                _ => unreachable!(),
            };
            Ok((vec![NPat::Ctor(ctor, Vec::new())], Vec::new()))
        }
        Pattern::Tuple { elems, line } => {
            let elem_tys = match view.shape(ty) {
                TypeKind::Tuple(elems) => elems,
                _ => {
                    return Err(format!(
                        "{}: tuple pattern cannot match value of type {}",
                        line,
                        view.type_name(ty)
                    ))
                }
            };
            if elems.len() != elem_tys.len() {
                return Err(format!(
                    "{}: tuple pattern has {} element(s), but tuple type {} has {}",
                    line,
                    elems.len(),
                    view.type_name(ty),
                    elem_tys.len()
                ));
            }
            let mut bindings = Vec::new();
            let mut field_alts = Vec::new();
            for (i, (elem, ety)) in elems.iter().zip(elem_tys.iter()).enumerate() {
                let field_ctx = format!("tuple pattern element {}", i + 1);
                let (alts, bs) =
                    normalize_pattern(view, ety, elem, Some(&field_ctx)).map_err(|e| {
                        // Keep detailed enum/struct context errors from nested patterns.
                        if e.starts_with(&format!("{}: ", pattern_line(elem))) {
                            e
                        } else {
                            format!("{}: {}", line, e)
                        }
                    })?;
                merge_bindings(&mut bindings, bs, *line)?;
                field_alts.push(alts);
            }
            Ok((wrap_ctor(CtorKind::Tuple, field_alts), bindings))
        }
        Pattern::Struct {
            name, fields, line, ..
        } => {
            let (sname, sfields) = match view.shape(ty) {
                TypeKind::Struct { name, fields } => (name, fields),
                _ => {
                    return Err(format!(
                        "{}: struct pattern `{}` cannot match value of type {}",
                        line,
                        display_source_name(name),
                        view.type_name(ty)
                    ))
                }
            };
            let expected_base = display_source_name(&sname);
            let given_base = display_source_name(name);
            if sname != *name && expected_base != given_base {
                return Err(format!(
                    "{}: struct pattern `{}` cannot match value of type {}",
                    line,
                    given_base,
                    view.type_name(ty)
                ));
            }
            let mut by_name: Vec<Option<&Pattern>> = vec![None; sfields.len()];
            for (fname, fpat) in fields {
                let idx = match sfields.iter().position(|(n, _)| n == fname) {
                    Some(i) => i,
                    None => {
                        return Err(format!(
                            "{}: struct `{}` has no field `{}` in pattern",
                            line, expected_base, fname
                        ))
                    }
                };
                by_name[idx] = Some(fpat);
            }
            let mut bindings = Vec::new();
            let mut field_alts = Vec::new();
            for (i, ((fname, fty), pat_opt)) in sfields.iter().zip(by_name.iter()).enumerate() {
                let _ = i;
                match pat_opt {
                    None => field_alts.push(vec![NPat::Wild]),
                    Some(fpat) => {
                        let field_ctx = format!(
                            "pattern `{}.{}` field",
                            expected_base,
                            display_source_name(fname)
                        );
                        let (alts, bs) = normalize_pattern(view, fty, fpat, Some(&field_ctx))?;
                        merge_bindings(&mut bindings, bs, *line)?;
                        field_alts.push(alts);
                    }
                }
            }
            Ok((wrap_ctor(CtorKind::Struct, field_alts), bindings))
        }
        Pattern::Variant {
            enum_name,
            variant,
            fields,
            line,
        } => {
            let shape = view.shape(ty);
            let (ename, variants) = match shape {
                TypeKind::Enum { name, variants } => (name, variants),
                _ => {
                    // Preserve the classic top-level `match x { name => ... }`
                    // form as a whole-value binding when the scrutinee is not
                    // an enum.
                    if enum_name.is_none() && fields.is_empty() {
                        return Ok((vec![NPat::Bind], vec![(variant.clone(), ty.clone())]));
                    }
                    return Err(format!(
                        "{}: enum pattern `{}` cannot match value of type {}",
                        line,
                        if enum_name.is_some() {
                            format!(
                                "{}.{}",
                                display_source_name(enum_name.as_deref().unwrap_or("")),
                                variant
                            )
                        } else {
                            variant.clone()
                        },
                        view.type_name(ty)
                    ));
                }
            };
            let display_enum = display_source_name(&ename).to_string();
            if let Some(q) = enum_name {
                let q_display = display_source_name(q);
                if q != &ename && q_display != display_enum {
                    return Err(format!(
                        "{}: pattern enum `{}` does not match value of enum `{}`",
                        line, q_display, display_enum
                    ));
                }
            }
            let (idx, field_tys) =
                match variants.iter().enumerate().find(|(_, (n, _))| n == variant) {
                    Some((i, (_, fs))) => (i, fs.clone()),
                    None => {
                        return Err(format!(
                            "{}: enum `{}` has no variant `{}`",
                            line, display_enum, variant
                        ))
                    }
                };
            if fields.len() != field_tys.len() {
                return Err(format!(
                    "{}: pattern `{}.{}` expects {} binding(s), got {}",
                    line,
                    display_enum,
                    variant,
                    field_tys.len(),
                    fields.len()
                ));
            }
            let mut bindings = Vec::new();
            let mut field_alts = Vec::new();
            for (i, (fp, fty)) in fields.iter().zip(field_tys.iter()).enumerate() {
                let field_ctx = format!("pattern `{}.{}` field {}", display_enum, variant, i + 1);
                let (alts, bs) = normalize_pattern(view, fty, fp, Some(&field_ctx))?;
                merge_bindings(&mut bindings, bs, *line)?;
                field_alts.push(alts);
            }
            Ok((wrap_ctor(CtorKind::Enum(idx), field_alts), bindings))
        }
        Pattern::Or { alternatives, line } => {
            if alternatives.is_empty() {
                return Err(format!("{}: empty or-pattern", line));
            }
            let mut all_alts = Vec::new();
            let mut first_bindings: Option<Vec<(String, V::Ty)>> = None;
            for alt in alternatives {
                if matches!(alt, Pattern::Wildcard { .. }) {
                    return Err(format!(
                        "{}: `_` cannot be combined with `|` in a pattern",
                        pattern_line(alt)
                    ));
                }
                let (alts, bs) = normalize_pattern(view, ty, alt, ctx)?;
                if let Some(first) = &first_bindings {
                    if !same_bindings(first, &bs) {
                        return Err(format!(
                            "{}: or-pattern alternatives must bind the same names with the same types",
                            pattern_line(alt)
                        ));
                    }
                } else {
                    first_bindings = Some(bs);
                }
                all_alts.extend(alts);
            }
            Ok((all_alts, first_bindings.unwrap_or_default()))
        }
    }
}

/// Validate one arm pattern against the scrutinee type and return its bindings
/// (the first alternative's bindings for an or-pattern).
pub fn pattern_bindings<V: MatchTypes>(
    view: &V,
    ty: &V::Ty,
    pattern: &Pattern,
) -> Result<Vec<(String, V::Ty)>, String> {
    Ok(normalize_pattern(view, ty, pattern, None)?.1)
}

fn ctor_fields<V: MatchTypes>(view: &V, ty: &V::Ty, ctor: &CtorKind) -> Vec<V::Ty> {
    match (view.shape(ty), ctor) {
        (TypeKind::Enum { variants, .. }, CtorKind::Enum(i)) => variants
            .get(*i)
            .map(|(_, fs)| fs.clone())
            .unwrap_or_default(),
        (TypeKind::Tuple(elems), CtorKind::Tuple) => elems,
        (TypeKind::Struct { fields, .. }, CtorKind::Struct) => {
            fields.into_iter().map(|(_, t)| t).collect()
        }
        _ => Vec::new(),
    }
}

fn finite_ctors<V: MatchTypes>(view: &V, ty: &V::Ty) -> Option<Vec<(CtorKind, Vec<V::Ty>)>> {
    match view.shape(ty) {
        TypeKind::Enum { variants, .. } => Some(
            variants
                .into_iter()
                .enumerate()
                .map(|(i, (_, fs))| (CtorKind::Enum(i), fs))
                .collect(),
        ),
        TypeKind::Tuple(elems) => Some(vec![(CtorKind::Tuple, elems)]),
        TypeKind::Struct { fields, .. } => Some(vec![(
            CtorKind::Struct,
            fields.into_iter().map(|(_, t)| t).collect(),
        )]),
        TypeKind::Scalar(ScalarKind::Bool) => Some(vec![
            (CtorKind::Bool(false), Vec::new()),
            (CtorKind::Bool(true), Vec::new()),
        ]),
        TypeKind::Scalar(_) => None,
    }
}

fn specialize_matrix(matrix: &[Vec<NPat>], ctor: &CtorKind, arity: usize) -> Vec<Vec<NPat>> {
    let mut out = Vec::new();
    for row in matrix {
        let Some((head, tail)) = row.split_first() else {
            continue;
        };
        match head {
            NPat::Wild | NPat::Bind => {
                let mut r = vec![NPat::Wild; arity];
                r.extend_from_slice(tail);
                out.push(r);
            }
            NPat::Ctor(c, args) if c == ctor => {
                let mut r = args.clone();
                r.extend_from_slice(tail);
                out.push(r);
            }
            _ => {}
        }
    }
    out
}

fn default_matrix(matrix: &[Vec<NPat>]) -> Vec<Vec<NPat>> {
    let mut out = Vec::new();
    for row in matrix {
        if let Some((NPat::Wild | NPat::Bind, tail)) = row.split_first() {
            out.push(tail.to_vec());
        }
    }
    out
}

fn useful<V: MatchTypes>(view: &V, types: &[V::Ty], matrix: &[Vec<NPat>], row: &[NPat]) -> bool {
    if row.is_empty() {
        return matrix.is_empty();
    }
    let ty = &types[0];
    let rest_types = &types[1..];
    let rest_row = &row[1..];
    match &row[0] {
        NPat::Ctor(ctor, args) => {
            let field_tys = ctor_fields(view, ty, ctor);
            let mut new_types = field_tys.clone();
            new_types.extend_from_slice(rest_types);
            let spec = specialize_matrix(matrix, ctor, args.len());
            let mut new_row = args.clone();
            new_row.extend_from_slice(rest_row);
            useful(view, &new_types, &spec, &new_row)
        }
        NPat::Wild | NPat::Bind => match finite_ctors(view, ty) {
            Some(ctors) => {
                let mut present: Vec<CtorKind> = Vec::new();
                for mrow in matrix {
                    if let Some((NPat::Ctor(c, _), _)) = mrow.split_first() {
                        if !present.contains(c) {
                            present.push(c.clone());
                        }
                    }
                }
                let complete = ctors.iter().all(|(c, _)| present.contains(c));
                if complete {
                    for (ctor, field_tys) in ctors {
                        let arity = field_tys.len();
                        let spec = specialize_matrix(matrix, &ctor, arity);
                        let mut new_types = field_tys;
                        new_types.extend_from_slice(rest_types);
                        let mut new_row = vec![NPat::Wild; arity];
                        new_row.extend_from_slice(rest_row);
                        if useful(view, &new_types, &spec, &new_row) {
                            return true;
                        }
                    }
                    false
                } else {
                    let def = default_matrix(matrix);
                    useful(view, rest_types, &def, rest_row)
                }
            }
            None => {
                let def = default_matrix(matrix);
                useful(view, rest_types, &def, rest_row)
            }
        },
    }
}

fn variant_label<V: MatchTypes>(view: &V, ty: &V::Ty, pat: &Pattern) -> Option<String> {
    match pat {
        Pattern::Variant { variant, .. } => match view.shape(ty) {
            TypeKind::Enum { name, .. } => {
                Some(format!("`{}.{}`", display_source_name(&name), variant))
            }
            _ => None,
        },
        _ => None,
    }
}

fn alt_pattern<'a>(pattern: &'a Pattern, idx: usize) -> &'a Pattern {
    match pattern {
        Pattern::Or { alternatives, .. } => alternatives.get(idx).unwrap_or(pattern),
        _ => pattern,
    }
}

fn unreachable_error<V: MatchTypes>(
    view: &V,
    ty: &V::Ty,
    arm: &MatchArm,
    alts: &[NPat],
    alt_idx: usize,
    unguarded_rows: &[Vec<NPat>],
    earlier_alt_rows: &[Vec<NPat>],
    unguarded_wild: Option<usize>,
) -> String {
    let is_or = matches!(arm.pattern, Pattern::Or { .. }) || alts.len() > 1;
    let row = &alts[alt_idx];
    if is_or {
        let target = alt_pattern(&arm.pattern, alt_idx);
        let pline = pattern_line(target);
        let label = variant_label(view, ty, target);
        let covered_before = !useful(
            view,
            std::slice::from_ref(ty),
            unguarded_rows,
            std::slice::from_ref(row),
        );
        let same_as_earlier = earlier_alt_rows
            .iter()
            .any(|r| r.len() == 1 && format!("{:?}", r[0]) == format!("{:?}", row));
        let reason = if covered_before {
            "is already covered".to_string()
        } else if same_as_earlier {
            "appears twice".to_string()
        } else {
            "is already covered by an earlier alternative".to_string()
        };
        match label {
            Some(l) => format!(
                "{}: unreachable pattern alternative: variant {} {}",
                pline, l, reason
            ),
            None => format!(
                "{}: unreachable pattern alternative: pattern {}",
                pline, reason
            ),
        }
    } else {
        let pline = pattern_line(&arm.pattern);
        if let Some(wline) = unguarded_wild {
            return format!(
                "{}: unreachable match arm: wildcard `_` at line {} already matches every value",
                pline, wline
            );
        }
        if matches!(arm.pattern, Pattern::Wildcard { .. }) {
            return match view.shape(ty) {
                TypeKind::Enum { .. } => format!(
                    "{}: unreachable match arm: all variants are already covered",
                    pline
                ),
                _ => format!(
                    "{}: unreachable match arm: all values are already covered",
                    pline
                ),
            };
        }
        if let Some(l) = variant_label(view, ty, &arm.pattern) {
            return format!(
                "{}: unreachable match arm: variant {} is already covered",
                pline, l
            );
        }
        format!(
            "{}: unreachable match arm: pattern at line {} is already covered",
            pline, pline
        )
    }
}

/// Validate all arms, check reachability and require exhaustive coverage.
/// Guarded arms are validated but do not count toward coverage.
pub fn check_match<V: MatchTypes>(
    view: &V,
    ty: &V::Ty,
    arms: &[MatchArm],
    line: usize,
) -> Result<(), String> {
    let mut unguarded_rows: Vec<Vec<NPat>> = Vec::new();
    let mut unguarded_wild: Option<usize> = None;
    let mut guarded_present = false;
    let mut literal_present = false;
    let types = vec![ty.clone()];

    for arm in arms {
        let (alts, _bindings) = normalize_pattern(view, ty, &arm.pattern, None)?;
        if pattern_has_literal(&arm.pattern) {
            literal_present = true;
        }
        let is_or = matches!(arm.pattern, Pattern::Or { .. }) || alts.len() > 1;
        let mut earlier_alt_rows: Vec<Vec<NPat>> = Vec::new();
        for (idx, row) in alts.iter().enumerate() {
            let mut test = unguarded_rows.clone();
            test.extend(earlier_alt_rows.clone());
            let row_vec = vec![row.clone()];
            if !useful(view, &types, &test, &row_vec) {
                return Err(unreachable_error(
                    view,
                    ty,
                    arm,
                    &alts,
                    idx,
                    &unguarded_rows,
                    &earlier_alt_rows,
                    unguarded_wild,
                ));
            }
            if is_or {
                earlier_alt_rows.push(row_vec.clone());
            }
        }
        if arm.guard.is_some() {
            guarded_present = true;
        } else {
            if matches!(arm.pattern, Pattern::Wildcard { .. }) {
                unguarded_wild = Some(pattern_line(&arm.pattern));
            }
            for row in alts {
                unguarded_rows.push(vec![row]);
            }
        }
    }

    let wild_row = vec![NPat::Wild];
    if !useful(view, &types, &unguarded_rows, &wild_row) {
        return Ok(());
    }

    let missing: Vec<String> = match view.shape(ty) {
        TypeKind::Enum { name, variants } => {
            let display = display_source_name(&name).to_string();
            let mut out = Vec::new();
            for (i, (vname, fields)) in variants.iter().enumerate() {
                let row = vec![NPat::Ctor(
                    CtorKind::Enum(i),
                    vec![NPat::Wild; fields.len()],
                )];
                if useful(view, &types, &unguarded_rows, &row) {
                    out.push(format!("`{}.{}`", display, vname));
                }
            }
            out
        }
        TypeKind::Scalar(ScalarKind::Bool) => {
            let mut out = Vec::new();
            for b in [false, true] {
                let row = vec![NPat::Ctor(CtorKind::Bool(b), Vec::new())];
                if useful(view, &types, &unguarded_rows, &row) {
                    out.push(format!("`{}`", b));
                }
            }
            out
        }
        _ => Vec::new(),
    };

    let mut msg = if !missing.is_empty() {
        format!(
            "{}: non-exhaustive `match`: missing {}",
            line,
            missing.join(", ")
        )
    } else {
        format!(
            "{}: non-exhaustive `match`: not all values of {} are covered",
            line,
            view.type_name(ty)
        )
    };
    let mut notes = Vec::new();
    if guarded_present {
        notes.push("guarded arms do not count toward coverage".to_string());
    }
    if literal_present && matches!(view.shape(ty), TypeKind::Enum { .. }) {
        notes.push(
            "literal patterns do not count toward coverage; add a binding or `_` arm".to_string(),
        );
    }
    if !notes.is_empty() {
        msg.push_str(&format!(" ({})", notes.join("; ")));
    }
    Err(msg)
}
