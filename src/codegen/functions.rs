use super::*;

impl Cg {
    pub(crate) fn emit_fn(&mut self, f: &FnDef, buf: &mut String) -> Result<(), String> {
        let key = f.name.clone();
        self.emit_fn_with_key(f, &key, buf)
    }

    pub(crate) fn emit_fn_instance(
        &mut self,
        f: &FnDef,
        key: &str,
        buf: &mut String,
    ) -> Result<(), String> {
        self.emit_fn_with_key(f, key, buf)
    }

    pub(crate) fn emit_fn_with_key(
        &mut self,
        f: &FnDef,
        key: &str,
        buf: &mut String,
    ) -> Result<(), String> {
        let info = self.fns.get(key).unwrap().clone();
        line(
            buf,
            0,
            &format!(
                "static {} {}({}) {{",
                info.ret.c_name(),
                c_fn(key),
                params_sig(&info)
            ),
        );
        if info.mutable_receiver {
            let recv = c_var(&info.params[0].0);
            line(buf, 0, &format!("#define {} (*{}_ptr)", recv, recv));
        }
        self.scopes.push(HashMap::new());
        for (pi, (n, t)) in info.params.iter().enumerate() {
            let is_mut_recv = pi == 0 && info.mutable_receiver;
            self.declare_var(n, Var::local(*t, is_mut_recv), f.line)?;
            if let Some(pat) = f.params.get(pi).and_then(|p| p.pattern.as_ref()) {
                self.emit_bind_pattern(pat, c_var(n), *t, false, f.line, buf, 1)?;
            }
        }
        let saved_ret = self.fn_ret;
        let saved_loop = std::mem::take(&mut self.loop_stack);
        self.fn_ret = Some(info.ret);
        let r = self.emit_fn_body(&f.body, info.ret, buf);
        self.fn_ret = saved_ret;
        self.loop_stack = saved_loop;
        self.scopes.pop();
        if info.mutable_receiver {
            let recv = c_var(&info.params[0].0);
            line(buf, 0, &format!("#undef {}", recv));
        }
        r?;
        line(buf, 0, "}");
        Ok(())
    }

