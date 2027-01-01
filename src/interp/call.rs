use super::*;
use crate::concurrency;

impl<'a> Interp<'a> {
    pub(crate) fn call(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: Vec<Value>,
        line: usize,
    ) -> EvalResult {
        self.call_inner(name, type_args, args, line, false)
    }

    /// Invoke one of the built-in collection/string methods on an already
    /// evaluated receiver. Built-in methods cannot be shadowed by user
    /// functions because the receiver was statically known to be a built-in
    /// Str/Array/Map value.
    pub(crate) fn try_value_method(
        &mut self,
        receiver: &Expr,
        recv_val: &Value,
        method: &str,
        args: &[Expr],
        line: usize,
    ) -> Result<Option<Value>, EvalErr> {
        let kind = match recv_val {
            Value::Str(_) => builtins::MethodKind::Str,
            Value::Array(_) => builtins::MethodKind::Array,
            Value::Map(_) => builtins::MethodKind::Map,
            _ => return Ok(None),
        };
        let Some(canon) = builtins::method_builtin(kind, method) else {
            return Ok(None);
        };
        if kind == builtins::MethodKind::Map
            && matches!(canon, "map_set" | "map_remove" | "map_clear")
        {
            match receiver {
                Expr::Ident { name, line: vline } => {
                    let b = self.lookup(name, *vline)?;
                    if !b.mutable {
                        return err(format!(
                            "{}: `{}` needs a mutable Map variable (declare it with `let mut`/`cara`)",
                            line, canon
                        ));
                    }
                }
                _ => {
                    return err(format!(
                        "{}: first argument to `{}` must be a Map variable",
                        line, canon
                    ))
                }
            }
        }
        let mut vals = Vec::with_capacity(args.len() + 1);
        vals.push(recv_val.clone());
        for a in args {
            vals.push(self.eval(a)?);
        }
        match self.call_inner(canon, &[], vals, line, true) {
            Ok(v) => Ok(Some(v)),
            Err(e) => Err(e),
        }
    }

