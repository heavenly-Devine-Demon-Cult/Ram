use super::*;

impl<'a> Interp<'a> {
    /// Look up a concrete struct or instantiate a generic struct template on
    /// demand. The cache is keyed by the canonical `Name<Args>` spelling.
    pub(crate) fn struct_for(&self, name: &str, args: &[Type]) -> Option<Rc<StructDef>> {
        if args.is_empty() {
            return self.structs.get(name).cloned();
        }
        let key = mono_type_key(name, args);
        if let Some(sd) = self.mono_structs.borrow().get(&key) {
            return Some(sd.clone());
        }
        let tmpl = self.generic_structs.get(name)?;
        if tmpl.type_params.len() != args.len() {
            return None;
        }
        let map: HashMap<String, Type> = tmpl
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        let fields = tmpl
            .fields
            .iter()
            .map(|(n, t)| (n.clone(), subst_type(t, &map)))
            .collect();
        let sd = Rc::new(StructDef {
            name: key.clone(),
            is_pub: false,
            type_params: Vec::new(),
            fields,
            line: tmpl.line,
        });
        self.mono_structs.borrow_mut().insert(key, sd.clone());
        Some(sd)
    }

    /// Look up a non-generic enum, a built-in Option/Result, or instantiate a
    /// generic user enum template on demand.
    pub(crate) fn enum_for(&self, name: &str, args: &[Type]) -> Option<Rc<EnumDef>> {
        if name == "Option" || name == "Result" {
            return synthetic_enum_def(name, args).map(Rc::new);
        }
        if args.is_empty() {
            return self.enums.get(name).cloned();
        }
        let key = mono_type_key(name, args);
        if let Some(ed) = self.mono_enums.borrow().get(&key) {
            return Some(ed.clone());
        }
        let tmpl = self.generic_enums.get(name)?;
        if tmpl.type_params.len() != args.len() {
            return None;
        }
        let map: HashMap<String, Type> = tmpl
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        let variants = tmpl
            .variants
            .iter()
            .map(|v| EnumVariant {
                name: v.name.clone(),
                fields: v.fields.iter().map(|t| subst_type(t, &map)).collect(),
                line: v.line,
            })
            .collect();
        let ed = Rc::new(EnumDef {
            name: key.clone(),
            is_pub: false,
            type_params: Vec::new(),
            variants,
            line: tmpl.line,
        });
        self.mono_enums.borrow_mut().insert(key, ed.clone());
        Some(ed)
    }

