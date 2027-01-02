use super::*;

fn replace_self_assoc(t: &Type, assoc: &[(String, Type)]) -> Type {
    match t {
        Type::Associated { base, name } => {
            if matches!(base.as_ref(), Type::Param(n) if n == "Self") {
                if let Some((_, ty)) = assoc.iter().find(|(n, _)| n == name) {
                    return ty.clone();
                }
            }
            Type::Associated {
                base: Box::new(replace_self_assoc(base, assoc)),
                name: name.clone(),
            }
        }
        Type::Array(x) => Type::Array(Box::new(replace_self_assoc(x, assoc))),
        Type::Tuple(xs) => Type::Tuple(xs.iter().map(|x| replace_self_assoc(x, assoc)).collect()),
        Type::Generic(n, xs) => Type::Generic(
            n.clone(),
            xs.iter().map(|x| replace_self_assoc(x, assoc)).collect(),
        ),
        Type::Option(x) => Type::Option(Box::new(replace_self_assoc(x, assoc))),
        Type::Result(a, b) => Type::Result(
            Box::new(replace_self_assoc(a, assoc)),
            Box::new(replace_self_assoc(b, assoc)),
        ),
        Type::Map(x) => Type::Map(Box::new(replace_self_assoc(x, assoc))),
        Type::Iter(x) => Type::Iter(Box::new(replace_self_assoc(x, assoc))),
        Type::Func(ps, r) => Type::Func(
            ps.iter().map(|x| replace_self_assoc(x, assoc)).collect(),
            Box::new(replace_self_assoc(r, assoc)),
        ),
        other => other.clone(),
    }
}

fn instantiate_trait_type(
    t: &Type,
    self_map: &HashMap<String, Type>,
    assoc: &[(String, Type)],
    impls: &[ImplDef],
) -> Result<Type, String> {
    let assoc_subst: Vec<(String, Type)> = assoc
        .iter()
        .map(|(n, ty)| (n.clone(), subst_type(ty, self_map)))
        .collect();
    let replaced = replace_self_assoc(t, &assoc_subst);
    let substituted = subst_type(&replaced, self_map);
    normalize_assoc_type(&substituted, impls)
}

fn standard_builtin_traits() -> Vec<TraitDef> {
    let self_item = Type::Associated {
        base: Box::new(Type::Param("Self".to_string())),
        name: "Item".to_string(),
    };
    let self_into_iter = Type::Associated {
        base: Box::new(Type::Param("Self".to_string())),
        name: "IntoIter".to_string(),
    };
    let self_param = |mutable: bool| Param {
        name: "self".to_string(),
        pattern: None,
        ty: None,
        receiver_mut: mutable,
    };
    let value_param = |name: &str, ty: Type| Param {
        name: name.to_string(),
        pattern: None,
        ty: Some(ty),
        receiver_mut: false,
    };
    let self_ty = || Type::Param("Self".to_string());
    let simple_trait = |name: &str, methods: Vec<TraitMethodSig>| TraitDef {
        name: name.to_string(),
        is_pub: true,
        type_params: Vec::new(),
        bounds: Vec::new(),
        assoc_types: Vec::new(),
        methods,
        line: 0,
    };
    let binary_op = |trait_name: &str, method: &str| {
        simple_trait(
            trait_name,
            vec![TraitMethodSig {
                name: method.to_string(),
                params: vec![self_param(false), value_param("rhs", self_ty())],
                ret: Some(self_ty()),
                body: None,
                line: 0,
            }],
        )
    };
    vec![
        TraitDef {
            name: "Iterator".to_string(),
            is_pub: true,
            type_params: Vec::new(),
            bounds: Vec::new(),
            assoc_types: vec![("Item".to_string(), 0)],
            methods: vec![TraitMethodSig {
                name: "next".to_string(),
                params: vec![self_param(true)],
                ret: Some(Type::Option(Box::new(self_item))),
                body: None,
                line: 0,
            }],
            line: 0,
        },
        TraitDef {
            name: "IntoIterator".to_string(),
            is_pub: true,
            type_params: Vec::new(),
            bounds: Vec::new(),
            assoc_types: vec![("Item".to_string(), 0), ("IntoIter".to_string(), 0)],
            methods: vec![TraitMethodSig {
                name: "into_iter".to_string(),
                params: vec![self_param(false)],
                ret: Some(self_into_iter),
                body: None,
                line: 0,
            }],
            line: 0,
        },
        binary_op("Add", "add"),
        binary_op("Sub", "sub"),
        binary_op("Mul", "mul"),
        binary_op("Div", "div"),
        binary_op("Rem", "rem"),
        simple_trait(
            "Neg",
            vec![TraitMethodSig {
                name: "neg".to_string(),
                params: vec![self_param(false)],
                ret: Some(self_ty()),
                body: None,
                line: 0,
            }],
        ),
        simple_trait(
            "Eq",
            vec![TraitMethodSig {
                name: "eq".to_string(),
                params: vec![self_param(false), value_param("other", self_ty())],
                ret: Some(Type::Bool),
                body: None,
                line: 0,
            }],
        ),
        simple_trait(
            "Ord",
            vec![TraitMethodSig {
                name: "cmp".to_string(),
                params: vec![self_param(false), value_param("other", self_ty())],
                ret: Some(Type::Int),
                body: None,
                line: 0,
            }],
        ),
        simple_trait(
            "Display",
            vec![TraitMethodSig {
                name: "show".to_string(),
                params: vec![self_param(false)],
                ret: Some(Type::Str),
                body: None,
                line: 0,
            }],
        ),
    ]
}

