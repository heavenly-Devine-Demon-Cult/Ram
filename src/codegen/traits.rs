use super::*;

impl Cg {
    pub(crate) fn type_implements_cg(&self, ty: &Type, tref: &TraitRef, depth: usize) -> bool {
        if depth > 32 {
            return false;
        }
        if builtin_implements_trait(ty, tref) {
            return true;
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
                    if !self.type_implements_cg(concrete, &b, depth + 1) {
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
                            if !self.type_implements_cg(&actual_arg, &b, depth + 1) {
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

    fn instantiate_default_method_cg(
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

    pub(crate) fn resolve_impl_method(
        &mut self,
        trait_filter: Option<&TraitRef>,
        method: &str,
        recv_ty: &Type,
        line_no: usize,
    ) -> Result<(String, FnInfo), String> {
        let mut matches: Vec<(String, FnDef, String)> = Vec::new();
        for im in self.impls.clone() {
            if let Some(tf) = trait_filter {
                if im.trait_name != tf.name {
                    continue;
                }
            }
            let Some(trait_def) = self.traits.get(&im.trait_name).cloned() else {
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
                    if !self.type_implements_cg(concrete, &tr, 0) {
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
                self.instantiate_default_method_cg(&trait_def, sig, &im, &map)?
            };
            concrete = normalize_assoc_fn(&concrete, &self.impls)?;
            let mut tag_parts: Vec<String> = im
                .trait_args
                .iter()
                .map(|t| subst_type(t, &map).key())
                .collect();
            for (an, at) in &im.trait_assoc {
                tag_parts.push(format!("{}={}", an, subst_type(at, &map).key()));
            }
            matches.push((im.trait_name.clone(), concrete, tag_parts.join(",")));
        }
        if matches.is_empty() {
            if let Some(tf) = trait_filter {
                if let Some(td) = self.traits.get(&tf.name) {
                    if !td.methods.iter().any(|m| m.name == method) {
                        return Err(format!(
                            "{}: trait `{}` has no method `{}`",
                            line_no,
                            strip_module_prefixes(&tf.name),
                            method
                        ));
                    }
                }
                return Err(format!(
                    "{}: type {} does not implement trait `{}` (or a required bound is unsatisfied)",
                    line_no,
                    recv_ty.display(),
                    tf.display()
                ));
            }
            return Err(format!(
                "{}: no trait method `{}` found for type {} (implement a trait with that method or check the name)",
                line_no,
                method,
                recv_ty.display()
            ));
        }
        if matches.len() > 1 {
            let names: Vec<String> = matches
                .iter()
                .map(|(t, _, _)| format!("`{}`", strip_module_prefixes(t)))
                .collect();
            return Err(format!(
                "{}: method `{}` is ambiguous for type {}; implemented by traits {} (use Trait.method(value, ...); for a generic trait use Trait<Type>.method(value, ...))",
                line_no,
                method,
                recv_ty.display(),
                names.join(", ")
            ));
        }
        let (matched_trait, mut concrete, instance_tag) = matches.remove(0);
        concrete.type_params.clear();
        concrete.bounds.clear();
        let receiver_mut = concrete
            .params
            .first()
            .map(|p| p.receiver_mut)
            .unwrap_or(false);
        // Include the trait so two traits with the same method name can coexist.
        let key = format!(
            "impl#{}#{}#{}#{}",
            matched_trait,
            recv_ty.key(),
            instance_tag,
            method
        );
        if !self.generated_instances.contains(&key) {
            let mut params = Vec::new();
            for p in &concrete.params {
                let Some(t) = &p.ty else {
                    return Err(format!(
                        "{}: method `{}` parameter `{}` has no type",
                        line_no, method, p.name
                    ));
                };
                let ct = self.ctype_of(t)?;
                params.push((p.name.clone(), ct));
            }
            let ret = match &concrete.ret {
                Some(t) => self.ctype_of(t)?,
                None => CType::Unit,
            };
            self.generated_instances.insert(key.clone());
            self.fns.insert(
                key.clone(),
                FnInfo {
                    params,
                    ret,
                    mutable_receiver: receiver_mut,
                },
            );
            self.pending_instances.push((key.clone(), concrete));
        }
        let info = self.fns[&key].clone();
        Ok((key, info))
    }

    pub(crate) fn emit_mut_receiver_addr(
        &mut self,
        receiver: &Expr,
        line_no: usize,
    ) -> Result<String, String> {
        let mut path: Vec<String> = Vec::new();
        let mut cur = receiver;
        loop {
            match cur {
                Expr::Field { target, field, .. } => {
                    path.push(field.clone());
                    cur = target;
                }
                Expr::Ident { name, .. } => {
                    path.reverse();
                    let var = self.lookup_var(name).ok_or_else(|| {
                        format!("{}: undefined variable `{}`", line_no, name)
                    })?;
                    if !var.mutable || var.c_expr.is_some() {
                        return Err(format!(
                            "{}: mutable receiver (`mut self`) requires a mutable variable or mutable struct field place; `{}` is immutable or captured",
                            line_no, name
                        ));
                    }
                    let mut fe = c_var(name);
                    let mut cur_ty = var.ty;
                    for seg in &path {
                        let sname = match cur_ty {
                            CType::Struct(n) => n.to_string(),
                            _ => {
                                return Err(format!(
                                    "{}: mutable receiver field `{}` is not on a struct (found {})",
                                    line_no,
                                    seg,
                                    cur_ty.name()
                                ))
                            }
                        };
                        let info = self.structs.get(&sname).cloned().ok_or_else(|| {
                            format!("{}: unknown struct `{}`", line_no, sname)
                        })?;
                        let ft = info
                            .fields
                            .iter()
                            .find(|(n, _)| n == seg)
                            .map(|(_, t)| *t)
                            .ok_or_else(|| {
                                format!(
                                    "{}: struct `{}` has no field `{}`",
                                    line_no, sname, seg
                                )
                            })?;
                        fe = c_field(&fe, seg);
                        cur_ty = ft;
                    }
                    return Ok(format!("(&{})", fe));
                }
                _ => {
                    return Err(format!(
                        "{}: mutable receiver (`mut self`) requires a mutable variable or mutable struct field place",
                        line_no
                    ))
                }
            }
        }
    }

    pub(crate) fn emit_method_call(
        &mut self,
        trait_filter: Option<&TraitRef>,
        receiver: &Expr,
        method: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let (rcode, rct) = self.emit_expr(receiver)?;
        if let Some(found) = self.emit_iter_method(receiver, &rcode, rct, method, args, line_no)? {
            return Ok(found);
        }
        // Struct fields holding function values remain callable as methods.
        if let CType::Struct(n) = rct {
            if let Some(info) = self.structs.get(n).cloned() {
                if let Some((_, fty)) = info.fields.iter().find(|(f, _)| f == method) {
                    let fty = *fty;
                    match fty {
                        CType::Func(ps, _) => {
                            if args.len() != ps.len() {
                                return Err(format!(
                                    "{}: function value expects {} argument(s), got {}",
                                    line_no,
                                    ps.len(),
                                    args.len()
                                ));
                            }
                            let stmp = self.fresh("st");
                            let field_code = format!(
                                "({{ {} {} = {}; {}; }})",
                                rct.c_name(),
                                stmp,
                                rcode,
                                c_field(&stmp, method)
                            );
                            let mut acodes = Vec::with_capacity(args.len());
                            for (a, pt) in args.iter().zip(ps.iter()) {
                                let (c, t) = self.emit_expr_expected(a, Some(*pt))?;
                                if t != *pt {
                                    return Err(format!(
                                        "{}: argument of type {} passed to function parameter of type {}",
                                        line_no,
                                        t.name(),
                                        pt.name()
                                    ));
                                }
                                acodes.push((c, t));
                            }
                            return self.emit_closure_invoke(&field_code, fty, acodes, line_no);
                        }
                        other => {
                            return Err(format!(
                                "{}: field `{}` of struct `{}` has type {} and is not callable",
                                line_no,
                                method,
                                strip_module_prefixes(n),
                                other.name()
                            ))
                        }
                    }
                }
            }
        }
        let at = self.ctype_to_ast(rct)?;
        let (key, info) = self.resolve_impl_method(trait_filter, method, &at, line_no)?;
        if args.len() + 1 != info.params.len() {
            return Err(format!(
                "{}: method `{}` expects {} argument(s) after the receiver, got {}",
                line_no,
                method,
                info.params.len().saturating_sub(1),
                args.len()
            ));
        }
        if info.params[0].1 != rct {
            return Err(format!(
                "{}: receiver of method `{}` has type {}, expected {}",
                line_no,
                method,
                rct.name(),
                info.params[0].1.name()
            ));
        }
        let mut codes = Vec::with_capacity(args.len() + 1);
        if info.mutable_receiver {
            codes.push(self.emit_mut_receiver_addr(receiver, line_no)?);
        } else {
            codes.push(rcode);
        }
        for (a, (pname, pt)) in args.iter().zip(info.params.iter().skip(1)) {
            let (c, t) = self.emit_expr_expected(a, Some(*pt))?;
            if t != *pt {
                return Err(format!(
                    "{}: argument of type {} passed to parameter `{}` of method `{}`, which expects {}",
                    line_no,
                    t.name(),
                    pname,
                    method,
                    pt.name()
                ));
            }
            codes.push(c);
        }
        Ok((format!("{}({})", c_fn(&key), codes.join(", ")), info.ret))
    }
}
