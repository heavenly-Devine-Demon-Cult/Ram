use super::*;

fn bool_result(v: Value, label: &str, line: usize) -> Result<bool, EvalErr> {
    match v {
        Value::Bool(b) => Ok(b),
        other => err(format!(
            "{}: `{}` callback must return Bool, found {}",
            line,
            label,
            other.ty_name()
        )),
    }
}

impl<'a> Interp<'a> {
    pub(crate) fn new_iter(&self, elem: Type, state: IterState) -> Value {
        Value::Iter(Rc::new(RefCell::new(IterVal { elem, state })))
    }

    /// Create a lazy iterator over an array, String, Map or another iterator.
    /// Custom `IntoIterator` implementations are handled by trait dispatch.
    pub(crate) fn iter_from_builtin(
        &self,
        value: Value,
        label: &str,
        line: usize,
    ) -> Result<Value, EvalErr> {
        match value {
            Value::Array(arr) => {
                let elem = arr.borrow().elem.clone();
                Ok(self.new_iter(elem, IterState::Array { arr, idx: 0 }))
            }
            Value::Str(s) => Ok(self.new_iter(
                Type::Str,
                IterState::Str {
                    chars: s.chars().collect(),
                    idx: 0,
                },
            )),
            Value::Map(map) => {
                let val = map.borrow().val.clone();
                let elem = Type::Tuple(vec![Type::Str, val]);
                Ok(self.new_iter(elem, IterState::Map { map, idx: 0 }))
            }
            Value::Iter(_) => Ok(value),
            other => err(format!(
                "{}: `{}` expects an array, string, Map or iterator, found {}",
                line,
                label,
                other.ty_name()
            )),
        }
    }

    pub(crate) fn builtin_range(&self, start: Value, end: Value, line: usize) -> EvalResult {
        match (start, end) {
            (Value::Int(s), Value::Int(e)) => {
                Ok(self.new_iter(Type::Int, IterState::Range { cur: s, end: e }))
            }
            (a, b) => err(format!(
                "{}: `range`/`shreni` bounds must be Int, found {} and {}",
                line,
                a.ty_name(),
                b.ty_name()
            )),
        }
    }