    pub(crate) fn emit_fn_body(
        &mut self,
        body: &[Stmt],
        ret: CType,
        buf: &mut String,
    ) -> Result<(), String> {
        let n = body.len();
        let mut tail_handled = false;
        let mut i = 0;
        while i < n {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = &body[i] {
                    let returns_inside =
                        matches!(expr, Expr::If { .. } | Expr::Block(_)) && expr_has_return(expr);
                    if ret == CType::Unit || returns_inside {
                        // Statement form: branches use explicit `return`.
                        self.emit_stmt(&body[i], buf, 1)?;
                        tail_handled = !returns_inside;
                    } else {
                        let (code, ty) = self.emit_expr_expected(expr, Some(ret))?;
                        if ty != ret {
                            return Err(format!(
                                "function returns {} but its tail expression has type {}",
                                ret.name(),
                                ty.name()
                            ));
                        }
                        line(buf, 1, &format!("return {};", code));
                        tail_handled = true;
                    }
                    i += 1;
                    continue;
                }
            }
            self.emit_stmt(&body[i], buf, 1)?;
            i += 1;
        }
        if ret == CType::Unit {
            line(buf, 1, "return;");
        } else if !tail_handled {
            line(buf, 1, &format!("return {};", ret.default_value()));
        }
        Ok(())
    }

    pub(crate) fn declare_var(
        &mut self,
        name: &str,
        var: Var,
        line_no: usize,
    ) -> Result<(), String> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name) {
            return Err(format!(
                "{}: variable `{}` is already defined in this scope",
                line_no, name
            ));
        }
        scope.insert(name.to_string(), var);
        Ok(())
    }

    pub(crate) fn lookup_var(&self, name: &str) -> Option<Var> {
        for s in self.scopes.iter().rev() {
            if let Some(v) = s.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    pub(crate) fn fresh(&mut self, hint: &str) -> String {
        let n = self.tmp;
        self.tmp += 1;
        format!("__ram_{}_{}", hint, n)
    }

    /// C statements that print one value of `ty`. Arrays (including nested
    /// arrays) are printed with an inline loop so every element type works
    /// without needing a helper function per nested array shape.
    pub(crate) fn print_code(&mut self, ty: CType, code: &str) -> String {
        match ty {
            CType::Int => format!("printf(\"%lld\", (long long)({}));", code),
            CType::Float => format!("printf(\"%.15g\", (double)({}));", code),
            CType::Bool => format!("printf(\"%s\", ({}) ? \"true\" : \"false\");", code),
            CType::Str => format!("printf(\"%s\", {});", code),
            CType::Unit => "(void)0;".to_string(),
            CType::RawPtr => format!("printf(\"%p\", {});", code),
            CType::Struct(n) => format!("{}({});", struct_print_fn(n), code),
            CType::Enum(n) => format!("{}({});", enum_print_fn(n), code),
            CType::Tuple(elems) => {
                let ttmp = self.fresh("pt");
                let mut s = format!("{{ RamTuple* {} = {}; printf(\"(\"); ", ttmp, code);
                for (i, elem) in elems.iter().enumerate() {
                    if i > 0 {
                        s.push_str("printf(\", \"); ");
                    }
                    let vtmp = self.fresh("pv");
                    let load = decode_u64(*elem, &format!("ram_tuple_get({}, {})", ttmp, i));
                    let body = self.print_code(*elem, &vtmp);
                    s.push_str(&format!("{} {} = {}; {} ", elem.c_name(), vtmp, load, body));
                }
                if elems.len() == 1 {
                    s.push_str("printf(\",\"); ");
                }
                s.push_str("printf(\")\"); }");
                s
            }
            CType::Map(inner) => {
                let mtmp = self.fresh("pm");
                let itmp = self.fresh("pmi");
                let etmp = self.fresh("pme");
                let body = self.print_code(*inner, &decode_u64(*inner, &format!("{}.val", etmp)));
                format!(
                    "{{ RamMap* {mtmp} = {code}; printf(\"Map {{ \"); for (int64_t {itmp} = 0; {itmp} < {mtmp}->len; {itmp}++) {{ if ({itmp}) printf(\", \"); RamMapEntry {etmp} = {mtmp}->data[{itmp}]; printf(\"%s: \", {etmp}.key); {body} }} printf(\" }}\"); }}"
                )
            }
            CType::Func(_, _) => format!("printf(\"<fn>\"); (void)({});", code),
            CType::Dyn(trait_name) => format!(
                "printf(\"%s\", {}); (void)({});",
                c_escape(&format!("<dyn {}>", strip_module_prefixes(trait_name))),
                code
            ),
            _ if ty.is_array() => {
                let inner = ty.elem().unwrap();
                let atmp = self.fresh("pa");
                let itmp = self.fresh("pi");
                let vtmp = self.fresh("pv");
                let load = load_from(inner, &atmp, &itmp);
                let body = self.print_code(inner, &vtmp);
                format!(
                    "{{ RamArr* {atmp} = {code}; printf(\"[\"); for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ if ({itmp}) printf(\", \"); {} {vtmp} = {}; {} }} printf(\"]\"); }}",
                    inner.c_name(),
                    load,
                    body
                )
            }
            _ => unreachable!("print_code called with unsupported type"),
        }
    }

    /// C boolean expression comparing two values of the same type. Arrays
    /// compare deeply and structurally; structs and enums use their helpers.
    pub(crate) fn eq_code(&mut self, ty: CType, a: &str, b: &str) -> String {
        match ty {
            CType::Int | CType::Float | CType::Bool => format!("(({}) == ({}))", a, b),
            CType::Str => format!("(strcmp({}, {}) == 0)", a, b),
            CType::Unit => "true".to_string(),
            CType::RawPtr => format!("(({}) == ({}))", a, b),
            CType::Struct(n) => format!("{}({}, {})", struct_eq_fn(n), a, b),
            CType::Enum(n) => format!("{}({}, {})", enum_eq_fn(n), a, b),
            CType::Tuple(elems) => {
                let atmp = self.fresh("ta");
                let btmp = self.fresh("tb");
                let res = self.fresh("te");
                let mut s = format!(
                    "({{ bool {} = true; RamTuple* {} = {}; RamTuple* {} = {}; ",
                    res, atmp, a, btmp, b
                );
                for (i, elem) in elems.iter().enumerate() {
                    let av = decode_u64(*elem, &format!("ram_tuple_get({}, {})", atmp, i));
                    let bv = decode_u64(*elem, &format!("ram_tuple_get({}, {})", btmp, i));
                    let cmp = self.eq_code(*elem, &av, &bv);
                    s.push_str(&format!("if (!({})) {} = false; ", cmp, res));
                }
                s.push_str(&format!("{}; }})", res));
                s
            }
            CType::Map(inner) => {
                let atmp = self.fresh("ma");
                let btmp = self.fresh("mb");
                let itmp = self.fresh("mi");
                let jtmp = self.fresh("mj");
                let res = self.fresh("me");
                let etmp = self.fresh("mv");
                let av = decode_u64(*inner, &format!("{}.val", etmp));
                let bv = decode_u64(*inner, &format!("{}->data[{}].val", btmp, jtmp));
                let cmp = self.eq_code(*inner, &av, &bv);
                format!(
                    "({{ bool {res} = true; RamMap* {atmp} = {a}; RamMap* {btmp} = {b}; if ({atmp}->len != {btmp}->len) {res} = false; else for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ RamMapEntry {etmp} = {atmp}->data[{itmp}]; int64_t {jtmp} = ram_map_find({btmp}, {etmp}.key); if ({jtmp} < 0) {{ {res} = false; break; }} if (!({cmp})) {{ {res} = false; break; }} }} {res}; }})"
                )
            }
            CType::Func(_, _) | CType::Dyn(_) => format!("(({}) == ({}))", a, b),
            _ if ty.is_array() => {
                let elem = ty.elem().unwrap();
                let atmp = self.fresh("ea");
                let btmp = self.fresh("eb");
                let itmp = self.fresh("ei");
                let res = self.fresh("ee");
                let vtmp = self.fresh("ev");
                let av = load_from(elem, &atmp, &itmp);
                let bv = load_from(elem, &btmp, &itmp);
                let cmp = self.eq_code(elem, &vtmp, &bv);
                format!(
                    "({{ bool {res} = true; RamArr* {atmp} = {a}; RamArr* {btmp} = {b}; if ({atmp}->len != {btmp}->len) {res} = false; else for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if (!({cmp})) {{ {res} = false; break; }} }} {res}; }})",
                    elem.c_name(),
                    av
                )
            }
            _ => unreachable!("eq_code called with unsupported type"),
        }
    }
}
