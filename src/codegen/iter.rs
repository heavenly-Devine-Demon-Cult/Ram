use super::*;

fn iter_ct(elem: CType) -> CType {
    CType::Iter(Box::leak(Box::new(elem)))
}

impl Cg {
    /// Emit built-in lazy iterator/iterable methods. Returns `Ok(None)` when
    /// the receiver/method is not part of the built-in protocol so normal
    /// trait dispatch can try user-defined `Iterator`/`IntoIterator` impls.
    pub(crate) fn emit_iter_method(
        &mut self,
        receiver: &Expr,
        rcode: &str,
        rct: CType,
        method: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<Option<(String, CType)>, String> {
        let Some(canon) = builtins::iterator_method(method) else {
            return Ok(None);
        };
        if matches!(canon, "iter" | "into_iter") {
            if !args.is_empty() {
                return Err(format!(
                    "{}: `{}` expects no arguments, got {}",
                    line_no,
                    method,
                    args.len()
                ));
            }
            if let CType::Iter(_) = rct {
                return Ok(Some((rcode.to_string(), rct)));
            }
            if let Some(elem) = rct.elem() {
                return Ok(Some((format!("ram_iter_array({})", rcode), iter_ct(elem))));
            }
            if rct == CType::Str {
                return Ok(Some((
                    format!("ram_iter_str({})", rcode),
                    iter_ct(CType::Str),
                )));
            }
            if let CType::Map(inner) = rct {
                return Ok(Some((
                    format!("ram_iter_map({})", rcode),
                    iter_ct(CType::Tuple(Box::leak(
                        vec![CType::Str, *inner].into_boxed_slice(),
                    ))),
                )));
            }
            // Custom IntoIterator / iterable methods fall through to traits.
            return Ok(None);
        }

        let elem = match rct {
            CType::Iter(elem) => *elem,
            _ => {
                if matches!(canon, "collect" | "collect_map") {
                    if !args.is_empty() {
                        return Err(format!(
                            "{}: `{}` expects no arguments, got {}",
                            line_no,
                            method,
                            args.len()
                        ));
                    }
                    return self.emit_custom_iter_collect(
                        rcode,
                        rct,
                        canon == "collect_map",
                        line_no,
                    );
                }
                return Ok(None);
            }
        };
        match canon {
            "next" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                if let Expr::Ident { name, .. } = receiver {
                    let var = self
                        .lookup_var(name)
                        .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                    if !var.mutable || var.c_expr.is_some() {
                        return Err(format!(
                            "{}: iterator `{}` must be mutable for `next` (declare it with `let mut`/`cara`)",
                            line_no, name
                        ));
                    }
                }
                let opt_ct = self.builtin_enum_ct("Option", &[elem]);
                let optn = opt_ct.c_name();
                let it = self.fresh("it");
                let raw = self.fresh("raw");
                let has = self.fresh("has");
                let opt = self.fresh("opt");
                let code = format!(
                    "({{ RamIter* {it} = {rcode}; uint64_t {raw} = 0; bool {has} = ram_iter_next({it}, &{raw}); {optn} {opt} = {{0}}; if ({has}) {{ {opt}.tag = 0; {opt}.p0 = {raw}; }} else {{ {opt}.tag = 1; }} {opt}; }})"
                );
                Ok(Some((code, opt_ct)))
            }
            "collect" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let out_ct = CType::from_elem(elem).ok_or_else(|| {
                    format!(
                        "{}: `{}` cannot collect iterator items of type {} into an array",
                        line_no,
                        method,
                        elem.name()
                    )
                })?;
                let it = self.fresh("it");
                let out = self.fresh("out");
                let raw = self.fresh("raw");
                let code = format!(
                    "({{ RamIter* {it} = {rcode}; RamArr* {out} = ram_arr_new(8); uint64_t {raw} = 0; while (ram_iter_next({it}, &{raw})) {{ ram_arr_push({out}, {raw}); }} {out}; }})"
                );
                Ok(Some((code, out_ct)))
            }
            "collect_map" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let val_ct = match elem {
                    CType::Tuple(ts) if ts.len() == 2 && ts[0] == CType::Str => ts[1],
                    _ => {
                        return Err(format!(
                            "{}: `collect_map` expects an Iterator<(Str, V)>, found {}",
                            line_no,
                            rct.name()
                        ))
                    }
                };
                let it = self.fresh("it");
                let out = self.fresh("out");
                let raw = self.fresh("raw");
                let tup = self.fresh("tup");
                let key = self.fresh("key");
                let code = format!(
                    "({{ RamIter* {it} = {rcode}; RamMap* {out} = ram_map_new(); uint64_t {raw} = 0; while (ram_iter_next({it}, &{raw})) {{ RamTuple* {tup} = (RamTuple*)(uintptr_t){raw}; const char* {key} = (const char*)(uintptr_t)ram_tuple_get({tup}, 0); ram_map_set({out}, {key}, ram_tuple_get({tup}, 1)); }} {out}; }})"
                );
                Ok(Some((code, CType::Map(Box::leak(Box::new(val_ct))))))
            }
            "map" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `{}` expects 1 callback argument, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let (fc, ft) = self.emit_expr(&args[0])?;
                let (fps, fret) = match ft {
                    CType::Func(ps, r) => (ps, *r),
                    other => {
                        return Err(format!(
                            "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                            line_no,
                            method,
                            elem.name(),
                            other.name()
                        ))
                    }
                };
                if fps.len() != 1 || fps[0] != elem {
                    return Err(format!(
                        "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                        line_no,
                        method,
                        elem.name(),
                        ft.name()
                    ));
                }
                if fret == CType::Unit {
                    return Err(format!(
                        "{}: `{}` callback cannot return Unit",
                        line_no, method
                    ));
                }
                Ok(Some((
                    format!("ram_iter_map_fn({}, {})", rcode, fc),
                    iter_ct(fret),
                )))
            }
            "filter" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `{}` expects 1 callback argument, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let expected = func_ct(vec![elem], CType::Bool);
                let (fc, ft) = self.emit_expr(&args[0])?;
                if ft != expected {
                    return Err(format!(
                        "{}: `{}` expects a callback of type {}, found {}",
                        line_no,
                        method,
                        expected.name(),
                        ft.name()
                    ));
                }
                Ok(Some((format!("ram_iter_filter({}, {})", rcode, fc), rct)))
            }
            "flat_map" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `{}` expects 1 callback argument, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let (fc, ft) = self.emit_expr(&args[0])?;
                let (fps, fret) = match ft {
                    CType::Func(ps, r) => (ps, *r),
                    other => {
                        return Err(format!(
                            "{}: `{}` expects a callback returning an array, found {}",
                            line_no,
                            method,
                            other.name()
                        ))
                    }
                };
                if fps.len() != 1 || fps[0] != elem {
                    return Err(format!(
                        "{}: `{}` expects a callback of type fn({}) -> [..], found {}",
                        line_no,
                        method,
                        elem.name(),
                        ft.name()
                    ));
                }
                let inner = fret.elem().ok_or_else(|| {
                    format!(
                        "{}: `{}` callback must return an array, found {}",
                        line_no,
                        method,
                        fret.name()
                    )
                })?;
                if inner == CType::Unit {
                    return Err(format!(
                        "{}: `{}` callback cannot return an array of Unit",
                        line_no, method
                    ));
                }
                Ok(Some((
                    format!("ram_iter_flat_map({}, {})", rcode, fc),
                    iter_ct(inner),
                )))
            }
            "take" | "skip" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `{}` expects 1 Int argument, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let (nc, nt) = self.emit_expr(&args[0])?;
                if nt != CType::Int {
                    return Err(format!(
                        "{}: `{}` expects an Int, found {}",
                        line_no,
                        method,
                        nt.name()
                    ));
                }
                let helper = if canon == "take" {
                    "ram_iter_take"
                } else {
                    "ram_iter_skip"
                };
                Ok(Some((format!("{}({}, {})", helper, rcode, nc), rct)))
            }
            "zip" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `{}` expects 1 iterator argument, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let (oc, ot) = self.emit_expr(&args[0])?;
                let other = match ot {
                    CType::Iter(o) => o,
                    _ => {
                        return Err(format!(
                            "{}: `{}` expects an Iterator argument, found {}",
                            line_no,
                            method,
                            ot.name()
                        ))
                    }
                };
                let pair = CType::Tuple(Box::leak(vec![elem, *other].into_boxed_slice()));
                Ok(Some((
                    format!("ram_iter_zip({}, {})", rcode, oc),
                    iter_ct(pair),
                )))
            }
            "chain" => {
                if args.len() != 1 {
                    return Err(format!(
                        "{}: `{}` expects 1 iterator argument, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let (oc, ot) = self.emit_expr(&args[0])?;
                let other = match ot {
                    CType::Iter(o) => o,
                    _ => {
                        return Err(format!(
                            "{}: `{}` expects an Iterator argument, found {}",
                            line_no,
                            method,
                            ot.name()
                        ))
                    }
                };
                if *other != elem {
                    return Err(format!(
                        "{}: `{}` requires both iterators to yield the same item type, found {} and {}",
                        line_no,
                        method,
                        elem.name(),
                        other.name()
                    ));
                }
                Ok(Some((format!("ram_iter_chain({}, {})", rcode, oc), rct)))
            }
            "enumerate" => {
                if !args.is_empty() {
                    return Err(format!(
                        "{}: `{}` expects no arguments, got {}",
                        line_no,
                        method,
                        args.len()
                    ));
                }
                let pair = CType::Tuple(Box::leak(vec![CType::Int, elem].into_boxed_slice()));
                Ok(Some((
                    format!("ram_iter_enumerate({})", rcode),
                    iter_ct(pair),
                )))
            }
            _ => Ok(None),
        }
    }
}