    /// Advance an iterator by one item. Returns `None` when exhausted.
    pub(crate) fn iter_next(
        &mut self,
        iter: &Rc<RefCell<IterVal>>,
        line: usize,
    ) -> Result<Option<Value>, EvalErr> {
        let state = iter.borrow().state.clone();
        match state {
            IterState::Array { arr, idx } => {
                let item = {
                    let b = arr.borrow();
                    b.items.get(idx).cloned()
                };
                if item.is_some() {
                    iter.borrow_mut().state = IterState::Array { arr, idx: idx + 1 };
                }
                Ok(item)
            }
            IterState::Str { chars, idx } => {
                if let Some(c) = chars.get(idx).copied() {
                    iter.borrow_mut().state = IterState::Str {
                        chars,
                        idx: idx + 1,
                    };
                    Ok(Some(Value::Str(c.to_string())))
                } else {
                    Ok(None)
                }
            }
            IterState::Map { map, idx } => {
                let item = {
                    let b = map.borrow();
                    b.entries
                        .get(idx)
                        .map(|(k, v)| Value::Tuple(vec![Value::Str(k.clone()), v.clone()]))
                };
                if item.is_some() {
                    iter.borrow_mut().state = IterState::Map { map, idx: idx + 1 };
                }
                Ok(item)
            }
            IterState::Range { cur, end } => {
                if cur < end {
                    let next = cur.checked_add(1);
                    match next {
                        Some(n) => {
                            iter.borrow_mut().state = IterState::Range { cur: n, end };
                        }
                        None => {
                            iter.borrow_mut().state = IterState::Range { cur: end, end };
                        }
                    }
                    Ok(Some(Value::Int(cur)))
                } else {
                    Ok(None)
                }
            }
            IterState::MapFn { up, f } => {
                let Some(v) = self.iter_next(&up, line)? else {
                    return Ok(None);
                };
                Ok(Some(self.call_closure(f, vec![v], line)?))
            }
            IterState::Filter { up, pred } => loop {
                let Some(v) = self.iter_next(&up, line)? else {
                    return Ok(None);
                };
                let keep = self.call_closure(pred.clone(), vec![v.clone()], line)?;
                if bool_result(keep, "filter/pratyek_chayana", line)? {
                    return Ok(Some(v));
                }
            },
            IterState::Take { up, remaining } => {
                if remaining <= 0 {
                    return Ok(None);
                }
                let Some(v) = self.iter_next(&up, line)? else {
                    return Ok(None);
                };
                iter.borrow_mut().state = IterState::Take {
                    up,
                    remaining: remaining - 1,
                };
                Ok(Some(v))
            }
            IterState::Skip { up, remaining } => {
                let mut left = remaining;
                while left > 0 {
                    if self.iter_next(&up, line)?.is_none() {
                        iter.borrow_mut().state = IterState::Skip { up, remaining: 0 };
                        return Ok(None);
                    }
                    left -= 1;
                }
                if left != remaining {
                    iter.borrow_mut().state = IterState::Skip {
                        up: up.clone(),
                        remaining: 0,
                    };
                }
                self.iter_next(&up, line)
            }
            IterState::Zip { a, b } => {
                let Some(va) = self.iter_next(&a, line)? else {
                    return Ok(None);
                };
                let Some(vb) = self.iter_next(&b, line)? else {
                    return Ok(None);
                };
                Ok(Some(Value::Tuple(vec![va, vb])))
            }
            IterState::Enumerate { up, idx } => {
                let Some(v) = self.iter_next(&up, line)? else {
                    return Ok(None);
                };
                iter.borrow_mut().state = IterState::Enumerate {
                    up,
                    idx: idx.saturating_add(1),
                };
                Ok(Some(Value::Tuple(vec![Value::Int(idx), v])))
            }
            IterState::Chain { a, b, second } => {
                if !second {
                    if let Some(v) = self.iter_next(&a, line)? {
                        return Ok(Some(v));
                    }
                    iter.borrow_mut().state = IterState::Chain {
                        a,
                        b: b.clone(),
                        second: true,
                    };
                }
                self.iter_next(&b, line)
            }
            IterState::FlatMap {
                up,
                f,
                inner,
                inner_idx,
            } => {
                let mut cur_inner = inner;
                let mut cur_idx = inner_idx;
                loop {
                    if let Some(arr) = cur_inner.clone() {
                        let item = {
                            let b = arr.borrow();
                            b.items.get(cur_idx).cloned()
                        };
                        if let Some(v) = item {
                            iter.borrow_mut().state = IterState::FlatMap {
                                up,
                                f,
                                inner: Some(arr),
                                inner_idx: cur_idx + 1,
                            };
                            return Ok(Some(v));
                        }
                    }
                    let Some(v) = self.iter_next(&up, line)? else {
                        return Ok(None);
                    };
                    let mapped = self.call_closure(f.clone(), vec![v], line)?;
                    match mapped {
                        Value::Array(arr) => {
                            cur_inner = Some(arr);
                            cur_idx = 0;
                        }
                        other => {
                            return err(format!(
                                "{}: `flat_map/pratyek_vistara` callback must return an array, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    }
                }
            }
        }
    }

    fn iter_collect(&mut self, iter: &Rc<RefCell<IterVal>>, line: usize) -> Result<Value, EvalErr> {
        let elem = iter.borrow().elem.clone();
        let mut items = Vec::new();
        while let Some(v) = self.iter_next(iter, line)? {
            items.push(v);
        }
        Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))))
    }

