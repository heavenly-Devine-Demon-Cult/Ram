use super::*;

/// Validate trait declarations, impl blocks and trait bounds, returning the
/// trait/impl tables used by runtime method dispatch.
pub(crate) fn validate_traits<'p>(
    prog: &'p [Stmt],
    fns: &HashMap<&'p str, &'p FnDef>,
) -> Result<(HashMap<String, TraitDef>, Vec<ImplDef>), String> {
    let mut traits: HashMap<String, TraitDef> = HashMap::new();
    for s in prog {
        if let Stmt::TraitDef(td) = s {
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
                }
            }
            traits.insert(td.name.clone(), td.clone());
        }
    }

    // Function trait bounds must mention declared type parameters and known traits.
    for f in fns.values() {
        for (param, names) in &f.bounds {
            if !f.type_params.contains(param) {
                return Err(format!(
                    "{}: bound on `{}` in function `{}` does not name a type parameter",
                    f.line,
                    param,
                    strip_module_prefixes(&f.name)
                ));
            }
            for n in names {
                if !traits.contains_key(n) {
                    return Err(format!(
                        "{}: unknown trait `{}` in bound for type parameter `{}` of function `{}`",
                        f.line,
                        strip_module_prefixes(n),
                        param,
                        strip_module_prefixes(&f.name)
                    ));
                }
            }
        }
    }

    let mut impls: Vec<ImplDef> = Vec::new();
    let mut impl_keys: std::collections::HashSet<(String, String)> =
        std::collections::HashSet::new();
    for s in prog {
        let Stmt::ImplDef(im) = s else { continue };
        let tname = strip_module_prefixes(&im.trait_name).to_string();
        let trait_def = traits.get(&im.trait_name).cloned().ok_or_else(|| {
            format!(
                "{}: impl for unknown trait `{}`",
                im.line,
                strip_module_prefixes(&im.trait_name)
            )
        })?;
        let key = (im.trait_name.clone(), im.target.key());
        if !impl_keys.insert(key) {
            return Err(format!(
                "{}: duplicate impl of trait `{}` for type {}",
                im.line,
                tname,
                im.target.display()
            ));
        }
        for (param, names) in &im.bounds {
            if !im.type_params.contains(param) {
                return Err(format!(
                    "{}: bound on `{}` in impl block does not name an impl type parameter",
                    im.line, param
                ));
            }
            for n in names {
                if !traits.contains_key(n) {
                    return Err(format!(
                        "{}: unknown trait `{}` in bound for type parameter `{}` of impl block",
                        im.line,
                        strip_module_prefixes(n),
                        param
                    ));
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        for m in &im.methods {
            if !seen.insert(m.name.as_str()) {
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
            if m.params[0].ty != Some(im.target.clone()) {
                return Err(format!(
                    "{}: receiver `self` of method `{}` must have type {}",
                    m.line,
                    m.name,
                    im.target.display()
                ));
            }
            let mut self_map = HashMap::new();
            self_map.insert("Self".to_string(), im.target.clone());
            for (i, (tp, ip)) in sig
                .params
                .iter()
                .skip(1)
                .zip(m.params.iter().skip(1))
                .enumerate()
            {
                let expected = tp.ty.as_ref().map(|t| subst_type(t, &self_map));
                if ip.ty != expected {
                    return Err(format!(
                        "{}: parameter {} of method `{}` has type {}, but trait `{}` requires {}",
                        m.line,
                        i + 2,
                        m.name,
                        ip.ty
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
            let expected_ret = subst_type(sig.ret.as_ref().unwrap_or(&Type::Unit), &self_map);
            let actual_ret = m.ret.clone().unwrap_or(Type::Unit);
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
            if !seen.contains(sig.name.as_str()) && sig.body.is_none() {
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
    Ok((traits, impls))
}

impl<'a> Interp<'a> {
    pub(crate) fn type_implements(&self, ty: &Type, trait_name: &str, depth: usize) -> bool {
        if depth > 32 {
            return false;
        }
        for im in &self.impls {
            if im.trait_name != trait_name {
                continue;
            }
            let mut map: HashMap<String, Type> = HashMap::new();
            if unify_type(&im.target, ty, &mut map).is_err() {
                continue;
            }
            let mut ok = true;
            'bounds: for (param, names) in &im.bounds {
                let Some(concrete) = map.get(param) else {
                    ok = false;
                    break;
                };
                for b in names {
                    if !self.type_implements(concrete, b, depth + 1) {
                        ok = false;
                        break 'bounds;
                    }
                }
            }
            if ok {
                return true;
            }
        }
        false
    }

    pub(crate) fn resolve_trait_method(
        &self,
        trait_filter: Option<&str>,
        method: &str,
        recv_ty: &Type,
        line: usize,
    ) -> Result<FnDef, String> {
        let mut matches: Vec<(String, FnDef)> = Vec::new();
        for im in &self.impls {
            if let Some(tf) = trait_filter {
                if im.trait_name != tf {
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
            for (param, names) in &im.bounds {
                let Some(concrete) = map.get(param) else {
                    bounds_ok = false;
                    break;
                };
                for b in names {
                    if !self.type_implements(concrete, b, 0) {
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
            let concrete = if let Some(method_fn) = im.methods.iter().find(|m| m.name == method) {
                subst_fn_def(method_fn, &map)
            } else {
                let Some(sig) = trait_def.methods.iter().find(|m| m.name == method) else {
                    continue;
                };
                let Some(_) = &sig.body else { continue };
                let base = trait_default_fn(sig, &im.target);
                let mut self_map: HashMap<String, Type> = HashMap::new();
                self_map.insert("Self".to_string(), im.target.clone());
                let with_self = subst_fn_def(&base, &self_map);
                subst_fn_def(&with_self, &map)
            };
            let mut concrete = concrete;
            concrete.type_params.clear();
            concrete.bounds.clear();
            matches.push((im.trait_name.clone(), concrete));
        }
        if matches.is_empty() {
            if let Some(tf) = trait_filter {
                let tname = strip_module_prefixes(tf);
                let trait_def = self.traits.get(tf);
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
                "{}: method `{}` is ambiguous for type {}; implemented by traits {} (use Trait.method(value, ...))",
                line,
                method,
                recv_ty.display(),
                names.join(", ")
            ));
        }
        Ok(matches.remove(0).1)
    }
}
