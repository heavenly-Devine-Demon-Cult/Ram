use super::*;

fn method_arity(args: &[Expr], total: usize, label: &str, line_no: usize) -> Result<(), String> {
    if args.len() + 1 != total {
        return Err(format!(
            "{}: {} expects {} argument(s), got {}",
            line_no,
            label,
            total,
            args.len() + 1
        ));
    }
    Ok(())
}

impl Cg {
    /// Emit built-in method-call sugar for Str, Array and Map receivers.
    /// Returns `Ok(None)` when the receiver/method is not a built-in method so
    /// iterator or trait dispatch can handle it.
    pub(crate) fn emit_value_method(
        &mut self,
        receiver: &Expr,
        rcode: &str,
        rct: CType,
        method: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<Option<(String, CType)>, String> {
        let kind = if rct == CType::Str {
            builtins::MethodKind::Str
        } else if matches!(rct, CType::Map(_)) {
            builtins::MethodKind::Map
        } else if rct.is_array() {
            builtins::MethodKind::Array
        } else {
            return Ok(None);
        };
        let Some(canon) = builtins::method_builtin(kind, method) else {
            return Ok(None);
        };
        let out = match kind {
            builtins::MethodKind::Str => self.emit_str_method(rcode, canon, args, line_no)?,
            builtins::MethodKind::Array => {
                self.emit_array_method(rcode, rct, canon, args, line_no)?
            }
            builtins::MethodKind::Map => {
                self.emit_map_method(receiver, rcode, rct, canon, args, line_no)?
            }
        };
        Ok(Some(out))
    }

    fn emit_str_method(
        &mut self,
        rcode: &str,
        canon: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        match canon {
            "len" | "char_len" => {
                let label = if canon == "len" {
                    "`len`/`maap`"
                } else {
                    "`char_len`/`varna_sankhya`"
                };
                method_arity(args, 1, label, line_no)?;
                Ok((format!("ram_str_len({})", rcode), CType::Int))
            }
            "byte_len" => {
                method_arity(args, 1, "`byte_len`/`akshara_ank_maap`", line_no)?;
                Ok((format!("ram_str_byte_len({})", rcode), CType::Int))
            }
            "chars" => {
                method_arity(args, 1, "`chars`/`varna_suchi`", line_no)?;
                Ok((format!("ram_str_chars({})", rcode), CType::ArrStr))
            }
            "str_to_bytes" => {
                method_arity(args, 1, "`str_to_bytes`/`akshara_ank`", line_no)?;
                Ok((format!("ram_str_to_bytes({})", rcode), CType::ArrInt))
            }
            "substr" => {
                let label = "`substr`/`vakya_ansha`";
                method_arity(args, 3, label, line_no)?;
                let (sc, st) = self.emit_expr(&args[0])?;
                if st != CType::Int {
                    return Err(format!(
                        "{}: {} expects an Int start, found {}",
                        line_no,
                        label,
                        st.name()
                    ));
                }
                let (lc, lt) = self.emit_expr(&args[1])?;
                if lt != CType::Int {
                    return Err(format!(
                        "{}: {} expects an Int length, found {}",
                        line_no,
                        label,
                        lt.name()
                    ));
                }
                let stmp = self.fresh("start");
                let ltmp = self.fresh("len");
                Ok((
                    format!(
                        "({{ const char* __ram_s = {}; int64_t {} = {}; int64_t {} = {}; ram_str_substr(__ram_s, {}, {}); }})",
                        rcode, stmp, sc, ltmp, lc, stmp, ltmp
                    ),
                    CType::Str,
                ))
            }
            "split" => {
                method_arity(args, 2, "`split`/`vibhaj`", line_no)?;
                let (pc, pt) = self.emit_expr(&args[0])?;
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
                        stmp, rcode, septmp, pc, stmp, septmp
                    ),
                    CType::ArrStr,
                ))
            }
            "trim" | "trim_start" | "trim_end" => {
                let (label, helper) = match canon {
                    "trim" => ("`trim`/`shodhay`", "ram_str_trim"),
                    "trim_start" => ("`trim_start`/`adi_shodhay`", "ram_str_trim_start"),
                    _ => ("`trim_end`/`anta_shodhay`", "ram_str_trim_end"),
                };
                method_arity(args, 1, label, line_no)?;
                Ok((format!("{}({})", helper, rcode), CType::Str))
            }
            "repeat" => {
                method_arity(args, 2, "`repeat`/`punaravritti`", line_no)?;
                let (nc, nt) = self.emit_expr(&args[0])?;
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
                        stmp, rcode, ntmp, nc, stmp, ntmp
                    ),
                    CType::Str,
                ))
            }
            "contains" => {
                method_arity(args, 2, "`contains`/`antargata`", line_no)?;
                let (bc, bt) = self.emit_expr(&args[0])?;
                if bt != CType::Str {
                    return Err(format!(
                        "{}: `contains`/`antargata` expects Str arguments, found {}",
                        line_no,
                        bt.name()
                    ));
                }
                let atmp = self.fresh("a");
                let btmp = self.fresh("b");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_str_contains({}, {}); }})",
                        atmp, rcode, btmp, bc, atmp, btmp
                    ),
                    CType::Bool,
                ))
            }
            "replace" => {
                method_arity(args, 3, "`replace`/`parivartay`", line_no)?;
                let (oc, ot) = self.emit_expr(&args[0])?;
                if ot != CType::Str {
                    return Err(format!(
                        "{}: `replace`/`parivartay` expects a Str to replace, found {}",
                        line_no,
                        ot.name()
                    ));
                }
                let (nc, nt) = self.emit_expr(&args[1])?;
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
                        stmp, rcode, otmp, oc, ntmp, nc, stmp, otmp, ntmp
                    ),
                    CType::Str,
                ))
            }
            "index_of" => {
                method_arity(args, 2, "`index_of`/`suchi`", line_no)?;
                let (bc, bt) = self.emit_expr(&args[0])?;
                if bt != CType::Str {
                    return Err(format!(
                        "{}: `index_of`/`suchi` expects Str arguments, found {}",
                        line_no,
                        bt.name()
                    ));
                }
                let atmp = self.fresh("a");
                let btmp = self.fresh("b");
                Ok((
                    format!(
                        "({{ const char* {} = {}; const char* {} = {}; ram_str_index_of({}, {}); }})",
                        atmp, rcode, btmp, bc, atmp, btmp
                    ),
                    CType::Int,
                ))
            }
            "starts_with" | "ends_with" => {
                let (label, helper) = if canon == "starts_with" {
                    ("`starts_with`/`purvapada`", "ram_str_starts_with")
                } else {
                    ("`ends_with`/`uttarapada`", "ram_str_ends_with")
                };
                method_arity(args, 2, label, line_no)?;
                let (bc, bt) = self.emit_expr(&args[0])?;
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
                        atmp, rcode, btmp, bc, helper, atmp, btmp
                    ),
                    CType::Bool,
                ))
            }
            "to_upper" | "to_lower" => {
                let (label, helper) = if canon == "to_upper" {
                    ("`to_upper`/`maha_akshara`", "ram_ascii_upper")
                } else {
                    ("`to_lower`/`laghu_akshara`", "ram_ascii_lower")
                };
                method_arity(args, 1, label, line_no)?;
                let tmp = self.fresh("s");
                Ok((
                    format!(
                        "({{ const char* {} = {}; {}({}); }})",
                        tmp, rcode, helper, tmp
                    ),
                    CType::Str,
                ))
            }
            "lines" => {
                method_arity(args, 1, "`lines`/`pankti_vibhaj`", line_no)?;
                let t = self.fresh("text");
                Ok((
                    format!("({{ const char* {} = {}; ram_lines({}); }})", t, rcode, t),
                    CType::ArrStr,
                ))
            }
            "pad_start" | "pad_end" => {
                let is_start = canon == "pad_start";
                let label = if is_start {
                    "`pad_start`/`adi_purnay`"
                } else {
                    "`pad_end`/`anta_purnay`"
                };
                method_arity(args, 3, label, line_no)?;
                let (wc, wt) = self.emit_expr(&args[0])?;
                if wt != CType::Int {
                    return Err(format!(
                        "{}: {} expects an Int width, found {}",
                        line_no,
                        label,
                        wt.name()
                    ));
                }
                let (fc, ft) = self.emit_expr(&args[1])?;
                if ft != CType::Str {
                    return Err(format!(
                        "{}: {} expects a Str fill, found {}",
                        line_no,
                        label,
                        ft.name()
                    ));
                }
                let ts = self.fresh("s");
                let tw = self.fresh("w");
                let tf = self.fresh("f");
                Ok((
                    format!(
                        "({{ const char* {ts} = {rcode}; int64_t {tw} = {wc}; const char* {tf} = {fc}; ram_pad({ts}, {tw}, {tf}, {}); }})",
                        if is_start { 1 } else { 0 }
                    ),
                    CType::Str,
                ))
            }
            "is_ascii" => {
                method_arity(args, 1, "`is_ascii`/`ascii_pariksha`", line_no)?;
                Ok((format!("ram_ascii({})", rcode), CType::Bool))
            }
            _ => Err(format!("{}: unknown string method `{}`", line_no, canon)),
        }
    }

    fn emit_array_method(
        &mut self,
        rcode: &str,
        rct: CType,
        canon: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        match canon {
            "len" => {
                method_arity(args, 1, "`len`/`maap`", line_no)?;
                let tmp = self.fresh("len");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; (int64_t)({}->len); }})",
                        tmp, rcode, tmp
                    ),
                    CType::Int,
                ))
            }
            "join" => {
                method_arity(args, 2, "`join`/`sanyojay`", line_no)?;
                if rct != CType::ArrStr {
                    return Err(format!(
                        "{}: `join`/`sanyojay` expects an array of Str, found {}",
                        line_no,
                        rct.name()
                    ));
                }
                let (sc, st) = self.emit_expr(&args[0])?;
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
                        atmp, rcode, septmp, sc, atmp, septmp
                    ),
                    CType::Str,
                ))
            }
            "contains" | "index_of" => {
                let (label, is_contains) = if canon == "contains" {
                    ("`contains`/`antargata`", true)
                } else {
                    ("`index_of`/`suchi`", false)
                };
                method_arity(args, 2, label, line_no)?;
                let elem = rct.elem().ok_or_else(|| {
                    format!(
                        "{}: {} expects a Str or an array as its first argument, found {}",
                        line_no,
                        label,
                        rct.name()
                    )
                })?;
                let (bc, bt) = self.emit_expr(&args[0])?;
                if bt != elem {
                    return Err(format!(
                        "{}: {} expects an element of type {} for this array, found {}",
                        line_no,
                        label,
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
                    "({{ RamArr* {atmp} = {rcode}; {} {btmp} = {bc}; int64_t {idx} = -1; for (int64_t {itmp} = 0; {itmp} < {atmp}->len; {itmp}++) {{ {} {vtmp} = {}; if ({cmp}) {{ {idx} = {itmp}; break; }} }} {idx}; }})",
                    elem.c_name(),
                    elem.c_name(),
                    load
                );
                if is_contains {
                    Ok((format!("(({}) >= 0)", search), CType::Bool))
                } else {
                    Ok((search, CType::Int))
                }
            }
            _ => Err(format!("{}: unknown array method `{}`", line_no, canon)),
        }
    }

    fn emit_map_method(
        &mut self,
        receiver: &Expr,
        rcode: &str,
        rct: CType,
        canon: &str,
        args: &[Expr],
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let inner = match rct {
            CType::Map(inner) => *inner,
            _ => unreachable!("map method emitted for non-map receiver"),
        };
        match canon {
            "len" => {
                method_arity(args, 1, "`len`/`maap`", line_no)?;
                let tmp = self.fresh("len");
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; (int64_t)({}->len); }})",
                        tmp, rcode, tmp
                    ),
                    CType::Int,
                ))
            }
            "map_has" => {
                method_arity(args, 2, "`map_has`", line_no)?;
                let (kc, kt) = self.emit_expr(&args[0])?;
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
                        mtmp, rcode, ktmp, kc, mtmp, ktmp
                    ),
                    CType::Bool,
                ))
            }
            "map_get" | "map_remove" => {
                let label = if canon == "map_get" {
                    "`map_get`"
                } else {
                    "`map_remove`"
                };
                method_arity(args, 2, label, line_no)?;
                let (kc, kt) = self.emit_expr(&args[0])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: {} key must be Str, found {}",
                        line_no,
                        label,
                        kt.name()
                    ));
                }
                let et = self.builtin_enum_ct("Option", &[inner]);
                let etn = et.c_name();
                let ktmp = self.fresh("k");
                let otmp = self.fresh("opt");
                let raw = self.fresh("raw");
                let call = if canon == "map_remove" {
                    let (var, _) = self.mutable_map_var(receiver, canon, line_no)?;
                    format!("ram_map_remove({}, {}, &{})", c_var(&var), ktmp, raw)
                } else {
                    let mtmp = self.fresh("m");
                    return Ok((
                        format!(
                            "({{ RamMap* {} = {}; const char* {} = {}; {} {} = {{0}}; uint64_t {} = 0; if (ram_map_lookup({}, {}, &{})) {{ {}.tag = 0; {}.p0 = {}; }} else {{ {}.tag = 1; }} {}; }})",
                            mtmp,
                            rcode,
                            ktmp,
                            kc,
                            etn,
                            otmp,
                            raw,
                            mtmp,
                            ktmp,
                            raw,
                            otmp,
                            otmp,
                            raw,
                            otmp,
                            otmp
                        ),
                        et,
                    ));
                };
                Ok((
                    format!(
                        "({{ const char* {} = {}; {} {} = {{0}}; uint64_t {} = 0; if ({}) {{ {}.tag = 0; {}.p0 = {}; }} else {{ {}.tag = 1; }} {}; }})",
                        ktmp, kc, etn, otmp, raw, call, otmp, otmp, raw, otmp, otmp
                    ),
                    et,
                ))
            }
            "map_set" => {
                method_arity(args, 3, "`map_set`", line_no)?;
                let (var, _) = self.mutable_map_var(receiver, canon, line_no)?;
                let (kc, kt) = self.emit_expr(&args[0])?;
                if kt != CType::Str {
                    return Err(format!(
                        "{}: `map_set` key must be Str, found {}",
                        line_no,
                        kt.name()
                    ));
                }
                let (vc, vt) = self.emit_expr_expected(&args[1], Some(inner))?;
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
            "map_keys" | "map_values" | "map_entries" => {
                let label = match canon {
                    "map_keys" => "`map_keys`",
                    "map_values" => "`map_values`",
                    _ => "`map_entries`/`kosh_yugm`",
                };
                method_arity(args, 1, label, line_no)?;
                let mtmp = self.fresh("m");
                let atmp = self.fresh("a");
                let itmp = self.fresh("i");
                if canon == "map_entries" {
                    let tuple_ct =
                        CType::Tuple(Box::leak(vec![CType::Str, inner].into_boxed_slice()));
                    let out_ct = CType::from_elem(tuple_ct).ok_or_else(|| {
                        format!(
                            "{}: arrays of {} are not supported",
                            line_no,
                            tuple_ct.name()
                        )
                    })?;
                    return Ok((
                        format!(
                            "({{ RamMap* {mtmp} = {rcode}; RamArr* {atmp} = ram_arr_new({mtmp}->len); for (int64_t {itmp} = 0; {itmp} < {mtmp}->len; {itmp}++) {{ RamTuple* __ram_t = ram_tuple_new(2); __ram_t->data[0] = (uint64_t)(uintptr_t){mtmp}->data[{itmp}].key; __ram_t->data[1] = {mtmp}->data[{itmp}].val; ram_arr_push({atmp}, (uint64_t)(uintptr_t)__ram_t); }} {atmp}; }})"
                        ),
                        out_ct,
                    ));
                }
                if canon == "map_keys" {
                    return Ok((
                        format!(
                            "({{ RamMap* {} = {}; RamArr* {} = ram_arr_new({}->len); for (int64_t {} = 0; {} < {}->len; {}++) {{ ram_arr_push({}, {}); }} {}; }})",
                            mtmp,
                            rcode,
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
                    ));
                }
                let at = CType::from_elem(inner).ok_or_else(|| {
                    format!("{}: arrays of {} are not supported", line_no, inner.name())
                })?;
                Ok((
                    format!(
                        "({{ RamMap* {} = {}; RamArr* {} = ram_arr_new({}->len); for (int64_t {} = 0; {} < {}->len; {}++) {{ ram_arr_push({}, {}->data[{}].val); }} {}; }})",
                        mtmp, rcode, atmp, mtmp, itmp, itmp, mtmp, itmp, atmp, mtmp, itmp, atmp
                    ),
                    at,
                ))
            }
            "map_clear" => {
                method_arity(args, 1, "`map_clear`", line_no)?;
                let (var, _) = self.mutable_map_var(receiver, canon, line_no)?;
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
            _ => Err(format!("{}: unknown map method `{}`", line_no, canon)),
        }
    }
}