    pub(crate) fn collect_pattern_bindings(
        &self,
        pattern: &BindingPattern,
        value: &Value,
        ty: &Type,
        out: &mut Vec<(String, Value, Type)>,
        line: usize,
    ) -> Result<(), EvalErr> {
        match pattern {
            BindingPattern::Name(n) => {
                if matches!(value, Value::Unit) {
                    return err(format!("{}: cannot bind `{}` to a Unit value", line, n));
                }
                out.push((n.clone(), value.clone(), ty.clone()));
                Ok(())
            }
            BindingPattern::Wildcard => Ok(()),
            BindingPattern::Tuple(ps) => {
                let vals = match value {
                    Value::Tuple(vs) => vs,
                    other => {
                        return err(format!(
                            "{}: tuple pattern cannot destructure {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let tys = match ty {
                    Type::Tuple(ts) => ts,
                    other => {
                        return err(format!(
                            "{}: tuple pattern cannot destructure {}",
                            line,
                            type_name(other)
                        ))
                    }
                };
                if vals.len() != ps.len() || tys.len() != ps.len() {
                    return err(format!(
                        "{}: tuple pattern has {} element(s), value has {}",
                        line,
                        ps.len(),
                        vals.len()
                    ));
                }
                for (i, p) in ps.iter().enumerate() {
                    self.collect_pattern_bindings(p, &vals[i], &tys[i], out, line)?;
                }
                Ok(())
            }
            BindingPattern::Struct { name, fields, .. } => {
                let sv = match value {
                    Value::Struct(s) if &s.name == name => s,
                    other => {
                        return err(format!(
                            "{}: struct pattern `{}` cannot destructure {}",
                            line,
                            display_source_name(name),
                            other.ty_name()
                        ))
                    }
                };
                let sd = match self.struct_for(&sv.name, &sv.type_args) {
                    Some(sd) => sd,
                    None => {
                        return err(format!(
                            "{}: unknown struct `{}`",
                            line,
                            display_source_name(name)
                        ))
                    }
                };
                for (fname, p) in fields {
                    let fv = match sv.fields.iter().find(|(n, _)| n == fname) {
                        Some((_, v)) => v,
                        None => {
                            return err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line,
                                display_source_name(name),
                                fname
                            ))
                        }
                    };
                    let fty = sd
                        .fields
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| t.clone())
                        .unwrap();
                    self.collect_pattern_bindings(p, fv, &fty, out, line)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn lookup_opt(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    pub(crate) fn lookup(&self, name: &str, line: usize) -> Result<Binding, EvalErr> {
        match self.lookup_opt(name) {
            Some(v) => Ok(v),
            None => err(format!("{}: undefined variable `{}`", line, name)),
        }
    }

    /// Snapshot every visible local binding, innermost first. Extra captures
    /// are harmless; the closure body only reads names it actually mentions.
    pub(crate) fn capture_visible(&self) -> Vec<(String, Value, Type)> {
        let mut seen = std::collections::HashSet::new();
        let mut caps = Vec::new();
        for scope in self.scopes.iter().rev() {
            for (name, b) in scope.vars.iter().rev() {
                if seen.insert(name.clone()) {
                    caps.push((name.clone(), b.value.clone(), b.ty.clone()));
                }
            }
        }
        caps
    }

    pub(crate) fn named_function_value(&self, f: &FnDef, line: usize) -> EvalResult {
        if f.is_async {
            return err(format!(
                "{}: async function `{}` returns a task handle and cannot be used as a function value; call it directly or wrap the call in a lambda",
                line,
                display_source_name(&f.name)
            ));
        }
        if !f.type_params.is_empty() {
            return err(format!(
                "{}: generic function `{}` cannot be used as a value; wrap it in a lambda or call it with explicit type arguments",
                line,
                display_source_name(&f.name)
            ));
        }
        let mut params = Vec::with_capacity(f.params.len());
        for (pi, p) in f.params.iter().enumerate() {
            let ty = match &p.ty {
                Some(t) => t.clone(),
                None => {
                    return err(format!(
                    "{}: function `{}` {} needs a type annotation to be used as a function value",
                    line,
                    display_source_name(&f.name),
                    param_label(p, pi)
                ))
                }
            };
            params.push(Param {
                name: p.name.clone(),
                pattern: p.pattern.clone(),
                ty: Some(ty),
                receiver_mut: p.receiver_mut,
            });
        }
        let ret = f.ret.clone().unwrap_or(Type::Unit);
        let func = FnDef {
            name: f.name.clone(),
            is_pub: false,
            is_async: false,
            type_params: Vec::new(),
            bounds: Vec::new(),
            params,
            ret: Some(ret),
            body: f.body.clone(),
            extern_abi: None,
            c_symbol: None,
            line: f.line,
        };
        Ok(Value::Closure(Rc::new(ClosureVal {
            func,
            captures: Vec::new(),
        })))
    }

    pub(crate) fn call_closure(
        &mut self,
        closure: Rc<ClosureVal>,
        args: Vec<Value>,
        line: usize,
    ) -> EvalResult {
        let name = if closure.func.name == "<lambda>" {
            "function value".to_string()
        } else {
            format!("function `{}`", display_source_name(&closure.func.name))
        };
        if args.len() != closure.func.params.len() {
            return err(format!(
                "{}: {} expects {} argument(s), got {}",
                line,
                name,
                closure.func.params.len(),
                args.len()
            ));
        }
        let captures = closure.captures.clone();
        let func = closure.func.clone();
        self.invoke_fn_with_captures(&func, &name, args, &captures, line)
    }

    pub(crate) fn expect_callback(
        &self,
        value: &Value,
        expected: &Type,
        label: &str,
        line: usize,
    ) -> Result<Rc<ClosureVal>, EvalErr> {
        match value {
            Value::Closure(c) => {
                let got = value.type_of();
                if &got != expected {
                    return err(format!(
                        "{}: `{}` expects a callback of type {}, found {}",
                        line,
                        label,
                        type_name(expected),
                        type_name(&got)
                    ));
                }
                Ok(c.clone())
            }
            other => err(format!(
                "{}: `{}` expects a function value, found {}",
                line,
                label,
                other.ty_name()
            )),
        }
    }

    pub(crate) fn declare(
        &mut self,
        name: String,
        value: Value,
        mutable: bool,
        ty: Type,
        line: usize,
    ) -> Result<(), EvalErr> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(&name) {
            return err(format!(
                "{}: variable `{}` is already defined in this scope",
                line, name
            ));
        }
        scope.insert(name, Binding { value, mutable, ty });
        Ok(())
    }

    pub(crate) fn assign(&mut self, name: &str, value: Value, line: usize) -> Result<(), EvalErr> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(b) = scope.get_mut(name) {
                if !b.mutable {
                    return err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line, name
                    ));
                }
                let vty = value.type_of();
                if vty != b.ty {
                    return err(format!(
                        "{}: cannot assign {} to variable `{}` of type {}",
                        line,
                        type_name(&vty),
                        name,
                        type_name(&b.ty)
                    ));
                }
                b.value = value;
                return Ok(());
            }
        }
        err(format!("{}: undefined variable `{}`", line, name))
    }
    /// Resolve a mutable receiver expression to a writable local place.
    /// Only variables and struct-field chains are supported, matching native mode.
    pub(crate) fn resolve_receiver_place(
        &self,
        e: &Expr,
        line: usize,
    ) -> Result<ReceiverPlace, EvalErr> {
        match e {
            Expr::Ident { name, .. } => {
                let b = self.lookup(name, line)?;
                if !b.mutable {
                    return err(format!(
                        "{}: mutable receiver (`mut self`) requires a mutable variable or struct field place; `{}` is immutable",
                        line, name
                    ));
                }
                Ok(ReceiverPlace::Var(name.clone()))
            }
            Expr::Field { .. } => {
                let mut path = Vec::new();
                let mut cur = e;
                loop {
                    match cur {
                        Expr::Field { target, field, .. } => {
                            path.push(field.clone());
                            cur = target;
                        }
                        Expr::Ident { name, .. } => {
                            path.reverse();
                            let b = self.lookup(name, line)?;
                            if !b.mutable {
                                return err(format!(
                                    "{}: mutable receiver (`mut self`) requires a mutable variable or struct field place; `{}` is immutable",
                                    line, name
                                ));
                            }
                            return Ok(ReceiverPlace::Field { root: name.clone(), path });
                        }
                        _ => {
                            return err(format!(
                                "{}: mutable receiver (`mut self`) requires a mutable variable or struct field place",
                                line
                            ))
                        }
                    }
                }
            }
            _ => err(format!(
                "{}: mutable receiver (`mut self`) requires a mutable variable or struct field place",
                line
            )),
        }
    }

