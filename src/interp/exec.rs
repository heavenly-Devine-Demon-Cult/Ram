use super::*;
use crate::concurrency;

impl<'a> Interp<'a> {
    // Executes a statement discarding any value.
    pub(crate) fn exec_stmt(&mut self, stmt: &Stmt) -> Result<(), EvalErr> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line,
            } => {
                // Empty array literal takes its element type from the annotation.
                let v = if let Expr::Array(elems) = value {
                    if elems.is_empty() {
                        match ty {
                            Some(Type::Array(inner)) => {
                                Value::Array(Rc::new(RefCell::new(ArrVal {
                                    elem: inner.as_ref().clone(),
                                    items: Vec::new(),
                                })))
                            }
                            _ => {
                                return err(format!(
                                    "{}: empty array literal needs a type annotation, e.g. `[Int]`",
                                    line
                                ))
                            }
                        }
                    } else {
                        self.eval_expected(value, ty.as_ref())?
                    }
                } else {
                    self.eval_expected(value, ty.as_ref())?
                };
                if matches!(v, Value::Unit) {
                    return err(format!("{}: cannot bind `{}` to a Unit value", line, name));
                }
                let inferred = v.type_of();
                if let Some(t) = ty {
                    if inferred != *t {
                        return err(format!(
                            "{}: `{}` is annotated as {} but the value has type {}",
                            line,
                            name,
                            type_name(t),
                            v.ty_name()
                        ));
                    }
                }
                let bind_ty = ty.clone().unwrap_or(inferred);
                self.declare(name.clone(), v, *mutable, bind_ty, *line)
            }
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line,
            } => {
                let v = self.eval_expected(value, ty.as_ref())?;
                let inferred = v.type_of();
                if let Some(t) = ty {
                    if inferred != *t {
                        return err(format!(
                            "{}: pattern is annotated as {} but the value has type {}",
                            line,
                            type_name(t),
                            v.ty_name()
                        ));
                    }
                }
                let bind_ty = ty.clone().unwrap_or(inferred);
                let mut bindings = Vec::new();
                self.collect_pattern_bindings(pattern, &v, &bind_ty, &mut bindings, *line)?;
                for (name, val, bt) in bindings {
                    self.declare(name, val, *mutable, bt, *line)?;
                }
                Ok(())
            }
            Stmt::Fn(_) | Stmt::TraitDef(_) | Stmt::ImplDef(_) => Ok(()), // hoisted already
            Stmt::Import { line, .. } => err(format!(
                "{}: import is only allowed at the top level",
                line
            )),
            Stmt::Use { line, .. } => err(format!(
                "{}: `use`/`upayoga` is only allowed at the top level",
                line
            )),
            Stmt::StructDef(sd) => err(format!(
                "{}: nested struct definition `{}` is not supported (define structs at the top level)",
                sd.line, sd.name
            )),
            Stmt::EnumDef(ed) => err(format!(
                "{}: nested enum definition `{}` is not supported (define enums at the top level)",
                ed.line, ed.name
            )),
            Stmt::Expr { expr, .. } => {
                self.eval(expr)?;
                Ok(())
            }
            Stmt::Block(stmts) => {
                self.exec_block(stmts, true)?;
                Ok(())
            }
            Stmt::While {
                label,
                cond,
                body,
                line,
            } => {
                loop {
                    let c = self.eval(cond)?;
                    match c {
                        Value::Bool(true) => {}
                        Value::Bool(false) => break,
                        other => {
                            return err(format!(
                                "{}: `while` condition must be Bool, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    }
                    match self.exec_block(body, true) {
                        Ok(_) => {}
                        Err(EvalErr::Break(lbl)) => {
                            if loop_jump_matches(&lbl, label) {
                                break;
                            }
                            return Err(EvalErr::Break(lbl));
                        }
                        Err(EvalErr::Continue(lbl)) => {
                            if loop_jump_matches(&lbl, label) {
                                continue;
                            }
                            return Err(EvalErr::Continue(lbl));
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(())
            }
            Stmt::For {
                label,
                var,
                iter,
                body,
                line,
            } => {
                match iter {
                    ForIter::Range { start, end } => {
                        let s = self.eval(start)?;
                        let e = self.eval(end)?;
                        let (s, e) = match (s, e) {
                            (Value::Int(a), Value::Int(b)) => (a, b),
                            (a, b) => {
                                return err(format!(
                                    "{}: `for` range bounds must be Int, found {} and {}",
                                    line,
                                    a.ty_name(),
                                    b.ty_name()
                                ))
                            }
                        };
                        let mut i = s;
                        while i < e {
                            let mut scope = Scope::new();
                            scope.insert(
                                var.clone(),
                                Binding {
                                    value: Value::Int(i),
                                    mutable: false,
                                    ty: Type::Int,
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
                            match i.checked_add(1) {
                                Some(n) => i = n,
                                None => break,
                            }
                        }
                        Ok(())
                    }
                    ForIter::Array(iter_expr) => {
                        let iterable = self.eval(iter_expr)?;
                        match iterable {
                            Value::Array(arr) => {
                                let elem_ty = { arr.borrow().elem.clone() };
                                let mut idx: usize = 0;
                                loop {
                                    // Re-read the length every iteration (live semantics,
                                    // identical to the native backend's loop condition).
                                    let item = {
                                        let b = arr.borrow();
                                        if idx >= b.items.len() {
                                            break;
                                        }
                                        b.items[idx].clone()
                                    };
                                    let mut scope = Scope::new();
                                    scope.insert(
                                        var.clone(),
                                        Binding {
                                            value: item,
                                            mutable: false,
                                            ty: elem_ty.clone(),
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
                                    idx += 1;
                                }
                                Ok(())
                            }
                            Value::Map(map) => {
                                let mut idx: usize = 0;
                                loop {
                                    let key = {
                                        let b = map.borrow();
                                        match b.entries.get(idx) {
                                            Some((k, _)) => k.clone(),
                                            None => break,
                                        }
                                    };
                                    let mut scope = Scope::new();
                                    scope.insert(
                                        var.clone(),
                                        Binding {
                                            value: Value::Str(key),
                                            mutable: false,
                                            ty: Type::Str,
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
                                    idx += 1;
                                }
                                Ok(())
                            }
                            Value::Str(s) => {
                                for ch in s.chars() {
                                    let mut scope = Scope::new();
                                    scope.insert(
                                        var.clone(),
                                        Binding {
                                            value: Value::Str(ch.to_string()),
                                            mutable: false,
                                            ty: Type::Str,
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
                            Value::Iter(it) => {
                                self.exec_for_builtin_iter(label, var, body, it, *line)
                            }
                            other => {
                                let ty = other.type_of();
                                let into_ref = TraitRef {
                                    name: "IntoIterator".to_string(),
                                    args: Vec::new(),
                                    assoc: Vec::new(),
                                };
                                if self
                                    .resolve_trait_method(
                                        Some(&into_ref),
                                        "into_iter",
                                        &ty,
                                        *line,
                                    )
                                    .is_ok()
                                {
                                    self.exec_for_custom_iterable(
                                        label, var, body, other, *line,
                                    )
                                } else {
                                    err(format!(
                                        "{}: `for`/`prati` expects an array, a string, a Map or a range, found {}; Iterator and IntoIterator values are also accepted",
                                        line,
                                        other.ty_name()
                                    ))
                                }
                            }
                        }
                    }
                }
            }
            Stmt::Return(opt) => {
                let expected = self.ret_stack.last().cloned();
                let v = match opt {
                    Some(e) => self.eval_expected(e, expected.as_ref())?,
                    None => Value::Unit,
                };
                Err(EvalErr::Return(v))
            }
            Stmt::Break(label) => Err(EvalErr::Break(label.clone())),
            Stmt::Continue(label) => Err(EvalErr::Continue(label.clone())),
        }
    }

    /// Executes a block. Returns the value of its tail expression (or Unit).
    pub(crate) fn exec_block(&mut self, stmts: &[Stmt], new_scope: bool) -> EvalResult {
        self.exec_block_expected(stmts, new_scope, None)
    }

    pub(crate) fn exec_block_expected(
        &mut self,
        stmts: &[Stmt],
        new_scope: bool,
        expected: Option<&Type>,
    ) -> EvalResult {
        if new_scope {
            self.scopes.push(Scope::new());
        }
        let n = stmts.len();
        let mut result = Value::Unit;
        let mut outcome: Result<(), EvalErr> = Ok(());
        for (i, stmt) in stmts.iter().enumerate() {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = stmt {
                    match self.eval_expected(expr, expected) {
                        Ok(v) => result = v,
                        Err(e) => outcome = Err(e),
                    }
                    break;
                }
            }
            if let Err(e) = self.exec_stmt(stmt) {
                outcome = Err(e);
                break;
            }
        }
        if new_scope {
            self.scopes.pop();
        }
        outcome?;
        Ok(result)
    }

    pub(crate) fn eval(&mut self, expr: &Expr) -> EvalResult {
        self.eval_expected(expr, None)
    }

    pub(crate) fn eval_expected(&mut self, expr: &Expr, expected: Option<&Type>) -> EvalResult {
        let value = self.eval_expected_raw(expr, expected)?;
        self.coerce_value_to_expected(value, expected)
    }

    /// Insert an explicit `dyn Trait` wrapper when the expected type is a
    /// trait object and the concrete value implements that trait.
    pub(crate) fn coerce_value_to_expected(
        &self,
        value: Value,
        expected: Option<&Type>,
    ) -> EvalResult {
        let Some(Type::Dyn(trait_name)) = expected else {
            return Ok(value);
        };
        if let Value::Dyn(existing) = &value {
            if existing.borrow().trait_name == *trait_name {
                return Ok(value);
            }
            return Ok(value);
        }
        let concrete_ty = value.type_of();
        let tref = TraitRef {
            name: trait_name.clone(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        if self.type_implements(&concrete_ty, &tref, 0) {
            return Ok(Value::Dyn(Rc::new(RefCell::new(DynVal {
                trait_name: trait_name.clone(),
                value,
            }))));
        }
        Ok(value)
    }

    fn eval_expected_raw(&mut self, expr: &Expr, expected: Option<&Type>) -> EvalResult {
        match expr {
            Expr::Int(v) => Ok(Value::Int(*v)),
            Expr::Float(v) => Ok(Value::Float(*v)),
            Expr::Bool(v) => Ok(Value::Bool(*v)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Array(elems) => {
                if elems.is_empty() {
                    return err("empty array literal needs a type annotation, e.g. `[Int]`");
                }
                let mut vals = Vec::with_capacity(elems.len());
                let mut elem: Option<Type> = match expected {
                    Some(Type::Array(inner)) => Some(inner.as_ref().clone()),
                    _ => None,
                };
                for e in elems {
                    let v = self.eval_expected(e, elem.as_ref())?;
                    let t = v.type_of();
                    match &elem {
                        None => {
                            if t == Type::Unit {
                                return err("array elements cannot be Unit");
                            }
                            elem = Some(t);
                        }
                        Some(et) => {
                            if *et != t {
                                return err(format!(
                                    "array elements must all have the same type: expected {}, found {}",
                                    type_name(et),
                                    type_name(&t)
                                ));
                            }
                        }
                    }
                    vals.push(v);
                }
                Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                    elem: elem.unwrap(),
                    items: vals,
                }))))
            }
            Expr::Tuple(elems) => {
                let expected_elems: Option<Vec<Type>> = match expected {
                    Some(Type::Tuple(ts)) if ts.len() == elems.len() => Some(ts.clone()),
                    _ => None,
                };
                let mut vals = Vec::with_capacity(elems.len());
                for (i, e) in elems.iter().enumerate() {
                    let v =
                        self.eval_expected(e, expected_elems.as_ref().and_then(|ts| ts.get(i)))?;
                    if matches!(v, Value::Unit) {
                        return err("tuple elements cannot be Unit");
                    }
                    vals.push(v);
                }
                Ok(Value::Tuple(vals))
            }
            Expr::StructLit {
                name,
                type_args,
                fields,
                base,
                line,
            } => {
                let concrete_args: Vec<Type> = if self.generic_structs.contains_key(name.as_str()) {
                    if !type_args.is_empty() {
                        type_args.clone()
                    } else if let Some(Type::Generic(base_name, args)) = expected {
                        if base_name == name {
                            args.clone()
                        } else {
                            return err(format!(
                                "{}: struct `{}` cannot be used where {} is expected",
                                line,
                                display_source_name(name),
                                type_name(expected.unwrap())
                            ));
                        }
                    } else {
                        return err(format!(
                            "{}: cannot infer type arguments for struct `{}`; write `{}<...> {{ ... }}` or add a type annotation",
                            line,
                            display_source_name(name),
                            display_source_name(name)
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return err(format!(
                            "{}: struct `{}` does not take type arguments",
                            line,
                            display_source_name(name)
                        ));
                    }
                    Vec::new()
                };
                let sd = match self.struct_for(name, &concrete_args) {
                    Some(s) => s,
                    None => {
                        return err(format!(
                            "{}: unknown struct `{}` (or wrong number of type arguments)",
                            line,
                            display_source_name(name)
                        ))
                    }
                };
                // Check the supplied field names before evaluating values.
                let mut seen: Vec<&str> = Vec::new();
                for (fname, _) in fields {
                    if !sd.fields.iter().any(|(d, _)| d == fname) {
                        return err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, name, fname
                        ));
                    }
                    if seen.contains(&fname.as_str()) {
                        return err(format!(
                            "{}: field `{}` given more than once in `{}` literal",
                            line, fname, name
                        ));
                    }
                    seen.push(fname.as_str());
                }
                if base.is_none() {
                    for (dname, _) in &sd.fields {
                        if !seen.contains(&dname.as_str()) {
                            return err(format!(
                                "{}: missing field `{}` in `{}` literal",
                                line, dname, name
                            ));
                        }
                    }
                }
                // Evaluate values in source order, using each declared field
                // type as the expected type for `Option.None` / `Result.Ok`.
                let mut given: Vec<(String, Value)> = Vec::new();
                for (fname, fexpr) in fields {
                    let expected_fty = sd.fields.iter().find(|(n, _)| n == fname).map(|(_, t)| t);
                    let v = self.eval_expected(fexpr, expected_fty)?;
                    given.push((fname.clone(), v));
                }
                let base_fields = if let Some(bexpr) = base {
                    let expected_struct_ty = if concrete_args.is_empty() {
                        Type::Struct(name.clone())
                    } else {
                        Type::Generic(name.clone(), concrete_args.clone())
                    };
                    let bval = self.eval_expected(bexpr, Some(&expected_struct_ty))?;
                    let bty = bval.type_of();
                    match bval {
                        Value::Struct(sv) if bty == expected_struct_ty => Some(sv.fields),
                        _ => {
                            return err(format!(
                                "{}: struct update `..` expects {}, found {}",
                                line,
                                type_name(&expected_struct_ty),
                                type_name(&bty)
                            ))
                        }
                    }
                } else {
                    None
                };
                // Store in definition order and check field types.
                let mut out_fields = Vec::new();
                for (dname, dty) in &sd.fields {
                    let v = if let Some((_, v)) = given.iter().find(|(n, _)| n == dname) {
                        v.clone()
                    } else if let Some(bf) = &base_fields {
                        bf.iter()
                            .find(|(n, _)| n == dname)
                            .map(|(_, v)| v.clone())
                            .unwrap()
                    } else {
                        unreachable!("missing field checked above")
                    };
                    let vt = v.type_of();
                    if vt != *dty {
                        return err(format!(
                            "{}: field `{}` of struct `{}` expects {}, found {}",
                            line,
                            dname,
                            name,
                            type_name(dty),
                            type_name(&vt)
                        ));
                    }
                    out_fields.push((dname.clone(), v));
                }
                Ok(Value::Struct(StructVal {
                    name: name.clone(),
                    type_args: concrete_args,
                    fields: out_fields,
                }))
            }
            Expr::EnumInit {
                enum_name,
                type_args,
                variant,
                args,
                line,
            } => {
                if enum_name == "Option" || enum_name == "Result" {
                    // Resolve concrete type arguments from explicit syntax or
                    // the expected type before evaluating payloads, so nested
                    // `Option.None` values inherit the right type.
                    let known: Option<Vec<Type>> = if !type_args.is_empty() {
                        Some(type_args.clone())
                    } else {
                        match (enum_name.as_str(), expected) {
                            ("Option", Some(Type::Option(t))) => Some(vec![(**t).clone()]),
                            ("Result", Some(Type::Result(ok, err))) => {
                                Some(vec![(**ok).clone(), (**err).clone()])
                            }
                            _ => None,
                        }
                    };
                    let (concrete_args, fields, vals) = if let Some(concrete) = known {
                        let fields = builtin_variant_fields(
                            enum_name,
                            variant,
                            &concrete,
                            args.len(),
                            *line,
                        )
                        .map_err(EvalErr::Error)?;
                        let mut vals = Vec::with_capacity(args.len());
                        for (a, ft) in args.iter().zip(fields.iter()) {
                            vals.push(self.eval_expected(a, Some(ft))?);
                        }
                        (concrete, fields, vals)
                    } else if enum_name == "Option" && variant == "Some" && args.len() == 1 {
                        let v = self.eval(&args[0])?;
                        let t = v.type_of();
                        if t == Type::Unit {
                            return err(format!(
                                "{}: value for `Option.Some` cannot be Unit",
                                line
                            ));
                        }
                        (vec![t.clone()], vec![t], vec![v])
                    } else {
                        if enum_name == "Option" {
                            return err(format!(
                                "{}: cannot infer the type of `Option.{}`; write `Option<Int>.{}` (for example `Option<Int>.None`) or add a type annotation",
                                line, variant, variant
                            ));
                        }
                        return err(format!(
                            "{}: cannot infer the type of `Result.{}`; write `Result<T, E>.{}` (for example `Result<Int, Str>.Ok(1)`) or add a type annotation",
                            line, variant, variant
                        ));
                    };
                    for (i, (v, ft)) in vals.iter().zip(fields.iter()).enumerate() {
                        let vt = v.type_of();
                        if vt != *ft {
                            return err(format!(
                                "{}: value for `{}.{}` field {} expects {}, found {}",
                                line,
                                enum_name,
                                variant,
                                i + 1,
                                type_name(ft),
                                type_name(&vt)
                            ));
                        }
                    }
                    return Ok(Value::Enum(EnumVal {
                        name: enum_name.clone(),
                        type_args: concrete_args,
                        variant: variant.clone(),
                        fields: vals,
                    }));
                }
                let concrete_args: Vec<Type> = if self
                    .generic_enums
                    .contains_key(enum_name.as_str())
                {
                    if !type_args.is_empty() {
                        type_args.clone()
                    } else if let Some(Type::Generic(base, args)) = expected {
                        if base == enum_name {
                            args.clone()
                        } else {
                            return err(format!(
                                "{}: enum `{}` cannot be used where {} is expected",
                                line,
                                display_source_name(enum_name),
                                type_name(expected.unwrap())
                            ));
                        }
                    } else {
                        return err(format!(
                            "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                            line,
                            display_source_name(enum_name),
                            display_source_name(enum_name),
                            variant
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return err(format!(
                            "{}: enum `{}` does not take type arguments",
                            line,
                            display_source_name(enum_name)
                        ));
                    }
                    Vec::new()
                };
                let ed = match self.enum_for(enum_name, &concrete_args) {
                    Some(e) => e,
                    None => {
                        return err(format!(
                            "{}: unknown enum `{}` (or wrong number of type arguments)",
                            line,
                            display_source_name(enum_name)
                        ))
                    }
                };
                let vd = match ed.variants.iter().find(|v| &v.name == variant) {
                    Some(v) => v,
                    None => {
                        return err(format!(
                            "{}: enum `{}` has no variant `{}`",
                            line, enum_name, variant
                        ))
                    }
                };
                if args.len() != vd.fields.len() {
                    return err(format!(
                        "{}: variant `{}.{}` expects {} value(s), got {}",
                        line,
                        enum_name,
                        variant,
                        vd.fields.len(),
                        args.len()
                    ));
                }
                // Evaluate arguments in source order, using field types as
                // expected types so `Option.None` payloads work.
                let mut vals = Vec::with_capacity(args.len());
                for (a, ft) in args.iter().zip(vd.fields.iter()) {
                    vals.push(self.eval_expected(a, Some(ft))?);
                }
                for (i, (v, expected)) in vals.iter().zip(vd.fields.iter()).enumerate() {
                    let vt = v.type_of();
                    if vt != *expected {
                        return err(format!(
                            "{}: value for `{}.{}` field {} expects {}, found {}",
                            line,
                            enum_name,
                            variant,
                            i + 1,
                            type_name(expected),
                            type_name(&vt)
                        ));
                    }
                }
                Ok(Value::Enum(EnumVal {
                    name: enum_name.clone(),
                    type_args: concrete_args,
                    variant: variant.clone(),
                    fields: vals,
                }))
            }
            Expr::Match {
                scrutinee,
                arms,
                line,
            } => {
                let sv = self.eval(scrutinee)?;
                let ty = sv.type_of();
                if let Err(e) = check_match(self, &ty, arms, *line) {
                    return err(e);
                }
                for arm in arms {
                    let mut bound: Vec<(String, Value, Type)> = Vec::new();
                    let matched = self.match_value_pattern(&arm.pattern, &sv, &ty, &mut bound);
                    if matched {
                        let mut scope = Scope::new();
                        for (name, val, ty) in bound {
                            scope.insert(
                                name,
                                Binding {
                                    value: val,
                                    mutable: false,
                                    ty,
                                },
                            );
                        }
                        self.scopes.push(scope);
                        let guard_ok: Result<bool, EvalErr> = match &arm.guard {
                            None => Ok(true),
                            Some((g, gline)) => match self.eval(g) {
                                Ok(Value::Bool(b)) => Ok(b),
                                Ok(other) => err(format!(
                                    "{}: `match` guard must be Bool, found {}",
                                    gline,
                                    other.ty_name()
                                )),
                                Err(e) => Err(e),
                            },
                        };
                        match guard_ok {
                            Ok(true) => {
                                let r = self.eval_expected(&arm.body, expected);
                                self.scopes.pop();
                                return r;
                            }
                            Ok(false) => {
                                self.scopes.pop();
                            }
                            Err(e) => {
                                self.scopes.pop();
                                return Err(e);
                            }
                        }
                    }
                }
                err(format!("{}: no match arm matched", line))
            }
            Expr::Field {
                target,
                field,
                line,
            } => {
                // `Option.None` / `Result...`: a built-in unit variant with no payload.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if name == "Option" || name == "Result" {
                        if field != "None" {
                            return err(format!(
                                "{}: `{}.{}` needs payload arguments or is not a unit variant (use `{}.{}(...)` or explicit type arguments)",
                                line, name, field, name, field
                            ));
                        }
                        let (concrete_args, _fields) =
                            resolve_builtin_init(name, &[], field, &[], expected, *line)
                                .map_err(EvalErr::Error)?;
                        let _ = iline;
                        return Ok(Value::Enum(EnumVal {
                            name: name.clone(),
                            type_args: concrete_args,
                            variant: field.clone(),
                            fields: Vec::new(),
                        }));
                    }
                }
                // `Maybe<Int>.None` is normally an EnumInit; also allow the
                // inferred form `Maybe.None` when the expected type supplies args.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if self.generic_enums.contains_key(name.as_str()) {
                        let args = match expected {
                            Some(Type::Generic(base, args)) if base == name => args.clone(),
                            _ => {
                                return err(format!(
                                    "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                                    line,
                                    display_source_name(name),
                                    display_source_name(name),
                                    field
                                ))
                            }
                        };
                        let ed = match self.enum_for(name, &args) {
                            Some(e) => e,
                            None => {
                                return err(format!(
                                    "{}: enum `{}` has wrong number of type arguments",
                                    iline,
                                    display_source_name(name)
                                ))
                            }
                        };
                        let vd = match ed.variants.iter().find(|v| &v.name == field) {
                            Some(v) => v,
                            None => {
                                return err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    iline,
                                    display_source_name(name),
                                    field
                                ))
                            }
                        };
                        if !vd.fields.is_empty() {
                            return err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line,
                                display_source_name(name),
                                field,
                                vd.fields.len()
                            ));
                        }
                        return Ok(Value::Enum(EnumVal {
                            name: name.clone(),
                            type_args: args,
                            variant: field.clone(),
                            fields: Vec::new(),
                        }));
                    }
                }
                // `Color.Red`: a unit enum variant when the target names an enum.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if let Some(ed) = self.enums.get(name.as_str()) {
                        let ed = ed.clone();
                        let vd = match ed.variants.iter().find(|v| &v.name == field) {
                            Some(v) => v,
                            None => {
                                return err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    iline, name, field
                                ))
                            }
                        };
                        if !vd.fields.is_empty() {
                            return err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line,
                                name,
                                field,
                                vd.fields.len()
                            ));
                        }
                        return Ok(Value::Enum(EnumVal {
                            name: name.clone(),
                            type_args: Vec::new(),
                            variant: field.clone(),
                            fields: Vec::new(),
                        }));
                    }
                }
                let tv = self.eval(target)?;
                match tv {
                    Value::Struct(s) => match s.fields.iter().find(|(n, _)| n == field) {
                        Some((_, v)) => Ok(v.clone()),
                        None => err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, s.name, field
                        )),
                    },
                    other => err(format!(
                        "{}: cannot access field `{}` on a value of type {}",
                        line,
                        field,
                        other.ty_name()
                    )),
                }
            }
            Expr::TupleIndex {
                target,
                index,
                line,
            } => {
                let tv = self.eval(target)?;
                match tv {
                    Value::Tuple(elems) => match elems.get(*index) {
                        Some(v) => Ok(v.clone()),
                        None => err(format!(
                            "{}: tuple index .{} out of range for tuple of length {}",
                            line,
                            index,
                            elems.len()
                        )),
                    },
                    other => err(format!(
                        "{}: cannot access tuple field .{} on a value of type {}",
                        line,
                        index,
                        other.ty_name()
                    )),
                }
            }
            Expr::FieldAssign {
                name,
                path,
                op,
                value,
                line,
            } => {
                let binding = self.lookup(name, *line)?;
                if !binding.mutable {
                    return err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line, name
                    ));
                }
                let mut root = match binding.value {
                    Value::Struct(s) => s,
                    other => {
                        return err(format!(
                            "{}: cannot assign a field of a value of type {} (only structs support `var.field = value`)",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                // Walk intermediate struct fields; they must all be structs.
                let mut cur = &mut root;
                for seg in &path[..path.len() - 1] {
                    let idx = match cur.fields.iter().position(|(n, _)| n == seg) {
                        Some(i) => i,
                        None => {
                            return err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line, cur.name, seg
                            ))
                        }
                    };
                    cur = match &mut cur.fields[idx].1 {
                        Value::Struct(s) => s,
                        other => {
                            return err(format!(
                                "{}: cannot assign field `{}` on a value of type {} (not a struct)",
                                line,
                                seg,
                                other.ty_name()
                            ))
                        }
                    };
                }
                let field = path.last().unwrap().clone();
                let owner = cur.name.clone();
                let idx = match cur.fields.iter().position(|(n, _)| n == &field) {
                    Some(i) => i,
                    None => {
                        return err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, owner, field
                        ))
                    }
                };
                let old = cur.fields[idx].1.clone();
                let dty = {
                    let sd = match self.struct_for(&cur.name, &cur.type_args) {
                        Some(sd) => sd,
                        None => {
                            return err(format!(
                                "{}: unknown struct `{}`",
                                line,
                                display_source_name(&owner)
                            ))
                        }
                    };
                    sd.fields
                        .iter()
                        .find(|(n, _)| n == &field)
                        .map(|(_, t)| t.clone())
                        .unwrap()
                };
                let newv = match op {
                    None => self.eval_expected(value, Some(&dty))?,
                    Some(bop) => {
                        let rhs = self.eval(value)?;
                        self.apply_binary_op(*bop, old, rhs, *line)?
                    }
                };
                let nty = newv.type_of();
                if nty != dty {
                    return err(format!(
                        "{}: cannot store {} in field `{}` of type {}",
                        line,
                        type_name(&nty),
                        field,
                        type_name(&dty)
                    ));
                }
                cur.fields[idx].1 = newv.clone();
                self.assign(name, Value::Struct(root), *line)?;
                Ok(newv)
            }
            Expr::Ident { name, line } => {
                if let Some(b) = self.lookup_opt(name) {
                    return Ok(b.value);
                }
                if let Some(f) = self.fns.get(name.as_str()).copied() {
                    return self.named_function_value(f, *line);
                }
                err(format!("{}: undefined variable `{}`", line, name))
            }
            Expr::Await { expr, line } => {
                let v = self.eval(expr)?;
                let handle = match v {
                    Value::Int(h) => h,
                    other => {
                        return err(format!(
                            "{}: `await`/`pratiksha` expects an Int async task handle, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let value = concurrency::task_join(handle)
                    .map_err(|e| EvalErr::Error(format!("{}: `await`/`pratiksha`: {}", line, e)))?;
                Ok(Value::Int(value))
            }
            Expr::Unary { op, expr, line } => {
                let v = self.eval(expr)?;
                self.apply_unary_op(*op, v, *line)
            }
            Expr::Binary { op, lhs, rhs, line } => {
                // short-circuit logical operators
                if matches!(op, BinOp::And | BinOp::Or) {
                    let l = self.eval(lhs)?;
                    let lb = match l {
                        Value::Bool(b) => b,
                        other => {
                            return err(format!(
                                "{}: `{}` requires Bool operands, found {}",
                                line,
                                op.symbol(),
                                other.ty_name()
                            ))
                        }
                    };
                    if matches!(op, BinOp::And) && !lb {
                        return Ok(Value::Bool(false));
                    }
                    if matches!(op, BinOp::Or) && lb {
                        return Ok(Value::Bool(true));
                    }
                    let r = self.eval(rhs)?;
                    return match r {
                        Value::Bool(b) => Ok(Value::Bool(b)),
                        other => err(format!(
                            "{}: `{}` requires Bool operands, found {}",
                            line,
                            op.symbol(),
                            other.ty_name()
                        )),
                    };
                }
                let l = self.eval(lhs)?;
                let r = self.eval(rhs)?;
                self.apply_binary_op(*op, l, r, *line)
            }
            Expr::Call {
                name,
                type_args,
                args,
                line,
            } => {
                // `push`/`pop` mutate their array in place; the array must be
                // held in a mutable variable.
                let canon = if self.fns.contains_key(name.as_str()) {
                    None
                } else {
                    builtins::canonical(name)
                };
                if matches!(canon, Some("push") | Some("pop")) {
                    match args.first() {
                        Some(Expr::Ident {
                            name: var,
                            line: vline,
                        }) => {
                            let b = self.lookup(var, *vline)?;
                            if !b.mutable {
                                return err(format!(
                                    "{}: `push`/`pop` need a mutable array variable (declare it with `let mut`/`cara`)",
                                    line
                                ));
                            }
                            if !matches!(b.value, Value::Array(_)) {
                                return err(format!(
                                    "{}: `push`/`pop` expect an array, found {}",
                                    line,
                                    b.value.ty_name()
                                ));
                            }
                        }
                        _ => {
                            return err(format!(
                                "{}: first argument to `push`/`pop` must be an array variable",
                                line
                            ))
                        }
                    }
                }
                if matches!(
                    canon,
                    Some("map_set") | Some("map_remove") | Some("map_clear")
                ) {
                    match args.first() {
                        Some(Expr::Ident {
                            name: var,
                            line: vline,
                        }) => {
                            let b = self.lookup(var, *vline)?;
                            if !b.mutable {
                                return err(format!(
                                    "{}: `{}` needs a mutable Map variable (declare it with `let mut`/`cara`)",
                                    line,
                                    canon.unwrap()
                                ));
                            }
                            if !matches!(b.value, Value::Map(_)) {
                                return err(format!(
                                    "{}: `{}` expects a Map, found {}",
                                    line,
                                    canon.unwrap(),
                                    b.value.ty_name()
                                ));
                            }
                        }
                        _ => {
                            return err(format!(
                                "{}: first argument to `{}` must be a Map variable",
                                line,
                                canon.unwrap()
                            ))
                        }
                    }
                }
                // For non-generic user functions, pass declared parameter
                // types as expected types so `Option.None` / `Result` literals
                // can infer their type arguments.
                let expected_params: Option<Vec<Option<Type>>> =
                    self.fns.get(name.as_str()).map(|f| {
                        if f.type_params.is_empty() {
                            f.params.iter().map(|p| p.ty.clone()).collect()
                        } else if !type_args.is_empty() && type_args.len() == f.type_params.len() {
                            let map: HashMap<String, Type> = f
                                .type_params
                                .iter()
                                .cloned()
                                .zip(type_args.iter().cloned())
                                .collect();
                            f.params
                                .iter()
                                .map(|p| p.ty.as_ref().map(|t| subst_type(t, &map)))
                                .collect()
                        } else {
                            vec![None; args.len()]
                        }
                    });
                let mut vals = Vec::with_capacity(args.len());
                for (i, a) in args.iter().enumerate() {
                    let exp = expected_params
                        .as_ref()
                        .and_then(|v| v.get(i).cloned().flatten());
                    vals.push(self.eval_expected(a, exp.as_ref())?);
                }
                self.call(name, type_args, vals, *line)
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                line,
            } => {
                let recv_val = self.eval(receiver)?;
                if matches!(recv_val, Value::Dyn(_)) {
                    return self.dispatch_dyn_method(&recv_val, None, method, args, *line);
                }
                // A function-valued struct field keeps priority over trait methods.
                if let Value::Struct(sv) = &recv_val {
                    if let Some((_, fv)) = sv.fields.iter().find(|(n, _)| n == method) {
                        return match fv {
                            Value::Closure(c) => {
                                if args.len() != c.func.params.len() {
                                    return err(format!(
                                        "{}: function value expects {} argument(s), got {}",
                                        line,
                                        c.func.params.len(),
                                        args.len()
                                    ));
                                }
                                let expected_ps: Vec<Option<Type>> =
                                    c.func.params.iter().map(|p| p.ty.clone()).collect();
                                let mut vals = Vec::with_capacity(args.len());
                                for (a, exp) in args.iter().zip(expected_ps.iter()) {
                                    vals.push(self.eval_expected(a, exp.as_ref())?);
                                }
                                self.call_closure(c.clone(), vals, *line)
                            }
                            other => err(format!(
                                "{}: field `{}` of struct `{}` has type {} and is not callable",
                                line,
                                method,
                                display_source_name(&sv.name),
                                other.ty_name()
                            )),
                        };
                    }
                }
                if let Some(v) = self.try_value_method(receiver, &recv_val, method, args, *line)? {
                    return Ok(v);
                }
                if let Some(v) = self.try_iter_method(receiver, &recv_val, method, args, *line)? {
                    return Ok(v);
                }
                let f = self
                    .resolve_trait_method(None, method, &recv_val.type_of(), *line)
                    .map_err(EvalErr::Error)?;
                let receiver_mut = f.params.first().map(|p| p.receiver_mut).unwrap_or(false);
                let recv_place = if receiver_mut {
                    Some(self.resolve_receiver_place(receiver, *line)?)
                } else {
                    None
                };
                let expected_ps: Vec<Option<Type>> =
                    f.params.iter().skip(1).map(|p| p.ty.clone()).collect();
                let mut vals = Vec::with_capacity(args.len() + 1);
                vals.push(recv_val);
                for (a, exp) in args.iter().zip(expected_ps.iter()) {
                    vals.push(self.eval_expected(a, exp.as_ref())?);
                }
                if let Some(place) = recv_place {
                    self.invoke_fn_with_mut_receiver(
                        &f,
                        &format!("method `{}`", method),
                        vals,
                        place,
                        *line,
                    )
                } else {
                    self.invoke_fn_with_captures(
                        &f,
                        &format!("method `{}`", method),
                        vals,
                        &[],
                        *line,
                    )
                }
            }
            Expr::TraitCall {
                trait_name,
                trait_args,
                trait_assoc,
                method,
                args,
                line,
            } => {
                if args.is_empty() {
                    return err(format!(
                        "{}: trait method call `{}.{}` needs a receiver argument",
                        line,
                        strip_module_prefixes(trait_name),
                        method
                    ));
                }
                let recv_val = self.eval(&args[0])?;
                if matches!(recv_val, Value::Dyn(_)) {
                    return self.dispatch_dyn_method(
                        &recv_val,
                        Some(trait_name.as_str()),
                        method,
                        &args[1..],
                        *line,
                    );
                }
                if let Some(v) =
                    self.try_iter_method(&args[0], &recv_val, method, &args[1..], *line)?
                {
                    return Ok(v);
                }
                let tref = TraitRef {
                    name: trait_name.clone(),
                    args: trait_args.clone(),
                    assoc: trait_assoc.clone(),
                };
                let f = self
                    .resolve_trait_method(Some(&tref), method, &recv_val.type_of(), *line)
                    .map_err(EvalErr::Error)?;
                let receiver_mut = f.params.first().map(|p| p.receiver_mut).unwrap_or(false);
                let recv_place = if receiver_mut {
                    Some(self.resolve_receiver_place(&args[0], *line)?)
                } else {
                    None
                };
                let expected_ps: Vec<Option<Type>> =
                    f.params.iter().skip(1).map(|p| p.ty.clone()).collect();
                let mut vals = Vec::with_capacity(args.len());
                vals.push(recv_val);
                for (a, exp) in args[1..].iter().zip(expected_ps.iter()) {
                    vals.push(self.eval_expected(a, exp.as_ref())?);
                }
                let label = format!("{}.{}", strip_module_prefixes(trait_name), method);
                if let Some(place) = recv_place {
                    self.invoke_fn_with_mut_receiver(&f, &label, vals, place, *line)
                } else {
                    self.invoke_fn_with_captures(&f, &label, vals, &[], *line)
                }
            }
            Expr::CallValue { callee, args, line } => {
                let callee_val = self.eval(callee)?;
                let closure = match callee_val {
                    Value::Closure(c) => c,
                    other => {
                        return err(format!(
                            "{}: this expression has type {} and is not callable",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                if args.len() != closure.func.params.len() {
                    return err(format!(
                        "{}: function value expects {} argument(s), got {}",
                        line,
                        closure.func.params.len(),
                        args.len()
                    ));
                }
                let expected_ps: Vec<Option<Type>> =
                    closure.func.params.iter().map(|p| p.ty.clone()).collect();
                let mut vals = Vec::with_capacity(args.len());
                for (a, exp) in args.iter().zip(expected_ps.iter()) {
                    vals.push(self.eval_expected(a, exp.as_ref())?);
                }
                self.call_closure(closure, vals, *line)
            }
            Expr::Lambda {
                params,
                ret,
                body,
                line,
            } => {
                let mut ps = Vec::with_capacity(params.len());
                let mut seen = std::collections::HashSet::new();
                for p in params {
                    if !seen.insert(p.name.clone()) {
                        return err(format!(
                            "{}: duplicate parameter `{}` in anonymous function",
                            line, p.name
                        ));
                    }
                    let ty = match &p.ty {
                        Some(t) => t.clone(),
                        None => {
                            return err(format!(
                                "{}: lambda parameter `{}` needs a type annotation, e.g. `{}: Int`",
                                line, p.name, p.name
                            ))
                        }
                    };
                    if matches!(ty, Type::Unit) {
                        return err(format!(
                            "{}: lambda parameter `{}` cannot have type Unit",
                            line, p.name
                        ));
                    }
                    ps.push(Param {
                        name: p.name.clone(),
                        pattern: None,
                        ty: Some(ty),
                        receiver_mut: false,
                    });
                }
                let ret_ty = ret.clone().unwrap_or(Type::Unit);
                let fty = Type::Func(
                    ps.iter().map(|p| p.ty.clone().unwrap()).collect(),
                    Box::new(ret_ty.clone()),
                );
                if let Some(exp) = expected {
                    if *exp != fty {
                        return err(format!(
                            "{}: anonymous function has type {} but {} was expected",
                            line,
                            type_name(&fty),
                            type_name(exp)
                        ));
                    }
                }
                let func = FnDef {
                    name: "<lambda>".to_string(),
                    is_pub: false,
                    is_async: false,
                    type_params: Vec::new(),
                    bounds: Vec::new(),
                    params: ps,
                    ret: Some(ret_ty),
                    body: body.clone(),
                    extern_abi: None,
                    c_symbol: None,
                    line: *line,
                };
                let captures = self.capture_visible();
                Ok(Value::Closure(Rc::new(ClosureVal { func, captures })))
            }
            Expr::Index {
                target,
                index,
                line,
            } => {
                let target_val = self.eval(target)?;
                let idx = self.eval(index)?;
                if let Value::Map(m) = target_val {
                    let key = match idx {
                        Value::Str(s) => s,
                        other => {
                            return err(format!(
                                "{}: map key must be Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let b = m.borrow();
                    let val_ty = b.val.clone();
                    return Ok(match b.get(&key) {
                        Some(v) => Value::Enum(EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![val_ty],
                            variant: "Some".to_string(),
                            fields: vec![v.clone()],
                        }),
                        None => Value::Enum(EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![val_ty],
                            variant: "None".to_string(),
                            fields: Vec::new(),
                        }),
                    });
                }
                let i = match idx {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: index must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                match target_val {
                    Value::Array(a) => {
                        let b = a.borrow();
                        if i < 0 || (i as usize) >= b.items.len() {
                            return err(format!(
                                "{}: index out of bounds: index {}, length {}",
                                line,
                                i,
                                b.items.len()
                            ));
                        }
                        Ok(b.items[i as usize].clone())
                    }
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        if i < 0 || (i as usize) >= chars.len() {
                            return err(format!(
                                "{}: index out of bounds: index {}, length {}",
                                line,
                                i,
                                chars.len()
                            ));
                        }
                        Ok(Value::Str(chars[i as usize].to_string()))
                    }
                    other => err(format!(
                        "{}: cannot index a value of type {}",
                        line,
                        other.ty_name()
                    )),
                }
            }
            Expr::Slice {
                target,
                start,
                end,
                line,
            } => {
                let target_val = self.eval(target)?;
                let a_opt = match start {
                    Some(s_expr) => match self.eval(s_expr)? {
                        Value::Int(i) => Some(i),
                        other => {
                            return err(format!(
                                "{}: slice bounds must be Int, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    },
                    None => None,
                };
                let b_opt = match end {
                    Some(e_expr) => match self.eval(e_expr)? {
                        Value::Int(i) => Some(i),
                        other => {
                            return err(format!(
                                "{}: slice bounds must be Int, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    },
                    None => None,
                };
                let check = |len: usize| -> Result<(usize, usize), EvalErr> {
                    let a = a_opt.unwrap_or(0);
                    let b = b_opt.unwrap_or(len as i64);
                    if a < 0 || b < a || b > len as i64 {
                        return err(format!(
                            "{}: slice range out of bounds: {}..{}, length {}",
                            line, a, b, len
                        ));
                    }
                    Ok((a as usize, b as usize))
                };
                match target_val {
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        let (lo, hi) = check(chars.len())?;
                        Ok(Value::Str(chars[lo..hi].iter().collect()))
                    }
                    Value::Array(arr) => {
                        let (lo, hi, elem) = {
                            let br = arr.borrow();
                            let (lo, hi) = check(br.items.len())?;
                            (lo, hi, br.elem.clone())
                        };
                        let items: Vec<Value> = {
                            let br = arr.borrow();
                            br.items[lo..hi].to_vec()
                        };
                        Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))))
                    }
                    other => err(format!(
                        "{}: cannot slice a value of type {}",
                        line,
                        other.ty_name()
                    )),
                }
            }
            Expr::Assign {
                name,
                op,
                value,
                line,
            } => {
                let old = self.lookup(name, *line)?;
                let expected = old.value.type_of();
                let newv = match op {
                    None => self.eval_expected(value, Some(&expected))?,
                    Some(bop) => {
                        let rhs = self.eval(value)?;
                        self.apply_binary_op(*bop, old.value, rhs, *line)?
                    }
                };
                self.assign(name, newv.clone(), *line)?;
                Ok(newv)
            }
            Expr::IndexAssign {
                name,
                index,
                op,
                value,
                line,
            } => {
                let binding = self.lookup(name, *line)?;
                if !binding.mutable {
                    return err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line, name
                    ));
                }
                let arr = match binding.value {
                    Value::Array(a) => a,
                    Value::Map(m) => {
                        let key = match self.eval(index)? {
                            Value::Str(s) => s,
                            other => {
                                return err(format!(
                                    "{}: map key must be Str, found {}",
                                    line,
                                    other.ty_name()
                                ))
                            }
                        };
                        let val_ty = m.borrow().val.clone();
                        let newv = match op {
                            None => self.eval_expected(value, Some(&val_ty))?,
                            Some(bop) => {
                                let old = match m.borrow().get(&key).cloned() {
                                    Some(v) => v,
                                    None => {
                                        return err(format!(
                                            "{}: map key `{}` not found for compound assignment",
                                            line, key
                                        ))
                                    }
                                };
                                let rhs = self.eval(value)?;
                                self.apply_binary_op(*bop, old, rhs, *line)?
                            }
                        };
                        let nty = newv.type_of();
                        if nty != val_ty {
                            return err(format!(
                                "{}: cannot store {} in map of {}",
                                line,
                                type_name(&nty),
                                type_name(&val_ty)
                            ));
                        }
                        m.borrow_mut().set(key, newv.clone());
                        return Ok(newv);
                    }
                    other => {
                        return err(format!(
                            "{}: cannot index-assign a value of type {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let iv = self.eval(index)?;
                let i = match iv {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: array index must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let (len, old, elem_ty) = {
                    let b = arr.borrow();
                    let old = if i >= 0 && (i as usize) < b.items.len() {
                        Some(b.items[i as usize].clone())
                    } else {
                        None
                    };
                    (b.items.len(), old, b.elem.clone())
                };
                let old = match old {
                    Some(v) => v,
                    None => {
                        return err(format!(
                            "{}: index out of bounds: index {}, length {}",
                            line, i, len
                        ))
                    }
                };
                let newv = match op {
                    None => self.eval_expected(value, Some(&elem_ty))?,
                    Some(bop) => {
                        let rhs = self.eval(value)?;
                        self.apply_binary_op(*bop, old, rhs, *line)?
                    }
                };
                let nty = newv.type_of();
                if nty != elem_ty {
                    return err(format!(
                        "{}: cannot store {} in array of {}",
                        line,
                        type_name(&nty),
                        type_name(&elem_ty)
                    ));
                }
                arr.borrow_mut().items[i as usize] = newv.clone();
                Ok(newv)
            }
            Expr::MapNew { value_ty, line } => {
                let inner = match value_ty {
                    Some(t) => t.clone(),
                    None => match expected {
                        Some(Type::Map(inner)) => inner.as_ref().clone(),
                        _ => {
                            return err(format!(
                                "{}: cannot infer the Map value type; write `Map<Int>()` or add a type annotation",
                                line
                            ))
                        }
                    },
                };
                if matches!(inner, Type::Unit) {
                    return err(format!("{}: Map value type cannot be Unit", line));
                }
                Ok(Value::Map(Rc::new(RefCell::new(MapVal::new(inner)))))
            }
            Expr::Try { expr, line } => {
                let ret = match self.ret_stack.last().cloned() {
                    Some(t) => t,
                    None => {
                        return err(format!("{}: `?` can only be used inside a function", line))
                    }
                };
                // The operand must have the same Option/Result type as the
                // enclosing function's return type, so it can be returned early.
                let v = self.eval_expected(expr, Some(&ret))?;
                let vty = v.type_of();
                let ev = match v {
                    Value::Enum(e) => e,
                    other => {
                        return err(format!(
                            "{}: `?` expects Option or Result, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                match &ret {
                    Type::Option(t) => {
                        if ev.name != "Option"
                            || ev.type_args.len() != 1
                            || &ev.type_args[0] != t.as_ref()
                        {
                            return err(format!(
                                "{}: `?` operand has type {}, but function returns {}",
                                line,
                                type_name(&vty),
                                type_name(&ret)
                            ));
                        }
                        match ev.variant.as_str() {
                            "Some" => Ok(ev.fields.into_iter().next().unwrap()),
                            "None" => Err(EvalErr::Return(Value::Enum(ev))),
                            _ => err(format!("{}: invalid Option variant", line)),
                        }
                    }
                    Type::Result(ok, err_ty) => {
                        let expected_args = [ok.as_ref().clone(), err_ty.as_ref().clone()];
                        if ev.name != "Result" || ev.type_args != expected_args {
                            return err(format!(
                                "{}: `?` operand does not have the function's Result type {}",
                                line,
                                type_name(&ret)
                            ));
                        }
                        match ev.variant.as_str() {
                            "Ok" => Ok(ev.fields.into_iter().next().unwrap()),
                            "Err" => Err(EvalErr::Return(Value::Enum(ev))),
                            _ => err(format!("{}: invalid Result variant", line)),
                        }
                    }
                    other => err(format!(
                        "{}: `?` can only be used in a function returning Option or Result, not {}",
                        line,
                        type_name(other)
                    )),
                }
            }
            Expr::If {
                cond,
                then_body,
                else_branch,
            } => {
                let c = self.eval(cond)?;
                match c {
                    Value::Bool(true) => self.exec_block_expected(then_body, true, expected),
                    Value::Bool(false) => match else_branch {
                        Some(e) => self.eval_expected(e, expected),
                        None => Ok(Value::Unit),
                    },
                    other => err(format!(
                        "`if` condition must be Bool, found {}",
                        other.ty_name()
                    )),
                }
            }
            Expr::Block(stmts) => self.exec_block_expected(stmts, true, expected),
        }
    }
}
