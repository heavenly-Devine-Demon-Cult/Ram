use super::*;

pub(crate) struct Analysis<'p> {
    fns: HashMap<&'p str, &'p FnDef>,
    traits: HashMap<String, TraitDef>,
    impls: Vec<ImplDef>,
    structs: HashMap<String, &'p StructDef>,
    enums: HashMap<String, &'p EnumDef>,
    generic_structs: HashMap<String, StructDef>,
    generic_enums: HashMap<String, EnumDef>,
}

/// Parse-time declaration and exhaustiveness validation shared by
/// `ram run`, `ram check`, `ram emit-c` and `ram build`.
pub fn static_validate(prog: &[Stmt]) -> Result<(), String> {
    analyze(prog).map(|_| ())
}

pub(crate) fn analyze<'p>(prog: &'p [Stmt]) -> Result<Analysis<'p>, String> {
    let mut fns: HashMap<&str, &FnDef> = HashMap::new();
    let mut structs: HashMap<String, &StructDef> = HashMap::new();
    let mut enums: HashMap<String, &EnumDef> = HashMap::new();
    let mut generic_structs: HashMap<String, StructDef> = HashMap::new();
    let mut generic_enums: HashMap<String, EnumDef> = HashMap::new();
    for s in prog {
        match s {
            Stmt::Fn(f) => {
                validate_async_signature(f)?;
                if fns.contains_key(f.name.as_str()) {
                    return Err(format!("{}: duplicate function `{}`", f.line, f.name));
                }
                fns.insert(f.name.as_str(), f);
            }
            Stmt::StructDef(sd) => {
                if sd.name == "Option"
                    || sd.name == "Result"
                    || sd.name == "Map"
                    || sd.name == "Iterator"
                {
                    return Err(format!(
                        "{}: `{}` is reserved for the built-in type",
                        sd.line,
                        strip_module_prefixes(&sd.name)
                    ));
                }
                if sd.type_params.is_empty() {
                    if structs.insert(sd.name.clone(), sd).is_some() {
                        return Err(format!(
                            "{}: duplicate struct `{}`",
                            sd.line,
                            strip_module_prefixes(&sd.name)
                        ));
                    }
                } else if generic_structs
                    .insert(sd.name.clone(), sd.clone())
                    .is_some()
                {
                    return Err(format!(
                        "{}: duplicate struct `{}`",
                        sd.line,
                        strip_module_prefixes(&sd.name)
                    ));
                }
            }
            Stmt::EnumDef(ed) => {
                if ed.name == "Option"
                    || ed.name == "Result"
                    || ed.name == "Map"
                    || ed.name == "Iterator"
                {
                    return Err(format!(
                        "{}: `{}` is reserved for the built-in enum",
                        ed.line,
                        strip_module_prefixes(&ed.name)
                    ));
                }
                if ed.type_params.is_empty() {
                    if enums.insert(ed.name.clone(), ed).is_some() {
                        return Err(format!(
                            "{}: duplicate enum `{}`",
                            ed.line,
                            strip_module_prefixes(&ed.name)
                        ));
                    }
                } else if generic_enums.insert(ed.name.clone(), ed.clone()).is_some() {
                    return Err(format!(
                        "{}: duplicate enum `{}`",
                        ed.line,
                        strip_module_prefixes(&ed.name)
                    ));
                }
            }
            _ => {}
        }
    }
    for name in structs.keys() {
        if enums.contains_key(name) || generic_enums.contains_key(name) {
            return Err(format!(
                "`{}` is defined as both a struct and an enum",
                strip_module_prefixes(name)
            ));
        }
    }
    for name in enum_names_all(&enums, &generic_enums) {
        if generic_structs.contains_key(&name) {
            return Err(format!(
                "`{}` is defined as both a struct and an enum",
                strip_module_prefixes(&name)
            ));
        }
    }
    validate_structs(&structs, &enums)?;
    validate_enums(&structs, &enums)?;
    for ed in generic_enums.values() {
        if ed.variants.is_empty() {
            return Err(format!(
                "{}: enum `{}` must have at least one variant",
                ed.line,
                strip_module_prefixes(&ed.name)
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for v in &ed.variants {
            if !seen.insert(v.name.as_str()) {
                return Err(format!(
                    "{}: duplicate variant `{}` in enum `{}`",
                    v.line,
                    v.name,
                    strip_module_prefixes(&ed.name)
                ));
            }
            for fty in &v.fields {
                if matches!(fty, Type::Unit) {
                    return Err(format!(
                        "{}: enum `{}`, variant `{}`: payload field cannot have type Unit",
                        v.line,
                        strip_module_prefixes(&ed.name),
                        v.name
                    ));
                }
            }
        }
    }
    for sd in generic_structs.values() {
        if sd.fields.is_empty() {
            return Err(format!(
                "{}: struct `{}` must have at least one field",
                sd.line,
                strip_module_prefixes(&sd.name)
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for (fname, fty) in &sd.fields {
            if !seen.insert(fname.as_str()) {
                return Err(format!(
                    "{}: duplicate field `{}` in struct `{}`",
                    sd.line,
                    fname,
                    strip_module_prefixes(&sd.name)
                ));
            }
            if matches!(fty, Type::Unit) {
                return Err(format!(
                    "{}: field `{}` of struct `{}` cannot have type Unit",
                    sd.line,
                    fname,
                    strip_module_prefixes(&sd.name)
                ));
            }
        }
    }
    check_struct_cycles(&structs, &enums, &generic_structs, &generic_enums)?;
    validate_matches(
        prog,
        &fns,
        &structs,
        &enums,
        &generic_structs,
        &generic_enums,
    )?;
    let (traits, impls) = validate_traits(prog, &fns)?;
    Ok(Analysis {
        fns,
        traits,
        impls,
        structs,
        enums,
        generic_structs,
        generic_enums,
    })
}

/// Stage-1 async functions are scalar tasks: top-level, non-generic and using
/// only plain `Int` parameters plus an `Int` result. The call returns an Int
/// task handle and `await` joins it.
pub(crate) fn validate_async_signature(f: &FnDef) -> Result<(), String> {
    if !f.is_async {
        return Ok(());
    }
    let display = strip_module_prefixes(&f.name);
    if f.extern_abi.is_some() {
        return Err(format!(
            "{}: extern function `{}` cannot be async",
            f.line, display
        ));
    }
    if !f.type_params.is_empty() {
        return Err(format!(
            "{}: async function `{}` cannot be generic in stage 1",
            f.line, display
        ));
    }
    for (pi, p) in f.params.iter().enumerate() {
        if p.pattern.is_some() || p.receiver_mut {
            return Err(format!(
                "{}: async function `{}` parameter {} must be a plain named parameter in stage 1",
                f.line,
                display,
                param_label(p, pi)
            ));
        }
        if p.ty != Some(Type::Int) {
            return Err(format!(
                "{}: async function `{}` parameter `{}` must have type Int in stage 1",
                f.line, display, p.name
            ));
        }
    }
    if f.ret != Some(Type::Int) {
        return Err(format!(
            "{}: async function `{}` must declare return type `Int` in stage 1 (for example `async fn {}(...) -> Int`)",
            f.line, display, display
        ));
    }
    Ok(())
}

fn reject_ffi_in_interpreter(fns: &HashMap<&str, &FnDef>) -> Result<(), String> {
    if let Some((_, f)) = fns.iter().find(|(_, f)| f.extern_abi.is_some()) {
        return Err(format!(
            "{}: FFI declaration `{}` uses the native C ABI; the interpreter does not execute foreign calls. Build with `ram build` (or test FFI code with `ram test --native`).",
            f.line,
            strip_module_prefixes(&f.name)
        ));
    }
    Ok(())
}

pub fn run(prog: &[Stmt], cli_args: &[String]) -> Result<(), String> {
    let info = analyze(prog)?;
    reject_ffi_in_interpreter(&info.fns)?;
    let concrete_structs: HashMap<String, Rc<StructDef>> = info
        .structs
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let concrete_enums: HashMap<String, Rc<EnumDef>> = info
        .enums
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let mut it = Interp {
        fns: info.fns,
        traits: info.traits,
        impls: info.impls,
        structs: concrete_structs,
        enums: concrete_enums,
        generic_structs: info.generic_structs,
        generic_enums: info.generic_enums,
        mono_structs: RefCell::new(HashMap::new()),
        mono_enums: RefCell::new(HashMap::new()),
        scopes: vec![Scope::new()],
        depth: 0,
        ret_stack: Vec::new(),
        cli_args: cli_args.to_vec(),
        program: prog.to_vec(),
    };
    for s in prog {
        if matches!(
            s,
            Stmt::Fn(_)
                | Stmt::StructDef(_)
                | Stmt::EnumDef(_)
                | Stmt::TraitDef(_)
                | Stmt::ImplDef(_)
        ) {
            continue;
        }
        match it.exec_stmt(s) {
            Ok(()) => {}
            Err(EvalErr::Error(e)) => return Err(e),
            Err(EvalErr::Return(_)) => return Err("return outside of a function".into()),
            Err(EvalErr::Break(lbl)) => return Err(loop_control_error("break", &lbl)),
            Err(EvalErr::Continue(lbl)) => return Err(loop_control_error("continue", &lbl)),
        }
    }
    Ok(())
}

/// Run one discovered test function after executing the program's top-level
/// statements. Used by the project test runner.
pub fn run_test(prog: &[Stmt], test_name: &str) -> Result<(), String> {
    let info = analyze(prog)?;
    reject_ffi_in_interpreter(&info.fns)?;
    let Some(f) = info.fns.get(test_name).copied().cloned() else {
        return Err(format!("test function `{}` was not found", test_name));
    };
    if !f.params.is_empty() || !f.type_params.is_empty() {
        return Err(format!(
            "test function `{}` must take no parameters and no type parameters",
            test_name
        ));
    }
    let concrete_structs: HashMap<String, Rc<StructDef>> = info
        .structs
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let concrete_enums: HashMap<String, Rc<EnumDef>> = info
        .enums
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let mut it = Interp {
        fns: info.fns,
        traits: info.traits,
        impls: info.impls,
        structs: concrete_structs,
        enums: concrete_enums,
        generic_structs: info.generic_structs,
        generic_enums: info.generic_enums,
        mono_structs: RefCell::new(HashMap::new()),
        mono_enums: RefCell::new(HashMap::new()),
        scopes: vec![Scope::new()],
        depth: 0,
        ret_stack: Vec::new(),
        cli_args: Vec::new(),
        program: prog.to_vec(),
    };
    for s in prog {
        if matches!(
            s,
            Stmt::Fn(_)
                | Stmt::StructDef(_)
                | Stmt::EnumDef(_)
                | Stmt::TraitDef(_)
                | Stmt::ImplDef(_)
        ) {
            continue;
        }
        match it.exec_stmt(s) {
            Ok(()) => {}
            Err(EvalErr::Error(e)) => return Err(e),
            Err(EvalErr::Return(_)) => return Err("return outside of a function".into()),
            Err(EvalErr::Break(lbl)) => return Err(loop_control_error("break", &lbl)),
            Err(EvalErr::Continue(lbl)) => return Err(loop_control_error("continue", &lbl)),
        }
    }
    let value = it
        .call(test_name, &[], Vec::new(), f.line)
        .map_err(|e| match e {
            EvalErr::Error(msg) => msg,
            EvalErr::Return(_) => "test returned from an unexpected place".to_string(),
            EvalErr::Break(lbl) => loop_control_error("break", &lbl),
            EvalErr::Continue(lbl) => loop_control_error("continue", &lbl),
        })?;
    match value {
        Value::Unit => Ok(()),
        Value::Enum(e) if e.name == "Result" => match e.variant.as_str() {
            "Ok" => Ok(()),
            "Err" => {
                let msg = e
                    .fields
                    .first()
                    .map(|v| v.display())
                    .unwrap_or_else(|| "test returned Result.Err".to_string());
                Err(format!("test failed: {}", msg))
            }
            other => Err(format!(
                "test returned unexpected Result variant `{}`",
                other
            )),
        },
        other => Err(format!(
            "test function `{}` must return Unit or Result<_, Str>, found {}",
            test_name,
            other.ty_name()
        )),
    }
}

/// Execute one top-level function as a fresh interpreter worker thread. The
/// worker sees only the program's functions and its single Int argument, never
/// the caller's local scopes, which matches the native thread boundary.
pub(crate) fn run_worker(
    prog: Vec<Stmt>,
    fn_name: &str,
    arg: i64,
    line: usize,
) -> Result<i64, String> {
    let info = analyze(&prog)?;
    let concrete_structs: HashMap<String, Rc<StructDef>> = info
        .structs
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let concrete_enums: HashMap<String, Rc<EnumDef>> = info
        .enums
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let mut it = Interp {
        fns: info.fns,
        traits: info.traits,
        impls: info.impls,
        structs: concrete_structs,
        enums: concrete_enums,
        generic_structs: info.generic_structs,
        generic_enums: info.generic_enums,
        mono_structs: RefCell::new(HashMap::new()),
        mono_enums: RefCell::new(HashMap::new()),
        scopes: vec![Scope::new()],
        depth: 0,
        ret_stack: Vec::new(),
        cli_args: Vec::new(),
        program: prog.clone(),
    };
    let value = it
        .call(fn_name, &[], vec![Value::Int(arg)], line)
        .map_err(|e| match e {
            EvalErr::Error(msg) => msg,
            EvalErr::Return(_) => "worker returned from an unexpected place".to_string(),
            EvalErr::Break(lbl) => loop_control_error("break", &lbl),
            EvalErr::Continue(lbl) => loop_control_error("continue", &lbl),
        })?;
    match value {
        Value::Unit => Ok(0),
        Value::Int(v) => Ok(v),
        other => Err(format!(
            "thread worker must return Unit or Int, found {}",
            other.ty_name()
        )),
    }
}

/// Execute one async task body on its own OS thread in a fresh interpreter.
/// The task boundary carries only Int arguments and an Int result, so no
/// interpreter `Rc` value is ever shared between threads.
pub(crate) fn run_async_task(
    prog: Vec<Stmt>,
    fn_name: &str,
    args: Vec<i64>,
    line: usize,
) -> Result<i64, String> {
    let info = analyze(&prog)?;
    let f = info
        .fns
        .get(fn_name)
        .copied()
        .cloned()
        .ok_or_else(|| format!("{}: undefined async function `{}`", line, fn_name))?;
    if !f.is_async {
        return Err(format!(
            "{}: `{}` is not an async function",
            line,
            display_source_name(fn_name)
        ));
    }
    let concrete_structs: HashMap<String, Rc<StructDef>> = info
        .structs
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let concrete_enums: HashMap<String, Rc<EnumDef>> = info
        .enums
        .iter()
        .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
        .collect();
    let mut it = Interp {
        fns: info.fns,
        traits: info.traits,
        impls: info.impls,
        structs: concrete_structs,
        enums: concrete_enums,
        generic_structs: info.generic_structs,
        generic_enums: info.generic_enums,
        mono_structs: RefCell::new(HashMap::new()),
        mono_enums: RefCell::new(HashMap::new()),
        scopes: vec![Scope::new()],
        depth: 0,
        ret_stack: Vec::new(),
        cli_args: Vec::new(),
        program: prog.clone(),
    };
    let values: Vec<Value> = args.into_iter().map(Value::Int).collect();
    let value = it
        .invoke_fn_with_captures(&f, fn_name, values, &[], line)
        .map_err(|e| match e {
            EvalErr::Error(msg) => msg,
            EvalErr::Return(_) => "async task returned from an unexpected place".to_string(),
            EvalErr::Break(lbl) => loop_control_error("break", &lbl),
            EvalErr::Continue(lbl) => loop_control_error("continue", &lbl),
        })?;
    match value {
        Value::Int(v) => Ok(v),
        other => Err(format!(
            "async task must return Int, found {}",
            other.ty_name()
        )),
    }
}

pub(crate) fn pattern_collect_names(
    p: &BindingPattern,
    out: &mut Vec<String>,
) -> Result<(), String> {
    match p {
        BindingPattern::Name(n) => {
            if out.contains(n) {
                return Err(format!(
                    "binding `{}` appears more than once in this pattern",
                    n
                ));
            }
            out.push(n.clone());
            Ok(())
        }
        BindingPattern::Wildcard => Ok(()),
        BindingPattern::Tuple(ps) => {
            for q in ps {
                pattern_collect_names(q, out)?;
            }
            Ok(())
        }
        BindingPattern::Struct { fields, .. } => {
            for (_, q) in fields {
                pattern_collect_names(q, out)?;
            }
            Ok(())
        }
    }
}

pub(crate) fn validate_pattern_types(
    p: &BindingPattern,
    ty: Option<&Type>,
    structs: &HashMap<String, &StructDef>,
    out: &mut Vec<(String, Option<Type>)>,
) -> Result<(), String> {
    match p {
        BindingPattern::Name(n) => {
            out.push((n.clone(), ty.cloned()));
            Ok(())
        }
        BindingPattern::Wildcard => Ok(()),
        BindingPattern::Tuple(ps) => {
            let elem_tys: Option<&[Type]> = match ty {
                Some(Type::Tuple(ts)) => {
                    if ts.len() != ps.len() {
                        return Err(format!(
                            "tuple pattern has {} element(s) but tuple type {} has {}",
                            ps.len(),
                            ty.unwrap().display(),
                            ts.len()
                        ));
                    }
                    Some(ts.as_slice())
                }
                Some(other) => {
                    return Err(format!(
                        "tuple pattern cannot destructure value of type {}",
                        other.display()
                    ))
                }
                None => None,
            };
            for (i, q) in ps.iter().enumerate() {
                validate_pattern_types(q, elem_tys.map(|ts| &ts[i]), structs, out)?;
            }
            Ok(())
        }
        BindingPattern::Struct { name, fields, .. } => {
            if let Some(Type::Generic(n, _)) = ty {
                if n != name {
                    return Err(format!(
                        "struct pattern `{}` cannot destructure value of type {}",
                        display_source_name(name),
                        ty.unwrap().display()
                    ));
                }
                // Generic instantiations are validated at runtime when their
                // concrete field types are available.
                for (_, q) in fields {
                    validate_pattern_types(q, None, structs, out)?;
                }
                return Ok(());
            }
            let sd = match structs.get(name.as_str()) {
                Some(s) => *s,
                None => {
                    return Err(format!(
                        "unknown struct `{}` in destructuring pattern",
                        name
                    ))
                }
            };
            if let Some(t) = ty {
                if t.display() != Type::Struct(name.clone()).display() {
                    return Err(format!(
                        "struct pattern `{}` cannot destructure value of type {}",
                        name,
                        t.display()
                    ));
                }
            }
            for (fname, q) in fields {
                let fty = match sd.fields.iter().find(|(n, _)| n == fname) {
                    Some((_, t)) => t,
                    None => {
                        return Err(format!(
                            "struct `{}` has no field `{}` in destructuring pattern",
                            name, fname
                        ))
                    }
                };
                validate_pattern_types(q, Some(fty), structs, out)?;
            }
            Ok(())
        }
    }
}

pub(crate) fn mono_type_key(name: &str, args: &[Type]) -> String {
    format!(
        "{}<{}>",
        name,
        args.iter().map(|a| a.key()).collect::<Vec<_>>().join(", ")
    )
}

/// Persistent interpreter session for `ram repl`.
///
/// Declarations (`fn`, `struct`, `enum`, `trait`, `impl`) accumulate across
/// inputs; redefining a function, struct, enum, or trait replaces the prior
/// definition. Top-level variable bindings persist in `globals` and are
/// rolled back if a snippet fails at analysis or runtime.
pub struct ReplSession {
    decls: Vec<Stmt>,
    globals: Scope,
}

impl Default for ReplSession {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplSession {
    pub fn new() -> Self {
        Self {
            decls: Vec::new(),
            globals: Scope::new(),
        }
    }

    pub fn reset(&mut self) {
        self.decls.clear();
        self.globals = Scope::new();
    }

    pub fn fn_names(&self) -> Vec<String> {
        self.decls
            .iter()
            .filter_map(|s| match s {
                Stmt::Fn(f) => Some(strip_module_prefixes(&f.name).to_string()),
                _ => None,
            })
            .collect()
    }

    pub fn var_summaries(&self) -> Vec<(String, String, bool)> {
        let mut seen = Vec::new();
        let mut out = Vec::new();
        for (name, binding) in self.globals.vars.iter().rev() {
            if seen.contains(name) {
                continue;
            }
            seen.push(name.clone());
            out.push((
                name.clone(),
                binding.ty.key(),
                binding.mutable,
            ));
        }
        out.reverse();
        out
    }

    fn merge_decl(decls: &mut Vec<Stmt>, stmt: Stmt) {
        match &stmt {
            Stmt::Fn(f) => {
                decls.retain(|s| !matches!(s, Stmt::Fn(existing) if existing.name == f.name));
            }
            Stmt::StructDef(sd) => {
                decls.retain(
                    |s| !matches!(s, Stmt::StructDef(existing) if existing.name == sd.name),
                );
            }
            Stmt::EnumDef(ed) => {
                decls.retain(|s| !matches!(s, Stmt::EnumDef(existing) if existing.name == ed.name));
            }
            Stmt::TraitDef(td) => {
                decls
                    .retain(|s| !matches!(s, Stmt::TraitDef(existing) if existing.name == td.name));
            }
            _ => {}
        }
        decls.push(stmt);
    }

    pub fn eval(&mut self, stmts: &[Stmt]) -> Result<Option<Value>, String> {
        let mut next_decls = self.decls.clone();
        let mut exec_stmts: Vec<Stmt> = Vec::new();
        for s in stmts {
            if matches!(
                s,
                Stmt::Fn(_)
                    | Stmt::StructDef(_)
                    | Stmt::EnumDef(_)
                    | Stmt::TraitDef(_)
                    | Stmt::ImplDef(_)
            ) {
                Self::merge_decl(&mut next_decls, s.clone());
            } else {
                exec_stmts.push(s.clone());
            }
        }

        let mut combined = next_decls.clone();
        combined.extend(exec_stmts.clone());

        let info = analyze(&combined)?;
        reject_ffi_in_interpreter(&info.fns)?;

        let concrete_structs: HashMap<String, Rc<StructDef>> = info
            .structs
            .iter()
            .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
            .collect();
        let concrete_enums: HashMap<String, Rc<EnumDef>> = info
            .enums
            .iter()
            .map(|(k, v)| (k.clone(), Rc::new((*v).clone())))
            .collect();

        let prev_globals = self.globals.clone();
        let mut last_value: Option<Value> = None;

        {
            let mut it = Interp {
                fns: info.fns,
                traits: info.traits,
                impls: info.impls,
                structs: concrete_structs,
                enums: concrete_enums,
                generic_structs: info.generic_structs,
                generic_enums: info.generic_enums,
                mono_structs: RefCell::new(HashMap::new()),
                mono_enums: RefCell::new(HashMap::new()),
                scopes: vec![prev_globals],
                depth: 0,
                ret_stack: Vec::new(),
                cli_args: Vec::new(),
                program: combined.clone(),
            };

            let last_idx = exec_stmts.len().saturating_sub(1);
            for (idx, s) in exec_stmts.iter().enumerate() {
                let res = if idx == last_idx {
                    match s {
                        Stmt::Expr { expr, .. } => it.eval_expected(expr, None).map(|v| {
                            if !matches!(v, Value::Unit) {
                                last_value = Some(v);
                            }
                        }),
                        _ => it.exec_stmt(s),
                    }
                } else {
                    it.exec_stmt(s)
                };
                match res {
                    Ok(()) => {}
                    Err(EvalErr::Error(e)) => return Err(e),
                    Err(EvalErr::Return(_)) => return Err("return outside of a function".into()),
                    Err(EvalErr::Break(lbl)) => return Err(loop_control_error("break", &lbl)),
                    Err(EvalErr::Continue(lbl)) => {
                        return Err(loop_control_error("continue", &lbl))
                    }
                }
            }
            self.globals = it.scopes.into_iter().next().unwrap_or_default();
        }

        self.decls = next_decls;
        Ok(last_value)
    }
}