impl Cg {
    /// Emit a call to a trait method on a value whose C expression has already
    /// been produced (used by `for`-loop desugaring for custom iterables).
    pub(crate) fn emit_trait_method_code(
        &mut self,
        trait_filter: Option<&TraitRef>,
        method: &str,
        recv_code: &str,
        recv_ty: CType,
        args: &[(String, CType)],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let at = self.ctype_to_ast(recv_ty)?;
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
        if info.params[0].1 != recv_ty {
            return Err(format!(
                "{}: receiver of method `{}` has type {}, expected {}",
                line_no,
                method,
                recv_ty.name(),
                info.params[0].1.name()
            ));
        }
        let mut codes = Vec::with_capacity(args.len() + 1);
        if info.mutable_receiver {
            codes.push(format!("(&({}))", recv_code));
        } else {
            codes.push(recv_code.to_string());
        }
        for (i, (ac, at)) in args.iter().enumerate() {
            let (pname, pt) = &info.params[i + 1];
            if *at != *pt {
                return Err(format!(
                    "{}: argument of type {} passed to parameter `{}` of method `{}`, which expects {}",
                    line_no,
                    at.name(),
                    pname,
                    method,
                    pt.name()
                ));
            }
            codes.push(ac.clone());
        }
        Ok((format!("{}({})", c_fn(&key), codes.join(", ")), info.ret))
    }
}