/// Built-in trait names injected by the language prelude.
pub(crate) fn is_builtin_prelude_trait(name: &str) -> bool {
    matches!(
        strip_module_prefixes(name).as_str(),
        "Iterator"
            | "IntoIterator"
            | "Add"
            | "Sub"
            | "Mul"
            | "Div"
            | "Rem"
            | "Neg"
            | "Eq"
            | "Ord"
            | "Display"
    )
}

/// Validate every `dyn Trait` occurrence nested inside a type. Unknown trait
/// names and non-object-safe traits are rejected with a source line.
pub(crate) fn validate_dyn_type(
    t: &Type,
    traits: &HashMap<String, TraitDef>,
    line: usize,
) -> Result<(), String> {
    match t {
        Type::Dyn(trait_name) => {
            let Some(td) = traits.get(trait_name) else {
                return Err(format!(
                    "{}: unknown trait `{}` in `dyn {}`",
                    line,
                    strip_module_prefixes(trait_name),
                    strip_module_prefixes(trait_name)
                ));
            };
            if let Some(why) = trait_object_safety_error(td) {
                return Err(format!("{}: {}", line, why));
            }
            Ok(())
        }
        Type::Array(x) | Type::Option(x) | Type::Map(x) | Type::Iter(x) => {
            validate_dyn_type(x, traits, line)
        }
        Type::Result(a, b) => {
            validate_dyn_type(a, traits, line)?;
            validate_dyn_type(b, traits, line)
        }
        Type::Tuple(xs) | Type::Generic(_, xs) => {
            for x in xs {
                validate_dyn_type(x, traits, line)?;
            }
            Ok(())
        }
        Type::Func(ps, ret) => {
            for p in ps {
                validate_dyn_type(p, traits, line)?;
            }
            validate_dyn_type(ret, traits, line)
        }
        Type::Associated { base, .. } => validate_dyn_type(base, traits, line),
        _ => Ok(()),
    }
}