    pub(crate) fn write_back_receiver(
        &mut self,
        place: &ReceiverPlace,
        value: Value,
        line: usize,
    ) -> Result<(), EvalErr> {
        match place {
            ReceiverPlace::Var(name) => self.assign(name, value, line),
            ReceiverPlace::Field { root, path } => {
                let b = self.lookup(root, line)?;
                if !b.mutable {
                    return err(format!(
                        "{}: cannot mutably update immutable variable `{}`",
                        line, root
                    ));
                }
                let mut rv = match b.value {
                    Value::Struct(s) => s,
                    other => {
                        return err(format!(
                            "{}: cannot write back mutable receiver through field on type {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let mut cur: &mut StructVal = &mut rv;
                for seg in &path[..path.len().saturating_sub(1)] {
                    let idx = cur
                        .fields
                        .iter()
                        .position(|(n, _)| n == seg)
                        .ok_or_else(|| {
                            EvalErr::Error(format!(
                                "{}: struct `{}` has no field `{}`",
                                line, cur.name, seg
                            ))
                        })?;
                    cur = match &mut cur.fields[idx].1 {
                        Value::Struct(s) => s,
                        other => {
                            return err(format!(
                                "{}: field `{}` has type {} and is not a struct",
                                line,
                                seg,
                                other.ty_name()
                            ))
                        }
                    };
                }
                let last = path.last().unwrap();
                let idx = cur
                    .fields
                    .iter()
                    .position(|(n, _)| n == last)
                    .ok_or_else(|| {
                        EvalErr::Error(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, cur.name, last
                        ))
                    })?;
                cur.fields[idx].1 = value;
                self.assign(root, Value::Struct(rv), line)
            }
        }
    }
}