impl Cg {
    pub(crate) fn emit_for_iter_var(
        &mut self,
        buf: &mut String,
        ind: usize,
        label: &Option<String>,
        var: &str,
        body: &[Stmt],
        it_var: &str,
        elem: CType,
        line_no: usize,
    ) -> Result<(), String> {
        let raw = self.fresh("raw");
        line(
            buf,
            ind,
            &format!("uint64_t {raw} = 0; while (ram_iter_next({it_var}, &{raw})) {{"),
        );
        let brk = self.fresh("brk");
        let cont = self.fresh("cont");
        self.loop_stack.push(LoopCtx {
            label: label.clone(),
            brk: brk.clone(),
            cont: cont.clone(),
        });
        self.scopes.push(HashMap::new());
        self.declare_var(var, Var::local(elem, false), line_no)?;
        line(
            buf,
            ind + 1,
            &format!(
                "{} {} = {};",
                elem.c_name(),
                c_var(var),
                decode_u64(elem, &raw)
            ),
        );
        for body_stmt in body {
            self.emit_stmt(body_stmt, buf, ind + 1)?;
        }
        line(buf, ind + 1, &format!("{}: ;", cont));
        self.scopes.pop();
        self.loop_stack.pop();
        line(buf, ind, "}");
        line(buf, ind, &format!("{}: ;", brk));
        Ok(())
    }
}

