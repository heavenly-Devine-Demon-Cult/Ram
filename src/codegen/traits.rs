use super::*;

impl Cg {
    pub(crate) fn type_implements_cg(&self, ty: &Type, trait_name: &str, depth: usize) -> bool {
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
                    if !self.type_implements_cg(concrete, b, depth + 1) {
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

    fn resolve_impl_method(
        &mut self,
        trait_filter: Option<&str>,
        method: &str,
        recv_ty: &Type,
        line_no: usize,
    ) -> Result<(String, FnInfo), String> {
        let mut matches: Vec<(String, FnDef)> = Vec::new();
        for im in self.impls.clone() {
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
                    if !self.type_implements_cg(concrete, b, 0) {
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
            matches.push((im.trait_name.clone(), concrete));
        }
        if matches.is_empty() {
            if let Some(tf) = trait_filter {
                if let Some(td) = self.traits.get(tf) {
                    if !td.methods.iter().any(|m| m.name == method) {
                        return Err(format!(
                            "{}: trait `{}` has no method `{}`",
                            line_no,
                            strip_module_prefixes(tf),
                            method
                        ));
                    }
                }
                return Err(format!(
                    "{}: type {} does not implement trait `{}` (or a required bound is unsatisfied)",
                    line_no,
                    recv_ty.display(),
                    strip_module_prefixes(tf)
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
                .map(|(t, _)| format!("`{}`", strip_module_prefixes(t)))
                .collect();
            return Err(format!(
                "{}: method `{}` is ambiguous for type {}; implemented by traits {} (use Trait.method(value, ...))",
                line_no,
                method,
                recv_ty.display(),
                names.join(", ")
            ));
        }
        let (matched_trait, mut concrete) = matches.remove(0);
        concrete.type_params.clear();
        concrete.bounds.clear();
        // Include the trait so two traits with the same method name can coexist.
        let key = format!("impl#{}#{}#{}", matched_trait, recv_ty.key(), method);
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
            self.fns.insert(key.clone(), FnInfo { params, ret });
            self.pending_instances.push((key.clone(), concrete));
        }
        let info = self.fns[&key].clone();
        Ok((key, info))
    }

    pub(crate) fn emit_method_call(
        &mut self,
        trait_filter: Option<&str>,
        receiver: &Expr,
        method: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let (rcode, rct) = self.emit_expr(receiver)?;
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
        codes.push(rcode);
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
