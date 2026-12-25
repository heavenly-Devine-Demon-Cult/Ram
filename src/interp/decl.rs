use super::*;

/// Validates struct declarations: unique/known field names, no Unit fields,
/// and no recursive by-value struct cycles (the C backend cannot represent
/// those, so both modes reject them).
pub(crate) fn validate_structs(
    structs: &HashMap<String, &StructDef>,
    enums: &HashMap<String, &EnumDef>,
) -> Result<(), String> {
    pub(crate) fn collect_deps(t: &Type, enums: &HashMap<String, &EnumDef>, out: &mut Vec<String>) {
        match t {
            Type::Struct(n) if !enums.contains_key(n) => out.push(n.clone()),
            Type::Array(inner) | Type::Option(inner) | Type::Map(inner) => {
                collect_deps(inner, enums, out)
            }
            Type::Result(ok, err) => {
                collect_deps(ok, enums, out);
                collect_deps(err, enums, out);
            }
            Type::Tuple(elems) => {
                for inner in elems {
                    collect_deps(inner, enums, out);
                }
            }
            Type::Generic(_, args) => {
                for inner in args {
                    collect_deps(inner, enums, out);
                }
            }
            // A function value is a pointer behind a closure; it does not make
            // the enclosing struct recursive by value.
            Type::Func(_, _) => {}
            _ => {}
        }
    }
    pub(crate) fn has_unit(t: &Type) -> bool {
        match t {
            Type::Unit => true,
            Type::Array(i) | Type::Option(i) | Type::Map(i) => has_unit(i),
            Type::Result(a, b) => has_unit(a) || has_unit(b),
            Type::Tuple(elems) => elems.iter().any(has_unit),
            Type::Generic(_, args) => args.iter().any(has_unit),
            Type::Func(_, _) => false,
            _ => false,
        }
    }
    pub(crate) fn check_func_names(
        t: &Type,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
    ) -> Result<(), String> {
        match t {
            Type::Int | Type::Float | Type::Bool | Type::Str | Type::Unit => Ok(()),
            Type::Array(i) | Type::Option(i) | Type::Map(i) => check_func_names(i, structs, enums),
            Type::Result(a, b) => {
                check_func_names(a, structs, enums)?;
                check_func_names(b, structs, enums)
            }
            Type::Tuple(es) => {
                for e in es {
                    check_func_names(e, structs, enums)?;
                }
                Ok(())
            }
            Type::Struct(n) => {
                if structs.contains_key(n) || enums.contains_key(n) {
                    Ok(())
                } else {
                    Err(format!("unknown type `{}` in function type", n))
                }
            }
            Type::Generic(_, args) => {
                for a in args {
                    check_func_names(a, structs, enums)?;
                }
                Ok(())
            }
            Type::Func(ps, ret) => {
                for p in ps {
                    if matches!(p, Type::Unit) {
                        return Err("function parameter cannot have type Unit".to_string());
                    }
                    check_func_names(p, structs, enums)?;
                }
                if !matches!(ret.as_ref(), Type::Unit) {
                    check_func_names(ret, structs, enums)?;
                }
                Ok(())
            }
            Type::Param(_) => Ok(()),
        }
    }
    pub(crate) fn visit(
        name: &str,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
        state: &mut HashMap<String, u8>,
    ) -> Result<(), String> {
        match state.get(name).copied().unwrap_or(0) {
            1 => {
                return Err(format!(
                    "recursive struct types are not supported (involving `{}`)",
                    name
                ))
            }
            2 => return Ok(()),
            _ => {}
        }
        state.insert(name.to_string(), 1);
        let sd = structs[name];
        for (_, t) in &sd.fields {
            let mut ds = Vec::new();
            collect_deps(t, enums, &mut ds);
            for d in ds {
                if !structs.contains_key(&d) {
                    return Err(format!(
                        "{}: struct `{}` has a field of unknown struct type `{}`",
                        sd.line, sd.name, d
                    ));
                }
                visit(&d, structs, enums, state)?;
            }
        }
        state.insert(name.to_string(), 2);
        Ok(())
    }
    let mut state: HashMap<String, u8> = HashMap::new();
    for sd in structs.values() {
        if sd.fields.is_empty() {
            return Err(format!(
                "{}: struct `{}` must have at least one field",
                sd.line, sd.name
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for (fname, fty) in &sd.fields {
            if !seen.insert(fname.as_str()) {
                return Err(format!(
                    "{}: duplicate field `{}` in struct `{}`",
                    sd.line, fname, sd.name
                ));
            }
            if has_unit(fty) {
                return Err(format!(
                    "{}: field `{}` of struct `{}` cannot have type Unit",
                    sd.line, fname, sd.name
                ));
            }
            if let Type::Func(ps, ret) = fty {
                for pt in ps {
                    if matches!(pt, Type::Unit) {
                        return Err(format!(
                            "{}: field `{}` of struct `{}`: function parameter cannot have type Unit",
                            sd.line, fname, sd.name
                        ));
                    }
                    check_func_names(pt, structs, enums).map_err(|e| {
                        format!(
                            "{}: field `{}` of struct `{}`: {}",
                            sd.line, fname, sd.name, e
                        )
                    })?;
                }
                if !matches!(ret.as_ref(), Type::Unit) {
                    check_func_names(ret, structs, enums).map_err(|e| {
                        format!(
                            "{}: field `{}` of struct `{}`: {}",
                            sd.line, fname, sd.name, e
                        )
                    })?;
                }
            }
        }
        visit(sd.name.as_str(), structs, enums, &mut state)?;
    }
    Ok(())
}

/// Validates enum declarations: at least one variant, unique variant names,
/// and scalar payload fields only (Int, Float, Bool, Str).
pub(crate) fn validate_enums(
    structs: &HashMap<String, &StructDef>,
    enums: &HashMap<String, &EnumDef>,
) -> Result<(), String> {
    pub(crate) fn check_type(
        t: &Type,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
    ) -> Result<(), String> {
        match t {
            Type::Int | Type::Float | Type::Bool | Type::Str => Ok(()),
            Type::Unit => Err("payload field cannot have type Unit".to_string()),
            Type::Param(p) => Err(format!("unknown type `{}`", p)),
            Type::Func(params, ret) => {
                for p in params {
                    if matches!(p, Type::Unit) {
                        return Err("function parameter cannot have type Unit".to_string());
                    }
                    check_type(p, structs, enums)?;
                }
                if !matches!(ret.as_ref(), Type::Unit) {
                    check_type(ret, structs, enums)?;
                }
                Ok(())
            }
            Type::Generic(_, args) => {
                for a in args {
                    check_type(a, structs, enums)?;
                }
                Ok(())
            }
            Type::Struct(n) => {
                if structs.contains_key(n) || enums.contains_key(n) {
                    Ok(())
                } else {
                    Err(format!("unknown type `{}`", n))
                }
            }
            Type::Array(inner) | Type::Option(inner) => {
                if matches!(inner.as_ref(), Type::Unit) {
                    return Err("Option/array payload cannot contain Unit".to_string());
                }
                check_type(inner, structs, enums)
            }
            Type::Result(a, b) => {
                if matches!(a.as_ref(), Type::Unit) || matches!(b.as_ref(), Type::Unit) {
                    return Err("Result payload types cannot be Unit".to_string());
                }
                check_type(a, structs, enums)?;
                check_type(b, structs, enums)
            }
            Type::Map(inner) => {
                if matches!(inner.as_ref(), Type::Unit) {
                    return Err("Map element type cannot be Unit".to_string());
                }
                check_type(inner, structs, enums)
            }
            Type::Tuple(elems) => {
                for e in elems {
                    if matches!(e, Type::Unit) {
                        return Err("tuple payload cannot contain Unit".to_string());
                    }
                    check_type(e, structs, enums)?;
                }
                Ok(())
            }
        }
    }
    let mut names: Vec<&EnumDef> = enums.values().copied().collect();
    names.sort_by(|a, b| a.name.cmp(&b.name));
    for ed in names {
        if ed.variants.is_empty() {
            return Err(format!(
                "{}: enum `{}` must have at least one variant",
                ed.line, ed.name
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for v in &ed.variants {
            if !seen.insert(v.name.as_str()) {
                return Err(format!(
                    "{}: duplicate variant `{}` in enum `{}`",
                    v.line, v.name, ed.name
                ));
            }
            for fty in &v.fields {
                check_type(fty, structs, enums).map_err(|e| {
                    format!(
                        "{}: enum `{}`, variant `{}`: {}",
                        v.line, ed.name, v.name, e
                    )
                })?;
            }
        }
    }
    Ok(())
}

/// Variant shapes for user enums and for built-in Option/Result instances.
pub(crate) fn enum_variants_for(
    enums: &HashMap<String, &EnumDef>,
    name: &str,
    args: &[Type],
) -> Option<Vec<(String, Vec<Type>)>> {
    match (name, args) {
        ("Option", [t]) => Some(vec![
            ("Some".to_string(), vec![t.clone()]),
            ("None".to_string(), vec![]),
        ]),
        ("Result", [ok, err]) => Some(vec![
            ("Ok".to_string(), vec![ok.clone()]),
            ("Err".to_string(), vec![err.clone()]),
        ]),
        _ => enums.get(name).map(|ed| {
            ed.variants
                .iter()
                .map(|v| (v.name.clone(), v.fields.clone()))
                .collect()
        }),
    }
}

pub(crate) fn synthetic_enum_def(name: &str, args: &[Type]) -> Option<EnumDef> {
    let vs = match (name, args) {
        ("Option", [t]) => vec![
            EnumVariant {
                name: "Some".into(),
                fields: vec![t.clone()],
                line: 0,
            },
            EnumVariant {
                name: "None".into(),
                fields: vec![],
                line: 0,
            },
        ],
        ("Result", [ok, err]) => vec![
            EnumVariant {
                name: "Ok".into(),
                fields: vec![ok.clone()],
                line: 0,
            },
            EnumVariant {
                name: "Err".into(),
                fields: vec![err.clone()],
                line: 0,
            },
        ],
        _ => return None,
    };
    Some(EnumDef {
        name: name.to_string(),
        is_pub: false,
        type_params: Vec::new(),
        variants: vs,
        line: 0,
    })
}

/// Validate a built-in enum variant and return its payload field types.
pub(crate) fn builtin_variant_fields(
    enum_name: &str,
    variant: &str,
    concrete: &[Type],
    arg_count: usize,
    line: usize,
) -> Result<Vec<Type>, String> {
    let (fields, good): (Vec<Type>, bool) = match (enum_name, variant, concrete) {
        ("Option", "Some", [t]) => (vec![t.clone()], true),
        ("Option", "None", [_]) => (vec![], true),
        ("Result", "Ok", [ok, _]) => (vec![ok.clone()], true),
        ("Result", "Err", [_, err]) => (vec![err.clone()], true),
        ("Option", _, _) => {
            return Err(format!(
                "{}: `Option` has no variant `{}` (expected `Some` or `None`)",
                line, variant
            ))
        }
        ("Result", _, _) => {
            return Err(format!(
                "{}: `Result` has no variant `{}` (expected `Ok` or `Err`)",
                line, variant
            ))
        }
        _ => (vec![], false),
    };
    if !good {
        return Err(format!("{}: invalid built-in enum type", line));
    }
    if fields.len() != arg_count {
        return Err(format!(
            "{}: variant `{}.{}` expects {} value(s), got {}",
            line,
            enum_name,
            variant,
            fields.len(),
            arg_count
        ));
    }
    Ok(fields)
}

/// Resolve the concrete type arguments and payload field types of a built-in
/// `Option` / `Result` constructor. `args` are already evaluated.
pub(crate) fn resolve_builtin_init(
    enum_name: &str,
    type_args: &[Type],
    variant: &str,
    args: &[Value],
    expected: Option<&Type>,
    line: usize,
) -> Result<(Vec<Type>, Vec<Type>), String> {
    match enum_name {
        "Option" => {
            let t = if let [t] = type_args {
                t.clone()
            } else if let Some(Type::Option(t)) = expected {
                (**t).clone()
            } else if variant == "Some" && args.len() == 1 {
                args[0].type_of()
            } else {
                return Err(format!(
                    "{}: cannot infer the type of `Option.{}`; write `Option<Int>.{}` (for example `Option<Int>.None`) or add a type annotation",
                    line, variant, variant
                ));
            };
            if matches!(t, Type::Unit) {
                return Err(format!("{}: Option<Unit> is not supported", line));
            }
            let fields = match variant {
                "Some" => vec![t.clone()],
                "None" => vec![],
                _ => {
                    return Err(format!(
                        "{}: `Option` has no variant `{}` (expected `Some` or `None`)",
                        line, variant
                    ))
                }
            };
            if args.len() != fields.len() {
                return Err(format!(
                    "{}: variant `Option.{}` expects {} value(s), got {}",
                    line,
                    variant,
                    fields.len(),
                    args.len()
                ));
            }
            Ok((vec![t], fields))
        }
        "Result" => {
            let (ok, err) = if let [ok, err] = type_args {
                (ok.clone(), err.clone())
            } else if let Some(Type::Result(ok, err)) = expected {
                ((**ok).clone(), (**err).clone())
            } else {
                return Err(format!(
                    "{}: cannot infer the type of `Result.{}`; write `Result<T, E>.{}` (for example `Result<Int, Str>.Ok(1)`) or add a type annotation",
                    line, variant, variant
                ));
            };
            let fields = match variant {
                "Ok" => vec![ok.clone()],
                "Err" => vec![err.clone()],
                _ => {
                    return Err(format!(
                        "{}: `Result` has no variant `{}` (expected `Ok` or `Err`)",
                        line, variant
                    ))
                }
            };
            if args.len() != fields.len() {
                return Err(format!(
                    "{}: variant `Result.{}` expects {} value(s), got {}",
                    line,
                    variant,
                    fields.len(),
                    args.len()
                ));
            }
            Ok((vec![ok, err], fields))
        }
        _ => unreachable!("not a built-in enum"),
    }
}