impl Cg {
    fn emit_custom_iter_collect(
        &mut self,
        rcode: &str,
        rct: CType,
        as_map: bool,
        line_no: usize,
    ) -> Result<Option<(String, CType)>, String> {
        let ast_ty = self.ctype_to_ast(rct)?;
        let iter_ref = TraitRef {
            name: "Iterator".to_string(),
            args: Vec::new(),
            assoc: Vec::new(),
        };
        if !self.type_implements_cg(&ast_ty, &iter_ref, 0) {
            return Ok(None);
        }
        let it = self.fresh("it");
        let (next_code, next_ret) =
            self.emit_trait_method_code(Some(&iter_ref), "next", &it, rct, &[], line_no)?;
        let opt_name = match next_ret {
            CType::Enum(n) if enum_base_name(n) == "Option" => n,
            _ => {
                return Err(format!(
                    "{}: Iterator.next must return Option<T>, found {}",
                    line_no,
                    next_ret.name()
                ))
            }
        };
        let info = self
            .enums
            .get(opt_name)
            .ok_or_else(|| format!("{}: missing Option type info `{}`", line_no, opt_name))?;
        let elem = info
            .variants
            .iter()
            .find(|v| v.name == "Some")
            .and_then(|v| v.fields.first().copied())
            .ok_or_else(|| {
                format!(
                    "{}: malformed Option type `{}` returned by Iterator.next",
                    line_no, opt_name
                )
            })?;
        let opt = self.fresh("opt");
        let out = self.fresh("out");
        if as_map {
            let val_ct = match elem {
                CType::Tuple(ts) if ts.len() == 2 && ts[0] == CType::Str => ts[1],
                _ => {
                    return Err(format!(
                    "{}: `collect_map` expects an iterator of (Str, V) tuples, found Iterator<{}>",
                    line_no,
                    elem.name()
                ))
                }
            };
            let tup = self.fresh("tup");
            let key = self.fresh("key");
            let code = format!(
                "({{ {} {it} = {rcode}; RamMap* {out} = ram_map_new(); for (;;) {{ {} {opt} = {next_code}; if ({opt}.tag != 0) break; RamTuple* {tup} = (RamTuple*)(uintptr_t){opt}.p0; const char* {key} = (const char*)(uintptr_t)ram_tuple_get({tup}, 0); ram_map_set({out}, {key}, ram_tuple_get({tup}, 1)); }} {out}; }})",
                rct.c_name(),
                next_ret.c_name(),
            );
            Ok(Some((code, CType::Map(Box::leak(Box::new(val_ct))))))
        } else {
            let out_ct = CType::from_elem(elem).ok_or_else(|| {
                format!(
                    "{}: `collect` cannot collect iterator items of type {} into an array",
                    line_no,
                    elem.name()
                )
            })?;
            let code = format!(
                "({{ {} {it} = {rcode}; RamArr* {out} = ram_arr_new(8); for (;;) {{ {} {opt} = {next_code}; if ({opt}.tag != 0) break; ram_arr_push({out}, {opt}.p0); }} {out}; }})",
                rct.c_name(),
                next_ret.c_name(),
            );
            Ok(Some((code, out_ct)))
        }
    }
}
