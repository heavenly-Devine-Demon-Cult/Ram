use super::*;

impl Cg {
    pub(crate) fn emit_call(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: &[Expr],
        line_no: usize,
        _expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        if self.generic_fns.contains_key(name) {
            return self.emit_generic_call(name, type_args, args, line_no);
        }
        if !type_args.is_empty() {
            return Err(format!(
                "{}: function `{}` is not generic and does not take type arguments",
                line_no,
                display_source_name(name)
            ));
        }
        if self.fns.contains_key(name) {
            let info = self.fns.get(name).unwrap().clone();
            return self.emit_direct_call(name, &info, args, line_no);
        }
        if let Some(info) = self.extern_fns.get(name).cloned() {
            return self.emit_extern_call(name, &info, args, line_no);
        }
        if let Some(var) = self.lookup_var(name) {
            let code = var.c_expr.unwrap_or_else(|| c_var(name));
            let fty = match var.ty {
                CType::Func(_, _) => var.ty,
                other => {
                    return Err(format!(
                        "{}: `{}` has type {} and is not callable",
                        line_no,
                        name,
                        other.name()
                    ))
                }
            };
            let params = match fty {
                CType::Func(ps, _) => ps,
                _ => unreachable!(),
            };
            if args.len() != params.len() {
                return Err(format!(
                    "{}: function value expects {} argument(s), got {}",
                    line_no,
                    params.len(),
                    args.len()
                ));
            }
            let mut acodes = Vec::with_capacity(args.len());
            for (a, pt) in args.iter().zip(params.iter()) {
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
            return self.emit_closure_invoke(&code, fty, acodes, line_no);
        }
        if let Some(canon) = builtins::canonical(name) {
            return self.emit_builtin(canon, args, line_no);
        }
        Err(format!("{}: undefined function `{}`", line_no, name))
    }

    pub(crate) fn emit_extern_call(
        &mut self,
        name: &str,
        info: &ExternFnInfo,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if args.len() != info.params.len() {
            return Err(format!(
                "{}: extern function `{}` expects {} argument(s), got {}",
                line_no,
                strip_module_prefixes(name),
                info.params.len(),
                args.len()
            ));
        }
        let mut codes = Vec::with_capacity(args.len());
        for (arg, (pname, pt)) in args.iter().zip(info.params.iter()) {
            if let CType::Func(cb_ps, cb_ret) = *pt {
                let Expr::Ident {
                    name: fn_name,
                    line: arg_line,
                } = arg
                else {
                    return Err(format!(
                        "{}: argument for callback parameter `{}` of extern function `{}` must name a top-level RAM function (capturing closures and computed function values are not supported at the C ABI boundary)",
                        line_no,
                        pname,
                        info.symbol
                    ));
                };
                let Some(finfo) = self.fns.get(fn_name).cloned() else {
                    if self.extern_fns.contains_key(fn_name) {
                        return Err(format!(
                            "{}: extern function `{}` cannot be used as a C callback",
                            arg_line,
                            strip_module_prefixes(fn_name)
                        ));
                    }
                    return Err(format!(
                        "{}: callback argument for parameter `{}` must be a top-level non-generic RAM function, found `{}`",
                        arg_line,
                        pname,
                        strip_module_prefixes(fn_name)
                    ));
                };
                let actual_params: Vec<CType> = finfo.params.iter().map(|(_, t)| *t).collect();
                if actual_params.as_slice() != cb_ps || finfo.ret != *cb_ret {
                    return Err(format!(
                        "{}: callback parameter `{}` of extern function `{}` expects fn({}) -> {}, but `{}` has type fn({}) -> {}",
                        line_no,
                        pname,
                        info.symbol,
                        cb_ps.iter().map(|t| t.name()).collect::<Vec<_>>().join(", "),
                        cb_ret.name(),
                        strip_module_prefixes(fn_name),
                        actual_params.iter().map(|t| t.name()).collect::<Vec<_>>().join(", "),
                        finfo.ret.name()
                    ));
                }
                let thunk = format!("ram_ffi_cb_{}", mangle(fn_name));
                if self.extern_callbacks.insert(fn_name.clone()) {
                    let plist = cb_ps
                        .iter()
                        .enumerate()
                        .map(|(i, t)| format!("{} a{}", t.c_name(), i))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let plist = if plist.is_empty() {
                        "void".to_string()
                    } else {
                        plist
                    };
                    let alist = (0..cb_ps.len())
                        .map(|i| format!("a{}", i))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let body = if *cb_ret == CType::Unit {
                        format!("{}({});", c_fn(fn_name), alist)
                    } else {
                        format!("return {}({});", c_fn(fn_name), alist)
                    };
                    self.pending_wrappers.push(format!(
                        "static {} {}({}) {{ {} }}",
                        cb_ret.c_name(),
                        thunk,
                        plist,
                        body
                    ));
                }
                codes.push(thunk);
                continue;
            }
            let (c, t) = self.emit_expr_expected(arg, Some(*pt))?;
            if t != *pt {
                return Err(format!(
                    "{}: argument of type {} passed to parameter `{}` of extern function `{}`, which expects {}",
                    line_no,
                    t.name(),
                    pname,
                    info.symbol,
                    pt.name()
                ));
            }
            codes.push(c);
        }
        let call = format!("{}({})", info.symbol, codes.join(", "));
        if info.ret == CType::Str {
            let tmp = self.fresh("ffi");
            let symbol = c_escape(&info.symbol);
            return Ok((
                format!("({{ const char* {tmp} = {call}; ram_ffi_str({tmp}, {symbol}); }})"),
                CType::Str,
            ));
        }
        Ok((call, info.ret))
    }

    pub(crate) fn emit_direct_call(
        &mut self,
        name: &str,
        info: &FnInfo,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if args.len() != info.params.len() {
            return Err(format!(
                "{}: function `{}` expects {} argument(s), got {}",
                line_no,
                name,
                info.params.len(),
                args.len()
            ));
        }
        let mut codes = Vec::new();
        for (a, (pname, pt)) in args.iter().zip(info.params.iter()) {
            let (c, t) = self.emit_expr_expected(a, Some(*pt))?;
            if t != *pt {
                return Err(format!(
                    "{}: argument of type {} passed to parameter `{}` of function `{}`, which expects {}",
                    line_no,
                    t.name(),
                    pname,
                    name,
                    pt.name()
                ));
            }
            codes.push(c);
        }
        if info.is_async {
            return self.emit_async_spawn(name, &info, &codes, line_no);
        }
        Ok((format!("{}({})", c_fn(name), codes.join(", ")), info.ret))
    }

    fn emit_async_spawn(
        &mut self,
        name: &str,
        info: &FnInfo,
        codes: &[String],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if info.ret != CType::Int
            || info.params.iter().any(|(_, t)| *t != CType::Int)
            || info.mutable_receiver
        {
            return Err(format!(
                "{}: async function `{}` must use only Int parameters and an Int result in stage 1",
                line_no,
                display_source_name(name)
            ));
        }
        let tag = mangle(name);
        let struct_name = format!("RamTaskArgs_{}", tag);
        let entry = format!("ram_task_entry_{}", tag);
        if self.task_wrappers.insert(name.to_string()) {
            let mut w = String::new();
            line(&mut w, 0, "typedef struct {");
            if codes.is_empty() {
                line(&mut w, 1, "int64_t _dummy;");
            }
            for i in 0..codes.len() {
                line(&mut w, 1, &format!("int64_t a{};", i));
            }
            line(&mut w, 0, &format!("}} {};", struct_name));
            line(
                &mut w,
                0,
                &format!("static int64_t {}(void* __raw) {{", entry),
            );
            line(
                &mut w,
                1,
                &format!("{}* __a = ({}*)__raw;", struct_name, struct_name),
            );
            let mut vars = Vec::new();
            for i in 0..codes.len() {
                let v = format!("__a{}", i);
                line(&mut w, 1, &format!("int64_t {} = __a->a{};", v, i));
                vars.push(v);
            }
            line(&mut w, 1, "ram_raw_free(__a);");
            line(
                &mut w,
                1,
                &format!("return {}({});", c_fn(name), vars.join(", ")),
            );
            line(&mut w, 0, "}");
            self.pending_wrappers.push(w);
        }
        let ptr = self.fresh("targs");
        let mut code = format!(
            "({{ {}* {} = ({}*)ram_raw_calloc(1, sizeof({})); ",
            struct_name, ptr, struct_name, struct_name
        );
        for (i, c) in codes.iter().enumerate() {
            code.push_str(&format!("{}->a{} = {}; ", ptr, i, c));
        }
        code.push_str(&format!("ram_task_spawn({}, {}); }})", entry, ptr));
        Ok((code, CType::Int))
    }

    pub(crate) fn emit_generic_call(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let f = match self.generic_fns.get(name) {
            Some(f) => f.clone(),
            None => {
                return Err(format!(
                    "{}: undefined generic function `{}`",
                    line_no, name
                ))
            }
        };
        if args.len() != f.params.len() {
            return Err(format!(
                "{}: function `{}` expects {} argument(s), got {}",
                line_no,
                name,
                f.params.len(),
                args.len()
            ));
        }
        let mut codes = Vec::new();
        let mut ctypes = Vec::new();
        for a in args {
            let (c, t) = self.emit_expr(a)?;
            codes.push(c);
            ctypes.push(t);
        }
        let mut map: HashMap<String, Type> = HashMap::new();
        if !type_args.is_empty() {
            if type_args.len() != f.type_params.len() {
                return Err(format!(
                    "{}: generic function `{}` expects {} type argument(s), got {}",
                    line_no,
                    display_source_name(name),
                    f.type_params.len(),
                    type_args.len()
                ));
            }
            for (tp, t) in f.type_params.iter().zip(type_args.iter()) {
                let mut resolved = self.resolve_ast_type(t)?;
                if let Type::Struct(key) = &resolved {
                    if let Some(orig) = self.origins.get(key) {
                        resolved = orig.clone();
                    }
                }
                map.insert(tp.clone(), resolved);
            }
        }
        for (p, ct) in f.params.iter().zip(ctypes.iter()) {
            let pt =
                p.ty.as_ref()
                    .expect("generic parameter annotation validated");
            let at = self.ctype_to_ast(*ct)?;
            let mut pt_resolved = pt.clone();
            if type_contains_associated(pt) {
                pt_resolved = subst_type(pt, &map);
                if let Ok(n) = normalize_assoc_type(&pt_resolved, &self.impls) {
                    pt_resolved = n;
                }
            }
            unify_type(&pt_resolved, &at, &mut map).map_err(|e| {
                format!(
                    "{}: argument of type {} passed to parameter `{}` of function `{}`: {}",
                    line_no,
                    ct.name(),
                    p.name,
                    name,
                    e
                )
            })?;
        }
        let missing: Vec<String> = f
            .type_params
            .iter()
            .filter(|tp| !map.contains_key(*tp))
            .map(|tp| format!("`{}`", tp))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "{}: cannot infer type parameter(s) {} for function `{}`; use a parameter whose type mentions them",
                line_no,
                missing.join(", "),
                name
            ));
        }
        for (param, refs) in &f.bounds {
            if let Some(concrete_ty) = map.get(param) {
                for tr in refs {
                    let tr = subst_trait_ref(tr, &map);
                    if !self.type_implements_cg(concrete_ty, &tr, 0) {
                        return Err(format!(
                            "{}: type {} does not implement trait `{}` required by type parameter `{}` of function `{}`",
                            line_no,
                            concrete_ty.display(),
                            tr.display(),
                            param,
                            display_source_name(name)
                        ));
                    }
                }
            }
        }
        let suffix: Vec<String> = f.type_params.iter().map(|tp| map[tp].display()).collect();
        let key = format!("{}#{}", name, suffix.join("_"));
        if !self.generated_instances.contains(&key) {
            let preferred = prefer_bound_method_calls(&f, &self.traits);
            let concrete = subst_fn_def(&preferred, &map);
            let concrete = normalize_assoc_fn(&concrete, &self.impls)?;
            let mut params = Vec::new();
            for (pi, p) in concrete.params.iter().enumerate() {
                let t = match &p.ty {
                    Some(t) => self.ctype_of(t)?,
                    None => unreachable!(),
                };
                params.push((cg_param_name(p, pi), t));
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
                    mutable_receiver: false,
                    is_async: false,
                },
            );
            self.pending_instances.push((key.clone(), concrete));
        }
        let ret = self.fns[&key].ret;
        Ok((format!("{}({})", c_fn(&key), codes.join(", ")), ret))
    }

    /// Resolve the first argument of `push`/`pop` to a mutable array variable.
    pub(crate) fn mutable_array_var(
        &self,
        arg: &Expr,
        builtin: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let var_name = match arg {
            Expr::Ident { name, .. } => name.clone(),
            _ => {
                return Err(format!(
                    "{}: argument to `{}` must be a mutable array variable",
                    line_no, builtin
                ))
            }
        };
        let var = self
            .lookup_var(&var_name)
            .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, var_name))?;
        if !var.mutable {
            return Err(format!(
                "{}: `{}` needs a mutable array variable (declare it with `let mut`/`cara`)",
                line_no, builtin
            ));
        }
        let elem = var.ty.elem().ok_or_else(|| {
            format!(
                "{}: `{}` expects an array, found {}",
                line_no,
                builtin,
                var.ty.name()
            )
        })?;
        Ok((var_name, elem))
    }

    /// Resolve the first argument of `map_set`/`map_remove`/`map_clear` to a
    /// mutable Map variable and return its value type.
    pub(crate) fn mutable_map_var(
        &self,
        arg: &Expr,
        builtin: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let var_name = match arg {
            Expr::Ident { name, .. } => name.clone(),
            _ => {
                return Err(format!(
                    "{}: argument to `{}` must be a mutable Map variable",
                    line_no, builtin
                ))
            }
        };
        let var = self
            .lookup_var(&var_name)
            .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, var_name))?;
        if !var.mutable {
            return Err(format!(
                "{}: `{}` needs a mutable Map variable (declare it with `let mut`/`cara`)",
                line_no, builtin
            ));
        }
        let inner = match var.ty {
            CType::Map(inner) => *inner,
            other => {
                return Err(format!(
                    "{}: `{}` expects a Map, found {}",
                    line_no,
                    builtin,
                    other.name()
                ))
            }
        };
        Ok((var_name, inner))
    }

    pub(crate) fn emit_builtin(
        &mut self,
        canon: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if let Some(result) = self.emit_stdlib_builtin(canon, args, line_no)? {
            return Ok(result);
        }
        match canon {
            "range" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `range`/`shreni` expects 2 arguments (start, end), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (ec, et) = self.emit_expr(&args[1])?;
                if st != CType::Int || et != CType::Int {
                    return Err(format!(
                        "{}: `range`/`shreni` bounds must be Int, found {} and {}",
                        line_no,
                        st.name(),
                        et.name()
                    ));
                }
                Ok((
                    format!("ram_iter_range({}, {})", sc, ec),
                    CType::Iter(Box::leak(Box::new(CType::Int))),
                ))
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
                    return Err(format!(
                        "{}: `{}` expects {} arguments, got {}",
                        line_no,
                        label,
                        need,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let elem = at.elem().ok_or_else(|| {
                    format!(
                        "{}: `{}` expects an array as its first argument, found {}",
                        line_no,
                        label,
                        at.name()
                    )
                })?;
                if canon == "sort_by" {
                    let expected = func_ct(vec![elem, elem], CType::Int);
                    let (fc, ft) = self.emit_expr(&args[1])?;
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("ssrc");
                    let fvar = self.fresh("sfn");
                    let out = self.fresh("sout");
                    let buf = self.fresh("sbuf");
                    let n = self.fresh("sn");
                    let w = self.fresh("sw");
                    let left = self.fresh("sl");
                    let mid = self.fresh("sm");
                    let right = self.fresh("sr");
                    let i = self.fresh("si");
                    let j = self.fresh("sj");
                    let dst = self.fresh("sd");
                    let av = self.fresh("sav");
                    let k = self.fresh("sk");
                    let tmp = self.fresh("stmp");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; int64_t {n} = {src}->len; RamArr* {out} = ram_arr_new({n}); for (int64_t {k} = 0; {k} < {n}; {k}++) {{ ram_arr_push({out}, {src}->data[{k}]); }} if ({n} > 1) {{ RamArr* {buf} = ram_arr_new({n}); {buf}->len = {n}; for (int64_t {w} = 1; {w} < {n}; {w} *= 2) {{ for (int64_t {left} = 0; {left} < {n}; {left} += {w} * 2) {{ int64_t {mid} = {left} + {w}; if ({mid} > {n}) {mid} = {n}; int64_t {right} = {left} + {w} * 2; if ({right} > {n}) {right} = {n}; int64_t {i} = {left}, {j} = {mid}, {dst} = {left}; while ({i} < {mid} && {j} < {right}) {{ uint64_t {av}[2]; {av}[0] = {out}->data[{i}]; {av}[1] = {out}->data[{j}]; if ((int64_t)ram_closure_call({fvar}, 2, {av}) <= 0) {{ {buf}->data[{dst}++] = {out}->data[{i}++]; }} else {{ {buf}->data[{dst}++] = {out}->data[{j}++]; }} }} while ({i} < {mid}) {{ {buf}->data[{dst}++] = {out}->data[{i}++]; }} while ({j} < {right}) {{ {buf}->data[{dst}++] = {out}->data[{j}++]; }} }} RamArr* {tmp} = {out}; {out} = {buf}; {buf} = {tmp}; }} }} {out}; }})"
                    );
                    return Ok((code, at));
                }
                if canon == "reduce" {
                    let (ic, it) = self.emit_expr(&args[1])?;
                    if it == CType::Unit {
                        return Err(format!(
                            "{}: `{}` initial value cannot be Unit",
                            line_no, label
                        ));
                    }
                    let expected = func_ct(vec![it, elem], it);
                    let (fc, ft) = self.emit_expr(&args[2])?;
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("rsrc");
                    let fvar = self.fresh("rfn");
                    let acc = self.fresh("racc");
                    let i = self.fresh("ri");
                    let av = self.fresh("rav");
                    let rv = self.fresh("rrv");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; {} {acc} = {ic}; RamClosure* {fvar} = {fc}; for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[2]; {av}[0] = {}; {av}[1] = {src}->data[{i}]; uint64_t {rv} = ram_closure_call({fvar}, 2, {av}); {acc} = {}; }} {acc}; }})",
                        it.c_name(),
                        store_u64(it, &acc),
                        decode_u64(it, &rv)
                    );
                    return Ok((code, it));
                }
                let (fc, ft) = self.emit_expr(&args[1])?;
                if canon == "any" || canon == "all" || canon == "find" {
                    let expected = func_ct(vec![elem], CType::Bool);
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("psrc");
                    let fvar = self.fresh("pfn");
                    let i = self.fresh("pi");
                    let av = self.fresh("pav");
                    let ans = self.fresh("pans");
                    if canon == "find" {
                        let et = self.builtin_enum_ct("Option", &[elem]);
                        let etn = et.c_name();
                        let otmp = self.fresh("popt");
                        let found =
                            store_u64(elem, &decode_u64(elem, &format!("{}->data[{}]", src, i)));
                        let code = format!(
                            "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; {etn} {otmp} = {{0}}; {otmp}.tag = 1; for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; if (ram_closure_call({fvar}, 1, {av})) {{ {otmp}.tag = 0; {otmp}.p0 = {found}; break; }} }} {otmp}; }})"
                        );
                        return Ok((code, et));
                    }
                    let code = if canon == "any" {
                        format!(
                            "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; bool {ans} = false; for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; if (ram_closure_call({fvar}, 1, {av})) {{ {ans} = true; break; }} }} {ans}; }})"
                        )
                    } else {
                        format!(
                            "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; bool {ans} = true; for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; if (!ram_closure_call({fvar}, 1, {av})) {{ {ans} = false; break; }} }} {ans}; }})"
                        )
                    };
                    return Ok((code, CType::Bool));
                }
                if canon == "flat_map" {
                    let (fps, fret) = match ft {
                        CType::Func(ps, r) => (ps, *r),
                        other => {
                            return Err(format!(
                                "{}: `{}` expects a callback returning an array, found {}",
                                line_no,
                                label,
                                other.name()
                            ))
                        }
                    };
                    if fps.len() != 1 || fps[0] != elem {
                        return Err(format!(
                            "{}: `{}` expects a callback of type fn({}) -> [..], found {}",
                            line_no,
                            label,
                            elem.name(),
                            ft.name()
                        ));
                    }
                    let Some(inner) = fret.elem() else {
                        return Err(format!(
                            "{}: `{}` callback must return an array, found {}",
                            line_no,
                            label,
                            fret.name()
                        ));
                    };
                    let Some(out_ct) = CType::from_elem(inner) else {
                        return Err(format!(
                            "{}: `{}` callback return element type {} cannot be stored in an array",
                            line_no,
                            label,
                            inner.name()
                        ));
                    };
                    let src = self.fresh("flsrc");
                    let fvar = self.fresh("flfn");
                    let out = self.fresh("flout");
                    let i = self.fresh("fli");
                    let j = self.fresh("flj");
                    let av = self.fresh("flav");
                    let sub = self.fresh("flsub");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; RamArr* {out} = ram_arr_new({src}->len); for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; RamArr* {sub} = (RamArr*)(uintptr_t)ram_closure_call({fvar}, 1, {av}); for (int64_t {j} = 0; {j} < {sub}->len; {j}++) ram_arr_push({out}, {sub}->data[{j}]); }} {out}; }})"
                    );
                    return Ok((code, out_ct));
                }
                if canon == "filter" {
                    let expected = func_ct(vec![elem], CType::Bool);
                    if ft != expected {
                        return Err(format!(
                            "{}: `{}` expects a callback of type {}, found {}",
                            line_no,
                            label,
                            expected.name(),
                            ft.name()
                        ));
                    }
                    let src = self.fresh("fsrc");
                    let fvar = self.fresh("ffn");
                    let out = self.fresh("fout");
                    let i = self.fresh("fi");
                    let av = self.fresh("fav");
                    let code = format!(
                        "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; RamArr* {out} = ram_arr_new({src}->len); for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; if (ram_closure_call({fvar}, 1, {av})) ram_arr_push({out}, {av}[0]); }} {out}; }})"
                    );
                    return Ok((code, at));
                }
                let (fps, fret) = match ft {
                    CType::Func(ps, r) => (ps, *r),
                    other => {
                        return Err(format!(
                            "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                            line_no,
                            label,
                            elem.name(),
                            other.name()
                        ))
                    }
                };
                if fps.len() != 1 || fps[0] != elem {
                    return Err(format!(
                        "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                        line_no,
                        label,
                        elem.name(),
                        ft.name()
                    ));
                }
                if fret == CType::Unit {
                    return Err(format!(
                        "{}: `{}` callback cannot return Unit",
                        line_no, label
                    ));
                }
                let out_ty = CType::from_elem(fret).ok_or_else(|| {
                    format!(
                        "{}: `{}` callback return type {} cannot be stored in an array",
                        line_no,
                        label,
                        fret.name()
                    )
                })?;
                let src = self.fresh("msrc");
                let fvar = self.fresh("mfn");
                let out = self.fresh("mout");
                let i = self.fresh("mi");
                let av = self.fresh("mav");
                let code = format!(
                    "({{ RamArr* {src} = {ac}; RamClosure* {fvar} = {fc}; RamArr* {out} = ram_arr_new({src}->len); for (int64_t {i} = 0; {i} < {src}->len; {i}++) {{ uint64_t {av}[1]; {av}[0] = {src}->data[{i}]; ram_arr_push({out}, ram_closure_call({fvar}, 1, {av})); }} {out}; }})"
                );
                Ok((code, out_ty))
            }
            "print" | "println" => {
                let mut s = String::from("({ ");
                for a in args {
                    let (c, t) = self.emit_expr(a)?;
                    let pc = self.print_code(t, &c);
                    s.push_str(&pc);
                    s.push(' ');
                }
                if canon == "println" {
                    s.push_str("printf(\"\\n\"); ");
                }
                s.push_str("(void)0; })");
                Ok((s, CType::Unit))
            }
            "len" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `len`/`maap` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t == CType::Str {
                    Ok((format!("ram_str_len({})", c), CType::Int))
                } else if t.elem().is_some() {
                    let tmp = self.fresh("len");
                    Ok((
                        format!("({{ RamArr* {} = {}; (int64_t)({}->len); }})", tmp, c, tmp),
                        CType::Int,
                    ))
                } else if let CType::Map(_) = t {
                    let tmp = self.fresh("len");
                    Ok((
                        format!("({{ RamMap* {} = {}; (int64_t)({}->len); }})", tmp, c, tmp),
                        CType::Int,
                    ))
                } else {
                    Err(format!(
                        "{}: `len`/`maap` expects a Str/vakya, an array or a Map, found {}",
                        line_no,
                        t.name()
                    ))
                }
            }
            "abs" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `abs`/`shuddha` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                match t {
                    CType::Int | CType::Float => {
                        let tmp = self.fresh("abs");
                        Ok((
                            format!(
                                "({{ {} {} = {}; {} < 0 ? -{} : {}; }})",
                                t.c_name(),
                                tmp,
                                c,
                                tmp,
                                tmp,
                                tmp
                            ),
                            t,
                        ))
                    }
                    other => Err(format!(
                        "{}: `abs`/`shuddha` expects a number, found {}",
                        line_no,
                        other.name()
                    )),
                }
            }
            "sqrt" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `sqrt`/`vargamula` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                match t {
                    CType::Int | CType::Float => {
                        Ok((format!("sqrt((double)({}))", c), CType::Float))
                    }
                    other => Err(format!(
                        "{}: `sqrt`/`vargamula` expects a number, found {}",
                        line_no,
                        other.name()
                    )),
                }
            }
            "push" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `push`/`yojay` expects 2 arguments (array, value), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var_name, elem) = self.mutable_array_var(&args[0], "push/yojay", line_no)?;
                let (vc, vt) = self.emit_expr(&args[1])?;
                if vt != elem {
                    return Err(format!(
                        "{}: cannot push {} into array of {}",
                        line_no,
                        vt.name(),
                        elem.name()
                    ));
                }
                let atmp = self.fresh("arr");
                let vtmp = self.fresh("val");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; {} {} = {}; ram_arr_push({}, {}); (void)0; }})",
                        atmp,
                        c_var(&var_name),
                        elem.c_name(),
                        vtmp,
                        vc,
                        atmp,
                        store_u64(elem, &vtmp)
                    ),
                    CType::Unit,
                ))
            }
            "pop" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `pop`/`apanay` expects 1 argument (array), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var_name, elem) = self.mutable_array_var(&args[0], "pop/apanay", line_no)?;
                let atmp = self.fresh("arr");
                let vtmp = self.fresh("val");
                let popped = format!("ram_arr_pop({})", atmp);
                let convert = decode_u64(elem, &popped);
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; {} {} = {}; {}; }})",
                        atmp,
                        c_var(&var_name),
                        elem.c_name(),
                        vtmp,
                        convert,
                        vtmp
                    ),
                    elem,
                ))
            }
            "args" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `args`/`yukti` expects 0 arguments, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let atmp = self.fresh("args");
                let itmp = self.fresh("ai");
                let raw = format!("ram_argv[{}]", itmp);
                let stored = store_u64(CType::Str, &raw);
                Ok((
                    format!(
                        "({{ RamArr* {} = ram_arr_new((int64_t)(ram_argc - 1)); for (int64_t {} = 1; {} < (int64_t)ram_argc; {}++) {{ ram_arr_push({}, {}); }} {}; }})",
                        atmp, itmp, itmp, itmp, atmp, stored, atmp
                    ),
                    CType::ArrStr,
                ))
            }
            "read_line" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `read_line`/`patha_pankti` expects 0 arguments, got {}",
                        line_no,
                        args.len()
                    ));
                }
                Ok(("ram_read_line()".to_string(), CType::Str))
            }
            "read_file" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `read_file`/`patha_patra` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `read_file`/`patha_patra` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_read_file({})", c), CType::Str))
            }
            "write_file" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `write_file`/`likh_patra` expects 2 arguments (path, text), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (pc, pt) = self.emit_expr(&args[0])?;
                let (tc, tt) = self.emit_expr(&args[1])?;
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `write_file`/`likh_patra` expects a Str path, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                if tt != CType::Str {
                    return Err(format!(
                        "{}: `write_file`/`likh_patra` expects Str text, found {}",
                        line_no,
                        tt.name()
                    ));
                }
                let ptmp = self.fresh("p");
                let ttmp = self.fresh("t");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_write_file({}, {}); (void)0; }})",
                        ptmp, pc, ttmp, tc, ptmp, ttmp
                    ),
                    CType::Unit,
                ))
            }
            "to_str" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `to_str`/`vakya_kuru` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                match t {
                    CType::Int => Ok((format!("ram_i2s({})", c), CType::Str)),
                    CType::Float => Ok((format!("ram_d2s({})", c), CType::Str)),
                    CType::Str => Ok((c, CType::Str)),
                    CType::Bool => {
                        let tmp = self.fresh("b");
                        Ok((
                            format!(
                                "({{ bool {} = {}; {} ? \"true\" : \"false\"; }})",
                                tmp, c, tmp
                            ),
                            CType::Str,
                        ))
                    }
                    other => Err(format!(
                        "{}: `to_str`/`vakya_kuru` expects Int, Float, Bool or Str, found {}",
                        line_no,
                        other.name()
                    )),
                }
            }
            "to_int" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `to_int`/`purnanka_kuru` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `to_int`/`purnanka_kuru` expects a Str, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_s2i({})", c), CType::Int))
            }
            "to_float" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `to_float`/`dashamsha_kuru` expects 1 argument, got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `to_float`/`dashamsha_kuru` expects a Str, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_s2f({})", c), CType::Float))
            }
            "assert" | "assert_eq" => {
                let is_eq = canon == "assert_eq";
                let label = if is_eq {
                    "`assert_eq`/`samata_pariksha`"
                } else {
                    "`assert`/`pratijna`"
                };
                let min_args = if is_eq { 2 } else { 1 };
                if args.len() < min_args || args.len() > min_args + 1 {
                    return Err(format!(
                        "{}: {} expects {} or {} arguments, got {}",
                        line_no,
                        label,
                        min_args,
                        min_args + 1,
                        args.len()
                    ));
                }
                let msg_code = if args.len() == min_args + 1 {
                    let (mc, mt) = self.emit_expr(&args[min_args])?;
                    if mt != CType::Str {
                        return Err(format!(
                            "{}: {} failure message must be Str, found {}",
                            line_no,
                            label,
                            mt.name()
                        ));
                    }
                    let mtmp = self.fresh("amsg");
                    Some((mtmp.clone(), format!("const char* {} = {};", mtmp, mc)))
                } else {
                    None
                };
                if !is_eq {
                    let (cc, ct) = self.emit_expr(&args[0])?;
                    if ct != CType::Bool {
                        return Err(format!(
                            "{}: {} expects Bool, found {}",
                            line_no,
                            label,
                            ct.name()
                        ));
                    }
                    let ctmp = self.fresh("acond");
                    let mtmp = msg_code.as_ref().map(|(n, _)| n.clone());
                    let msg_setup = msg_code
                        .as_ref()
                        .map(|(_, setup)| setup.clone())
                        .unwrap_or_default();
                    let fail = if let Some(m) = mtmp {
                        format!(
                            "fprintf(stderr, \"assertion failed at line {line_no}: %s\\n\", {m});",
                        )
                    } else {
                        format!("fprintf(stderr, \"assertion failed at line {line_no}\\n\");")
                    };
                    return Ok((
                        format!(
                            "({{ bool {ctmp} = {cc}; {msg_setup} if (!{ctmp}) {{ {fail} fflush(stderr); exit(1); }} (void)0; }})"
                        ),
                        CType::Unit,
                    ));
                }
                let (lc, lt) = self.emit_expr(&args[0])?;
                let (rc, rt) = self.emit_expr(&args[1])?;
                if lt != rt {
                    return Err(format!(
                        "{}: {} arguments must have the same type, found {} and {}",
                        line_no,
                        label,
                        lt.name(),
                        rt.name()
                    ));
                }
                let ltmp = self.fresh("aleft");
                let rtmp = self.fresh("aright");
                let (eq_code, eq_ty) = self.binop_code(BinOp::Eq, lt, &ltmp, rt, &rtmp, line_no)?;
                if eq_ty != CType::Bool {
                    return Err(format!(
                        "{}: {} equality comparison did not produce Bool",
                        line_no, label
                    ));
                }
                let eqtmp = self.fresh("aeq");
                let lprint = self.print_code(lt, &ltmp);
                let rprint = self.print_code(rt, &rtmp);
                let mtmp = msg_code.as_ref().map(|(n, _)| n.clone());
                let msg_setup = msg_code
                    .as_ref()
                    .map(|(_, setup)| setup.clone())
                    .unwrap_or_default();
                let fail = if let Some(m) = mtmp {
                    format!("fprintf(stderr, \"assertion failed at line {line_no}: %s\\n\", {m});",)
                } else {
                    format!(
                        "fprintf(stderr, \"assertion failed at line {line_no}: values are not equal\\n\");"
                    )
                };
                return Ok((
                    format!(
                        "({{ {} {} = {}; {} {} = {}; {msg_setup} bool {eqtmp} = {}; if (!{eqtmp}) {{ {fail} printf(\"  left:  \"); {} printf(\"\\n  right: \"); {} printf(\"\\n\"); fflush(stdout); fflush(stderr); exit(1); }} (void)0; }})",
                        lt.c_name(),
                        ltmp,
                        lc,
                        rt.c_name(),
                        rtmp,
                        rc,
                        eq_code,
                        lprint,
                        rprint
                    ),
                    CType::Unit,
                ));
            }
            "exit" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `exit`/`nirgama` expects 1 argument (code), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Int {
                    return Err(format!(
                        "{}: `exit`/`nirgama` expects an Int code, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("code");
                Ok((
                    format!(
                        "({{ int64_t {} = {}; exit((int){}); (void)0; }})",
                        tmp, c, tmp
                    ),
                    CType::Unit,
                ))
            }
            "split" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `split`/`vibhaj` expects 2 arguments (string, separator), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (pc, pt) = self.emit_expr(&args[1])?;
                if st != CType::Str {
                    return Err(format!(
                        "{}: `split`/`vibhaj` expects a Str, found {}",
                        line_no,
                        st.name()
                    ));
                }
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `split`/`vibhaj` expects a Str separator, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                let stmp = self.fresh("s");
                let septmp = self.fresh("sep");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_str_split({}, {}); }})",
                        stmp, sc, septmp, pc, stmp, septmp
                    ),
                    CType::ArrStr,
                ))
            }
            "join" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects 2 arguments (array of Str, separator), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (sc, st) = self.emit_expr(&args[1])?;
                if at != CType::ArrStr {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects an array of Str, found {}",
                        line_no,
                        at.name()
                    ));
                }
                if st != CType::Str {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects a Str separator, found {}",
                        line_no,
                        st.name()
                    ));
                }
                let atmp = self.fresh("arr");
                let septmp = self.fresh("sep");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; const char* {} = {}; ram_str_join({}, {}); }})",
                        atmp, ac, septmp, sc, atmp, septmp
                    ),
                    CType::Str,
                ))
            }
            "trim" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `trim`/`shodhay` expects 1 argument (string), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `trim`/`shodhay` expects a Str, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_str_trim({})", c), CType::Str))
            }
            "trim_start" | "trim_end" => {
                let (label, helper) = if canon == "trim_start" {
                    ("`trim_start`/`adi_shodhay`", "ram_str_trim_start")
                } else {
                    ("`trim_end`/`anta_shodhay`", "ram_str_trim_end")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                Ok((format!("{}({})", helper, c), CType::Str))
            }
            "repeat" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `repeat`/`punaravritti` expects 2 arguments (string, count), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (nc, nt) = self.emit_expr(&args[1])?;
                if st != CType::Str {
                    return Err(format!(
                        "{}: `repeat`/`punaravritti` expects a Str, found {}",
                        line_no,
                        st.name()
                    ));
                }
                if nt != CType::Int {
                    return Err(format!(
                        "{}: `repeat`/`punaravritti` expects an Int count, found {}",
                        line_no,
                        nt.name()
                    ));
                }
                let stmp = self.fresh("s");
                let ntmp = self.fresh("n");
                Ok((
                    format!(
                        "({{ const char* {} = {}; int64_t {} = {}; ram_str_repeat({}, {}); }})",
                        stmp, sc, ntmp, nc, stmp, ntmp
                    ),
                    CType::Str,
                ))
            }
            "contains" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `contains`/`antargata` expects 2 arguments (string and substring, or array and element), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if at == CType::Str {
                    if bt != CType::Str {
                        return Err(format!(
                            "{}: `contains`/`antargata` expects Str arguments, found {}",
                            line_no,
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; const char* {} = {}; ram_str_contains({}, {}); }})",
                            atmp, ac, btmp, bc, atmp, btmp
                        ),
                        CType::Bool,
                    ));
                }
                if let Some(elem) = at.elem() {
                    if bt != elem {
                        return Err(format!(
                            "{}: `contains`/`antargata` expects an element of type {} for this array, found {}",
                            line_no,
                            elem.name(),
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    let itmp = self.fresh("i");
                    let idx = self.fresh("idx");
                    let vtmp = self.fresh("v");
                    let load = load_from(elem, &atmp, &itmp);
                    let cmp = self.eq_code(elem, &vtmp, &btmp);
                    let search = format!(
                        "({{ RamArr* {atmp} = {ac}; {} {btmp} = {bc}; int64_t {idx} = -1; for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if ({cmp}) {{ {idx} = {itmp}; break; }} }} {idx}; }})",
                        elem.c_name(),
                        elem.c_name(),
                        load
                    );
                    return Ok((format!("(({}) >= 0)", search), CType::Bool));
                }
                Err(format!(
                    "{}: `contains`/`antargata` expects a Str or an array as its first argument, found {}",
                    line_no,
                    at.name()
                ))
            }
            "replace" => {
                if args.len() != 3 {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects 3 arguments (string, old, new), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
                let (oc, ot) = self.emit_expr(&args[1])?;
                let (nc, nt) = self.emit_expr(&args[2])?;
                if st != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a Str, found {}",
                        line_no,
                        st.name()
                    ));
                }
                if ot != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a Str to replace, found {}",
                        line_no,
                        ot.name()
                    ));
                }
                if nt != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a replacement Str, found {}",
                        line_no,
                        nt.name()
                    ));
                }
                let stmp = self.fresh("s");
                let otmp = self.fresh("old");
                let ntmp = self.fresh("neu");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; const char* {} = {}; ram_str_replace({}, {}, {}); }})",
                        stmp, sc, otmp, oc, ntmp, nc, stmp, otmp, ntmp
                    ),
                    CType::Str,
                ))
            }
            "index_of" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `index_of`/`suchi` expects 2 arguments (string and substring, or array and element), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if at == CType::Str {
                    if bt != CType::Str {
                        return Err(format!(
                            "{}: `index_of`/`suchi` expects Str arguments, found {}",
                            line_no,
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; const char* {} = {}; ram_str_index_of({}, {}); }})",
                            atmp, ac, btmp, bc, atmp, btmp
                        ),
                        CType::Int,
                    ));
                }
                if let Some(elem) = at.elem() {
                    if bt != elem {
                        return Err(format!(
                            "{}: `index_of`/`suchi` expects an element of type {} for this array, found {}",
                            line_no,
                            elem.name(),
                            bt.name()
                        ));
                    }
                    let atmp = self.fresh("a");
                    let btmp = self.fresh("b");
                    let itmp = self.fresh("i");
                    let idx = self.fresh("idx");
                    let vtmp = self.fresh("v");
                    let load = load_from(elem, &atmp, &itmp);
                    let cmp = self.eq_code(elem, &vtmp, &btmp);
                    let search = format!(
                        "({{ RamArr* {atmp} = {ac}; {} {btmp} = {bc}; int64_t {idx} = -1; for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if ({cmp}) {{ {idx} = {itmp}; break; }} }} {idx}; }})",
                        elem.c_name(),
                        elem.c_name(),
                        load
                    );
                    return Ok((search, CType::Int));
                }
                Err(format!(
                    "{}: `index_of`/`suchi` expects a Str or an array as its first argument, found {}",
                    line_no,
                    at.name()
                ))
            }
            "fmt" => {
                if args.is_empty() {
                    return Err(format!(
                        "{}: `fmt`/`samskara` expects at least 1 argument (template), got 0",
                        line_no
                    ));
                }
                let (tc, tt) = self.emit_expr(&args[0])?;
                if tt != CType::Str {
                    return Err(format!(
                        "{}: `fmt`/`samskara` expects a Str template, found {}",
                        line_no,
                        tt.name()
                    ));
                }
                let ttmp = self.fresh("tmpl");
                let mut setup = format!("const char* {} = {}; ", ttmp, tc);
                let mut names = Vec::new();
                for a in &args[1..] {
                    let (c, t) = self.emit_expr(a)?;
                    let p = self.fresh("fp");
                    match t {
                        CType::Int => {
                            setup.push_str(&format!("const char* {} = ram_i2s({}); ", p, c))
                        }
                        CType::Float => {
                            setup.push_str(&format!("const char* {} = ram_d2s({}); ", p, c))
                        }
                        CType::Str => setup.push_str(&format!("const char* {} = {}; ", p, c)),
                        CType::Bool => {
                            let bt = self.fresh("fb");
                            setup.push_str(&format!(
                                "bool {} = {}; const char* {} = {} ? \"true\" : \"false\"; ",
                                bt, c, p, bt
                            ));
                        }
                        other => {
                            return Err(format!(
                            "{}: `fmt`/`samskara` expects Int, Float, Bool or Str values, found {}",
                            line_no,
                            other.name()
                        ))
                        }
                    }
                    names.push(p);
                }
                let n = names.len();
                let parts_expr = if n == 0 {
                    "(const char**)0".to_string()
                } else {
                    format!("(const char*[]){{{}}}", names.join(", "))
                };
                Ok((
                    format!("({{ {}ram_fmt({}, {}, {}); }})", setup, ttmp, n, parts_expr),
                    CType::Str,
                ))
            }
            "starts_with" | "ends_with" => {
                let (label, helper) = if canon == "starts_with" {
                    ("`starts_with`/`purvapada`", "ram_str_starts_with")
                } else {
                    ("`ends_with`/`uttarapada`", "ram_str_ends_with")
                };
                if args.len() != 2 {
                    return Err(format!(
                        "{}: {} expects 2 arguments (string, {}), got {}",
                        line_no,
                        label,
                        if canon == "starts_with" {
                            "prefix"
                        } else {
                            "suffix"
                        },
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if at != CType::Str {
                    return Err(format!(
                        "{}: {} expects Str arguments, found {}",
                        line_no,
                        label,
                        at.name()
                    ));
                }
                if bt != CType::Str {
                    return Err(format!(
                        "{}: {} expects Str arguments, found {}",
                        line_no,
                        label,
                        bt.name()
                    ));
                }
                let atmp = self.fresh("a");
                let btmp = self.fresh("b");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; {}({}, {}); }})",
                        atmp, ac, btmp, bc, helper, atmp, btmp
                    ),
                    CType::Bool,
                ))
            }
            "file_exists" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `file_exists`/`patra_asti` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `file_exists`/`patra_asti` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let p = self.fresh("p");
                Ok((
                    format!("({{ const char* {} = {}; ram_file_exists({}); }})", p, c, p),
                    CType::Bool,
                ))
            }
            "append_file" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `append_file`/`sanyojay_patra` expects 2 arguments (path, text), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (pc, pt) = self.emit_expr(&args[0])?;
                let (tc, tt) = self.emit_expr(&args[1])?;
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `append_file`/`sanyojay_patra` expects a Str path, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                if tt != CType::Str {
                    return Err(format!(
                        "{}: `append_file`/`sanyojay_patra` expects Str text, found {}",
                        line_no,
                        tt.name()
                    ));
                }
                let ptmp = self.fresh("p");
                let ttmp = self.fresh("t");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_append_file({}, {}); (void)0; }})",
                        ptmp, pc, ttmp, tc, ptmp, ttmp
                    ),
                    CType::Unit,
                ))
            }
            "remove_file" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `remove_file`/`apanay_patra` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `remove_file`/`apanay_patra` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let p = self.fresh("p");
                Ok((
                    format!(
                        "({{ const char* {} = {}; ram_remove_file({}); (void)0; }})",
                        p, c, p
                    ),
                    CType::Unit,
                ))
            }
            "floor" | "ceil" | "round" => {
                let (label, helper) = match canon {
                    "floor" => ("`floor`/`bhumi`", "floor"),
                    "ceil" => ("`ceil`/`vitana`", "ceil"),
                    _ => ("`round`/`vritta`", "round"),
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (Float), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Float {
                    return Err(format!(
                        "{}: {} expects a Float, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("x");
                Ok((
                    format!(
                        "({{ double {} = {}; (int64_t){}({}); }})",
                        tmp, c, helper, tmp
                    ),
                    CType::Int,
                ))
            }
            "min" | "max" => {
                let (label, is_min) = if canon == "min" {
                    ("`min`/`nyunatama`", true)
                } else {
                    ("`max`/`adhikatama`", false)
                };
                if args.len() != 2 {
                    return Err(format!(
                        "{}: {} expects 2 arguments (Int or Float), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (ac, at) = self.emit_expr(&args[0])?;
                let (bc, bt) = self.emit_expr(&args[1])?;
                if !matches!(at, CType::Int | CType::Float) {
                    return Err(format!(
                        "{}: {} expects Int or Float values, found {}",
                        line_no,
                        label,
                        at.name()
                    ));
                }
                if !matches!(bt, CType::Int | CType::Float) {
                    return Err(format!(
                        "{}: {} expects Int or Float values, found {}",
                        line_no,
                        label,
                        bt.name()
                    ));
                }
                let atmp = self.fresh("a");
                let btmp = self.fresh("b");
                let cmp = if is_min { "<" } else { ">" };
                if at == CType::Int && bt == CType::Int {
                    Ok((
                        format!(
                            "({{ int64_t {} = {}; int64_t {} = {}; {} {} {} ? {} : {}; }})",
                            atmp, ac, btmp, bc, atmp, cmp, btmp, atmp, btmp
                        ),
                        CType::Int,
                    ))
                } else {
                    let conv_a = if at == CType::Int {
                        format!("(double)({})", ac)
                    } else {
                        ac
                    };
                    let conv_b = if bt == CType::Int {
                        format!("(double)({})", bc)
                    } else {
                        bc
                    };
                    Ok((
                        format!(
                            "({{ double {} = {}; double {} = {}; {} {} {} ? {} : {}; }})",
                            atmp, conv_a, btmp, conv_b, atmp, cmp, btmp, atmp, btmp
                        ),
                        CType::Float,
                    ))
                }
            }
            "sort" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `sort`/`kramay` expects 1 argument (array), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                let kind = match t {
                    CType::ArrInt => 0,
                    CType::ArrFloat => 1,
                    CType::ArrStr => 2,
                    CType::ArrBool
                    | CType::ArrStruct(_)
                    | CType::ArrEnum(_)
                    | CType::ArrNested(_) => {
                        return Err(format!(
                            "{}: `sort`/`kramay` expects an array of Int, Float or Str, found {}",
                            line_no,
                            t.name()
                        ))
                    }
                    other => {
                        return Err(format!(
                            "{}: `sort`/`kramay` expects an array, found {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let tmp = self.fresh("arr");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; ram_arr_sort({}, {}); }})",
                        tmp, c, tmp, kind
                    ),
                    t,
                ))
            }
            "reverse" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `reverse`/`viparyay` expects 1 argument (array), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if !matches!(
                    t,
                    CType::ArrInt
                        | CType::ArrFloat
                        | CType::ArrBool
                        | CType::ArrStr
                        | CType::ArrStruct(_)
                        | CType::ArrEnum(_)
                        | CType::ArrNested(_)
                ) {
                    return Err(format!(
                        "{}: `reverse`/`viparyay` expects an array, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("arr");
                Ok((
                    format!("({{ RamArr* {} = {}; ram_arr_reverse({}); }})", tmp, c, tmp),
                    t,
                ))
            }
            "try_to_int" | "try_to_float" => {
                let (label, is_int) = if canon == "try_to_int" {
                    ("`try_to_int`/`purnanka_pariksha`", true)
                } else {
                    ("`try_to_float`/`dashamsha_pariksha`", false)
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let (stmp, itype, helper, store_ty) = if is_int {
                    ("ti", CType::Int, "ram_try_s2i", CType::Int)
                } else {
                    ("tf", CType::Float, "ram_try_s2f", CType::Float)
                };
                let stmp = self.fresh(stmp);
                let vtmp = self.fresh("tval");
                let otmp = self.fresh("topt");
                let et = self.builtin_enum_ct("Option", &[itype]);
                let etn = et.c_name();
                let decl = if is_int { "int64_t" } else { "double" };
                let conv = if is_int { "int64_t" } else { "double" };
                let code = format!(
                    "({{ const char* {stmp} = {c}; {decl} {vtmp} = 0; {etn} {otmp} = {{0}}; if ({helper}({stmp}, &{vtmp})) {{ {otmp}.tag = 0; {otmp}.p0 = {}; }} else {{ {otmp}.tag = 1; }} {otmp}; }})",
                    store_u64(store_ty, &format!("({conv}){vtmp}")),
                    stmp = stmp, c = c, decl = decl, vtmp = vtmp, etn = etn, otmp = otmp, helper = helper
                );
                return Ok((code, et));
            }
            "codepoint" | "from_codepoint" => {
                if canon == "codepoint" {
                    if args.len() != 2 {
                        return Err(format!(
                            "{}: `codepoint`/`varnanka` expects 2 arguments (string, index), got {}",
                            line_no,
                            args.len()
                        ));
                    }
                    let (sc, st) = self.emit_expr(&args[0])?;
                    if st != CType::Str {
                        return Err(format!(
                            "{}: `codepoint`/`varnanka` expects a Str, found {}",
                            line_no,
                            st.name()
                        ));
                    }
                    let (ic, it) = self.emit_expr(&args[1])?;
                    if it != CType::Int {
                        return Err(format!(
                            "{}: `codepoint`/`varnanka` expects an Int index, found {}",
                            line_no,
                            it.name()
                        ));
                    }
                    let stmp = self.fresh("cps");
                    let itmp = self.fresh("cpi");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; int64_t {} = {}; ram_str_codepoint({}, {}); }})",
                            stmp, sc, itmp, ic, stmp, itmp
                        ),
                        CType::Int,
                    ));
                }
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `from_codepoint`/`varnanka_akshara` expects 1 argument (code point), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Int {
                    return Err(format!(
                        "{}: `from_codepoint`/`varnanka_akshara` expects an Int code point, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("cpv");
                return Ok((
                    format!(
                        "({{ int64_t {} = {}; ram_from_codepoint({}); }})",
                        tmp, c, tmp
                    ),
                    CType::Str,
                ));
            }
            "is_int" | "is_float" => {
                let (label, helper) = if canon == "is_int" {
                    ("`is_int`/`purnanka_asti`", "ram_is_i")
                } else {
                    ("`is_float`/`dashamsha_asti`", "ram_is_f")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("s");
                Ok((
                    format!("({{ const char* {} = {}; {}({}); }})", tmp, c, helper, tmp),
                    CType::Bool,
                ))
            }
            "read_all" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `read_all`/`patha_sarvam` expects 0 arguments, got {}",
                        line_no,
                        args.len()
                    ));
                }
                Ok(("ram_read_all()".to_string(), CType::Str))
            }
            "read_lines" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `read_lines`/`patha_panktayah` expects 1 argument (path), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: `read_lines`/`patha_panktayah` expects a Str path, found {}",
                        line_no,
                        t.name()
                    ));
                }
                let tmp = self.fresh("p");
                Ok((
                    format!(
                        "({{ const char* {} = {}; ram_read_lines({}); }})",
                        tmp, c, tmp
                    ),
                    CType::ArrStr,
                ))
            }
            "write_lines" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `write_lines`/`likh_panktayah` expects 2 arguments (path, lines), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (pc, pt) = self.emit_expr(&args[0])?;
                let (lc, lt) = self.emit_expr(&args[1])?;
                if pt != CType::Str {
                    return Err(format!(
                        "{}: `write_lines`/`likh_panktayah` expects a Str path, found {}",
                        line_no,
                        pt.name()
                    ));
                }
                if lt != CType::ArrStr {
                    return Err(format!(
                        "{}: `write_lines`/`likh_panktayah` expects a [Str] array of lines, found {}",
                        line_no,
                        lt.name()
                    ));
                }
                let ptmp = self.fresh("p");
                let ltmp = self.fresh("ls");
                Ok((
                    format!(
                        "({{ const char* {} = {}; RamArr* {} = {}; ram_write_lines({}, {}); (void)0; }})",
                        ptmp, pc, ltmp, lc, ptmp, ltmp
                    ),
                    CType::Unit,
                ))
            }
            "to_upper" | "to_lower" => {
                let (label, helper) = if canon == "to_upper" {
                    ("`to_upper`/`maha_akshara`", "ram_ascii_upper")
                } else {
                    ("`to_lower`/`laghu_akshara`", "ram_ascii_lower")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (string), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("s");
                Ok((
                    format!("({{ const char* {} = {}; {}({}); }})", tmp, c, helper, tmp),
                    CType::Str,
                ))
            }
            "env" | "env_exists" => {
                let (label, helper) = if canon == "env" {
                    ("`env`/`paryavarana`", "ram_env")
                } else {
                    ("`env_exists`/`paryavarana_asti`", "ram_env_exists")
                };
                if args.len() != 1 {
                    return Err(format!(
                        "{}: {} expects 1 argument (name), got {}",
                        line_no,
                        label,
                        args.len()
                    ));
                }
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str name, found {}",
                        line_no,
                        label,
                        t.name()
                    ));
                }
                let tmp = self.fresh("n");
                let ret = if canon == "env" {
                    CType::Str
                } else {
                    CType::Bool
                };
                Ok((
                    format!("({{ const char* {} = {}; {}({}); }})", tmp, c, helper, tmp),
                    ret,
                ))
            }
            "map_set" => {
                if args.len() != 3 {
                    return Err(format!(
                        "{}: `map_set` expects 3 arguments (map, key, value), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var, inner) = self.mutable_map_var(&args[0], "map_set", line_no)?;
                let (kc, kt) = self.emit_expr(&args[1])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `map_set` key must be Str, found {}",
                        line_no,
                        kt.name()
                    ));
                }
                let (vc, vt) = self.emit_expr_expected(&args[2], Some(inner))?;
                if vt != inner {
                    return Err(format!(
                        "{}: `map_set` expects a value of type {}, found {}",
                        line_no,
                        inner.name(),
                        vt.name()
                    ));
                }
                let mtmp = self.fresh("m");
                let ktmp = self.fresh("k");
                let vtmp = self.fresh("v");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; const char* {} = {}; {} {} = {}; ram_map_set({}, {}, {}); (void)0; }})",
                        mtmp,
                        c_var(&var),
                        ktmp,
                        kc,
                        inner.c_name(),
                        vtmp,
                        vc,
                        mtmp,
                        ktmp,
                        store_u64(inner, &vtmp)
                    ),
                    CType::Unit,
                ))
            }
            "map_get" | "map_remove" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `{}` expects 2 arguments (map, key), got {}",
                        line_no,
                        canon,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                let inner = match mt {
                    CType::Map(inner) => *inner,
                    other => {
                        return Err(format!(
                            "{}: `{}` expects a Map, found {}",
                            line_no,
                            canon,
                            other.name()
                        ))
                    }
                };
                let (kc, kt) = self.emit_expr(&args[1])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `{}` key must be Str, found {}",
                        line_no,
                        canon,
                        kt.name()
                    ));
                }
                let lookup = if canon == "map_remove" {
                    let (var, _) = self.mutable_map_var(&args[0], "map_remove", line_no)?;
                    let _ = mc;
                    format!("ram_map_remove({}, {{K}}, &{{RAW}})", c_var(&var))
                } else {
                    format!("ram_map_lookup({{M}}, {{K}}, &{{RAW}})")
                };
                let et = self.builtin_enum_ct("Option", &[inner]);
                let etn = et.c_name();
                let mtmp = self.fresh("m");
                let ktmp = self.fresh("k");
                let otmp = self.fresh("opt");
                let raw = self.fresh("raw");
                let call = if canon == "map_remove" {
                    lookup.replace("{K}", &ktmp).replace("{RAW}", &raw)
                } else {
                    lookup
                        .replace("{M}", &mtmp)
                        .replace("{K}", &ktmp)
                        .replace("{RAW}", &raw)
                };
                let m_init = if canon == "map_remove" {
                    String::new()
                } else {
                    format!("RamMap* {} = {}; ", mtmp, mc)
                };
                Ok((
                    format!(
                        "({{ {}const char* {} = {}; {} {} = {{0}}; uint64_t {} = 0; if ({}) {{ {}.tag = 0; {}.p0 = {}; }} else {{ {}.tag = 1; }} {}; }})",
                        m_init, ktmp, kc, etn, otmp, raw, call, otmp, otmp, raw, otmp, otmp
                    ),
                    et,
                ))
            }
            "map_has" => {
                if args.len() != 2 {
                    return Err(format!(
                        "{}: `map_has` expects 2 arguments (map, key), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                if !matches!(mt, CType::Map(_)) {
                    return Err(format!(
                        "{}: `map_has` expects a Map, found {}",
                        line_no,
                        mt.name()
                    ));
                }
                let (kc, kt) = self.emit_expr(&args[1])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `map_has` key must be Str, found {}",
                        line_no,
                        kt.name()
                    ));
                }
                let mtmp = self.fresh("m");
                let ktmp = self.fresh("k");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; const char* {} = {}; ram_map_has({}, {}); }})",
                        mtmp, mc, ktmp, kc, mtmp, ktmp
                    ),
                    CType::Bool,
                ))
            }
            "map_keys" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_keys` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                if !matches!(mt, CType::Map(_)) {
                    return Err(format!(
                        "{}: `map_keys` expects a Map, found {}",
                        line_no,
                        mt.name()
                    ));
                }
                let mtmp = self.fresh("m");
                let atmp = self.fresh("a");
                let itmp = self.fresh("i");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; RamArr* {} = ram_arr_new({}->len); for (int64_t {} = 0; {} < {}->len; {}++) {{ ram_arr_push({}, {}); }} {}; }})",
                        mtmp,
                        mc,
                        atmp,
                        mtmp,
                        itmp,
                        itmp,
                        mtmp,
                        itmp,
                        atmp,
                        store_u64(CType::Str, &format!("{}->data[{}].key", mtmp, itmp)),
                        atmp
                    ),
                    CType::ArrStr,
                ))
            }
            "map_values" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_values` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                let inner = match mt {
                    CType::Map(inner) => *inner,
                    other => {
                        return Err(format!(
                            "{}: `map_values` expects a Map, found {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let at = CType::from_elem(inner).ok_or_else(|| {
                    format!("{}: arrays of {} are not supported", line_no, inner.name())
                })?;
                let mtmp = self.fresh("m");
                let atmp = self.fresh("a");
                let itmp = self.fresh("i");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; RamArr* {} = ram_arr_new({}->len); for (int64_t {} = 0; {} < {}->len; {}++) {{ ram_arr_push({}, {}->data[{}].val); }} {}; }})",
                        mtmp, mc, atmp, mtmp, itmp, itmp, mtmp, itmp, atmp, mtmp, itmp, atmp
                    ),
                    at,
                ))
            }
            "map_entries" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_entries`/`kosh_yugm` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (mc, mt) = self.emit_expr(&args[0])?;
                let inner = match mt {
                    CType::Map(inner) => *inner,
                    other => {
                        return Err(format!(
                            "{}: `map_entries`/`kosh_yugm` expects a Map, found {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                let tuple_ct = CType::Tuple(Box::leak(vec![CType::Str, inner].into_boxed_slice()));
                let out_ct = CType::from_elem(tuple_ct).ok_or_else(|| {
                    format!(
                        "{}: arrays of {} are not supported",
                        line_no,
                        tuple_ct.name()
                    )
                })?;
                let mtmp = self.fresh("m");
                let atmp = self.fresh("a");
                let itmp = self.fresh("i");
                Ok((
                    format!(
                        "({{ RamMap* {mtmp} = {mc}; RamArr* {atmp} = ram_arr_new({mtmp}->len); for (int64_t {itmp} = 0; {itmp} < {mtmp}->len; {itmp}++) {{ RamTuple* __ram_t = ram_tuple_new(2); __ram_t->data[0] = (uint64_t)(uintptr_t){mtmp}->data[{itmp}].key; __ram_t->data[1] = {mtmp}->data[{itmp}].val; ram_arr_push({atmp}, (uint64_t)(uintptr_t)__ram_t); }} {atmp}; }})"
                    ),
                    out_ct,
                ))
            }
            "map_clear" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `map_clear` expects 1 argument (map), got {}",
                        line_no,
                        args.len()
                    ));
                }
                let (var, _) = self.mutable_map_var(&args[0], "map_clear", line_no)?;
                let mtmp = self.fresh("m");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; ram_map_clear({}); (void)0; }})",
                        mtmp,
                        c_var(&var),
                        mtmp
                    ),
                    CType::Unit,
                ))
            }
            _ => Err(format!("{}: unknown builtin `{}`", line_no, canon)),
        }
    }
}