    fn iter_collect_map(
        &mut self,
        iter: &Rc<RefCell<IterVal>>,
        line: usize,
    ) -> Result<Value, EvalErr> {
        let elem = iter.borrow().elem.clone();
        let val_ty = match &elem {
            Type::Tuple(ts) if ts.len() == 2 && ts[0] == Type::Str => ts[1].clone(),
            other => {
                return err(format!(
                    "{}: `collect_map` expects an iterator of (Str, V) tuples, found Iterator<{}>",
                    line,
                    type_name(other)
                ))
            }
        };
        let mut entries: Vec<(String, Value)> = Vec::new();
        while let Some(v) = self.iter_next(iter, line)? {
            match v {
                Value::Tuple(parts) if parts.len() == 2 => {
                    let key = match &parts[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `collect_map` key must be Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    if let Some(slot) = entries.iter_mut().find(|(k, _)| *k == key) {
                        slot.1 = parts[1].clone();
                    } else {
                        entries.push((key, parts[1].clone()));
                    }
                }
                other => {
                    return err(format!(
                        "{}: `collect_map` expected a (Str, V) tuple, found {}",
                        line,
                        other.ty_name()
                    ))
                }
            }
        }
        Ok(Value::Map(Rc::new(RefCell::new(MapVal {
            val: val_ty,
            entries,
        }))))
    }

    /// Built-in iterator and iterable methods. Returns `Ok(None)` when the
    /// method is not part of the built-in iterator protocol, so normal trait
    /// method dispatch can handle it.
    pub(crate) fn try_iter_method(
        &mut self,
        receiver: &Expr,
        recv_val: &Value,
        method: &str,
        args: &[Expr],
        line: usize,
    ) -> Result<Option<Value>, EvalErr> {
        let canon = match builtins::iterator_method(method) {
            Some(c) => c,
            None => return Ok(None),
        };
        // Iterable source methods (English and Sanskrit aliases).
        if matches!(canon, "iter" | "into_iter") {
            if args.len() != 0 {
                return err(format!(
                    "{}: `{}` expects no arguments, got {}",
                    line,
                    method,
                    args.len()
                ));
            }
            if matches!(recv_val, Value::Iter(_)) {
                return Ok(Some(recv_val.clone()));
            }
            if matches!(recv_val, Value::Array(_) | Value::Str(_) | Value::Map(_)) {
                return Ok(Some(self.iter_from_builtin(
                    recv_val.clone(),
                    method,
                    line,
                )?));
            }
            // Custom IntoIterator impls are resolved through trait dispatch.
            return Ok(None);
        }

        let it = match recv_val {
            Value::Iter(it) => it.clone(),
            _ => {
                if matches!(canon, "collect" | "collect_map") {
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `{}` expects no arguments, got {}",
                            line,
                            method,
                            args.len()
                        ));
                    }
                    return self.collect_custom_iter(
                        recv_val.clone(),
                        canon == "collect_map",
                        method,
                        line,
                    );
                }
                return Ok(None);
            }
        };
        let elem = it.borrow().elem.clone();
        match canon {
            "next" => {
                if !args.is_empty() {
                    return err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                // `next` mutates the iterator; require a mutable variable when
                // the receiver is a plain binding (temporaries are allowed).
                if let Expr::Ident { name, line: vline } = receiver {
                    let b = self.lookup(name, *vline)?;
                    if !b.mutable {
                        return err(format!(
                            "{}: iterator `{}` must be mutable for `next` (declare it with `let mut`/`cara`)",
                            line, name
                        ));
                    }
                }
                let got = self.iter_next(&it, line)?;
                let (variant, fields) = match got {
                    Some(v) => ("Some", vec![v]),
                    None => ("None", Vec::new()),
                };
                Ok(Some(Value::Enum(EnumVal {
                    name: "Option".to_string(),
                    type_args: vec![elem],
                    variant: variant.to_string(),
                    fields,
                })))
            }
            "collect" => {
                if !args.is_empty() {
                    return err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                Ok(Some(self.iter_collect(&it, line)?))
            }
            "collect_map" => {
                if !args.is_empty() {
                    return err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                Ok(Some(self.iter_collect_map(&it, line)?))
            }
            "map" => {
                if args.len() != 1 {
                    return err(format!(
                        "{}: `{}` expects 1 callback argument, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let fv = self.eval(&args[0])?;
                let ret_ty = match fv.type_of() {
                    Type::Func(ps, r) if ps.len() == 1 && ps[0] == elem => *r,
                    other => {
                        return err(format!(
                            "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                            line,
                            method,
                            type_name(&elem),
                            type_name(&other)
                        ))
                    }
                };
                if matches!(ret_ty, Type::Unit) {
                    return err(format!(
                        "{}: `{}` callback cannot return Unit",
                        line, method
                    ));
                }
                let expected = Type::Func(vec![elem.clone()], Box::new(ret_ty.clone()));
                let f = self.expect_callback(&fv, &expected, method, line)?;
                Ok(Some(self.new_iter(ret_ty, IterState::MapFn { up: it, f })))
            }
            "filter" => {
                if args.len() != 1 {
                    return err(format!(
                        "{}: `{}` expects 1 callback argument, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let fv = self.eval(&args[0])?;
                let expected = Type::Func(vec![elem.clone()], Box::new(Type::Bool));
                let pred = self.expect_callback(&fv, &expected, method, line)?;
                Ok(Some(
                    self.new_iter(elem, IterState::Filter { up: it, pred }),
                ))
            }
            "flat_map" => {
                if args.len() != 1 {
                    return err(format!(
                        "{}: `{}` expects 1 callback argument, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let fv = self.eval(&args[0])?;
                let ret_ty = match fv.type_of() {
                    Type::Func(ps, r) if ps.len() == 1 && ps[0] == elem => *r,
                    other => {
                        return err(format!(
                            "{}: `{}` expects a callback of type fn({}) -> [..], found {}",
                            line,
                            method,
                            type_name(&elem),
                            type_name(&other)
                        ))
                    }
                };
                let inner = match &ret_ty {
                    Type::Array(inner) => (**inner).clone(),
                    _ => {
                        return err(format!(
                            "{}: `{}` callback must return an array, found {}",
                            line,
                            method,
                            type_name(&ret_ty)
                        ))
                    }
                };
                if matches!(inner, Type::Unit) {
                    return err(format!(
                        "{}: `{}` callback cannot return an array of Unit",
                        line, method
                    ));
                }
                let expected = Type::Func(vec![elem], Box::new(ret_ty));
                let f = self.expect_callback(&fv, &expected, method, line)?;
                Ok(Some(self.new_iter(
                    inner,
                    IterState::FlatMap {
                        up: it,
                        f,
                        inner: None,
                        inner_idx: 0,
                    },
                )))
            }
            "take" | "skip" => {
                if args.len() != 1 {
                    return err(format!(
                        "{}: `{}` expects 1 Int argument, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let n = match self.eval(&args[0])? {
                    Value::Int(n) => n,
                    other => {
                        return err(format!(
                            "{}: `{}` expects an Int, found {}",
                            line,
                            method,
                            other.ty_name()
                        ))
                    }
                };
                if n < 0 {
                    return err(format!(
                        "{}: `{}` count cannot be negative (got {})",
                        line, method, n
                    ));
                }
                let state = if canon == "take" {
                    IterState::Take {
                        up: it,
                        remaining: n,
                    }
                } else {
                    IterState::Skip {
                        up: it,
                        remaining: n,
                    }
                };
                Ok(Some(self.new_iter(elem, state)))
            }
            "zip" => {
                if args.len() != 1 {
                    return err(format!(
                        "{}: `{}` expects 1 iterator argument, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let other = match self.eval(&args[0])? {
                    Value::Iter(o) => o,
                    other => {
                        return err(format!(
                            "{}: `{}` expects an Iterator argument, found {}",
                            line,
                            method,
                            other.ty_name()
                        ))
                    }
                };
                let other_elem = other.borrow().elem.clone();
                let out = Type::Tuple(vec![elem, other_elem]);
                Ok(Some(self.new_iter(out, IterState::Zip { a: it, b: other })))
            }
            "chain" => {
                if args.len() != 1 {
                    return err(format!(
                        "{}: `{}` expects 1 iterator argument, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let other = match self.eval(&args[0])? {
                    Value::Iter(o) => o,
                    other => {
                        return err(format!(
                            "{}: `{}` expects an Iterator argument, found {}",
                            line,
                            method,
                            other.ty_name()
                        ))
                    }
                };
                let other_elem = other.borrow().elem.clone();
                if other_elem != elem {
                    return err(format!(
                        "{}: `{}` requires both iterators to yield the same item type, found {} and {}",
                        line,
                        method,
                        type_name(&elem),
                        type_name(&other_elem)
                    ));
                }
                Ok(Some(self.new_iter(
                    elem,
                    IterState::Chain {
                        a: it,
                        b: other,
                        second: false,
                    },
                )))
            }
            "enumerate" => {
                if !args.is_empty() {
                    return err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line,
                        method,
                        args.len()
                    ));
                }
                let out = Type::Tuple(vec![Type::Int, elem]);
                Ok(Some(
                    self.new_iter(out, IterState::Enumerate { up: it, idx: 0 }),
                ))
            }
            _ => Ok(None),
        }
    }
}

impl<'a> Interp<'a> {
    pub(crate) fn exec_for_builtin_iter(
        &mut self,
        label: &Option<String>,
        var: &str,
        body: &[Stmt],
        it: Rc<RefCell<IterVal>>,
        line: usize,
    ) -> Result<(), EvalErr> {
        let elem_ty = it.borrow().elem.clone();
        loop {
            let Some(item) = self.iter_next(&it, line)? else {
                break;
            };
            let mut scope = Scope::new();
            scope.insert(
                var.to_string(),
                Binding {
                    ty: match &item {
                        Value::Array(a) => Type::Array(Box::new(a.borrow().elem.clone())),
                        Value::Map(m) => Type::Map(Box::new(m.borrow().val.clone())),
                        _ => elem_ty.clone(),
                    },
                    value: item,
                    mutable: false,
                },
            );
            self.scopes.push(scope);
            let r = self.exec_block(body, false);
            self.scopes.pop();
            match r {
                Ok(_) => {}
                Err(EvalErr::Break(lbl)) => {
                    if loop_jump_matches(&lbl, label) {
                        break;
                    }
                    return Err(EvalErr::Break(lbl));
                }
                Err(EvalErr::Continue(lbl)) => {
                    if !loop_jump_matches(&lbl, label) {
                        return Err(EvalErr::Continue(lbl));
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Run a `for` loop over a user-defined `IntoIterator` value. The returned
    /// iterator may itself be one of the built-in lazy iterators or a custom
    /// `Iterator` implementation.
    pub(crate) fn exec_for_custom_iterable(
        &mut self,
        label: &Option<String>,
        var: &str,
        body: &[Stmt],
        iterable: Value,
        line: usize,
    ) -> Result<(), EvalErr> {
        let ty = iterable.type_of();
        let into_ref = TraitRef {
            name: "IntoIterator".to_string(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        let into_fn = self
            .resolve_trait_method(Some(&into_ref), "into_iter", &ty, line)
            .map_err(EvalErr::Error)?;
        let mut current = self.invoke_fn_with_captures(
            &into_fn,
            "IntoIterator.into_iter",
            vec![iterable],
            &[],
            line,
        )?;
        if let Value::Iter(it) = current {
            return self.exec_for_builtin_iter(label, var, body, it, line);
        }

        let hidden = format!("$ram_for_iter_{}_{}", line, self.scopes.len());
        let mut hidden_scope = Scope::new();
        hidden_scope.insert(
            hidden.clone(),
            Binding {
                ty: current.type_of(),
                value: current.clone(),
                mutable: true,
            },
        );
        self.scopes.push(hidden_scope);
        let iter_ref = TraitRef {
            name: "Iterator".to_string(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        let result = (|| -> Result<(), EvalErr> {
            loop {
                let cur_ty = current.type_of();
                let next_fn = self
                    .resolve_trait_method(Some(&iter_ref), "next", &cur_ty, line)
                    .map_err(EvalErr::Error)?;
                let receiver_mut = next_fn
                    .params
                    .first()
                    .map(|p| p.receiver_mut)
                    .unwrap_or(false);
                let next_val = if receiver_mut {
                    self.invoke_fn_with_mut_receiver(
                        &next_fn,
                        "Iterator.next",
                        vec![current.clone()],
                        ReceiverPlace::Var(hidden.clone()),
                        line,
                    )?
                } else {
                    self.invoke_fn_with_captures(
                        &next_fn,
                        "Iterator.next",
                        vec![current.clone()],
                        &[],
                        line,
                    )?
                };
                current = self.lookup(&hidden, line)?.value.clone();
                let item = match next_val {
                    Value::Enum(e) if e.name == "Option" => match e.variant.as_str() {
                        "Some" if !e.fields.is_empty() => e.fields[0].clone(),
                        "None" => break,
                        other => {
                            return err(format!(
                                "{}: Iterator.next returned unexpected Option variant `{}`",
                                line, other
                            ))
                        }
                    },
                    other => {
                        return err(format!(
                            "{}: Iterator.next must return Option<T>, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let mut scope = Scope::new();
                let item_ty = item.type_of();
                scope.insert(
                    var.to_string(),
                    Binding {
                        ty: item_ty,
                        value: item,
                        mutable: false,
                    },
                );
                self.scopes.push(scope);
                let r = self.exec_block(body, false);
                self.scopes.pop();
                match r {
                    Ok(_) => {}
                    Err(EvalErr::Break(lbl)) => {
                        if loop_jump_matches(&lbl, label) {
                            break;
                        }
                        return Err(EvalErr::Break(lbl));
                    }
                    Err(EvalErr::Continue(lbl)) => {
                        if !loop_jump_matches(&lbl, label) {
                            return Err(EvalErr::Continue(lbl));
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        })();
        self.scopes.pop();
        result
    }
}

impl<'a> Interp<'a> {
    fn collect_custom_iter(
        &mut self,
        iterable: Value,
        as_map: bool,
        method: &str,
        line: usize,
    ) -> Result<Option<Value>, EvalErr> {
        let ty = iterable.type_of();
        let iter_ref = TraitRef {
            name: "Iterator".to_string(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        if !self.type_implements(&ty, &iter_ref, 0) {
            return Ok(None);
        }
        let next_fn = self
            .resolve_trait_method(Some(&iter_ref), "next", &ty, line)
            .map_err(EvalErr::Error)?;
        let receiver_mut = next_fn
            .params
            .first()
            .map(|p| p.receiver_mut)
            .unwrap_or(false);
        let elem_ty = match &next_fn.ret {
            Some(Type::Option(inner)) => (**inner).clone(),
            _ => Type::Unit,
        };
        let hidden = format!("$ram_collect_iter_{}_{}", line, self.scopes.len());
        let mut hidden_scope = Scope::new();
        hidden_scope.insert(
            hidden.clone(),
            Binding {
                ty: ty.clone(),
                value: iterable.clone(),
                mutable: true,
            },
        );
        self.scopes.push(hidden_scope);
        let result = (|this: &mut Self| -> Result<Value, EvalErr> {
            let mut items: Vec<Value> = Vec::new();
            let mut entries: Vec<(String, Value)> = Vec::new();
            let mut val_ty: Option<Type> = None;
            loop {
                let cur = this.lookup(&hidden, line)?.value.clone();
                let next_val = if receiver_mut {
                    this.invoke_fn_with_mut_receiver(
                        &next_fn,
                        "Iterator.next",
                        vec![cur.clone()],
                        ReceiverPlace::Var(hidden.clone()),
                        line,
                    )?
                } else {
                    this.invoke_fn_with_captures(&next_fn, "Iterator.next", vec![cur], &[], line)?
                };
                let item = match next_val {
                    Value::Enum(e) if e.name == "Option" => match e.variant.as_str() {
                        "Some" if !e.fields.is_empty() => e.fields[0].clone(),
                        "None" => break,
                        other => {
                            return err(format!(
                                "{}: Iterator.next returned unexpected Option variant `{}`",
                                line, other
                            ))
                        }
                    },
                    other => {
                        return err(format!(
                            "{}: Iterator.next must return Option<T>, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                if as_map {
                    match &item {
                        Value::Tuple(parts) if parts.len() == 2 => {
                            let key = match &parts[0] {
                                Value::Str(s) => s.clone(),
                                other => {
                                    return err(format!(
                                        "{}: `{}` key must be Str, found {}",
                                        line,
                                        method,
                                        other.ty_name()
                                    ))
                                }
                            };
                            val_ty.get_or_insert_with(|| parts[1].type_of());
                            if let Some(slot) = entries.iter_mut().find(|(k, _)| *k == key) {
                                slot.1 = parts[1].clone();
                            } else {
                                entries.push((key, parts[1].clone()));
                            }
                        }
                        other => {
                            return err(format!(
                                "{}: `{}` expected a (Str, V) tuple, found {}",
                                line,
                                method,
                                other.ty_name()
                            ))
                        }
                    }
                } else {
                    items.push(item);
                }
            }
            if as_map {
                let val_ty = val_ty.unwrap_or_else(|| match &elem_ty {
                    Type::Tuple(ts) if ts.len() == 2 && ts[0] == Type::Str => ts[1].clone(),
                    _ => Type::Unit,
                });
                if matches!(val_ty, Type::Unit) {
                    return err(format!(
                        "{}: `{}` expects an iterator of (Str, V) tuples",
                        line, method
                    ));
                }
                Ok(Value::Map(Rc::new(RefCell::new(MapVal {
                    val: val_ty,
                    entries,
                }))))
            } else {
                let elem = if matches!(elem_ty, Type::Unit) {
                    items.first().map(|v| v.type_of()).unwrap_or(Type::Unit)
                } else {
                    elem_ty
                };
                Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))))
            }
        })(self);
        self.scopes.pop();
        Ok(Some(result?))
    }
}