fn validate_program_dyn_types(
    prog: &[Stmt],
    traits: &HashMap<String, TraitDef>,
) -> Result<(), String> {
    for s in prog {
        match s {
            Stmt::Fn(f) => {
                for p in &f.params {
                    if let Some(t) = &p.ty {
                        validate_dyn_type(t, traits, f.line)?;
                    }
                }
                if let Some(t) = &f.ret {
                    validate_dyn_type(t, traits, f.line)?;
                }
            }
            Stmt::StructDef(sd) => {
                for (_, t) in &sd.fields {
                    validate_dyn_type(t, traits, sd.line)?;
                }
            }
            Stmt::EnumDef(ed) => {
                for v in &ed.variants {
                    for t in &v.fields {
                        validate_dyn_type(t, traits, ed.line)?;
                    }
                }
            }
            Stmt::TraitDef(td) => {
                for m in &td.methods {
                    for p in &m.params {
                        if let Some(t) = &p.ty {
                            validate_dyn_type(t, traits, m.line)?;
                        }
                    }
                    if let Some(t) = &m.ret {
                        validate_dyn_type(t, traits, m.line)?;
                    }
                }
            }
            Stmt::ImplDef(im) => {
                for m in &im.methods {
                    for p in &m.params {
                        if let Some(t) = &p.ty {
                            validate_dyn_type(t, traits, m.line)?;
                        }
                    }
                    if let Some(t) = &m.ret {
                        validate_dyn_type(t, traits, m.line)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether a trait can be used behind `dyn Trait` in this release.
/// Object safety is intentionally conservative: no generic parameters, no
/// generic methods, no associated types, and no `Self` in argument or return
/// positions. Built-in iterator traits are therefore not dyn-compatible yet.
pub(crate) fn trait_object_safety_error(td: &TraitDef) -> Option<String> {
    let tname = strip_module_prefixes(&td.name);
    if !td.type_params.is_empty() {
        return Some(format!(
            "trait `{}` is not object-safe because it has generic type parameters",
            tname
        ));
    }
    if !td.assoc_types.is_empty() {
        return Some(format!(
            "trait `{}` is not object-safe because it declares associated types (trait-object associated-type bindings are not supported yet)",
            tname
        ));
    }
    fn has_self(t: &Type) -> bool {
        match t {
            Type::Param(n) => n == "Self",
            Type::Array(x) | Type::Option(x) | Type::Map(x) | Type::Iter(x) => has_self(x),
            Type::Tuple(xs) | Type::Generic(_, xs) => xs.iter().any(has_self),
            Type::Result(a, b) => has_self(a) || has_self(b),
            Type::Func(ps, r) => ps.iter().any(has_self) || has_self(r),
            Type::Associated { base, .. } => has_self(base),
            _ => false,
        }
    }
    for m in &td.methods {
        if m.params.first().map(|p| p.receiver_mut).unwrap_or(false) {
            return Some(format!(
                "trait `{}` is not object-safe because method `{}` uses a mutable receiver (`mut self`); dynamic mutation through trait objects is not supported yet",
                tname, m.name
            ));
        }
        for p in m.params.iter().skip(1) {
            if p.ty.as_ref().map(has_self).unwrap_or(false) {
                return Some(format!(
                    "trait `{}` is not object-safe because method `{}` uses `Self` in a parameter type",
                    tname, m.name
                ));
            }
        }
        if m.ret.as_ref().map(has_self).unwrap_or(false) {
            return Some(format!(
                "trait `{}` is not object-safe because method `{}` returns `Self` or a type containing it",
                tname, m.name
            ));
        }
    }
    None
}

/// Validate trait declarations, impl blocks and trait bounds, returning the
/// trait/impl tables used by runtime method dispatch.
pub(crate) fn validate_traits<'p>(
    prog: &'p [Stmt],
    fns: &HashMap<&'p str, &'p FnDef>,
) -> Result<(HashMap<String, TraitDef>, Vec<ImplDef>), String> {
    let mut traits: HashMap<String, TraitDef> = HashMap::new();
    for td in standard_builtin_traits() {
        traits.insert(td.name.clone(), td);
    }
    for s in prog {
        if let Stmt::TraitDef(td) = s {
            if is_builtin_prelude_trait(&td.name) {
                return Err(format!(
                    "{}: trait `{}` is reserved for the built-in language prelude",
                    td.line,
                    strip_module_prefixes(&td.name)
                ));
            }
            if traits.contains_key(&td.name) {
                return Err(format!(
                    "{}: duplicate trait `{}`",
                    td.line,
                    strip_module_prefixes(&td.name)
                ));
            }
            if td.methods.is_empty() {
                return Err(format!(
                    "{}: trait `{}` must declare at least one method",
                    td.line,
                    strip_module_prefixes(&td.name)
                ));
            }
            let mut seen_assoc = std::collections::HashSet::new();
            for (an, aline) in &td.assoc_types {
                if !seen_assoc.insert(an.as_str()) {
                    return Err(format!(
                        "{}: duplicate associated type `{}` in trait `{}`",
                        aline,
                        an,
                        strip_module_prefixes(&td.name)
                    ));
                }
            }
            let mut seen = std::collections::HashSet::new();
            for m in &td.methods {
                if !seen.insert(m.name.as_str()) {
                    return Err(format!(
                        "{}: duplicate method `{}` in trait `{}`",
                        m.line,
                        m.name,
                        strip_module_prefixes(&td.name)
                    ));
                }
                if m.params.first().map(|p| p.name.as_str()) != Some("self") {
                    return Err(format!(
                        "{}: first parameter of trait method `{}` must be `self`",
                        m.line, m.name
                    ));
                }
                if m.params.first().map(|p| p.ty.is_some()).unwrap_or(false) {
                    return Err(format!(
                        "{}: trait method `{}` must write `self` without a type annotation",
                        m.line, m.name
                    ));
                }
                for p in m.params.iter().skip(1) {
                    if p.ty.is_none() {
                        return Err(format!(
                            "{}: parameter `{}` of trait method `{}` needs a type annotation",
                            m.line, p.name, m.name
                        ));
                    }
                    if p.receiver_mut {
                        return Err(format!(
                            "{}: `mut`/`cara` receiver modifier is only valid on `self`",
                            m.line
                        ));
                    }
                }
            }
            for (param, refs) in &td.bounds {
                if !td.type_params.contains(param) {
                    return Err(format!(
                        "{}: bound on `{}` in trait `{}` does not name a trait type parameter",
                        td.line,
                        param,
                        strip_module_prefixes(&td.name)
                    ));
                }
                let _ = refs;
            }
            traits.insert(td.name.clone(), td.clone());
        }
    }

    // Bound trait names must exist. (Full satisfaction is checked per call/impl.)
    fn check_bounds(
        traits: &HashMap<String, TraitDef>,
        bounds: &[(String, Vec<TraitRef>)],
        owner: &str,
        line: usize,
    ) -> Result<(), String> {
        for (param, refs) in bounds {
            for tr in refs {
                if !traits.contains_key(&tr.name) {
                    return Err(format!(
                        "{}: unknown trait `{}` in bound for type parameter `{}` of {}",
                        line,
                        strip_module_prefixes(&tr.name),
                        param,
                        owner
                    ));
                }
            }
        }
        Ok(())
    }
    for td in traits.values() {
        check_bounds(
            &traits,
            &td.bounds,
            &format!("trait `{}`", strip_module_prefixes(&td.name)),
            td.line,
        )?;
    }
    for f in fns.values() {
        for (param, _) in &f.bounds {
            if !f.type_params.contains(param) {
                return Err(format!(
                    "{}: bound on `{}` in function `{}` does not name a type parameter",
                    f.line,
                    param,
                    strip_module_prefixes(&f.name)
                ));
            }
        }
        check_bounds(
            &traits,
            &f.bounds,
            &format!("function `{}`", strip_module_prefixes(&f.name)),
            f.line,
        )?;
    }

    let mut impls: Vec<ImplDef> = Vec::new();
    let mut user_types: std::collections::HashSet<String> = std::collections::HashSet::new();
    for s in prog {
        match s {
            Stmt::StructDef(sd) => {
                user_types.insert(sd.name.clone());
            }
            Stmt::EnumDef(ed) => {
                user_types.insert(ed.name.clone());
            }
            _ => {}
        }
    }
    let mut impl_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut inherent_idx = 0usize;
    for s in prog {
        let Stmt::ImplDef(orig_im) = s else { continue };
        let mut owned_im: Option<ImplDef> = None;
        if orig_im.trait_name.is_empty() {
            let synth_name = format!("__inherent_{}", inherent_idx);
            inherent_idx += 1;
            let mut seen_methods: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            let mut sigs = Vec::with_capacity(orig_im.methods.len());
            for m in &orig_im.methods {
                if !seen_methods.insert(m.name.clone()) {
                    return Err(format!(
                        "{}: duplicate inherent method `{}` for `{}`",
                        m.line,
                        m.name,
                        orig_im.target.display()
                    ));
                }
                if m.params.is_empty() || m.params[0].name != "self" {
                    return Err(format!(
                        "{}: inherent method `{}` on `{}` must take `self` or `mut self` as its first parameter",
                        m.line,
                        m.name,
                        orig_im.target.display()
                    ));
                }
                let mut params = m.params.clone();
                if params[0].ty.is_none() {
                    params[0].ty = Some(orig_im.target.clone());
                }
                sigs.push(TraitMethodSig {
                    name: m.name.clone(),
                    params,
                    ret: m.ret.clone(),
                    body: None,
                    line: m.line,
                });
            }
            let synth_trait = TraitDef {
                name: synth_name.clone(),
                is_pub: true,
                type_params: Vec::new(),
                bounds: Vec::new(),
                assoc_types: Vec::new(),
                methods: sigs,
                line: orig_im.line,
            };
            traits.insert(synth_name.clone(), synth_trait);
            let mut cloned = orig_im.clone();
            cloned.trait_name = synth_name;
            owned_im = Some(cloned);
        }
        let im = owned_im.as_ref().unwrap_or(orig_im);
        let tname = strip_module_prefixes(&im.trait_name).to_string();
        let trait_def = traits.get(&im.trait_name).cloned().ok_or_else(|| {
            format!(
                "{}: impl for unknown trait `{}`",
                im.line,
                strip_module_prefixes(&im.trait_name)
            )
        })?;
        if matches!(
            tname.as_str(),
            "Add" | "Sub" | "Mul" | "Div" | "Rem" | "Neg" | "Eq" | "Ord"
        ) {
            let nominal = match &im.target {
                Type::Struct(n) => user_types.contains(n),
                Type::Generic(n, _) => user_types.contains(n),
                _ => false,
            };
            if !nominal {
                return Err(format!(
                    "{}: operator trait `{}` can only be implemented for user-defined struct or enum types; primitive and built-in operators keep their built-in behavior",
                    im.line, tname
                ));
            }
        }
        if im.trait_args.len() != trait_def.type_params.len() {
            return Err(format!(
                "{}: trait `{}` expects {} type argument(s), got {}",
                im.line,
                tname,
                trait_def.type_params.len(),
                im.trait_args.len()
            ));
        }
        for (param, _) in &im.bounds {
            if !im.type_params.contains(param) {
                return Err(format!(
                    "{}: bound on `{}` in impl block does not name an impl type parameter",
                    im.line, param
                ));
            }
        }
        check_bounds(&traits, &im.bounds, "impl block", im.line)?;

        // Associated type binding validation.
        let mut seen_assoc: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (an, _) in &im.trait_assoc {
            if !trait_def.assoc_types.iter().any(|(n, _)| n == an) {
                return Err(format!(
                    "{}: trait `{}` has no associated type `{}`",
                    im.line, tname, an
                ));
            }
            if !seen_assoc.insert(an.clone()) {
                return Err(format!(
                    "{}: duplicate associated type binding `{}` in impl of trait `{}` for {}",
                    im.line,
                    an,
                    tname,
                    im.target.display()
                ));
            }
        }
        for (an, aline) in &trait_def.assoc_types {
            if !seen_assoc.contains(an) {
                return Err(format!(
                    "{}: impl of trait `{}` for {} is missing associated type `{}` (declared at line {})",
                    im.line, tname, im.target.display(), an, aline
                ));
            }
        }

        let trait_arg_keys: Vec<String> = im.trait_args.iter().map(|t| t.key()).collect();
        let key = format!(
            "{}<{}>#{}",
            im.trait_name,
            trait_arg_keys.join(","),
            im.target.key()
        );
        if !impl_keys.insert(key) {
            return Err(format!(
                "{}: duplicate impl of trait `{}` for type {}",
                im.line,
                tname,
                im.target.display()
            ));
        }

        let mut seen_methods = std::collections::HashSet::new();
        let mut check_impls = impls.clone();
        check_impls.push(im.clone());
        let mut self_map: HashMap<String, Type> = HashMap::new();
        self_map.insert("Self".to_string(), im.target.clone());
        for (tp, ta) in trait_def.type_params.iter().zip(im.trait_args.iter()) {
            self_map.insert(tp.clone(), ta.clone());
        }
        for m in &im.methods {
            if !seen_methods.insert(m.name.as_str()) {
                return Err(format!(
                    "{}: duplicate method `{}` in impl of trait `{}` for {}",
                    m.line,
                    m.name,
                    tname,
                    im.target.display()
                ));
            }
            if !m.type_params.is_empty() {
                return Err(format!(
                    "{}: generic method `{}` inside an impl block is not supported yet",
                    m.line, m.name
                ));
            }
            let sig = trait_def
                .methods
                .iter()
                .find(|s| s.name == m.name)
                .ok_or_else(|| {
                    format!(
                        "{}: method `{}` is not declared by trait `{}`",
                        m.line, m.name, tname
                    )
                })?;
            if m.params.len() != sig.params.len() {
                return Err(format!(
                    "{}: method `{}` of trait `{}` expects {} parameter(s), got {}",
                    m.line,
                    m.name,
                    tname,
                    sig.params.len(),
                    m.params.len()
                ));
            }
            if m.params.first().map(|p| p.name.as_str()) != Some("self") {
                return Err(format!(
                    "{}: first parameter of method `{}` must be `self`",
                    m.line, m.name
                ));
            }
            if m.params[0].receiver_mut != sig.params[0].receiver_mut {
                return Err(format!(
                    "{}: method `{}` receiver mutability does not match trait `{}` (use `{}self`)",
                    m.line,
                    m.name,
                    tname,
                    if sig.params[0].receiver_mut {
                        "mut "
                    } else {
                        ""
                    }
                ));
            }
            if m.params[0].ty != Some(im.target.clone()) {
                return Err(format!(
                    "{}: receiver `self` of method `{}` must have type {}",
                    m.line,
                    m.name,
                    im.target.display()
                ));
            }
            for (i, (tp, ip)) in sig
                .params
                .iter()
                .skip(1)
                .zip(m.params.iter().skip(1))
                .enumerate()
            {
                let expected = match &tp.ty {
                    Some(t) => Some(instantiate_trait_type(
                        t,
                        &self_map,
                        &im.trait_assoc,
                        &check_impls,
                    )?),
                    None => None,
                };
                let actual = match &ip.ty {
                    Some(t) => Some(instantiate_trait_type(
                        t,
                        &self_map,
                        &im.trait_assoc,
                        &check_impls,
                    )?),
                    None => None,
                };
                if actual != expected {
                    return Err(format!(
                        "{}: parameter {} of method `{}` has type {}, but trait `{}` requires {}",
                        m.line,
                        i + 2,
                        m.name,
                        actual
                            .as_ref()
                            .map(|t| t.display())
                            .unwrap_or_else(|| "?".into()),
                        tname,
                        expected
                            .as_ref()
                            .map(|t| t.display())
                            .unwrap_or_else(|| "Unit".into())
                    ));
                }
            }
            let expected_ret = instantiate_trait_type(
                sig.ret.as_ref().unwrap_or(&Type::Unit),
                &self_map,
                &im.trait_assoc,
                &check_impls,
            )?;
            let actual_ret = match &m.ret {
                Some(t) => instantiate_trait_type(t, &self_map, &im.trait_assoc, &check_impls)?,
                None => Type::Unit,
            };
            if actual_ret != expected_ret {
                return Err(format!(
                    "{}: method `{}` returns {}, but trait `{}` requires {}",
                    m.line,
                    m.name,
                    actual_ret.display(),
                    tname,
                    expected_ret.display()
                ));
            }
        }
        for sig in &trait_def.methods {
            if !seen_methods.contains(sig.name.as_str()) && sig.body.is_none() {
                return Err(format!(
                    "{}: impl of trait `{}` for {} is missing method `{}`",
                    im.line,
                    tname,
                    im.target.display(),
                    sig.name
                ));
            }
        }
        impls.push(im.clone());
    }
    // Check bounds declared on a trait's own type parameters for concrete impls.
    for im in &impls {
        let Some(td) = traits.get(&im.trait_name) else {
            continue;
        };
        let trait_map: HashMap<String, Type> = td
            .type_params
            .iter()
            .cloned()
            .zip(im.trait_args.iter().cloned())
            .collect();
        for (tp, refs) in &td.bounds {
            let Some(idx) = td.type_params.iter().position(|p| p == tp) else {
                continue;
            };
            let actual_arg = &im.trait_args[idx];
            if type_has_param(actual_arg) {
                continue;
            }
            for b in refs {
                let b = subst_trait_ref(b, &trait_map);
                if !type_implements_impls(actual_arg, &b, &traits, &impls, 0) {
                    return Err(format!(
                        "{}: type {} does not satisfy trait bound `{}` for trait `{}`",
                        im.line,
                        actual_arg.display(),
                        b.display(),
                        strip_module_prefixes(&im.trait_name)
                    ));
                }
            }
        }
    }
    validate_program_dyn_types(prog, &traits)?;
    Ok((traits, impls))
}

impl<'a> Interp<'a> {
    pub(crate) fn type_implements(&self, ty: &Type, tref: &TraitRef, depth: usize) -> bool {
        if depth > 32 {
            return false;
        }
        if builtin_implements_trait(ty, tref) {
            return true;
        }
        if let Type::Dyn(object_trait) = ty {
            if strip_module_prefixes(object_trait) == strip_module_prefixes(&tref.name)
                && tref.args.is_empty()
                && tref.assoc.is_empty()
            {
                return true;
            }
        }
        for im in &self.impls {
            if im.trait_name != tref.name {
                continue;
            }
            let mut map: HashMap<String, Type> = HashMap::new();
            if unify_type(&im.target, ty, &mut map).is_err() {
                continue;
            }
            let mut ok = true;
            'bounds: for (param, refs) in &im.bounds {
                let Some(concrete) = map.get(param) else {
                    ok = false;
                    break;
                };
                for b in refs {
                    let b = subst_trait_ref(b, &map);
                    if !self.type_implements(concrete, &b, depth + 1) {
                        ok = false;
                        break 'bounds;
                    }
                }
            }
            if ok {
                if let Some(td) = self.traits.get(&im.trait_name) {
                    let trait_map: HashMap<String, Type> = td
                        .type_params
                        .iter()
                        .cloned()
                        .zip(im.trait_args.iter().cloned())
                        .collect();
                    'trait_bounds: for (tp, refs) in &td.bounds {
                        let Some(idx) = td.type_params.iter().position(|p| p == tp) else {
                            continue;
                        };
                        let Some(actual_arg) = im.trait_args.get(idx) else {
                            continue;
                        };
                        let actual_arg = subst_type(actual_arg, &map);
                        for b in refs {
                            let b = subst_trait_ref(b, &trait_map);
                            let b = subst_trait_ref(&b, &map);
                            if !self.type_implements(&actual_arg, &b, depth + 1) {
                                ok = false;
                                break 'trait_bounds;
                            }
                        }
                    }
                }
            }
            if !ok {
                continue;
            }
            if !tref.args.is_empty() {
                if tref.args.len() != im.trait_args.len() {
                    continue;
                }
                for (want, got) in tref.args.iter().zip(im.trait_args.iter()) {
                    let got = subst_type(got, &map);
                    let mut scratch = HashMap::new();
                    if unify_type(want, &got, &mut scratch).is_err() {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
            }
            for (an, want) in &tref.assoc {
                let Some((_, at)) = im.trait_assoc.iter().find(|(n, _)| n == an) else {
                    ok = false;
                    break;
                };
                let got = subst_type(at, &map);
                let got = match normalize_assoc_type(&got, &self.impls) {
                    Ok(t) => t,
                    Err(_) => got,
                };
                let mut scratch = HashMap::new();
                if unify_type(want, &got, &mut scratch).is_err() {
                    ok = false;
                    break;
                }
            }
            if ok {
                return true;
            }
        }
        false
    }

    pub(crate) fn instantiate_default_method(
        &self,
        trait_def: &TraitDef,
        sig: &TraitMethodSig,
        im: &ImplDef,
        impl_map: &HashMap<String, Type>,
    ) -> Result<FnDef, String> {
        let base = trait_default_fn(sig, &im.target);
        let mut trait_map: HashMap<String, Type> = HashMap::new();
        trait_map.insert("Self".to_string(), im.target.clone());
        for (tp, ta) in trait_def.type_params.iter().zip(im.trait_args.iter()) {
            trait_map.insert(tp.clone(), ta.clone());
        }
        let with_trait = subst_fn_def(&base, &trait_map);
        let with_impl = subst_fn_def(&with_trait, impl_map);
        normalize_assoc_fn(&with_impl, &self.impls)
    }

    pub(crate) fn resolve_trait_method(
        &self,
        trait_filter: Option<&TraitRef>,
        method: &str,
        recv_ty: &Type,
        line: usize,
    ) -> Result<FnDef, String> {
        let mut matches: Vec<(String, FnDef)> = Vec::new();
        for im in &self.impls {
            if let Some(tf) = trait_filter {
                if im.trait_name != tf.name {
                    continue;
                }
            }
            let Some(trait_def) = self.traits.get(&im.trait_name) else {
                continue;
            };
            if !trait_def.methods.iter().any(|m| m.name == method) {
                continue;
            }
            let mut map: HashMap<String, Type> = HashMap::new();
            if unify_type(&im.target, recv_ty, &mut map).is_err() {
                continue;
            }
            if im.type_params.iter().any(|p| !map.contains_key(p)) {
                continue;
            }
            let mut bounds_ok = true;
            for (param, refs) in &im.bounds {
                let Some(concrete) = map.get(param) else {
                    bounds_ok = false;
                    break;
                };
                for tr in refs {
                    let tr = subst_trait_ref(tr, &map);
                    if !self.type_implements(concrete, &tr, 0) {
                        bounds_ok = false;
                        break;
                    }
                }
                if !bounds_ok {
                    break;
                }
            }
            if !bounds_ok {
                continue;
            }
            if let Some(tf) = trait_filter {
                if !tf.args.is_empty() {
                    if tf.args.len() != im.trait_args.len() {
                        continue;
                    }
                    let mut filter_ok = true;
                    for (want, got) in tf.args.iter().zip(im.trait_args.iter()) {
                        let got = subst_type(got, &map);
                        let mut scratch = HashMap::new();
                        if unify_type(want, &got, &mut scratch).is_err() {
                            filter_ok = false;
                            break;
                        }
                    }
                    if !filter_ok {
                        continue;
                    }
                }
                let mut assoc_ok = true;
                for (an, want) in &tf.assoc {
                    let Some((_, at)) = im.trait_assoc.iter().find(|(n, _)| n == an) else {
                        assoc_ok = false;
                        break;
                    };
                    let got = subst_type(at, &map);
                    let got = normalize_assoc_type(&got, &self.impls).unwrap_or(got);
                    let mut scratch = HashMap::new();
                    if unify_type(want, &got, &mut scratch).is_err() {
                        assoc_ok = false;
                        break;
                    }
                }
                if !assoc_ok {
                    continue;
                }
            }
            let mut concrete = if let Some(method_fn) = im.methods.iter().find(|m| m.name == method)
            {
                subst_fn_def(method_fn, &map)
            } else {
                let Some(sig) = trait_def.methods.iter().find(|m| m.name == method) else {
                    continue;
                };
                let Some(_) = &sig.body else { continue };
                self.instantiate_default_method(trait_def, sig, im, &map)?
            };
            concrete = normalize_assoc_fn(&concrete, &self.impls)?;
            concrete.type_params.clear();
            concrete.bounds.clear();
            matches.push((im.trait_name.clone(), concrete));
        }
        if matches.is_empty() {
            if let Some(tf) = trait_filter {
                let tname = strip_module_prefixes(&tf.name);
                let trait_def = self.traits.get(&tf.name);
                if let Some(td) = trait_def {
                    if !td.methods.iter().any(|m| m.name == method) {
                        return Err(format!(
                            "{}: trait `{}` has no method `{}`",
                            line, tname, method
                        ));
                    }
                }
                return Err(format!(
                    "{}: type {} does not implement trait `{}` (or a required bound is unsatisfied)",
                    line,
                    recv_ty.display(),
                    tname
                ));
            }
            return Err(format!(
                "{}: no trait method `{}` found for type {} (implement a trait with that method or check the name)",
                line,
                method,
                recv_ty.display()
            ));
        }
        if matches.len() > 1 {
            let names: Vec<String> = matches
                .iter()
                .map(|(t, _)| format!("`{}`", strip_module_prefixes(t)))
                .collect();
            return Err(format!(
                "{}: method `{}` is ambiguous for type {}; implemented by traits {} (use Trait.method(value, ...); for a generic trait use Trait<Type>.method(value, ...))",
                line,
                method,
                recv_ty.display(),
                names.join(", ")
            ));
        }
        Ok(matches.remove(0).1)
    }

    /// Apply a binary operator, preferring an explicit user `Add`/`Sub`/
    /// `Mul`/`Div`/`Eq`/`Ord` impl for non-primitive left operands. Existing
    /// structural equality remains the fallback when no `Eq` impl is declared.
    pub(crate) fn apply_binary_op(
        &mut self,
        op: BinOp,
        l: Value,
        r: Value,
        line: usize,
    ) -> EvalResult {
        use BinOp::*;
        let (trait_name, method, kind): (&str, &str, u8) = match op {
            Add => ("Add", "add", 0),
            Sub => ("Sub", "sub", 0),
            Mul => ("Mul", "mul", 0),
            Div => ("Div", "div", 0),
            Mod => ("Rem", "rem", 0),
            Eq => ("Eq", "eq", 1),
            Ne => ("Eq", "eq", 2),
            Lt => ("Ord", "cmp", 3),
            Le => ("Ord", "cmp", 4),
            Gt => ("Ord", "cmp", 5),
            Ge => ("Ord", "cmp", 6),
            And | Or => return apply_binary(op, l, r, line),
        };
        let lty = l.type_of();
        let tref = TraitRef {
            name: trait_name.to_string(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        if !self.type_implements(&lty, &tref, 0) {
            return apply_binary(op, l, r, line);
        }
        let f = self
            .resolve_trait_method(Some(&tref), method, &lty, line)
            .map_err(EvalErr::Error)?;
        if f.params.len() != 2 {
            return err(format!(
                "{}: operator method `{}::{}` has an invalid signature",
                line, trait_name, method
            ));
        }
        if let Some(pty) = &f.params[1].ty {
            let rty = r.type_of();
            if rty != *pty {
                return err(format!(
                    "{}: operator `{}` on {} expects a right operand of type {}, found {}",
                    line,
                    op.symbol(),
                    lty.display(),
                    pty.display(),
                    rty.display()
                ));
            }
        }
        let out = self.invoke_fn_with_captures(
            &f,
            &format!("{}.{} operator", trait_name, method),
            vec![l, r],
            &[],
            line,
        )?;
        match kind {
            1 => Ok(out),
            2 => match out {
                Value::Bool(b) => Ok(Value::Bool(!b)),
                other => err(format!(
                    "{}: Eq.eq must return Bool, found {}",
                    line,
                    other.ty_name()
                )),
            },
            3..=6 => {
                let c = match out {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: Ord.cmp must return Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let b = match kind {
                    3 => c < 0,
                    4 => c <= 0,
                    5 => c > 0,
                    _ => c >= 0,
                };
                Ok(Value::Bool(b))
            }
            _ => Ok(out),
        }
    }

    /// Apply unary negation, using `Neg.neg` for user types that implement it.
    pub(crate) fn apply_unary_op(&mut self, op: UnOp, value: Value, line: usize) -> EvalResult {
        match op {
            UnOp::Neg => {
                let ty = value.type_of();
                let tref = TraitRef {
                    name: "Neg".to_string(),
                    args: Vec::new(),
                    assoc: Vec::new(),
                };
                if !matches!(value, Value::Int(_) | Value::Float(_))
                    && self.type_implements(&ty, &tref, 0)
                {
                    let f = self
                        .resolve_trait_method(Some(&tref), "neg", &ty, line)
                        .map_err(EvalErr::Error)?;
                    if f.params.len() != 1 || f.params[0].receiver_mut {
                        return err(format!(
                            "{}: operator method `Neg.neg` has an invalid signature",
                            line
                        ));
                    }
                    return self.invoke_fn_with_captures(
                        &f,
                        "Neg.neg operator",
                        vec![value],
                        &[],
                        line,
                    );
                }
                match value {
                    Value::Int(i) => Ok(Value::Int(i.wrapping_neg())),
                    Value::Float(f) => Ok(Value::Float(-f)),
                    other => err(format!(
                        "{}: cannot apply unary `-` to {}",
                        line,
                        other.ty_name()
                    )),
                }
            }
            UnOp::Not => match value {
                Value::Bool(b) => Ok(Value::Bool(!b)),
                other => err(format!(
                    "{}: cannot apply unary `!` to {}",
                    line,
                    other.ty_name()
                )),
            },
        }
    }

    /// Dynamic dispatch for a `Value::Dyn` receiver. The trait comes from the
    /// object, so only methods declared by that trait are visible.
    pub(crate) fn dispatch_dyn_method(
        &mut self,
        recv: &Value,
        trait_filter: Option<&str>,
        method: &str,
        args: &[Expr],
        line: usize,
    ) -> EvalResult {
        let Value::Dyn(handle) = recv else {
            return err(format!(
                "{}: internal error: dynamic dispatch requires a trait object",
                line
            ));
        };
        let (trait_name, inner) = {
            let b = handle.borrow();
            (b.trait_name.clone(), b.value.clone())
        };
        if let Some(want) = trait_filter {
            if want != trait_name {
                return err(format!(
                    "{}: trait object has type dyn {}, not dyn {}",
                    line,
                    strip_module_prefixes(&trait_name),
                    strip_module_prefixes(want)
                ));
            }
        }
        let Some(td) = self.traits.get(&trait_name).cloned() else {
            return err(format!(
                "{}: unknown trait object type dyn {}",
                line,
                strip_module_prefixes(&trait_name)
            ));
        };
        if !td.methods.iter().any(|m| m.name == method) {
            return err(format!(
                "{}: trait `{}` has no method `{}`",
                line,
                strip_module_prefixes(&trait_name),
                method
            ));
        }
        let tref = TraitRef {
            name: trait_name.clone(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        let f = self
            .resolve_trait_method(Some(&tref), method, &inner.type_of(), line)
            .map_err(EvalErr::Error)?;
        if f.params.first().map(|p| p.receiver_mut).unwrap_or(false) {
            return err(format!(
                "{}: dynamic dispatch cannot call mutable-receiver method `{}`",
                line, method
            ));
        }
        if args.len() + 1 != f.params.len() {
            return err(format!(
                "{}: method `{}` expects {} argument(s) after the receiver, got {}",
                line,
                method,
                f.params.len().saturating_sub(1),
                args.len()
            ));
        }
        let expected_ps: Vec<Option<Type>> =
            f.params.iter().skip(1).map(|p| p.ty.clone()).collect();
        let mut vals = Vec::with_capacity(args.len() + 1);
        vals.push(inner);
        for (a, exp) in args.iter().zip(expected_ps.iter()) {
            vals.push(self.eval_expected(a, exp.as_ref())?);
        }
        let label = format!("{}.{}", strip_module_prefixes(&trait_name), method);
        self.invoke_fn_with_captures(&f, &label, vals, &[], line)
    }
}

fn type_has_param(t: &Type) -> bool {
    match t {
        Type::Param(_) | Type::Associated { .. } => true,
        Type::Array(x) | Type::Option(x) | Type::Map(x) | Type::Iter(x) => type_has_param(x),
        Type::Dyn(_) => false,
        Type::Tuple(xs) | Type::Generic(_, xs) => xs.iter().any(type_has_param),
        Type::Result(a, b) => type_has_param(a) || type_has_param(b),
        Type::Func(ps, r) => ps.iter().any(type_has_param) || type_has_param(r),
        _ => false,
    }
}

fn type_implements_impls(
    ty: &Type,
    tref: &TraitRef,
    traits: &HashMap<String, TraitDef>,
    impls: &[ImplDef],
    depth: usize,
) -> bool {
    if depth > 32 {
        return false;
    }
    for im in impls {
        if im.trait_name != tref.name {
            continue;
        }
        let mut map: HashMap<String, Type> = HashMap::new();
        if unify_type(&im.target, ty, &mut map).is_err() {
            continue;
        }
        let mut ok = true;
        'bounds: for (param, refs) in &im.bounds {
            let Some(concrete) = map.get(param) else {
                ok = false;
                break;
            };
            for b in refs {
                let b = subst_trait_ref(b, &map);
                if !type_implements_impls(concrete, &b, traits, impls, depth + 1) {
                    ok = false;
                    break 'bounds;
                }
            }
        }
        if ok {
            if let Some(td) = traits.get(&im.trait_name) {
                let trait_map: HashMap<String, Type> = td
                    .type_params
                    .iter()
                    .cloned()
                    .zip(im.trait_args.iter().cloned())
                    .collect();
                'tb: for (tp, refs) in &td.bounds {
                    let Some(idx) = td.type_params.iter().position(|p| p == tp) else {
                        continue;
                    };
                    let Some(arg) = im.trait_args.get(idx) else {
                        continue;
                    };
                    let arg = subst_type(arg, &map);
                    for b in refs {
                        let b = subst_trait_ref(b, &trait_map);
                        let b = subst_trait_ref(&b, &map);
                        if !type_implements_impls(&arg, &b, traits, impls, depth + 1) {
                            ok = false;
                            break 'tb;
                        }
                    }
                }
            }
        }
        if !ok {
            continue;
        }
        if !tref.args.is_empty() {
            if tref.args.len() != im.trait_args.len() {
                continue;
            }
            for (want, got) in tref.args.iter().zip(im.trait_args.iter()) {
                let got = subst_type(got, &map);
                let mut scratch = HashMap::new();
                if unify_type(want, &got, &mut scratch).is_err() {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
        }
        for (an, want) in &tref.assoc {
            let Some((_, at)) = im.trait_assoc.iter().find(|(n, _)| n == an) else {
                ok = false;
                break;
            };
            let got = subst_type(at, &map);
            let got = normalize_assoc_type(&got, impls).unwrap_or(got);
            let mut scratch = HashMap::new();
            if unify_type(want, &got, &mut scratch).is_err() {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}