    fn call_inner(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: Vec<Value>,
        line: usize,
        force_builtin: bool,
    ) -> EvalResult {
        if !type_args.is_empty()
            && !self
                .fns
                .get(name)
                .map(|f| !f.type_params.is_empty())
                .unwrap_or(false)
        {
            return err(format!(
                "{}: function `{}` is not generic and does not take type arguments",
                line,
                display_source_name(name)
            ));
        }
        // Builtins (user functions may shadow them). English, Sanskrit ASCII,
        // IAST and Devanagari spellings resolve to the same canonical builtin.
        let canon =
            if !force_builtin && (self.fns.contains_key(name) || self.lookup_opt(name).is_some()) {
                None
            } else {
                builtins::canonical(name)
            };
        if let Some(canon) = canon {
            if canon == "thread_spawn" {
                if args.len() != 2 {
                    return err(format!(
                        "{}: `thread_spawn`/`sutra_arambh` expects 2 arguments (fn(Int) -> Unit|Int, Int), got {}",
                        line,
                        args.len()
                    ));
                }
                let clo = match &args[0] {
                    Value::Closure(c) => c.clone(),
                    other => {
                        return err(format!(
                            "{}: `thread_spawn`/`sutra_arambh` expects a top-level function value, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                if clo.func.name == "<lambda>" || !clo.captures.is_empty() {
                    return err(format!(
                        "{}: `thread_spawn`/`sutra_arambh` callback must name a top-level non-capturing function",
                        line
                    ));
                }
                if clo.func.params.len() != 1 || clo.func.params[0].ty.as_ref() != Some(&Type::Int)
                {
                    return err(format!(
                        "{}: `thread_spawn`/`sutra_arambh` callback must have type fn(Int) -> Unit|Int",
                        line
                    ));
                }
                let ret = clo.func.ret.clone().unwrap_or(Type::Unit);
                if ret != Type::Unit && ret != Type::Int {
                    return err(format!(
                        "{}: `thread_spawn`/`sutra_arambh` callback must return Unit or Int, found {}",
                        line,
                        type_name(&ret)
                    ));
                }
                let arg = match &args[1] {
                    Value::Int(v) => *v,
                    other => {
                        return err(format!(
                            "{}: `thread_spawn`/`sutra_arambh` argument must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let fname = clo.func.name.clone();
                if !self.fns.contains_key(fname.as_str()) {
                    return err(format!(
                        "{}: `thread_spawn`/`sutra_arambh` callback `{}` is not a top-level function",
                        line,
                        display_source_name(&fname)
                    ));
                }
                let prog = self.program.clone();
                let worker_line = clo.func.line;
                return match crate::concurrency::thread_spawn(move || {
                    super::analyze::run_worker(prog, &fname, arg, worker_line)
                }) {
                    Ok(handle) => Ok(Value::Int(handle)),
                    Err(e) => err(format!("{}: {}", line, e)),
                };
            }
            if let Some(value) = super::stdlib_call::call_stdlib(canon, &args, line)? {
                return Ok(value);
            }
            match canon {
                "range" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `range`/`shreni` expects 2 arguments (start, end), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return self.builtin_range(args[0].clone(), args[1].clone(), line);
                }
                "assert" | "assert_eq" => {
                    let is_eq = canon == "assert_eq";
                    let min_args = if is_eq { 2 } else { 1 };
                    if args.len() < min_args || args.len() > min_args + 1 {
                        return err(format!(
                            "{}: `{}` expects {} or {} arguments, got {}",
                            line,
                            if is_eq {
                                "assert_eq/samata_pariksha"
                            } else {
                                "assert/pratijna"
                            },
                            min_args,
                            min_args + 1,
                            args.len()
                        ));
                    }
                    let message = if args.len() == min_args + 1 {
                        match &args[min_args] {
                            Value::Str(s) => Some(s.clone()),
                            other => {
                                return err(format!(
                                    "{}: `{}` failure message must be Str, found {}",
                                    line,
                                    if is_eq { "assert_eq" } else { "assert" },
                                    other.ty_name()
                                ))
                            }
                        }
                    } else {
                        None
                    };
                    if is_eq {
                        let left = args[0].clone();
                        let right = args[1].clone();
                        let eq =
                            self.apply_binary_op(BinOp::Eq, left.clone(), right.clone(), line)?;
                        if let Value::Bool(true) = eq {
                            return Ok(Value::Unit);
                        }
                        let detail = format!(
                            "assertion failed: left == right\n  left:  {}\n  right: {}",
                            left.display(),
                            right.display()
                        );
                        return err(match message {
                            Some(m) => format!("{}: {}: {}", line, m, detail),
                            None => format!("{}: {}", line, detail),
                        });
                    }
                    match &args[0] {
                        Value::Bool(true) => return Ok(Value::Unit),
                        Value::Bool(false) => {
                            return err(match message {
                                Some(m) => format!("{}: assertion failed: {}", line, m),
                                None => format!("{}: assertion failed", line),
                            })
                        }
                        other => {
                            return err(format!(
                                "{}: `assert`/`pratijna` expects Bool, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    }
                }
                "print" | "println" => {
                    let mut out = String::new();
                    for a in &args {
                        out.push_str(&a.display());
                    }
                    if canon == "println" {
                        println!("{}", out);
                    } else {
                        print!("{}", out);
                    }
                    return Ok(Value::Unit);
                }
                "map" | "filter" | "reduce" | "sort_by" | "any" | "all" | "find" | "flat_map" => {
                    let label = match canon {
                        "map" => "map/pratyek_parivartay",
                        "filter" => "filter/pratyek_chayana",
                        "reduce" => "reduce/sankalan",
                        "any" => "any/kashchit",
                        "all" => "all/sakala",
                        "find" => "find/anveshay",
                        "flat_map" => "flat_map/pratyek_vistara",
                        _ => "sort_by/kramay_anusar",
                    };
                    let need = if canon == "reduce" { 3 } else { 2 };
                    if args.len() != need {
                        return err(format!(
                            "{}: `{}` expects {} arguments, got {}",
                            line,
                            label,
                            need,
                            args.len()
                        ));
                    }
                    let arr = match &args[0] {
                        Value::Array(a) => a.clone(),
                        other => {
                            return err(format!(
                                "{}: `{}` expects an array as its first argument, found {}",
                                line,
                                label,
                                other.ty_name()
                            ))
                        }
                    };
                    let elem = arr.borrow().elem.clone();
                    if canon == "sort_by" {
                        let expected =
                            Type::Func(vec![elem.clone(), elem.clone()], Box::new(Type::Int));
                        let clo = self.expect_callback(&args[1], &expected, label, line)?;
                        let mut items = arr.borrow().items.clone();
                        let len = items.len();
                        if len > 1 {
                            let mut buf = items.clone();
                            let mut width = 1usize;
                            while width < len {
                                let mut left = 0usize;
                                while left < len {
                                    let mid = (left + width).min(len);
                                    let right = (left + width * 2).min(len);
                                    let mut i = left;
                                    let mut j = mid;
                                    let mut dst = left;
                                    while i < mid && j < right {
                                        let cmp = self.call_closure(
                                            clo.clone(),
                                            vec![items[i].clone(), items[j].clone()],
                                            line,
                                        )?;
                                        let c = match cmp {
                                            Value::Int(c) => c,
                                            other => {
                                                return err(format!(
                                                    "{}: `{}` comparator must return Int, found {}",
                                                    line,
                                                    label,
                                                    other.ty_name()
                                                ))
                                            }
                                        };
                                        if c <= 0 {
                                            buf[dst] = items[i].clone();
                                            i += 1;
                                        } else {
                                            buf[dst] = items[j].clone();
                                            j += 1;
                                        }
                                        dst += 1;
                                    }
                                    while i < mid {
                                        buf[dst] = items[i].clone();
                                        i += 1;
                                        dst += 1;
                                    }
                                    while j < right {
                                        buf[dst] = items[j].clone();
                                        j += 1;
                                        dst += 1;
                                    }
                                    left += width * 2;
                                }
                                std::mem::swap(&mut items, &mut buf);
                                width *= 2;
                            }
                        }
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                    }
                    if canon == "reduce" {
                        let init = args[1].clone();
                        let acc_ty = init.type_of();
                        let expected = Type::Func(
                            vec![acc_ty.clone(), elem.clone()],
                            Box::new(acc_ty.clone()),
                        );
                        let clo = self.expect_callback(&args[2], &expected, label, line)?;
                        let mut acc = init;
                        let mut i = 0usize;
                        loop {
                            let item = {
                                let b = arr.borrow();
                                b.items.get(i).cloned()
                            };
                            let Some(item) = item else { break };
                            acc = self.call_closure(clo.clone(), vec![acc, item], line)?;
                            i += 1;
                        }
                        return Ok(acc);
                    }
                    if canon == "map" {
                        let ret_ty = match args[1].type_of() {
                            Type::Func(ps, r) if ps.len() == 1 && ps[0] == elem => *r,
                            other => {
                                return err(format!(
                                    "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                                    line,
                                    label,
                                    type_name(&elem),
                                    type_name(&other)
                                ))
                            }
                        };
                        if matches!(ret_ty, Type::Unit) {
                            return err(format!(
                                "{}: `{}` callback cannot return Unit",
                                line, label
                            ));
                        }
                        let expected = Type::Func(vec![elem.clone()], Box::new(ret_ty.clone()));
                        let clo = self.expect_callback(&args[1], &expected, label, line)?;
                        let mut out = Vec::new();
                        let mut i = 0usize;
                        loop {
                            let item = {
                                let b = arr.borrow();
                                b.items.get(i).cloned()
                            };
                            let Some(item) = item else { break };
                            out.push(self.call_closure(clo.clone(), vec![item], line)?);
                            i += 1;
                        }
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                            elem: ret_ty,
                            items: out,
                        }))));
                    }
                    if canon == "any" || canon == "all" || canon == "find" {
                        let expected = Type::Func(vec![elem.clone()], Box::new(Type::Bool));
                        let clo = self.expect_callback(&args[1], &expected, label, line)?;
                        let mut i = 0usize;
                        loop {
                            let item = {
                                let b = arr.borrow();
                                b.items.get(i).cloned()
                            };
                            let Some(item) = item else { break };
                            let got = self.call_closure(clo.clone(), vec![item.clone()], line)?;
                            let keep = match got {
                                Value::Bool(b) => b,
                                other => {
                                    return err(format!(
                                        "{}: `{}` callback must return Bool, found {}",
                                        line,
                                        label,
                                        other.ty_name()
                                    ))
                                }
                            };
                            if keep {
                                if canon == "any" {
                                    return Ok(Value::Bool(true));
                                }
                                if canon == "all" {
                                    i += 1;
                                    continue;
                                }
                                return Ok(Value::Enum(EnumVal {
                                    name: "Option".to_string(),
                                    type_args: vec![elem.clone()],
                                    variant: "Some".to_string(),
                                    fields: vec![item],
                                }));
                            }
                            if canon == "all" {
                                return Ok(Value::Bool(false));
                            }
                            i += 1;
                        }
                        if canon == "find" {
                            return Ok(Value::Enum(EnumVal {
                                name: "Option".to_string(),
                                type_args: vec![elem],
                                variant: "None".to_string(),
                                fields: Vec::new(),
                            }));
                        }
                        return Ok(Value::Bool(canon == "all"));
                    }
                    if canon == "flat_map" {
                        let ret_ty = match args[1].type_of() {
                            Type::Func(ps, r) if ps.len() == 1 && ps[0] == elem => *r,
                            other => {
                                return err(format!(
                                    "{}: `{}` expects a callback of type fn({}) -> [..], found {}",
                                    line,
                                    label,
                                    type_name(&elem),
                                    type_name(&other)
                                ))
                            }
                        };
                        let inner_ty = match &ret_ty {
                            Type::Array(inner) => (**inner).clone(),
                            _ => {
                                return err(format!(
                                    "{}: `{}` callback must return an array, found {}",
                                    line,
                                    label,
                                    type_name(&ret_ty)
                                ))
                            }
                        };
                        let expected = Type::Func(vec![elem.clone()], Box::new(ret_ty.clone()));
                        let clo = self.expect_callback(&args[1], &expected, label, line)?;
                        let mut out = Vec::new();
                        let mut i = 0usize;
                        loop {
                            let item = {
                                let b = arr.borrow();
                                b.items.get(i).cloned()
                            };
                            let Some(item) = item else { break };
                            let mapped = self.call_closure(clo.clone(), vec![item], line)?;
                            match mapped {
                                Value::Array(a) => {
                                    let b = a.borrow();
                                    out.extend(b.items.iter().cloned());
                                }
                                other => {
                                    return err(format!(
                                        "{}: `{}` callback must return an array, found {}",
                                        line,
                                        label,
                                        other.ty_name()
                                    ))
                                }
                            }
                            i += 1;
                        }
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                            elem: inner_ty,
                            items: out,
                        }))));
                    }
                    // filter
                    let expected = Type::Func(vec![elem.clone()], Box::new(Type::Bool));
                    let clo = self.expect_callback(&args[1], &expected, label, line)?;
                    let mut out = Vec::new();
                    let mut i = 0usize;
                    loop {
                        let item = {
                            let b = arr.borrow();
                            b.items.get(i).cloned()
                        };
                        let Some(item) = item else { break };
                        let keep = self.call_closure(clo.clone(), vec![item.clone()], line)?;
                        match keep {
                            Value::Bool(true) => out.push(item),
                            Value::Bool(false) => {}
                            other => {
                                return err(format!(
                                    "{}: `{}` callback must return Bool, found {}",
                                    line,
                                    label,
                                    other.ty_name()
                                ))
                            }
                        }
                        i += 1;
                    }
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem,
                        items: out,
                    }))));
                }
                "len" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `len`/`maap` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
                        Value::Array(a) => Ok(Value::Int(a.borrow().items.len() as i64)),
                        Value::Map(m) => Ok(Value::Int(m.borrow().len() as i64)),
                        other => err(format!(
                            "{}: `len`/`maap` expects a Str/vakya, an array or a Map, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "abs" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `abs`/`shuddha` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(i) => Ok(Value::Int(i.wrapping_abs())),
                        Value::Float(f) => Ok(Value::Float(f.abs())),
                        other => err(format!(
                            "{}: `abs`/`shuddha` expects a number, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "sqrt" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `sqrt`/`vargamula` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(i) => Ok(Value::Float((*i as f64).sqrt())),
                        Value::Float(f) => Ok(Value::Float(f.sqrt())),
                        other => err(format!(
                            "{}: `sqrt`/`vargamula` expects a number, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "push" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `push`/`yojay` expects 2 arguments (array, value), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Array(a) => {
                            let elem_ty = a.borrow().elem.clone();
                            let val =
                                self.coerce_value_to_expected(args[1].clone(), Some(&elem_ty))?;
                            let vty = val.type_of();
                            if vty != elem_ty {
                                return err(format!(
                                    "{}: cannot push {} into array of {}",
                                    line,
                                    type_name(&vty),
                                    type_name(&elem_ty)
                                ));
                            }
                            a.borrow_mut().items.push(val);
                            Ok(Value::Unit)
                        }
                        other => err(format!(
                            "{}: `push`/`yojay` expects an array, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "pop" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `pop`/`apanay` expects 1 argument (array), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Array(a) => match a.borrow_mut().items.pop() {
                            Some(v) => Ok(v),
                            None => err(format!("{}: `pop`/`apanay` from empty array", line)),
                        },
                        other => err(format!(
                            "{}: `pop`/`apanay` expects an array, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "args" => {
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `args`/`yukti` expects 0 arguments, got {}",
                            line,
                            args.len()
                        ));
                    }
                    let items: Vec<Value> = self
                        .cli_args
                        .iter()
                        .map(|s| Value::Str(s.clone()))
                        .collect();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem: Type::Str,
                        items,
                    }))));
                }
                "read_line" => {
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `read_line`/`patha_pankti` expects 0 arguments, got {}",
                            line,
                            args.len()
                        ));
                    }
                    let mut buf = String::new();
                    match std::io::stdin().read_line(&mut buf) {
                        Ok(_) => {
                            if buf.ends_with('\n') {
                                buf.pop();
                                if buf.ends_with('\r') {
                                    buf.pop();
                                }
                            }
                            return Ok(Value::Str(buf));
                        }
                        Err(e) => {
                            return err(format!("{}: cannot read line from stdin: {}", line, e))
                        }
                    }
                }
                "read_file" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `read_file`/`patha_patra` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `read_file`/`patha_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::fs::read_to_string(&path) {
                        Ok(text) => Ok(Value::Str(text)),
                        Err(e) => err(format!("{}: cannot read file `{}`: {}", line, path, e)),
                    };
                }
                "write_file" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `write_file`/`likh_patra` expects 2 arguments (path, text), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `write_file`/`likh_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let text = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `write_file`/`likh_patra` expects Str text, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::fs::write(&path, text.as_bytes()) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot write file `{}`: {}", line, path, e)),
                    };
                }
                "to_str" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_str`/`vakya_kuru` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(i) => Ok(Value::Str(i.to_string())),
                        Value::Float(f) => Ok(Value::Str(format!("{}", f))),
                        Value::Bool(b) => {
                            Ok(Value::Str(if *b { "true" } else { "false" }.to_string()))
                        }
                        Value::Str(s) => Ok(Value::Str(s.clone())),
                        other => err(format!(
                            "{}: `to_str`/`vakya_kuru` expects Int, Float, Bool or Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "to_int" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_int`/`purnanka_kuru` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => match s.trim().parse::<i64>() {
                            Ok(i) => Ok(Value::Int(i)),
                            Err(_) => err(format!("{}: cannot convert `{}` to Int", line, s)),
                        },
                        other => err(format!(
                            "{}: `to_int`/`purnanka_kuru` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "to_float" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_float`/`dashamsha_kuru` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => match s.trim().parse::<f64>() {
                            Ok(f) => Ok(Value::Float(f)),
                            Err(_) => err(format!("{}: cannot convert `{}` to Float", line, s)),
                        },
                        other => err(format!(
                            "{}: `to_float`/`dashamsha_kuru` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "exit" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `exit`/`nirgama` expects 1 argument (code), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(code) => std::process::exit(*code as i32),
                        other => err(format!(
                            "{}: `exit`/`nirgama` expects an Int code, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "split" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `split`/`vibhaj` expects 2 arguments (string, separator), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let s = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `split`/`vibhaj` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let sep = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `split`/`vibhaj` expects a Str separator, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let pieces: Vec<String> = if sep.is_empty() {
                        s.chars().map(|c| c.to_string()).collect()
                    } else {
                        s.split(sep.as_str()).map(|p| p.to_string()).collect()
                    };
                    let items: Vec<Value> = pieces.into_iter().map(Value::Str).collect();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem: Type::Str,
                        items,
                    }))));
                }
                "join" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `join`/`sanyojay` expects 2 arguments (array of Str, separator), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let pieces: Vec<String> = match &args[0] {
                        Value::Array(a) if a.borrow().elem == Type::Str => a
                            .borrow()
                            .items
                            .iter()
                            .map(|v| match v {
                                Value::Str(s) => s.clone(),
                                _ => String::new(),
                            })
                            .collect(),
                        other => {
                            return err(format!(
                                "{}: `join`/`sanyojay` expects an array of Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let sep = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `join`/`sanyojay` expects a Str separator, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return Ok(Value::Str(pieces.join(&sep)));
                }
                "trim" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `trim`/`shodhay` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Str(
                            s.trim_matches(|c: char| c.is_ascii_whitespace())
                                .to_string(),
                        )),
                        other => err(format!(
                            "{}: `trim`/`shodhay` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "trim_start" | "trim_end" => {
                    let (label, is_start) = if canon == "trim_start" {
                        ("`trim_start`/`adi_shodhay`", true)
                    } else {
                        ("`trim_end`/`anta_shodhay`", false)
                    };
                    if args.len() != 1 {
                        return err(format!(
                            "{}: {} expects 1 argument (string), got {}",
                            line,
                            label,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => {
                            let is_ws = |c: char| c.is_ascii_whitespace();
                            let out = if is_start {
                                s.trim_start_matches(is_ws)
                            } else {
                                s.trim_end_matches(is_ws)
                            };
                            Ok(Value::Str(out.to_string()))
                        }
                        other => err(format!(
                            "{}: {} expects a Str, found {}",
                            line,
                            label,
                            other.ty_name()
                        )),
                    };
                }
                "repeat" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `repeat`/`punaravritti` expects 2 arguments (string, count), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let s = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `repeat`/`punaravritti` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let n = match &args[1] {
                        Value::Int(n) => *n,
                        other => {
                            return err(format!(
                                "{}: `repeat`/`punaravritti` expects an Int count, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    if n < 0 {
                        return err(format!(
                            "{}: repeat count must be non-negative, got {}",
                            line, n
                        ));
                    }
                    let n = n as usize;
                    let total = match s.len().checked_mul(n) {
                        Some(t) if t <= isize::MAX as usize => t,
                        _ => {
                            return err(format!(
                                "{}: repeat result is too large ({} bytes x {})",
                                line,
                                s.len(),
                                n
                            ))
                        }
                    };
                    let mut out = String::new();
                    if out.try_reserve_exact(total).is_err() {
                        return err(format!(
                            "{}: repeat result is too large or out of memory ({} bytes)",
                            line, total
                        ));
                    }
                    for _ in 0..n {
                        out.push_str(&s);
                    }
                    return Ok(Value::Str(out));
                }
                "contains" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `contains`/`antargata` expects 2 arguments (string and substring, or array and element), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(sub)) => {
                            Ok(Value::Bool(s.contains(sub.as_str())))
                        }
                        (Value::Array(a), needle) => {
                            let idx =
                                array_search_index(a, needle, line, "`contains`/`antargata`")?;
                            Ok(Value::Bool(idx >= 0))
                        }
                        (Value::Str(_), b) => err(format!(
                            "{}: `contains`/`antargata` expects Str arguments, found {}",
                            line,
                            b.ty_name()
                        )),
                        (a, _) => err(format!(
                            "{}: `contains`/`antargata` expects a Str or an array as its first argument, found {}",
                            line,
                            a.ty_name()
                        )),
                    };
                }
                "replace" => {
                    if args.len() != 3 {
                        return err(format!(
                            "{}: `replace`/`parivartay` expects 3 arguments (string, old, new), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let s = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `replace`/`parivartay` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let old = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `replace`/`parivartay` expects a Str to replace, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let neu = match &args[2] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `replace`/`parivartay` expects a replacement Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return Ok(Value::Str(s.replace(old.as_str(), neu.as_str())));
                }
                "index_of" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `index_of`/`suchi` expects 2 arguments (string and substring, or array and element), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(sub)) => {
                            Ok(Value::Int(match s.find(sub.as_str()) {
                                Some(byte_idx) => s[..byte_idx].chars().count() as i64,
                                None => -1,
                            }))
                        }
                        (Value::Array(a), needle) => {
                            let idx = array_search_index(a, needle, line, "`index_of`/`suchi`")?;
                            Ok(Value::Int(idx))
                        }
                        (Value::Str(_), b) => err(format!(
                            "{}: `index_of`/`suchi` expects Str arguments, found {}",
                            line,
                            b.ty_name()
                        )),
                        (a, _) => err(format!(
                            "{}: `index_of`/`suchi` expects a Str or an array as its first argument, found {}",
                            line,
                            a.ty_name()
                        )),
                    };
                }
                "fmt" => {
                    if args.is_empty() {
                        return err(format!(
                            "{}: `fmt`/`samskara` expects at least 1 argument (template), got 0",
                            line
                        ));
                    }
                    let tmpl = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `fmt`/`samskara` expects a Str template, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut parts: Vec<String> = Vec::new();
                    for v in &args[1..] {
                        match scalar_to_string(v) {
                            Some(s) => parts.push(s),
                            None => {
                                return err(format!(
                                    "{}: `fmt`/`samskara` expects Int, Float, Bool or Str values, found {}",
                                    line,
                                    v.ty_name()
                                ))
                            }
                        }
                    }
                    return match format_template(&tmpl, &parts, line) {
                        Ok(s) => Ok(Value::Str(s)),
                        Err(e) => Err(EvalErr::Error(e)),
                    };
                }
                "starts_with" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `starts_with`/`purvapada` expects 2 arguments (string, prefix), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(p)) => {
                            Ok(Value::Bool(s.starts_with(p.as_str())))
                        }
                        (a, b) => {
                            let bad = if !matches!(a, Value::Str(_)) { a } else { b };
                            err(format!(
                                "{}: `starts_with`/`purvapada` expects Str arguments, found {}",
                                line,
                                bad.ty_name()
                            ))
                        }
                    };
                }
                "ends_with" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `ends_with`/`uttarapada` expects 2 arguments (string, suffix), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(p)) => Ok(Value::Bool(s.ends_with(p.as_str()))),
                        (a, b) => {
                            let bad = if !matches!(a, Value::Str(_)) { a } else { b };
                            err(format!(
                                "{}: `ends_with`/`uttarapada` expects Str arguments, found {}",
                                line,
                                bad.ty_name()
                            ))
                        }
                    };
                }
                "file_exists" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `file_exists`/`patra_asti` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(p) => Ok(Value::Bool(std::path::Path::new(p).is_file())),
                        other => err(format!(
                            "{}: `file_exists`/`patra_asti` expects a Str path, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "append_file" => {
                    use std::io::Write;
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `append_file`/`sanyojay_patra` expects 2 arguments (path, text), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `append_file`/`sanyojay_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let text = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `append_file`/`sanyojay_patra` expects Str text, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut f = match std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                    {
                        Ok(f) => f,
                        Err(e) => {
                            return err(format!(
                                "{}: cannot append to file `{}`: {}",
                                line, path, e
                            ))
                        }
                    };
                    return match f.write_all(text.as_bytes()) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot append to file `{}`: {}", line, path, e)),
                    };
                }
                "remove_file" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `remove_file`/`apanay_patra` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `remove_file`/`apanay_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::fs::remove_file(&path) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot remove file `{}`: {}", line, path, e)),
                    };
                }
                "floor" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `floor`/`bhumi` expects 1 argument (Float), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Float(f) => Ok(Value::Int(f.floor() as i64)),
                        other => err(format!(
                            "{}: `floor`/`bhumi` expects a Float, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "ceil" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `ceil`/`vitana` expects 1 argument (Float), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Float(f) => Ok(Value::Int(f.ceil() as i64)),
                        other => err(format!(
                            "{}: `ceil`/`vitana` expects a Float, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "round" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `round`/`vritta` expects 1 argument (Float), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Float(f) => Ok(Value::Int(f.round() as i64)),
                        other => err(format!(
                            "{}: `round`/`vritta` expects a Float, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "min" | "max" => {
                    let label = if canon == "min" {
                        "`min`/`nyunatama`"
                    } else {
                        "`max`/`adhikatama`"
                    };
                    if args.len() != 2 {
                        return err(format!(
                            "{}: {} expects 2 arguments (Int or Float), got {}",
                            line,
                            label,
                            args.len()
                        ));
                    }
                    let is_min = canon == "min";
                    return match (&args[0], &args[1]) {
                        (Value::Int(a), Value::Int(b)) => Ok(Value::Int(if is_min {
                            if a < b {
                                *a
                            } else {
                                *b
                            }
                        } else if a > b {
                            *a
                        } else {
                            *b
                        })),
                        (a, b) => {
                            let fa = match a {
                                Value::Int(i) => *i as f64,
                                Value::Float(f) => *f,
                                other => {
                                    return err(format!(
                                        "{}: {} expects Int or Float values, found {}",
                                        line,
                                        label,
                                        other.ty_name()
                                    ))
                                }
                            };
                            let fb = match b {
                                Value::Int(i) => *i as f64,
                                Value::Float(f) => *f,
                                other => {
                                    return err(format!(
                                        "{}: {} expects Int or Float values, found {}",
                                        line,
                                        label,
                                        other.ty_name()
                                    ))
                                }
                            };
                            Ok(Value::Float(if is_min {
                                if fa < fb {
                                    fa
                                } else {
                                    fb
                                }
                            } else if fa > fb {
                                fa
                            } else {
                                fb
                            }))
                        }
                    };
                }
                "sort" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `sort`/`kramay` expects 1 argument (array), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let arr = match &args[0] {
                        Value::Array(a) => a,
                        other => {
                            return err(format!(
                                "{}: `sort`/`kramay` expects an array, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let elem = arr.borrow().elem.clone();
                    let mut items = arr.borrow().items.clone();
                    match &elem {
                        Type::Int => items.sort_by(|a, b| match (a, b) {
                            (Value::Int(x), Value::Int(y)) => x.cmp(y),
                            _ => std::cmp::Ordering::Equal,
                        }),
                        Type::Float => items.sort_by(|a, b| match (a, b) {
                            (Value::Float(x), Value::Float(y)) => match (x.is_nan(), y.is_nan()) {
                                (true, true) => std::cmp::Ordering::Equal,
                                (true, false) => std::cmp::Ordering::Greater,
                                (false, true) => std::cmp::Ordering::Less,
                                _ => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal),
                            },
                            _ => std::cmp::Ordering::Equal,
                        }),
                        Type::Str => items.sort_by(|a, b| match (a, b) {
                            (Value::Str(x), Value::Str(y)) => x.cmp(y),
                            _ => std::cmp::Ordering::Equal,
                        }),
                        other => {
                            return err(format!(
                            "{}: `sort`/`kramay` expects an array of Int, Float or Str, found [{}]",
                            line,
                            type_name(other)
                        ))
                        }
                    }
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                }
                "reverse" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `reverse`/`viparyay` expects 1 argument (array), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let arr = match &args[0] {
                        Value::Array(a) => a,
                        other => {
                            return err(format!(
                                "{}: `reverse`/`viparyay` expects an array, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let elem = arr.borrow().elem.clone();
                    let mut items = arr.borrow().items.clone();
                    items.reverse();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                }
                "try_to_int" | "try_to_float" => {
                    let (label, is_int) = if canon == "try_to_int" {
                        ("`try_to_int`/`purnanka_pariksha`", true)
                    } else {
                        ("`try_to_float`/`dashamsha_pariksha`", false)
                    };
                    if args.len() != 1 {
                        return err(format!(
                            "{}: {} expects 1 argument (string), got {}",
                            line,
                            label,
                            args.len()
                        ));
                    }
                    let text = match &args[0] {
                        Value::Str(s) => s,
                        other => {
                            return err(format!(
                                "{}: {} expects a Str, found {}",
                                line,
                                label,
                                other.ty_name()
                            ))
                        }
                    };
                    let (ty, value) = if is_int {
                        match text.trim().parse::<i64>() {
                            Ok(v) => (Type::Int, Some(Value::Int(v))),
                            Err(_) => (Type::Int, None),
                        }
                    } else {
                        match text.trim().parse::<f64>() {
                            Ok(v) => (Type::Float, Some(Value::Float(v))),
                            Err(_) => (Type::Float, None),
                        }
                    };
                    return Ok(match value {
                        Some(v) => Value::Enum(EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![ty],
                            variant: "Some".to_string(),
                            fields: vec![v],
                        }),
                        None => Value::Enum(EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![ty],
                            variant: "None".to_string(),
                            fields: Vec::new(),
                        }),
                    });
                }
                "codepoint" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `codepoint`/`varnanka` expects 2 arguments (string, index), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let text = match &args[0] {
                        Value::Str(s) => s,
                        other => {
                            return err(format!(
                                "{}: `codepoint`/`varnanka` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let idx = match &args[1] {
                        Value::Int(i) => *i,
                        other => {
                            return err(format!(
                                "{}: `codepoint`/`varnanka` expects an Int index, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let len = text.chars().count() as i64;
                    if idx < 0 || idx >= len {
                        return err(format!(
                            "{}: codepoint index out of range: index {}, length {}",
                            line, idx, len
                        ));
                    }
                    let cp = text.chars().nth(idx as usize).unwrap() as u32;
                    return Ok(Value::Int(cp as i64));
                }
                "from_codepoint" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `from_codepoint`/`varnanka_akshara` expects 1 argument (code point), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let code = match &args[0] {
                        Value::Int(i) => *i,
                        other => {
                            return err(format!(
                                "{}: `from_codepoint`/`varnanka_akshara` expects an Int code point, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let ch = u32::try_from(code).ok().and_then(char::from_u32);
                    let Some(ch) = ch else {
                        return err(format!(
                            "{}: from_codepoint expects a valid Unicode code point (0..=0x10FFFF, excluding surrogates), got {}",
                            line, code
                        ));
                    };
                    return Ok(Value::Str(ch.to_string()));
                }
                "is_int" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `is_int`/`purnanka_asti` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Bool(s.trim().parse::<i64>().is_ok())),
                        other => err(format!(
                            "{}: `is_int`/`purnanka_asti` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "is_float" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `is_float`/`dashamsha_asti` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Bool(s.trim().parse::<f64>().is_ok())),
                        other => err(format!(
                            "{}: `is_float`/`dashamsha_asti` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "read_all" => {
                    use std::io::Read;
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `read_all`/`patha_sarvam` expects 0 arguments, got {}",
                            line,
                            args.len()
                        ));
                    }
                    let mut buf = String::new();
                    return match std::io::stdin().read_to_string(&mut buf) {
                        Ok(_) => Ok(Value::Str(buf)),
                        Err(e) => err(format!("{}: cannot read standard input: {}", line, e)),
                    };
                }
                "read_lines" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `read_lines`/`patha_panktayah` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `read_lines`/`patha_panktayah` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let text = match std::fs::read_to_string(&path) {
                        Ok(t) => t,
                        Err(e) => {
                            return err(format!("{}: cannot read file `{}`: {}", line, path, e))
                        }
                    };
                    let bytes = text.as_bytes();
                    let mut items = Vec::new();
                    let mut start = 0usize;
                    for i in 0..bytes.len() {
                        if bytes[i] == b'\n' {
                            let mut end = i;
                            if end > start && bytes[end - 1] == b'\r' {
                                end -= 1;
                            }
                            items.push(Value::Str(text[start..end].to_string()));
                            start = i + 1;
                        }
                    }
                    if start < bytes.len() {
                        let mut end = bytes.len();
                        if end > start && bytes[end - 1] == b'\r' {
                            end -= 1;
                        }
                        items.push(Value::Str(text[start..end].to_string()));
                    }
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem: Type::Str,
                        items,
                    }))));
                }
                "env" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `env`/`paryavarana` expects 1 argument (name), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let name = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `env`/`paryavarana` expects a Str name, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::env::var(&name) {
                        Ok(v) => Ok(Value::Str(v)),
                        Err(std::env::VarError::NotPresent) => Ok(Value::Str(String::new())),
                        Err(std::env::VarError::NotUnicode(_)) => err(format!(
                            "{}: environment variable `{}` is not valid UTF-8",
                            line, name
                        )),
                    };
                }
                "env_exists" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `env_exists`/`paryavarana_asti` expects 1 argument (name), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(name) => Ok(Value::Bool(std::env::var_os(name).is_some())),
                        other => err(format!(
                            "{}: `env_exists`/`paryavarana_asti` expects a Str name, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "write_lines" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `write_lines`/`likh_panktayah` expects 2 arguments (path, lines), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `write_lines`/`likh_panktayah` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let items = match &args[1] {
                        Value::Array(a) => {
                            let b = a.borrow();
                            if b.elem != Type::Str {
                                return err(format!(
                                    "{}: `write_lines`/`likh_panktayah` expects a [Str] array of lines, found [{}]",
                                    line,
                                    type_name(&b.elem)
                                ));
                            }
                            b.items.clone()
                        }
                        other => {
                            return err(format!(
                                "{}: `write_lines`/`likh_panktayah` expects a [Str] array of lines, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut out = String::new();
                    for v in &items {
                        if let Value::Str(s) = v {
                            out.push_str(s);
                            out.push('\n');
                        }
                    }
                    return match std::fs::write(&path, out) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot write file `{}`: {}", line, path, e)),
                    };
                }
                "to_upper" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_upper`/`maha_akshara` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Str(s.to_ascii_uppercase())),
                        other => err(format!(
                            "{}: `to_upper`/`maha_akshara` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "to_lower" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_lower`/`laghu_akshara` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Str(s.to_ascii_lowercase())),
                        other => err(format!(
                            "{}: `to_lower`/`laghu_akshara` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "map_set" => {
                    if args.len() != 3 {
                        return err(format!(
                            "{}: `map_set` expects 3 arguments (map, key, value), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m.clone(),
                        other => {
                            return err(format!(
                                "{}: `map_set` expects a Map, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let key = match &args[1] {
                        Value::Str(k) => k.clone(),
                        other => {
                            return err(format!(
                                "{}: `map_set` key must be Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let expected_ty = m.borrow().val.clone();
                    let val = self.coerce_value_to_expected(args[2].clone(), Some(&expected_ty))?;
                    let mut b = m.borrow_mut();
                    if val.type_of() != b.val {
                        let expected = type_name(&b.val);
                        return err(format!(
                            "{}: `map_set` expects a value of type {}, found {}",
                            line,
                            expected,
                            val.ty_name()
                        ));
                    }
                    b.set(key, val);
                    return Ok(Value::Unit);
                }
                "map_get" | "map_remove" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `{}` expects 2 arguments (map, key), got {}",
                            line,
                            canon,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m.clone(),
                        other => {
                            return err(format!(
                                "{}: `{}` expects a Map, found {}",
                                line,
                                canon,
                                other.ty_name()
                            ))
                        }
                    };
                    let key = match &args[1] {
                        Value::Str(k) => k.clone(),
                        other => {
                            return err(format!(
                                "{}: `{}` key must be Str, found {}",
                                line,
                                canon,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut b = m.borrow_mut();
                    let found = if canon == "map_remove" {
                        b.remove(&key)
                    } else {
                        b.get(&key).cloned()
                    };
                    let inner = b.val.clone();
                    drop(b);
                    let ev = match found {
                        Some(v) => EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![inner],
                            variant: "Some".to_string(),
                            fields: vec![v],
                        },
                        None => EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![inner],
                            variant: "None".to_string(),
                            fields: Vec::new(),
                        },
                    };
                    return Ok(Value::Enum(ev));
                }
                "map_has" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `map_has` expects 2 arguments (map, key), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m,
                        other => {
                            return err(format!(
                                "{}: `map_has` expects a Map, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let key = match &args[1] {
                        Value::Str(k) => k,
                        other => {
                            return err(format!(
                                "{}: `map_has` key must be Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return Ok(Value::Bool(m.borrow().contains_key(key)));
                }
                "map_keys" | "map_values" | "map_entries" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `{}` expects 1 argument (map), got {}",
                            line,
                            canon,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m,
                        other => {
                            return err(format!(
                                "{}: `{}` expects a Map, found {}",
                                line,
                                canon,
                                other.ty_name()
                            ))
                        }
                    };
                    let b = m.borrow();
                    if canon == "map_keys" {
                        let items = b
                            .entries
                            .iter()
                            .map(|(k, _)| Value::Str(k.clone()))
                            .collect();
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                            elem: Type::Str,
                            items,
                        }))));
                    }
                    if canon == "map_entries" {
                        let items = b
                            .entries
                            .iter()
                            .map(|(k, v)| Value::Tuple(vec![Value::Str(k.clone()), v.clone()]))
                            .collect();
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                            elem: Type::Tuple(vec![Type::Str, b.val.clone()]),
                            items,
                        }))));
                    }
                    let elem = b.val.clone();
                    let items = b.entries.iter().map(|(_, v)| v.clone()).collect();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                }
                "map_clear" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `map_clear` expects 1 argument (map), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m,
                        other => {
                            return err(format!(
                                "{}: `map_clear` expects a Map, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    m.borrow_mut().clear();
                    return Ok(Value::Unit);
                }
                _ => {}
            }
        }

        if !self.fns.contains_key(name) {
            if let Some(b) = self.lookup_opt(name) {
                return match b.value {
                    Value::Closure(c) => self.call_closure(c, args, line),
                    other => err(format!(
                        "{}: `{}` has type {} and is not callable",
                        line,
                        name,
                        other.ty_name()
                    )),
                };
            }
        }
        let f = match self.fns.get(name) {
            Some(f) => *f,
            None => return err(format!("{}: undefined function `{}`", line, name)),
        };
        if args.len() != f.params.len() {
            return err(format!(
                "{}: function `{}` expects {} argument(s), got {}",
                line,
                name,
                f.params.len(),
                args.len()
            ));
        }
        if f.is_async {
            let label = format!("`{}`", display_source_name(name));
            let mut int_args = Vec::with_capacity(args.len());
            for (pi, a) in args.iter().enumerate() {
                match a {
                    Value::Int(v) => int_args.push(*v),
                    other => {
                        return err(format!(
                            "{}: argument of type {} passed to async function {}, parameter {} expects Int",
                            line,
                            other.ty_name(),
                            label,
                            pi + 1
                        ))
                    }
                }
            }
            let prog = self.program.clone();
            let fname = f.name.clone();
            let worker_line = f.line;
            return match concurrency::task_spawn(move |_cancel| {
                super::analyze::run_async_task(prog, &fname, int_args, worker_line)
            }) {
                Ok(handle) => Ok(Value::Int(handle)),
                Err(e) => err(format!("{}: {}", line, e)),
            };
        }
        if !f.type_params.is_empty() {
            // Infer the concrete type arguments from the evaluated arguments,
            // substitute them into the function, and run that instance.
            let mut map: HashMap<String, Type> = HashMap::new();
            if !type_args.is_empty() {
                if type_args.len() != f.type_params.len() {
                    return err(format!(
                        "{}: generic function `{}` expects {} type argument(s), got {}",
                        line,
                        display_source_name(name),
                        f.type_params.len(),
                        type_args.len()
                    ));
                }
                for (tp, t) in f.type_params.iter().zip(type_args.iter()) {
                    map.insert(tp.clone(), t.clone());
                }
            }
            for (p, a) in f.params.iter().zip(args.iter()) {
                let pt = match &p.ty {
                    Some(t) => t,
                    None => {
                        return err(format!(
                            "{}: generic function `{}` needs a type annotation on parameter `{}`",
                            line, name, p.name
                        ))
                    }
                };
                let mut pt_resolved = pt.clone();
                if type_contains_associated(pt) {
                    pt_resolved = subst_type(pt, &map);
                    if let Ok(n) = normalize_assoc_type(&pt_resolved, &self.impls) {
                        pt_resolved = n;
                    }
                }
                unify_type(&pt_resolved, &a.type_of(), &mut map).map_err(|e| {
                    EvalErr::Error(format!(
                        "{}: argument of type {} passed to parameter `{}` of function `{}`: {}",
                        line,
                        a.ty_name(),
                        p.name,
                        name,
                        e
                    ))
                })?;
            }
            let missing: Vec<&str> = f
                .type_params
                .iter()
                .filter(|tp| !map.contains_key(*tp))
                .map(|s| s.as_str())
                .collect();
            if !missing.is_empty() {
                return err(format!(
                    "{}: cannot infer type parameter(s) {} for function `{}`; use a parameter whose type mentions them",
                    line,
                    missing.iter().map(|m| format!("`{}`", m)).collect::<Vec<_>>().join(", "),
                    name
                ));
            }
            for (param, refs) in &f.bounds {
                if let Some(concrete_ty) = map.get(param) {
                    for tr in refs {
                        let tr = subst_trait_ref(tr, &map);
                        if !self.type_implements(concrete_ty, &tr, 0) {
                            return err(format!(
                                "{}: type {} does not implement trait `{}` required by type parameter `{}` of function `{}`",
                                line,
                                concrete_ty.display(),
                                tr.display(),
                                param,
                                display_source_name(name)
                            ));
                        }
                    }
                }
            }
            let preferred = prefer_bound_method_calls(f, &self.traits);
            let concrete = subst_fn_def(&preferred, &map);
            let concrete = normalize_assoc_fn(&concrete, &self.impls).map_err(EvalErr::Error)?;
            return self.invoke_fn_with_captures(&concrete, name, args, &[], line);
        }
        self.invoke_fn_with_captures(f, name, args, &[], line)
    }

    pub(crate) fn invoke_fn_with_captures(
        &mut self,
        f: &FnDef,
        name: &str,
        args: Vec<Value>,
        captures: &[(String, Value, Type)],
        line: usize,
    ) -> EvalResult {
        self.invoke_fn_inner(f, name, args, captures, line, None)
    }

    pub(crate) fn invoke_fn_with_mut_receiver(
        &mut self,
        f: &FnDef,
        name: &str,
        args: Vec<Value>,
        place: ReceiverPlace,
        line: usize,
    ) -> EvalResult {
        self.invoke_fn_inner(f, name, args, &[], line, Some(place))
    }

    fn invoke_fn_inner(
        &mut self,
        f: &FnDef,
        name: &str,
        args: Vec<Value>,
        captures: &[(String, Value, Type)],
        line: usize,
        mut receiver_place: Option<ReceiverPlace>,
    ) -> EvalResult {
        if self.depth >= MAX_DEPTH {
            return err(format!("{}: maximum recursion depth exceeded", line));
        }
        let mut scope = Scope::new();
        for (pi, (p, a)) in f.params.iter().zip(args).enumerate() {
            let ty = match &p.ty {
                Some(t) => {
                    let at = a.type_of();
                    if at != *t {
                        return err(format!(
                            "{}: argument of type {} passed to {} of function `{}`, which expects {}",
                            line,
                            type_name(&at),
                            param_label(p, pi),
                            name,
                            type_name(t)
                        ));
                    }
                    t.clone()
                }
                None => a.type_of(),
            };
            match &p.pattern {
                Some(pat) => {
                    let mut binds = Vec::new();
                    self.collect_pattern_bindings(pat, &a, &ty, &mut binds, line)?;
                    for (bname, bval, bty) in binds {
                        scope.insert(
                            bname,
                            Binding {
                                value: bval,
                                mutable: false,
                                ty: bty,
                            },
                        );
                    }
                }
                None => {
                    let bind_mut = p.receiver_mut && pi == 0 && receiver_place.is_some();
                    scope.insert(
                        p.name.clone(),
                        Binding {
                            value: a,
                            mutable: bind_mut,
                            ty,
                        },
                    );
                }
            }
        }
        let expected_ret = f.ret.clone().unwrap_or(Type::Unit);
        let pushed_caps = !captures.is_empty();
        if pushed_caps {
            let mut cap_scope = Scope::new();
            for (n, v, t) in captures {
                cap_scope.insert(
                    n.clone(),
                    Binding {
                        value: v.clone(),
                        mutable: false,
                        ty: t.clone(),
                    },
                );
            }
            self.scopes.push(cap_scope);
        }
        self.scopes.push(scope);
        self.depth += 1;
        self.ret_stack.push(expected_ret.clone());
        let r = self.exec_block_expected(&f.body, false, Some(&expected_ret));
        self.ret_stack.pop();
        self.depth -= 1;
        let popped = self.scopes.pop();
        let mutated_self = if receiver_place.is_some() {
            popped
                .as_ref()
                .and_then(|s| s.get("self"))
                .map(|b| b.value.clone())
        } else {
            None
        };
        if pushed_caps {
            self.scopes.pop();
        }
        let got = match r {
            Ok(v) => v,
            Err(EvalErr::Return(v)) => v,
            Err(EvalErr::Break(lbl)) => {
                return err(format!("{}: {}", line, loop_control_error("break", &lbl)))
            }
            Err(EvalErr::Continue(lbl)) => {
                return err(format!(
                    "{}: {}",
                    line,
                    loop_control_error("continue", &lbl)
                ))
            }
            Err(EvalErr::Error(e)) => return Err(EvalErr::Error(e)),
        };
        let got_ty = got.type_of();
        if got_ty != expected_ret {
            return err(format!(
                "{}: function `{}` returns {} but produced {}",
                line,
                name,
                type_name(&expected_ret),
                type_name(&got_ty)
            ));
        }
        if let (Some(place), Some(v)) = (receiver_place.take(), mutated_self) {
            self.write_back_receiver(&place, v, line)?;
        }
        Ok(got)
    }
}
