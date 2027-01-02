use super::*;

/// Trait/method and lowering kind for a user-definable binary operator.
/// Kind 0 returns the method result, 1/2 are Eq and negated Eq, and 3..=6 map
/// Ord.cmp's Int result to `<`, `<=`, `>`, `>=`.
pub(crate) fn operator_trait_info(op: BinOp) -> Option<(&'static str, &'static str, u8)> {
    use BinOp::*;
    Some(match op {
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
        And | Or => return None,
    })
}

impl Cg {
    pub(crate) fn type_implements_cg(&self, ty: &Type, tref: &TraitRef, depth: usize) -> bool {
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
                    is_async: false,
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

    /// Return the C vtable symbol for `actual_ast` implementing `trait_name`,
    /// generating thunks and the static vtable on first use.
    fn dyn_vtable_for(
        &mut self,
        actual_ast: &Type,
        trait_name: &str,
        line_no: usize,
    ) -> Result<String, String> {
        let td = self.traits.get(trait_name).cloned().ok_or_else(|| {
            format!(
                "{}: unknown trait `{}` in `dyn {}`",
                line_no,
                strip_module_prefixes(trait_name),
                strip_module_prefixes(trait_name)
            )
        })?;
        if let Some(why) = crate::interp::trait_object_safety_error(&td) {
            return Err(format!("{}: {}", line_no, why));
        }
        let key = format!("{}|{}", trait_name, actual_ast.key());
        let vt_sym = format!(
            "__ram_vt_{}_{}",
            mangle(trait_name),
            mangle(&actual_ast.key())
        );
        if !self.generated_vtables.insert(key) {
            return Ok(vt_sym);
        }
        let tref = TraitRef {
            name: trait_name.to_string(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        let mut code = String::new();
        let mut thunk_names = Vec::new();
        for (slot, sig) in td.methods.iter().enumerate() {
            let (fn_key, info) =
                self.resolve_impl_method(Some(&tref), &sig.name, actual_ast, line_no)?;
            if info.mutable_receiver {
                return Err(format!(
                    "{}: dynamic dispatch cannot call mutable-receiver method `{}::{}`",
                    line_no,
                    strip_module_prefixes(trait_name),
                    sig.name
                ));
            }
            if info.params.len() != sig.params.len() {
                return Err(format!(
                    "{}: method `{}::{}` has an invalid signature for dynamic dispatch",
                    line_no,
                    strip_module_prefixes(trait_name),
                    sig.name
                ));
            }
            let thunk = format!(
                "__ram_dyn_{}_{}_{}",
                mangle(trait_name),
                mangle(&actual_ast.key()),
                slot
            );
            thunk_names.push(thunk.clone());
            line(
                &mut code,
                0,
                &format!(
                    "static uint64_t {thunk}(RamDyn* __dyn_self, int64_t __dyn_argc, uint64_t* __dyn_argv) {{",
                ),
            );
            line(&mut code, 1, "(void)__dyn_argv;");
            line(
                &mut code,
                1,
                &format!(
                    "if (__dyn_argc != {}) ram_fatal(\"trait method called with wrong argument count\");",
                    sig.params.len().saturating_sub(1)
                ),
            );
            let recv_ct = info.params[0].1;
            line(
                &mut code,
                1,
                &format!(
                    "{} __dyn_recv = *(({}*)__dyn_self->payload);",
                    recv_ct.c_name(),
                    recv_ct.c_name()
                ),
            );
            let mut call_args = vec!["__dyn_recv".to_string()];
            for (i, (pname, pct)) in info.params.iter().skip(1).enumerate() {
                let name = format!("__dyn_p{}", i);
                line(
                    &mut code,
                    1,
                    &format!(
                        "{} {} = {};",
                        pct.c_name(),
                        name,
                        decode_u64(*pct, &format!("__dyn_argv[{}]", i))
                    ),
                );
                let _ = pname;
                call_args.push(name);
            }
            let call = format!("{}({})", c_fn(&fn_key), call_args.join(", "));
            if info.ret == CType::Unit {
                line(&mut code, 1, &format!("{};", call));
                line(&mut code, 1, "return 0;");
            } else {
                line(
                    &mut code,
                    1,
                    &format!("return {};", store_u64(info.ret, &call)),
                );
            }
            line(&mut code, 0, "}");
            code.push('\n');
        }
        line(
            &mut code,
            0,
            &format!(
                "static RamDynMethod __ram_dyn_methods_{}_{}[] = {{ {} }};",
                mangle(trait_name),
                mangle(&actual_ast.key()),
                thunk_names.join(", ")
            ),
        );
        line(
            &mut code,
            0,
            &format!(
                "static RamDynVtable {vt_sym} = {{ {}, {}, __ram_dyn_methods_{}_{} }};",
                c_escape(&strip_module_prefixes(trait_name)),
                td.methods.len(),
                mangle(trait_name),
                mangle(&actual_ast.key())
            ),
        );
        self.pending_vtables.push(code);
        Ok(vt_sym)
    }

    /// Coerce an already-emitted value to the expected trait-object type.
    pub(crate) fn coerce_expr_to_expected(
        &mut self,
        code: String,
        actual: CType,
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        let Some(CType::Dyn(want)) = expected else {
            return Ok((code, actual));
        };
        if let CType::Dyn(have) = actual {
            if have == want {
                return Ok((code, actual));
            }
            return Err(format!(
                "type {} cannot be coerced to {}",
                actual.name(),
                CType::Dyn(want).name()
            ));
        }
        let actual_ast = self.ctype_to_ast(actual)?;
        let vt_sym = self.dyn_vtable_for(&actual_ast, want, 0)?;
        let tmp = self.fresh("dynval");
        let boxed = self.fresh("dynbox");
        let c_name = actual.c_name();
        let coerced = format!(
            "({{ {c_name} {tmp} = {code}; {c_name}* {boxed} = ({c_name}*)malloc(sizeof({c_name})); if (!{boxed}) ram_fatal(\"out of memory\"); *{boxed} = {tmp}; (RamDyn*)ram_dyn_new(&{vt_sym}, {boxed}); }})"
        );
        Ok((coerced, CType::Dyn(want)))
    }

    /// Emit a dynamically dispatched method call on a `dyn Trait` receiver.
    fn emit_dyn_method_call(
        &mut self,
        trait_filter: Option<&TraitRef>,
        rcode: &str,
        rct: CType,
        method: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let CType::Dyn(trait_name) = rct else {
            return Err(format!(
                "{}: internal error: expected trait object",
                line_no
            ));
        };
        if let Some(tf) = trait_filter {
            if tf.name != trait_name {
                return Err(format!(
                    "{}: trait object has type dyn {}, not dyn {}",
                    line_no,
                    strip_module_prefixes(trait_name),
                    strip_module_prefixes(&tf.name)
                ));
            }
        }
        let td = self.traits.get(trait_name).cloned().ok_or_else(|| {
            format!(
                "{}: unknown trait object type dyn {}",
                line_no,
                strip_module_prefixes(trait_name)
            )
        })?;
        if let Some(why) = crate::interp::trait_object_safety_error(&td) {
            return Err(format!("{}: {}", line_no, why));
        }
        let Some(slot) = td.methods.iter().position(|m| m.name == method) else {
            return Err(format!(
                "{}: trait `{}` has no method `{}`",
                line_no,
                strip_module_prefixes(trait_name),
                method
            ));
        };
        let sig = &td.methods[slot];
        if args.len() + 1 != sig.params.len() {
            return Err(format!(
                "{}: method `{}` expects {} argument(s) after the receiver, got {}",
                line_no,
                method,
                sig.params.len().saturating_sub(1),
                args.len()
            ));
        }
        let ret_ast = sig.ret.clone().unwrap_or(Type::Unit);
        let ret_ct = self.ctype_of(&ret_ast)?;
        let mut arg_vals = Vec::new();
        for (i, p) in sig.params.iter().skip(1).enumerate() {
            let pty = p.ty.clone().ok_or_else(|| {
                format!(
                    "{}: parameter {} of trait method `{}::{}` has no type",
                    line_no,
                    i + 1,
                    strip_module_prefixes(trait_name),
                    method
                )
            })?;
            let pct = self.ctype_of(&pty)?;
            let (ac, at) = self.emit_expr_expected(&args[i], Some(pct))?;
            if at != pct {
                return Err(format!(
                    "{}: argument of type {} passed to parameter `{}` of method `{}`, which expects {}",
                    line_no,
                    at.name(),
                    p.name,
                    method,
                    pct.name()
                ));
            }
            arg_vals.push((ac, pct));
        }
        let dt = self.fresh("dynrecv");
        let argv = self.fresh("dynargv");
        let mut s = format!(
            "({{ RamDyn* {} = {}; uint64_t {}[{}]; ",
            dt,
            rcode,
            argv,
            arg_vals.len().max(1)
        );
        for (i, (ac, pct)) in arg_vals.iter().enumerate() {
            s.push_str(&format!("{}[{}] = {}; ", argv, i, store_u64(*pct, ac)));
        }
        let call = format!(
            "ram_dyn_call({}, {}, {}, {})",
            dt,
            slot,
            arg_vals.len(),
            argv
        );
        if ret_ct == CType::Unit {
            s.push_str(&format!("{}; (void)0; }})", call));
        } else {
            s.push_str(&format!("{}; }})", decode_u64(ret_ct, &call)));
        }
        Ok((s, ret_ct))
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
        if let Some(found) = self.emit_value_method(receiver, &rcode, rct, method, args, line_no)? {
            return Ok(found);
        }
        if let Some(found) = self.emit_iter_method(receiver, &rcode, rct, method, args, line_no)? {
            return Ok(found);
        }
        if matches!(rct, CType::Dyn(_)) {
            return self.emit_dyn_method_call(trait_filter, &rcode, rct, method, args, line_no);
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
