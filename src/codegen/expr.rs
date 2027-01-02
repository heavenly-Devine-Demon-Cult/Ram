use super::*;

impl Cg {
    pub(crate) fn emit_expr(&mut self, expr: &Expr) -> Result<(String, CType), String> {
        self.emit_expr_expected(expr, None)
    }

    pub(crate) fn emit_expr_expected(
        &mut self,
        expr: &Expr,
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        let (code, ty) = self.emit_expr_raw(expr, expected)?;
        self.coerce_expr_to_expected(code, ty, expected)
    }

    fn emit_expr_raw(
        &mut self,
        expr: &Expr,
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        match expr {
            Expr::Int(v) => Ok((format!("INT64_C({})", v), CType::Int)),
            Expr::Float(v) => {
                let s = format!("{:?}", v);
                let s = if s.contains('.') || s.contains('e') || s.contains('E') {
                    s
                } else {
                    format!("{}.0", s)
                };
                Ok((s, CType::Float))
            }
            Expr::Bool(b) => Ok((b.to_string(), CType::Bool)),
            Expr::Str(s) => Ok((c_escape(s), CType::Str)),
            Expr::Array(elems) => {
                if elems.is_empty() {
                    return Err(
                        "empty array literal needs a type annotation, e.g. `let a: [Int] = []`"
                            .to_string(),
                    );
                }
                let mut codes: Vec<(String, CType)> = Vec::with_capacity(elems.len());
                let mut elem_ty: Option<CType> = expected.and_then(|t| t.elem());
                for e in elems {
                    let (c, t) = self.emit_expr_expected(e, elem_ty)?;
                    if t == CType::Unit {
                        return Err("array elements cannot be Unit".to_string());
                    }
                    match elem_ty {
                        None => elem_ty = Some(t),
                        Some(et) => {
                            if et != t {
                                return Err(format!(
                                    "array elements must all have the same type: expected {}, found {}",
                                    et.name(),
                                    t.name()
                                ));
                            }
                        }
                    }
                    codes.push((c, t));
                }
                let et = elem_ty.unwrap();
                let at = CType::from_elem(et).ok_or_else(|| {
                    format!(
                        "arrays of {} are not supported in compiled mode yet",
                        et.name()
                    )
                })?;
                let tmp = self.fresh("arr");
                let mut s = format!("({{ RamArr* {} = ram_arr_new({}); ", tmp, codes.len());
                for (c, _) in &codes {
                    s.push_str(&format!("ram_arr_push({}, {}); ", tmp, store_u64(et, c)));
                }
                s.push_str(&format!("{}; }})", tmp));
                Ok((s, at))
            }
            Expr::Tuple(elems) => {
                let expected_elems: Option<&'static [CType]> = match expected {
                    Some(CType::Tuple(ts)) if ts.len() == elems.len() => Some(ts),
                    _ => None,
                };
                let mut codes: Vec<(String, CType)> = Vec::with_capacity(elems.len());
                for (i, e) in elems.iter().enumerate() {
                    let exp = expected_elems.and_then(|ts| ts.get(i).copied());
                    let (c, t) = self.emit_expr_expected(e, exp)?;
                    if t == CType::Unit {
                        return Err("tuple elements cannot be Unit".to_string());
                    }
                    codes.push((c, t));
                }
                let tys: Vec<CType> = codes.iter().map(|(_, t)| *t).collect();
                let tup_ty = CType::Tuple(Box::leak(tys.into_boxed_slice()));
                let tmp = self.fresh("tup");
                let mut s = format!("({{ RamTuple* {} = ram_tuple_new({}); ", tmp, codes.len());
                for (i, (c, t)) in codes.iter().enumerate() {
                    let vtmp = self.fresh("tv");
                    s.push_str(&format!(
                        "{} {} = {}; {}->data[{}] = {}; ",
                        t.c_name(),
                        vtmp,
                        c,
                        tmp,
                        i,
                        store_u64(*t, &vtmp)
                    ));
                }
                s.push_str(&format!("{}; }})", tmp));
                Ok((s, tup_ty))
            }
            Expr::TupleIndex {
                target,
                index,
                line: line_no,
            } => {
                let (tc, tt) = self.emit_expr(target)?;
                let elems = match tt {
                    CType::Tuple(elems) => elems,
                    _ => {
                        return Err(format!(
                            "{}: cannot access tuple field .{} on a value of type {}",
                            line_no,
                            index,
                            tt.name()
                        ))
                    }
                };
                if *index >= elems.len() {
                    return Err(format!(
                        "{}: tuple index .{} out of range for tuple of length {}",
                        line_no,
                        index,
                        elems.len()
                    ));
                }
                let elem = elems[*index];
                let tmp = self.fresh("tg");
                let raw = format!("ram_tuple_get({}, {})", tmp, index);
                let val = decode_u64(elem, &raw);
                Ok((
                    format!("({{ RamTuple* {} = {}; {}; }})", tmp, tc, val),
                    elem,
                ))
            }
            Expr::StructLit {
                name,
                type_args,
                fields,
                base,
                line: line_no,
            } => {
                let specialized: String;
                let name: &str = if self.generic_structs.contains_key(name) {
                    if !type_args.is_empty() {
                        specialized = self.specialize_generic_args(name, type_args, false)?;
                        &specialized
                    } else if let Some(CType::Struct(n)) = expected {
                        match self.origins.get(n) {
                            Some(Type::Generic(base_name, _)) if base_name == name => n,
                            _ => {
                                return Err(format!(
                                    "{}: cannot infer type arguments for struct `{}`; write `{}<...> {{ ... }}` or add a type annotation",
                                    line_no,
                                    display_source_name(name),
                                    display_source_name(name)
                                ))
                            }
                        }
                    } else {
                        return Err(format!(
                            "{}: cannot infer type arguments for struct `{}`; write `{}<...> {{ ... }}` or add a type annotation",
                            line_no,
                            display_source_name(name),
                            display_source_name(name)
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return Err(format!(
                            "{}: struct `{}` does not take type arguments",
                            line_no,
                            display_source_name(name)
                        ));
                    }
                    name
                };
                let info = self
                    .structs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, name))?;
                let mut seen: Vec<&str> = Vec::new();
                for (fname, _) in fields {
                    if !info.fields.iter().any(|(d, _)| d == fname) {
                        return Err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line_no, name, fname
                        ));
                    }
                    if seen.contains(&fname.as_str()) {
                        return Err(format!(
                            "{}: field `{}` given more than once in `{}` literal",
                            line_no, fname, name
                        ));
                    }
                    seen.push(fname.as_str());
                }
                if base.is_none() {
                    for (dname, _) in &info.fields {
                        if !seen.contains(&dname.as_str()) {
                            return Err(format!(
                                "{}: missing field `{}` in `{}` literal",
                                line_no, dname, name
                            ));
                        }
                    }
                }
                // Evaluate values in source order, then assemble the struct.
                let mut decls = String::new();
                let mut vals: Vec<(String, String)> = Vec::new();
                for (fname, fexpr) in fields {
                    let dt = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| *t)
                        .unwrap();
                    let (code, vt) = self.emit_expr_expected(fexpr, Some(dt))?;
                    if vt != dt {
                        return Err(format!(
                            "{}: field `{}` of struct `{}` expects {}, found {}",
                            line_no,
                            fname,
                            name,
                            dt.name(),
                            vt.name()
                        ));
                    }
                    let tmp = self.fresh("fld");
                    decls.push_str(&format!("{} {} = {}; ", dt.c_name(), tmp, code));
                    vals.push((fname.clone(), tmp));
                }
                let st_ty = struct_tag(name);
                let init_expr = if let Some(bexpr) = base {
                    let (bcode, bty) = self.emit_expr_expected(bexpr, Some(st_ty))?;
                    if bty != st_ty {
                        return Err(format!(
                            "{}: struct update `..` expects {}, found {}",
                            line_no,
                            st_ty.name(),
                            bty.name()
                        ));
                    }
                    bcode
                } else {
                    "{0}".to_string()
                };
                let stmp = self.fresh("st");
                let mut s = format!(
                    "({{ {}{} {} = {}; ",
                    decls,
                    st_ty.c_name(),
                    stmp,
                    init_expr
                );
                for (fname, tmp) in &vals {
                    s.push_str(&format!("{} = {}; ", c_field(&stmp, fname), tmp));
                }
                s.push_str(&format!("{}; }})", stmp));
                Ok((s, st_ty))
            }
            Expr::MapNew {
                value_ty,
                line: line_no,
            } => {
                let inner = match value_ty {
                    Some(t) => self.ctype_of(t)?,
                    None => match expected {
                        Some(CType::Map(inner)) => *inner,
                        _ => {
                            return Err(format!(
                                "{}: cannot infer the Map value type; write `Map<Int>()` or add a type annotation",
                                line_no
                            ))
                        }
                    },
                };
                if inner == CType::Unit {
                    return Err(format!("{}: Map value type cannot be Unit", line_no));
                }
                let ty = CType::Map(Box::leak(Box::new(inner)));
                Ok(("ram_map_new()".to_string(), ty))
            }
            Expr::EnumInit {
                enum_name,
                type_args,
                variant,
                args,
                line: line_no,
            } => {
                if enum_name == "Option" || enum_name == "Result" {
                    // Resolve concrete type arguments either from explicit
                    // `Option<Int>.None` / `Result<Int, Str>.Ok(1)` syntax, from
                    // the expected type, or (for `Option.Some(1)`) the payload.
                    let explicit: Option<Vec<CType>> = if type_args.is_empty() {
                        None
                    } else {
                        let mut v = Vec::new();
                        for t in type_args {
                            v.push(self.ctype_of(t)?);
                        }
                        Some(v)
                    };
                    let mut concrete: Option<Vec<CType>> = explicit.clone();
                    if concrete.is_none() {
                        if let Some(CType::Enum(n)) = expected {
                            if enum_base_name(n) == enum_name {
                                let info = self.enums.get(n).cloned().ok_or_else(|| {
                                    format!("{}: unknown built-in enum `{}`", line_no, n)
                                })?;
                                if enum_name == "Option" {
                                    concrete = Some(vec![info.variants[0].fields[0]]);
                                } else {
                                    concrete = Some(vec![
                                        info.variants[0].fields[0],
                                        info.variants[1].fields[0],
                                    ]);
                                }
                            }
                        }
                    }
                    if concrete.is_none() && enum_name == "Option" && variant == "Some" {
                        // Evaluate the payload once to infer T; expected payload
                        // type is not known before that.
                        if args.len() != 1 {
                            return Err(format!(
                                "{}: variant `Option.Some` expects 1 value, got {}",
                                line_no,
                                args.len()
                            ));
                        }
                        let (code, vt) = self.emit_expr(&args[0])?;
                        if vt == CType::Unit {
                            return Err(format!("{}: Option.Some cannot hold Unit", line_no));
                        }
                        let etag = self.builtin_enum_ct("Option", &[vt]);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = 0; {}.p0 = {}; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tmp,
                                store_u64(vt, &code),
                                tmp
                            ),
                            etag,
                        ));
                    }
                    let concrete = match concrete {
                        Some(c) => c,
                        None => {
                            if enum_name == "Option" {
                                return Err(format!(
                                    "{}: cannot infer the type of `Option.{}`; write `Option<Int>.{}` (for example `Option<Int>.None`) or add a type annotation",
                                    line_no, variant, variant
                                ));
                            }
                            return Err(format!(
                                "{}: cannot infer the type of `Result.{}`; write `Result<T, E>.{}` (for example `Result<Int, Str>.Ok(1)`) or add a type annotation",
                                line_no, variant, variant
                            ));
                        }
                    };
                    if enum_name == "Option" && concrete.len() != 1 {
                        return Err(format!(
                            "{}: `Option` expects 1 type argument, got {}",
                            line_no,
                            concrete.len()
                        ));
                    }
                    if enum_name == "Result" && concrete.len() != 2 {
                        return Err(format!(
                            "{}: `Result` expects 2 type arguments, got {}",
                            line_no,
                            concrete.len()
                        ));
                    }
                    let (fields, tag): (Vec<CType>, usize) =
                        match (enum_name.as_str(), variant.as_str()) {
                            ("Option", "Some") => (vec![concrete[0]], 0),
                            ("Option", "None") => (vec![], 1),
                            ("Result", "Ok") => (vec![concrete[0]], 0),
                            ("Result", "Err") => (vec![concrete[1]], 1),
                            _ => {
                                return Err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    line_no, enum_name, variant
                                ))
                            }
                        };
                    if args.len() != fields.len() {
                        return Err(format!(
                            "{}: variant `{}.{}` expects {} value(s), got {}",
                            line_no,
                            enum_name,
                            variant,
                            fields.len(),
                            args.len()
                        ));
                    }
                    let etag = self.builtin_enum_ct(enum_name, &concrete);
                    let tmp = self.fresh("en");
                    let mut code = format!(
                        "({{ {} {} = {{0}}; {}.tag = {}; ",
                        etag.c_name(),
                        tmp,
                        tmp,
                        tag
                    );
                    for (i, a) in args.iter().enumerate() {
                        let ft = fields[i];
                        let (ac, vt) = self.emit_expr_expected(a, Some(ft))?;
                        if vt != ft {
                            return Err(format!(
                                "{}: value for `{}.{}` field {} expects {}, found {}",
                                line_no,
                                enum_name,
                                variant,
                                i + 1,
                                ft.name(),
                                vt.name()
                            ));
                        }
                        code.push_str(&format!("{}.p{} = {}; ", tmp, i, store_u64(ft, &ac)));
                    }
                    code.push_str(&format!("{}; }})", tmp));
                    return Ok((code, etag));
                }
                let specialized_enum: String;
                let enum_name: &str = if self.generic_enums.contains_key(enum_name.as_str()) {
                    if !type_args.is_empty() {
                        specialized_enum =
                            self.specialize_generic_args(enum_name, type_args, true)?;
                        &specialized_enum
                    } else if let Some(CType::Enum(n)) = expected {
                        match self.origins.get(n) {
                            Some(Type::Generic(base, _)) if base == enum_name => n,
                            _ => {
                                return Err(format!(
                                    "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                                    line_no,
                                    display_source_name(enum_name),
                                    display_source_name(enum_name),
                                    variant
                                ))
                            }
                        }
                    } else {
                        return Err(format!(
                            "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                            line_no,
                            display_source_name(enum_name),
                            display_source_name(enum_name),
                            variant
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return Err(format!(
                            "{}: enum `{}` does not take type arguments",
                            line_no,
                            display_source_name(enum_name)
                        ));
                    }
                    enum_name
                };
                let info = self
                    .enums
                    .get(enum_name)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown enum `{}`", line_no, enum_name))?;
                let (tag, vinfo) = info
                    .variants
                    .iter()
                    .enumerate()
                    .find(|(_, v)| &v.name == variant)
                    .ok_or_else(|| {
                        format!(
                            "{}: enum `{}` has no variant `{}`",
                            line_no, enum_name, variant
                        )
                    })?;
                if args.len() != vinfo.fields.len() {
                    return Err(format!(
                        "{}: variant `{}.{}` expects {} value(s), got {}",
                        line_no,
                        enum_name,
                        variant,
                        vinfo.fields.len(),
                        args.len()
                    ));
                }
                let etag = enum_tag(enum_name);
                let tmp = self.fresh("en");
                let mut s = format!(
                    "({{ {} {} = {{0}}; {}.tag = {}; ",
                    etag.c_name(),
                    tmp,
                    tmp,
                    tag
                );
                for (i, a) in args.iter().enumerate() {
                    let ft = vinfo.fields[i];
                    let (code, vt) = self.emit_expr_expected(a, Some(ft))?;
                    if vt != ft {
                        return Err(format!(
                            "{}: value for `{}.{}` field {} expects {}, found {}",
                            line_no,
                            enum_name,
                            variant,
                            i + 1,
                            ft.name(),
                            vt.name()
                        ));
                    }
                    s.push_str(&format!("{}.p{} = {}; ", tmp, i, store_u64(ft, &code)));
                }
                s.push_str(&format!("{}; }})", tmp));
                Ok((s, etag))
            }
            Expr::Match {
                scrutinee,
                arms,
                line: line_no,
            } => {
                let (sc, st) = self.emit_expr(scrutinee)?;
                {
                    let view = self.match_view();
                    check_match(&view, &st, arms, *line_no)?;
                }
                let mtmp = self.fresh("m");
                let mut compiled: Vec<(String, String, String, String, CType)> = Vec::new();
                let mut result_ty: Option<CType> = None;
                for arm in arms {
                    self.scopes.push(HashMap::new());
                    let bindings_res = {
                        let view = self.match_view();
                        pattern_bindings(&view, &st, &arm.pattern)
                    };
                    let arm_res: Result<(String, String, String, String, CType), String> = (|| {
                        let bindings = bindings_res?;
                        let pat_line = pattern_line(&arm.pattern);
                        let mut decls = String::new();
                        for (name, bty) in bindings {
                            if bty == CType::Unit {
                                return Err(format!(
                                    "{}: cannot bind `{}` to a Unit value",
                                    pat_line, name
                                ));
                            }
                            self.declare_var(&name, Var::local(bty, false), pat_line)?;
                            decls.push_str(&format!(
                                "{} {} = {}; ",
                                bty.c_name(),
                                c_var(&name),
                                bty.default_value()
                            ));
                        }
                        let cond = self.emit_pattern_condition(&arm.pattern, &mtmp, st)?;
                        let guard = match &arm.guard {
                            None => "1".to_string(),
                            Some((gexpr, gline)) => {
                                let (gc, gt) = self.emit_expr(gexpr)?;
                                if gt == CType::Bool {
                                    gc
                                } else {
                                    return Err(format!(
                                        "{}: `match` guard must be Bool, found {}",
                                        gline,
                                        gt.name()
                                    ));
                                }
                            }
                        };
                        let (bc, bt) = self.emit_expr_expected(&arm.body, expected)?;
                        Ok((decls, cond, guard, bc, bt))
                    })(
                    );
                    self.scopes.pop();
                    let (decls, cond, guard, bc, bt) = arm_res?;
                    match result_ty {
                        None => result_ty = Some(bt),
                        Some(rt) => {
                            if rt != bt {
                                return Err(format!(
                                    "`match` arms have different types: {} and {}",
                                    rt.name(),
                                    bt.name()
                                ));
                            }
                        }
                    }
                    compiled.push((decls, cond, guard, bc, bt));
                }
                let rt = result_ty.unwrap_or(CType::Unit);
                let done = self.fresh("done");
                let res = self.fresh("res");
                let mut s = if st == CType::Unit {
                    format!("({{ {}; ", sc)
                } else {
                    format!("({{ {} {} = {}; ", st.c_name(), mtmp, sc)
                };
                if rt == CType::Unit {
                    s.push_str(&format!("int {} = 0; ", done));
                } else {
                    s.push_str(&format!(
                        "{} {} = {}; int {} = 0; ",
                        rt.c_name(),
                        res,
                        rt.default_value(),
                        done
                    ));
                }
                for (decls, cond, guard, body, _) in &compiled {
                    if rt == CType::Unit {
                        s.push_str(&format!(
                            "if (!{}) {{ {} if ({}) {{ if ({}) {{ {} = 1; (void)({}); }} }} }} ",
                            done, decls, cond, guard, done, body
                        ));
                    } else {
                        s.push_str(&format!(
                            "if (!{}) {{ {} if ({}) {{ if ({}) {{ {} = 1; {} = {}; }} }} }} ",
                            done, decls, cond, guard, done, res, body
                        ));
                    }
                }
                s.push_str(&format!(
                    "if (!{}) ram_fatal(\"no match arm matched\"); ",
                    done
                ));
                if rt == CType::Unit {
                    s.push_str("(void)0; })");
                } else {
                    s.push_str(&format!("{}; }})", res));
                }
                Ok((s, rt))
            }
            Expr::Field {
                target,
                field,
                line: line_no,
            } => {
                // `Option.None`: built-in unit variant, resolved from context.
                if let Expr::Ident { name, .. } = target.as_ref() {
                    if name == "Option" || name == "Result" {
                        if name != "Option" || field != "None" {
                            return Err(format!(
                                "{}: `{}.{}` is not a unit variant; write its payload arguments, e.g. `{}.{}(...)`, and give explicit type arguments when needed",
                                line_no, name, field, name, field
                            ));
                        }
                        let resolved = match expected {
                            Some(CType::Enum(n)) if enum_base_name(n) == "Option" => {
                                self.enums.get(n).map(|_| n)
                            }
                            _ => None,
                        };
                        let ename = match resolved {
                            Some(n) => n.to_string(),
                            None => {
                                return Err(format!(
                                    "{}: cannot infer the type of `Option.None`; write `Option<Int>.None` (for example) or add a type annotation",
                                    line_no
                                ))
                            }
                        };
                        let etag = enum_tag(&ename);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = 1; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tmp
                            ),
                            etag,
                        ));
                    }
                }
                // `List.Nil`: inferred unit variant of a generic user enum.
                if let Expr::Ident { name, .. } = target.as_ref() {
                    if self.generic_enums.contains_key(name.as_str()) {
                        let ename = match expected {
                            Some(CType::Enum(n)) => match self.origins.get(n) {
                                Some(Type::Generic(base, _)) if base == name => n,
                                _ => "",
                            },
                            _ => "",
                        };
                        if ename.is_empty() {
                            return Err(format!(
                                "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                                line_no,
                                display_source_name(name),
                                display_source_name(name),
                                field
                            ));
                        }
                        let info = self.enums.get(ename).cloned().ok_or_else(|| {
                            format!("{}: unknown enum `{}`", line_no, display_source_name(name))
                        })?;
                        let (tag, vinfo) = match info
                            .variants
                            .iter()
                            .enumerate()
                            .find(|(_, v)| &v.name == field)
                        {
                            Some(x) => x,
                            None => {
                                return Err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    line_no,
                                    display_source_name(name),
                                    field
                                ))
                            }
                        };
                        if !vinfo.fields.is_empty() {
                            return Err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line_no,
                                display_source_name(name),
                                field,
                                vinfo.fields.len()
                            ));
                        }
                        let etag = enum_tag(ename);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = {}; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tag,
                                tmp
                            ),
                            etag,
                        ));
                    }
                }
                // `Color.Red`: a unit enum variant when the target names an enum.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if let Some(info) = self.enums.get(name.as_str()).cloned() {
                        let (tag, vinfo) = match info
                            .variants
                            .iter()
                            .enumerate()
                            .find(|(_, v)| &v.name == field)
                        {
                            Some(x) => x,
                            None => {
                                return Err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    iline, name, field
                                ))
                            }
                        };
                        if !vinfo.fields.is_empty() {
                            return Err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line_no,
                                name,
                                field,
                                vinfo.fields.len()
                            ));
                        }
                        let etag = enum_tag(name);
                        let tmp = self.fresh("en");
                        return Ok((
                            format!(
                                "({{ {} {} = {{0}}; {}.tag = {}; {}; }})",
                                etag.c_name(),
                                tmp,
                                tmp,
                                tag,
                                tmp
                            ),
                            etag,
                        ));
                    }
                }
                let (tc, tt) = self.emit_expr(target)?;
                let sname = match tt {
                    CType::Struct(n) => n.to_string(),
                    _ => {
                        return Err(format!(
                            "{}: cannot access field `{}` on a value of type {}",
                            line_no,
                            field,
                            tt.name()
                        ))
                    }
                };
                let info = self
                    .structs
                    .get(&sname)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, sname))?;
                let fty = info
                    .fields
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, t)| *t)
                    .ok_or_else(|| {
                        format!("{}: struct `{}` has no field `{}`", line_no, sname, field)
                    })?;
                let tmp = self.fresh("st");
                Ok((
                    format!(
                        "({{ {} {} = {}; {}; }})",
                        tt.c_name(),
                        tmp,
                        tc,
                        c_field(&tmp, field)
                    ),
                    fty,
                ))
            }
            Expr::FieldAssign {
                name,
                path,
                op,
                value,
                line: line_no,
            } => {
                let var = self
                    .lookup_var(name)
                    .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                if !var.mutable {
                    return Err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line_no, name
                    ));
                }
                // Resolve the path `a.b.c` to a C lvalue `v_a.f_b.f_c`.
                let mut fe = c_var(name);
                let mut cur_ty = var.ty;
                for (i, seg) in path.iter().enumerate() {
                    let sname = match cur_ty {
                        CType::Struct(n) => n.to_string(),
                        _ => {
                            return Err(if i == 0 {
                                format!(
                                    "{}: cannot assign a field of a value of type {} (only structs support `var.field = value`)",
                                    line_no,
                                    cur_ty.name()
                                )
                            } else {
                                format!(
                                    "{}: cannot assign field `{}` on a value of type {} (not a struct)",
                                    line_no,
                                    seg,
                                    cur_ty.name()
                                )
                            })
                        }
                    };
                    let info = self
                        .structs
                        .get(&sname)
                        .cloned()
                        .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, sname))?;
                    let ft = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == seg)
                        .map(|(_, t)| *t)
                        .ok_or_else(|| {
                            format!("{}: struct `{}` has no field `{}`", line_no, sname, seg)
                        })?;
                    fe = c_field(&fe, seg);
                    cur_ty = ft;
                }
                let fty = cur_ty;
                let field_name = path.last().cloned().unwrap_or_default();
                let (vc, vt) = match op {
                    None => self.emit_expr_expected(value, Some(fty))?,
                    Some(_) => self.emit_expr(value)?,
                };
                let vtmp = self.fresh("v");
                match op {
                    None => {
                        if vt != fty {
                            return Err(format!(
                                "{}: cannot store {} in field `{}` of type {}",
                                line_no,
                                vt.name(),
                                field_name,
                                fty.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ {} {} = {}; {} = {}; {}; }})",
                                fty.c_name(),
                                vtmp,
                                vc,
                                fe,
                                vtmp,
                                vtmp
                            ),
                            fty,
                        ))
                    }
                    Some(bop) => {
                        let otmp = self.fresh("old");
                        let (rhs, rhs_ty) = self.binop_code(*bop, fty, &otmp, vt, &vc, *line_no)?;
                        if rhs_ty != fty {
                            return Err(format!(
                                "{}: cannot store {} in field `{}` of type {}",
                                line_no,
                                rhs_ty.name(),
                                field_name,
                                fty.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ {} {} = {}; {} {} = {}; {} = {}; {}; }})",
                                fty.c_name(),
                                otmp,
                                fe,
                                fty.c_name(),
                                vtmp,
                                rhs,
                                fe,
                                vtmp,
                                vtmp
                            ),
                            fty,
                        ))
                    }
                }
            }
            Expr::Ident {
                name,
                line: line_no,
            } => {
                if let Some(v) = self.lookup_var(name) {
                    let code = v.c_expr.unwrap_or_else(|| c_var(name));
                    return Ok((code, v.ty));
                }
                if self.fns.contains_key(name) {
                    return self.emit_named_function_value(name, *line_no);
                }
                if self.generic_fns.contains_key(name) {
                    return Err(format!(
                        "{}: generic function `{}` cannot be used as a value; wrap it in a lambda or call it with explicit type arguments",
                        line_no,
                        display_source_name(name)
                    ));
                }
                Err(format!("{}: undefined variable `{}`", line_no, name))
            }
            Expr::Await {
                expr,
                line: line_no,
            } => {
                let (c, t) = self.emit_expr(expr)?;
                if t != CType::Int {
                    return Err(format!(
                        "{}: `await`/`pratiksha` expects an Int async task handle, found {}",
                        line_no,
                        t.name()
                    ));
                }
                Ok((format!("ram_task_join({})", c), CType::Int))
            }
            Expr::Unary {
                op,
                expr,
                line: line_no,
            } => {
                let (c, t) = self.emit_expr(expr)?;
                match op {
                    UnOp::Neg => {
                        if t == CType::Int {
                            Ok((format!("(-({}))", c), CType::Int))
                        } else if t == CType::Float {
                            Ok((format!("(-({}))", c), CType::Float))
                        } else if let Ok(ast_ty) = self.ctype_to_ast(t) {
                            let tref = TraitRef {
                                name: "Neg".to_string(),
                                args: Vec::new(),
                                assoc: Vec::new(),
                            };
                            if self.type_implements_cg(&ast_ty, &tref, 0) {
                                let (key, info) = self.resolve_impl_method(
                                    Some(&tref),
                                    "neg",
                                    &ast_ty,
                                    *line_no,
                                )?;
                                if info.params.len() != 1 || info.mutable_receiver {
                                    return Err(format!(
                                        "{}: operator method `Neg.neg` has an invalid signature",
                                        line_no
                                    ));
                                }
                                Ok((format!("{}({})", c_fn(&key), c), info.ret))
                            } else {
                                Err(format!(
                                    "{}: cannot apply unary `-` to {}",
                                    line_no,
                                    t.name()
                                ))
                            }
                        } else {
                            Err(format!(
                                "{}: cannot apply unary `-` to {}",
                                line_no,
                                t.name()
                            ))
                        }
                    }
                    UnOp::Not => {
                        if t == CType::Bool {
                            Ok((format!("(!({}))", c), CType::Bool))
                        } else {
                            Err(format!(
                                "{}: cannot apply unary `!` to {}",
                                line_no,
                                t.name()
                            ))
                        }
                    }
                }
            }
            Expr::Binary {
                op,
                lhs,
                rhs,
                line: line_no,
            } => {
                if matches!(op, BinOp::And | BinOp::Or) {
                    let (lc, lt) = self.emit_expr(lhs)?;
                    let (rc, rt) = self.emit_expr(rhs)?;
                    if lt != CType::Bool || rt != CType::Bool {
                        return Err(format!(
                            "{}: `{}` requires Bool operands, found {} and {}",
                            line_no,
                            op.symbol(),
                            lt.name(),
                            rt.name()
                        ));
                    }
                    return Ok((format!("({} {} {})", lc, op.symbol(), rc), CType::Bool));
                }
                let (lc, lt) = self.emit_expr(lhs)?;
                let (rc, rt) = self.emit_expr(rhs)?;
                self.binop_code(*op, lt, &lc, rt, &rc, *line_no)
            }
            Expr::Call {
                name,
                type_args,
                args,
                line: line_no,
            } => self.emit_call(name, type_args, args, *line_no, expected),
            Expr::MethodCall {
                receiver,
                method,
                args,
                line: line_no,
            } => self.emit_method_call(None, receiver, method, args, *line_no),
            Expr::TraitCall {
                trait_name,
                trait_args,
                trait_assoc,
                method,
                args,
                line: line_no,
            } => {
                if args.is_empty() {
                    return Err(format!(
                        "{}: trait method call `{}.{}` needs a receiver argument",
                        line_no,
                        strip_module_prefixes(trait_name),
                        method
                    ));
                }
                let tref = TraitRef {
                    name: trait_name.clone(),
                    args: trait_args.clone(),
                    assoc: trait_assoc.clone(),
                };
                self.emit_method_call(Some(&tref), &args[0], method, &args[1..], *line_no)
            }
            Expr::CallValue {
                callee,
                args,
                line: line_no,
            } => {
                let (cc, ct) = self.emit_expr(callee)?;
                let fty = match ct {
                    CType::Func(_, _) => ct,
                    other => {
                        return Err(format!(
                            "{}: this expression has type {} and is not callable",
                            line_no,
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
                self.emit_closure_invoke(&cc, fty, acodes, *line_no)
            }
            Expr::Lambda {
                params,
                ret,
                body,
                line: line_no,
            } => self.emit_lambda(params, ret, body, *line_no, expected),
            Expr::Index {
                target,
                index,
                line: line_no,
            } => {
                let (tc, tt) = self.emit_expr(target)?;
                let (ic, it) = self.emit_expr(index)?;
                if let CType::Map(inner) = tt {
                    if it != CType::Str {
                        return Err(format!(
                            "{}: map key must be Str, found {}",
                            line_no,
                            it.name()
                        ));
                    }
                    let et = self.builtin_enum_ct("Option", &[*inner]);
                    let etn = et.c_name();
                    let mtmp = self.fresh("m");
                    let ktmp = self.fresh("k");
                    let otmp = self.fresh("opt");
                    let raw = self.fresh("raw");
                    return Ok((
                        format!(
                            "({{ RamMap* {} = {}; const char* {} = {}; {} {} = {{0}}; uint64_t {} = 0; if (ram_map_lookup({}, {}, &{})) {{ {}.tag = 0; {}.p0 = {}; }} else {{ {}.tag = 1; }} {}; }})",
                            mtmp, tc, ktmp, ic, etn, otmp, raw, mtmp, ktmp, raw, otmp, otmp, raw, otmp, otmp
                        ),
                        et,
                    ));
                }
                if it != CType::Int {
                    return Err(format!(
                        "{}: index must be Int, found {}",
                        line_no,
                        it.name()
                    ));
                }
                let itmp = self.fresh("i");
                if tt == CType::Str {
                    let stmp = self.fresh("str");
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; int64_t {} = {}; ram_str_at({}, {}); }})",
                            stmp, tc, itmp, ic, stmp, itmp
                        ),
                        CType::Str,
                    ));
                }
                let elem = tt.elem().ok_or_else(|| {
                    format!("{}: cannot index a value of type {}", line_no, tt.name())
                })?;
                let atmp = self.fresh("arr");
                Ok((
                    format!(
                        "({{ RamArr* {} = {}; int64_t {} = {}; {}; }})",
                        atmp,
                        tc,
                        itmp,
                        ic,
                        load_from(elem, &atmp, &itmp)
                    ),
                    elem,
                ))
            }
            Expr::Slice {
                target,
                start,
                end,
                line: line_no,
            } => {
                let (tc, tt) = self.emit_expr(target)?;
                let start_code = match start {
                    Some(s_expr) => {
                        let (sc, st) = self.emit_expr(s_expr)?;
                        if st != CType::Int {
                            return Err(format!(
                                "{}: slice bounds must be Int, found {}",
                                line_no,
                                st.name()
                            ));
                        }
                        sc
                    }
                    None => "0".to_string(),
                };
                let end_code = match end {
                    Some(e_expr) => {
                        let (ec, et) = self.emit_expr(e_expr)?;
                        if et != CType::Int {
                            return Err(format!(
                                "{}: slice bounds must be Int, found {}",
                                line_no,
                                et.name()
                            ));
                        }
                        Some(ec)
                    }
                    None => None,
                };
                let stmp = self.fresh("sl");
                let etmp = self.fresh("el");
                if tt == CType::Str {
                    let ttmp = self.fresh("str");
                    let ec = end_code.unwrap_or_else(|| format!("ram_str_len({})", ttmp));
                    return Ok((
                        format!(
                            "({{ const char* {} = {}; int64_t {} = {}; int64_t {} = {}; ram_str_slice({}, {}, {}); }})",
                            ttmp, tc, stmp, start_code, etmp, ec, ttmp, stmp, etmp
                        ),
                        CType::Str,
                    ));
                }
                let elem = tt.elem().ok_or_else(|| {
                    format!("{}: cannot slice a value of type {}", line_no, tt.name())
                })?;
                let atmp = self.fresh("arr");
                let ntmp = self.fresh("n");
                let rtmp = self.fresh("res");
                let jtmp = self.fresh("j");
                let ec = end_code.unwrap_or_else(|| ntmp.clone());
                let pushed = store_u64(elem, &load_from(elem, &atmp, &jtmp));
                let mut code = String::from("({ ");
                code.push_str(&format!("RamArr* {} = {}; ", atmp, tc));
                code.push_str(&format!("int64_t {} = {}->len; ", ntmp, atmp));
                code.push_str(&format!("int64_t {} = {}; ", stmp, start_code));
                code.push_str(&format!("int64_t {} = {}; ", etmp, ec));
                code.push_str(&format!("ram_slice_check({}, {}, {}); ", stmp, etmp, ntmp));
                code.push_str(&format!(
                    "RamArr* {} = ram_arr_new({} - {}); ",
                    rtmp, etmp, stmp
                ));
                code.push_str(&format!(
                    "for (int64_t {} = {}; {} < {}; {}++) {{ ram_arr_push({}, {}); }} ",
                    jtmp, stmp, jtmp, etmp, jtmp, rtmp, pushed
                ));
                code.push_str(&format!("{}; }})", rtmp));
                Ok((code, tt))
            }
            Expr::Assign {
                name,
                op,
                value,
                line: line_no,
            } => {
                let var = self
                    .lookup_var(name)
                    .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                if !var.mutable {
                    return Err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line_no, name
                    ));
                }
                let (vc, vt) = match op {
                    None => self.emit_expr_expected(value, Some(var.ty))?,
                    Some(_) => self.emit_expr(value)?,
                };
                let (rhs_code, rhs_ty) = match op {
                    None => (vc, vt),
                    Some(bop) => self.binop_code(*bop, var.ty, &c_var(name), vt, &vc, *line_no)?,
                };
                if rhs_ty != var.ty {
                    return Err(format!(
                        "{}: cannot assign {} to variable `{}` of type {}",
                        line_no,
                        rhs_ty.name(),
                        name,
                        var.ty.name()
                    ));
                }
                Ok((format!("({} = {})", c_var(name), rhs_code), var.ty))
            }
            Expr::IndexAssign {
                name,
                index,
                op,
                value,
                line: line_no,
            } => {
                let var = self
                    .lookup_var(name)
                    .ok_or_else(|| format!("{}: undefined variable `{}`", line_no, name))?;
                if !var.mutable {
                    return Err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line_no, name
                    ));
                }
                if let CType::Map(inner) = var.ty {
                    let val_ty = *inner;
                    let (kc, kt) = self.emit_expr(index)?;
                    if kt != CType::Str {
                        return Err(format!(
                            "{}: map key must be Str, found {}",
                            line_no,
                            kt.name()
                        ));
                    }
                    let (vc, vt) = match op {
                        None => self.emit_expr_expected(value, Some(val_ty))?,
                        Some(_) => self.emit_expr(value)?,
                    };
                    let mtmp = self.fresh("m");
                    let ktmp = self.fresh("k");
                    let vtmp = self.fresh("v");
                    match op {
                        None => {
                            if vt != val_ty {
                                return Err(format!(
                                    "{}: cannot store {} in map of {}",
                                    line_no,
                                    vt.name(),
                                    val_ty.name()
                                ));
                            }
                            return Ok((
                                format!(
                                    "({{ RamMap* {} = {}; const char* {} = {}; {} {} = {}; ram_map_set({}, {}, {}); {}; }})",
                                    mtmp,
                                    c_var(name),
                                    ktmp,
                                    kc,
                                    val_ty.c_name(),
                                    vtmp,
                                    vc,
                                    mtmp,
                                    ktmp,
                                    store_u64(val_ty, &vtmp),
                                    vtmp
                                ),
                                val_ty,
                            ));
                        }
                        Some(bop) => {
                            let raw = self.fresh("raw");
                            let old = self.fresh("old");
                            let (combined, res_ty) =
                                self.binop_code(*bop, val_ty, &old, vt, &vc, *line_no)?;
                            if res_ty != val_ty {
                                return Err(format!(
                                    "{}: cannot store {} in map of {}",
                                    line_no,
                                    res_ty.name(),
                                    val_ty.name()
                                ));
                            }
                            return Ok((
                                format!(
                                    "({{ RamMap* {} = {}; const char* {} = {}; uint64_t {} = 0; if (!ram_map_lookup({}, {}, &{})) {{ fprintf(stderr, \"error: %d: map key `%s` not found for compound assignment\\n\", {}, {}); exit(1); }} {} {} = {}; {} {} = {}; ram_map_set({}, {}, {}); {}; }})",
                                    mtmp,
                                    c_var(name),
                                    ktmp,
                                    kc,
                                    raw,
                                    mtmp,
                                    ktmp,
                                    raw,
                                    line_no,
                                    ktmp,
                                    val_ty.c_name(),
                                    old,
                                    decode_u64(val_ty, &raw),
                                    val_ty.c_name(),
                                    vtmp,
                                    combined,
                                    mtmp,
                                    ktmp,
                                    store_u64(val_ty, &vtmp),
                                    vtmp
                                ),
                                val_ty,
                            ));
                        }
                    }
                }
                let elem = var.ty.elem().ok_or_else(|| {
                    format!(
                        "{}: cannot index-assign a value of type {}",
                        line_no,
                        var.ty.name()
                    )
                })?;
                let (ic, it) = self.emit_expr(index)?;
                if it != CType::Int {
                    return Err(format!(
                        "{}: array index must be Int, found {}",
                        line_no,
                        it.name()
                    ));
                }
                let (vc, vt) = match op {
                    None => self.emit_expr_expected(value, Some(elem))?,
                    Some(_) => self.emit_expr(value)?,
                };
                let atmp = self.fresh("arr");
                let itmp = self.fresh("i");
                let vtmp = self.fresh("v");
                match op {
                    None => {
                        if vt != elem {
                            return Err(format!(
                                "{}: cannot store {} in array of {}",
                                line_no,
                                vt.name(),
                                elem.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ RamArr* {} = {}; int64_t {} = {}; {} {} = {}; ram_arr_set({}, {}, {}); {}; }})",
                                atmp,
                                c_var(name),
                                itmp,
                                ic,
                                elem.c_name(),
                                vtmp,
                                vc,
                                atmp,
                                itmp,
                                store_u64(elem, &vtmp),
                                vtmp
                            ),
                            elem,
                        ))
                    }
                    Some(bop) => {
                        let otmp = self.fresh("old");
                        let load = load_from(elem, &atmp, &itmp);
                        let (rhs, rhs_ty) =
                            self.binop_code(*bop, elem, &otmp, vt, &vc, *line_no)?;
                        if rhs_ty != elem {
                            return Err(format!(
                                "{}: cannot store {} in array of {}",
                                line_no,
                                rhs_ty.name(),
                                elem.name()
                            ));
                        }
                        Ok((
                            format!(
                                "({{ RamArr* {} = {}; int64_t {} = {}; {} {} = {}; {} {} = {}; ram_arr_set({}, {}, {}); {}; }})",
                                atmp,
                                c_var(name),
                                itmp,
                                ic,
                                elem.c_name(),
                                otmp,
                                load,
                                elem.c_name(),
                                vtmp,
                                rhs,
                                atmp,
                                itmp,
                                store_u64(elem, &vtmp),
                                vtmp
                            ),
                            elem,
                        ))
                    }
                }
            }
            Expr::Try {
                expr,
                line: line_no,
            } => {
                let ret = match self.fn_ret {
                    Some(r) => r,
                    None => {
                        return Err(format!(
                            "{}: `?` can only be used inside a function returning Option or Result",
                            line_no
                        ))
                    }
                };
                let (inner, it) = self.emit_expr_expected(expr, Some(ret))?;
                if it != ret {
                    return Err(format!(
                        "{}: `?` operand has type {}, but the function returns {}; they must match exactly",
                        line_no,
                        it.name(),
                        ret.name()
                    ));
                }
                let base = match ret {
                    CType::Enum(n) => enum_base_name(n).to_string(),
                    _ => {
                        return Err(format!(
                        "{}: `?` can only be used in a function returning Option or Result, not {}",
                        line_no,
                        ret.name()
                    ))
                    }
                };
                if base != "Option" && base != "Result" {
                    return Err(format!(
                        "{}: `?` can only be used in a function returning Option or Result, not {}",
                        line_no,
                        ret.name()
                    ));
                }
                let ename = match ret {
                    CType::Enum(n) => n.to_string(),
                    _ => unreachable!(),
                };
                let info = self
                    .enums
                    .get(&ename)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown built-in enum `{}`", line_no, ename))?;
                let ok_fields = info.variants[0].fields.clone();
                let payload = if ok_fields.is_empty() {
                    CType::Unit
                } else {
                    ok_fields[0]
                };
                let tmp = self.fresh("tryv");
                let decoded = decode_u64(payload, &format!("{}.p0", tmp));
                Ok((
                    format!(
                        "({{ {} {} = {}; if ({}.tag != 0) return {}; {}; }})",
                        ret.c_name(),
                        tmp,
                        inner,
                        tmp,
                        tmp,
                        decoded
                    ),
                    payload,
                ))
            }
            Expr::If {
                cond,
                then_body,
                else_branch,
            } => {
                let (c, ct) = self.emit_expr(cond)?;
                if ct != CType::Bool {
                    return Err(format!("`if` condition must be Bool, found {}", ct.name()));
                }
                let (then_code, then_ty) = self.emit_block_expr_expected(then_body, expected)?;
                match else_branch {
                    Some(eb) => {
                        let (else_code, else_ty) = self.emit_expr_expected(eb, expected)?;
                        if then_ty != else_ty {
                            return Err(format!(
                                "`if` branches have different types: {} and {}",
                                then_ty.name(),
                                else_ty.name()
                            ));
                        }
                        if then_ty == CType::Unit {
                            Ok((
                                format!(
                                    "({{ if ({}) {{ (void)({}); }} else {{ (void)({}); }} (void)0; }})",
                                    c, then_code, else_code
                                ),
                                CType::Unit,
                            ))
                        } else {
                            let tmp = self.fresh("if");
                            Ok((
                                format!(
                                    "({{ {} {}; if ({}) {{ {} = {}; }} else {{ {} = {}; }} {}; }})",
                                    then_ty.c_name(),
                                    tmp,
                                    c,
                                    tmp,
                                    then_code,
                                    tmp,
                                    else_code,
                                    tmp
                                ),
                                then_ty,
                            ))
                        }
                    }
                    None => Ok((
                        format!("({{ if ({}) {{ (void)({}); }} (void)0; }})", c, then_code),
                        CType::Unit,
                    )),
                }
            }
            Expr::Block(stmts) => self.emit_block_expr_expected(stmts, expected),
        }
    }

    pub(crate) fn emit_block_expr_expected(
        &mut self,
        stmts: &[Stmt],
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        self.scopes.push(HashMap::new());
        let mut buf = String::new();
        let n = stmts.len();
        let mut tail: Option<&Expr> = None;
        let mut i = 0;
        while i < n {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = &stmts[i] {
                    tail = Some(expr);
                    i += 1;
                    continue;
                }
            }
            self.emit_stmt(&stmts[i], &mut buf, 1)?;
            i += 1;
        }
        let res = if let Some(t) = tail {
            let (code, ty) = self.emit_expr_expected(t, expected)?;
            if ty == CType::Unit {
                // A block tail expression that returns Unit (for example a
                // println or push call) must not become `void tmp = ...`,
                // which is invalid C. Evaluate it for effect instead.
                Ok((
                    format!("({{ {} (void)({}); (void)0; }})", buf, code),
                    CType::Unit,
                ))
            } else {
                let tmp = self.fresh("blk");
                Ok((
                    format!(
                        "({{ {} {} {} = {}; {}; }})",
                        buf,
                        ty.c_name(),
                        tmp,
                        code,
                        tmp
                    ),
                    ty,
                ))
            }
        } else {
            Ok((format!("({{ {} (void)0; }})", buf), CType::Unit))
        };
        self.scopes.pop();
        res
    }

    pub(crate) fn binop_code(
        &mut self,
        op: BinOp,
        lt: CType,
        lc: &str,
        rt: CType,
        rc: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        use BinOp::*;

        // Explicit user operator traits take priority for non-primitive user
        // types. Primitive operators fall through to the built-in rules below.
        if let Some((trait_name, method, kind)) = operator_trait_info(op) {
            if let Ok(lt_ast) = self.ctype_to_ast(lt) {
                let tref = TraitRef {
                    name: trait_name.to_string(),
                    args: Vec::new(),
                    assoc: Vec::new(),
                };
                if self.type_implements_cg(&lt_ast, &tref, 0) {
                    let (key, info) =
                        self.resolve_impl_method(Some(&tref), method, &lt_ast, line_no)?;
                    if info.params.len() != 2 || info.mutable_receiver {
                        return Err(format!(
                            "{}: operator method `{}::{}` has an invalid signature",
                            line_no, trait_name, method
                        ));
                    }
                    if info.params[1].1 != rt {
                        return Err(format!(
                            "{}: operator `{}` on {} expects a right operand of type {}, found {}",
                            line_no,
                            op.symbol(),
                            lt.name(),
                            info.params[1].1.name(),
                            rt.name()
                        ));
                    }
                    let call = format!("{}({}, {})", c_fn(&key), lc, rc);
                    return match kind {
                        1 => Ok((call, CType::Bool)),
                        2 => Ok((format!("(!({}))", call), CType::Bool)),
                        3 => Ok((format!("({} < 0)", call), CType::Bool)),
                        4 => Ok((format!("({} <= 0)", call), CType::Bool)),
                        5 => Ok((format!("({} > 0)", call), CType::Bool)),
                        6 => Ok((format!("({} >= 0)", call), CType::Bool)),
                        _ => Ok((call, info.ret)),
                    };
                }
            }
        }

        // Tuples: deep/structural equality and lexicographical ordering on orderable elements.
        if matches!(lt, CType::Tuple(_)) || matches!(rt, CType::Tuple(_)) {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((self.eq_code(lt, lc, rc), CType::Bool)),
                Ne => Ok((format!("(!({}))", self.eq_code(lt, lc, rc)), CType::Bool)),
                Lt | Le | Gt | Ge => {
                    let Some(cmp_expr) = self.tuple_cmp_code(lt, lc, rc) else {
                        return Err(format!(
                            "{}: cannot apply `{}` to {} and {}",
                            line_no,
                            op.symbol(),
                            lt.name(),
                            rt.name()
                        ));
                    };
                    let sym = match op {
                        Lt => "< 0",
                        Le => "<= 0",
                        Gt => "> 0",
                        Ge => ">= 0",
                        _ => unreachable!(),
                    };
                    Ok((format!("(({}) {})", cmp_expr, sym), CType::Bool))
                }
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Arrays: equality is deep/structural; no ordering or arithmetic.
        if lt.is_array() || rt.is_array() {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            let eq = self.eq_code(lt, lc, rc);
            return match op {
                Eq => Ok((eq, CType::Bool)),
                Ne => Ok((format!("(!({}))", eq), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Maps: equality is structural and order-insensitive; no ordering.
        if matches!(lt, CType::Map(_)) || matches!(rt, CType::Map(_)) {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            let eq = self.eq_code(lt, lc, rc);
            return match op {
                Eq => Ok((eq, CType::Bool)),
                Ne => Ok((format!("(!({}))", eq), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Strings: + is sandhi (concatenation), comparisons are lexicographic.
        if lt == CType::Str || rt == CType::Str {
            if lt != CType::Str || rt != CType::Str {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Add => Ok((format!("ram_str_concat({}, {})", lc, rc), CType::Str)),
                Eq => Ok((format!("(strcmp({}, {}) == 0)", lc, rc), CType::Bool)),
                Ne => Ok((format!("(strcmp({}, {}) != 0)", lc, rc), CType::Bool)),
                Lt => Ok((format!("(strcmp({}, {}) < 0)", lc, rc), CType::Bool)),
                Le => Ok((format!("(strcmp({}, {}) <= 0)", lc, rc), CType::Bool)),
                Gt => Ok((format!("(strcmp({}, {}) > 0)", lc, rc), CType::Bool)),
                Ge => Ok((format!("(strcmp({}, {}) >= 0)", lc, rc), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to Str and Str",
                    line_no,
                    op.symbol()
                )),
            };
        }

        // Enums: equality compares variant tags and payload fields.
        if let (CType::Enum(ln), CType::Enum(rn)) = (lt, rt) {
            if ln != rn {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("{}({}, {})", enum_eq_fn(ln), lc, rc), CType::Bool)),
                Ne => Ok((
                    format!("(!{}({}, {}))", enum_eq_fn(ln), lc, rc),
                    CType::Bool,
                )),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Structs: equality compares every field structurally.
        if let (CType::Struct(ln), CType::Struct(rn)) = (lt, rt) {
            if ln != rn {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("{}({}, {})", struct_eq_fn(ln), lc, rc), CType::Bool)),
                Ne => Ok((
                    format!("(!{}({}, {}))", struct_eq_fn(ln), lc, rc),
                    CType::Bool,
                )),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Function values, trait objects and raw pointers: only identity equality.
        if matches!(lt, CType::Func(_, _) | CType::Dyn(_) | CType::RawPtr)
            || matches!(rt, CType::Func(_, _) | CType::Dyn(_) | CType::RawPtr)
        {
            if lt != rt {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("(({}) == ({}))", lc, rc), CType::Bool)),
                Ne => Ok((format!("(({}) != ({}))", lc, rc), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                )),
            };
        }

        // Bools: only equality.
        if lt == CType::Bool || rt == CType::Bool {
            if lt != CType::Bool || rt != CType::Bool {
                return Err(format!(
                    "{}: cannot apply `{}` to {} and {}",
                    line_no,
                    op.symbol(),
                    lt.name(),
                    rt.name()
                ));
            }
            return match op {
                Eq => Ok((format!("({} == {})", lc, rc), CType::Bool)),
                Ne => Ok((format!("({} != {})", lc, rc), CType::Bool)),
                _ => Err(format!(
                    "{}: cannot apply `{}` to Bool",
                    line_no,
                    op.symbol()
                )),
            };
        }

        // Numbers, with Int -> Float promotion for mixed operands.
        if !lt.is_num() || !rt.is_num() {
            return Err(format!(
                "{}: cannot apply `{}` to {} and {}",
                line_no,
                op.symbol(),
                lt.name(),
                rt.name()
            ));
        }
        let (l2, r2, num_ty) = if lt == rt {
            (lc.to_string(), rc.to_string(), lt)
        } else {
            let l2 = if lt == CType::Int {
                format!("((double)({}))", lc)
            } else {
                lc.to_string()
            };
            let r2 = if rt == CType::Int {
                format!("((double)({}))", rc)
            } else {
                rc.to_string()
            };
            (l2, r2, CType::Float)
        };
        match op {
            Add | Sub | Mul | Div => {
                if num_ty == CType::Int && op == Div {
                    Ok((format!("ram_div({}, {}, 0)", l2, r2), CType::Int))
                } else {
                    Ok((format!("({} {} {})", l2, op.symbol(), r2), num_ty))
                }
            }
            Mod => {
                if num_ty == CType::Int {
                    Ok((format!("ram_div({}, {}, 1)", l2, r2), CType::Int))
                } else {
                    Ok((format!("fmod({}, {})", l2, r2), CType::Float))
                }
            }
            Eq | Ne | Lt | Le | Gt | Ge => {
                Ok((format!("({} {} {})", l2, op.symbol(), r2), CType::Bool))
            }
            And | Or => unreachable!("logical ops are handled in emit_expr"),
        }
    }

    pub(crate) fn tuple_cmp_code(&mut self, ty: CType, lc: &str, rc: &str) -> Option<String> {
        let CType::Tuple(elems) = ty else {
            return None;
        };
        let lt_var = self.fresh("tl");
        let rt_var = self.fresh("tr");
        let res_var = self.fresh("tcmp");
        let mut body = format!(
            "({{ RamTuple* {lt_var} = {lc}; RamTuple* {rt_var} = {rc}; int {res_var} = 0; "
        );
        for (i, &et) in elems.iter().enumerate() {
            let lv = self.fresh("te");
            let rv = self.fresh("te");
            let lraw = format!("ram_tuple_get({lt_var}, {i})");
            let rraw = format!("ram_tuple_get({rt_var}, {i})");
            let cmp_step = match et {
                CType::Int | CType::Bool => format!(
                    "if ({res_var} == 0) {{ {} {lv} = {}; {} {rv} = {}; if ({lv} < {rv}) {res_var} = -1; else if ({lv} > {rv}) {res_var} = 1; }} ",
                    et.c_name(), decode_u64(et, &lraw),
                    et.c_name(), decode_u64(et, &rraw)
                ),
                CType::Float => format!(
                    "if ({res_var} == 0) {{ double {lv} = {}; double {rv} = {}; if ({lv} < {rv}) {res_var} = -1; else if ({lv} > {rv}) {res_var} = 1; }} ",
                    decode_u64(et, &lraw),
                    decode_u64(et, &rraw)
                ),
                CType::Str => format!(
                    "if ({res_var} == 0) {{ const char* {lv} = {}; const char* {rv} = {}; int __sc = strcmp({lv}, {rv}); if (__sc < 0) {res_var} = -1; else if (__sc > 0) {res_var} = 1; }} ",
                    decode_u64(et, &lraw),
                    decode_u64(et, &rraw)
                ),
                CType::Tuple(_) => {
                    let inner = self.tuple_cmp_code(
                        et,
                        &decode_u64(et, &lraw),
                        &decode_u64(et, &rraw),
                    )?;
                    format!("if ({res_var} == 0) {{ {res_var} = {inner}; }} ")
                }
                _ => return None,
            };
            body.push_str(&cmp_step);
        }
        body.push_str(&format!("{res_var}; }})"));
        Some(body)
    }

    pub(crate) fn emit_named_function_value(
        &mut self,
        name: &str,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        if self.generic_fns.contains_key(name) {
            return Err(format!(
                "{}: generic function `{}` cannot be used as a value; wrap it in a lambda or call it with explicit type arguments",
                line_no,
                display_source_name(name)
            ));
        }
        let info = self
            .fns
            .get(name)
            .cloned()
            .ok_or_else(|| format!("{}: undefined function `{}`", line_no, name))?;
        if info.is_async {
            return Err(format!(
                "{}: async function `{}` returns a task handle and cannot be used as a function value; call it directly or wrap the call in a lambda",
                line_no,
                display_source_name(name)
            ));
        }
        let wrap = format!("ram_wrap_{}", mangle(name));
        if self.named_wrappers.insert(name.to_string()) {
            let mut w = String::new();
            line(
                &mut w,
                0,
                &format!(
                    "static uint64_t {}(void* __raw_env, int64_t __argc, uint64_t* __argv) {{",
                    wrap
                ),
            );
            line(&mut w, 1, "(void)__raw_env;");
            line(
                &mut w,
                1,
                &format!(
                    "if (__argc != {}) ram_fatal(\"function value called with the wrong number of arguments\");",
                    info.params.len()
                ),
            );
            let mut arg_names = Vec::new();
            for (i, (_, pt)) in info.params.iter().enumerate() {
                let tmp = format!("__p{}", i);
                line(
                    &mut w,
                    1,
                    &format!(
                        "{} {} = {};",
                        pt.c_name(),
                        tmp,
                        decode_u64(*pt, &format!("__argv[{}]", i))
                    ),
                );
                arg_names.push(tmp);
            }
            if info.ret == CType::Unit {
                line(
                    &mut w,
                    1,
                    &format!("{}({});", c_fn(name), arg_names.join(", ")),
                );
                line(&mut w, 1, "return 0;");
            } else {
                let rtmp = self.fresh("wrapret");
                line(
                    &mut w,
                    1,
                    &format!(
                        "{} {} = {}({});",
                        info.ret.c_name(),
                        rtmp,
                        c_fn(name),
                        arg_names.join(", ")
                    ),
                );
                line(
                    &mut w,
                    1,
                    &format!("return {};", store_u64(info.ret, &rtmp)),
                );
            }
            line(&mut w, 0, "}");
            self.pending_wrappers.push(w);
        }
        let pts: Vec<CType> = info.params.iter().map(|(_, t)| *t).collect();
        let fty = func_ct(pts, info.ret);
        Ok((
            format!("ram_closure_new({}, 0, {})", wrap, info.params.len()),
            fty,
        ))
    }

    pub(crate) fn emit_closure_invoke(
        &mut self,
        closure_code: &str,
        fty: CType,
        arg_codes: Vec<(String, CType)>,
        line_no: usize,
    ) -> Result<(String, CType), String> {
        let (params, ret) = match fty {
            CType::Func(ps, r) => (ps, *r),
            _ => return Err(format!("{}: value is not a function", line_no)),
        };
        if arg_codes.len() != params.len() {
            return Err(format!(
                "{}: function value expects {} argument(s), got {}",
                line_no,
                params.len(),
                arg_codes.len()
            ));
        }
        let ctmp = self.fresh("cl");
        let atmp = self.fresh("av");
        let mut out = format!(
            "({{ RamClosure* {} = {}; uint64_t {}[{}]; ",
            ctmp,
            closure_code,
            atmp,
            arg_codes.len().max(1)
        );
        for (i, (code, ty)) in arg_codes.iter().enumerate() {
            out.push_str(&format!("{}[{}] = {}; ", atmp, i, store_u64(*ty, code)));
        }
        if ret == CType::Unit {
            out.push_str(&format!(
                "ram_closure_call({}, {}, {}); (void)0; }})",
                ctmp,
                arg_codes.len(),
                atmp
            ));
            return Ok((out, CType::Unit));
        }
        let rtmp = self.fresh("cr");
        let dtmp = self.fresh("cd");
        out.push_str(&format!(
            "uint64_t {} = ram_closure_call({}, {}, {}); {} {} = {}; {}; }})",
            rtmp,
            ctmp,
            arg_codes.len(),
            atmp,
            ret.c_name(),
            dtmp,
            decode_u64(ret, &rtmp),
            dtmp
        ));
        Ok((out, ret))
    }

    pub(crate) fn emit_lambda(
        &mut self,
        params: &[Param],
        ret_ann: &Option<Type>,
        body: &[Stmt],
        line_no: usize,
        expected: Option<CType>,
    ) -> Result<(String, CType), String> {
        let mut ps: Vec<(String, CType)> = Vec::with_capacity(params.len());
        let mut seen = std::collections::HashSet::new();
        for p in params {
            if !seen.insert(p.name.clone()) {
                return Err(format!(
                    "{}: duplicate parameter `{}` in anonymous function",
                    line_no, p.name
                ));
            }
            let ty = match &p.ty {
                Some(t) => self
                    .ctype_of(t)
                    .map_err(|e| format!("{}: {}", line_no, e))?,
                None => {
                    return Err(format!(
                        "{}: lambda parameter `{}` needs a type annotation, e.g. `{}: Int`",
                        line_no, p.name, p.name
                    ))
                }
            };
            if ty == CType::Unit {
                return Err(format!(
                    "{}: lambda parameter `{}` cannot have type Unit",
                    line_no, p.name
                ));
            }
            ps.push((p.name.clone(), ty));
        }
        let ret = match ret_ann {
            Some(t) => self
                .ctype_of(t)
                .map_err(|e| format!("{}: {}", line_no, e))?,
            None => CType::Unit,
        };
        let fty = func_ct(ps.iter().map(|(_, t)| *t).collect(), ret);
        if let Some(exp) = expected {
            if exp != fty {
                return Err(format!(
                    "{}: anonymous function has type {} but {} was expected",
                    line_no,
                    fty.name(),
                    exp.name()
                ));
            }
        }

        // Snapshot every visible local (innermost binding wins). Arrays and
        // maps are still reference values; scalar/struct captures are copies.
        let mut names = std::collections::HashSet::new();
        let mut captures: Vec<(String, CType, String)> = Vec::new();
        for scope in self.scopes.iter().rev() {
            for (name, var) in scope.iter() {
                if names.insert(name.clone()) {
                    let expr = var.c_expr.clone().unwrap_or_else(|| c_var(name));
                    captures.push((name.clone(), var.ty, expr));
                }
            }
        }

        let typed_name = self.fresh("lambda_fn");
        let code_name = self.fresh("lambda_code");
        let mut lbuf = String::new();

        let mut sig = String::from("uint64_t* __env");
        for (n, t) in &ps {
            sig.push_str(&format!(", {} {}", t.c_name(), c_var(n)));
        }
        line(
            &mut lbuf,
            0,
            &format!("static {} {}({}) {{", ret.c_name(), typed_name, sig),
        );
        line(&mut lbuf, 1, "(void)__env;");
        self.scopes.push(HashMap::new());
        for (i, (name, ty, _)) in captures.iter().enumerate() {
            let expr = format!("({})", decode_u64(*ty, &format!("__env[{}]", i)));
            self.scopes.last_mut().unwrap().insert(
                name.clone(),
                Var {
                    ty: *ty,
                    mutable: false,
                    c_expr: Some(expr),
                },
            );
        }
        self.scopes.push(HashMap::new());
        for (n, t) in &ps {
            self.declare_var(n, Var::local(*t, false), line_no)?;
        }
        let saved_ret = self.fn_ret;
        let saved_loop = std::mem::take(&mut self.loop_stack);
        self.fn_ret = Some(ret);
        let emit_res = self.emit_fn_body(body, ret, &mut lbuf);
        self.fn_ret = saved_ret;
        self.loop_stack = saved_loop;
        self.scopes.pop();
        self.scopes.pop();
        emit_res?;
        line(&mut lbuf, 0, "}");

        line(
            &mut lbuf,
            0,
            &format!(
                "static uint64_t {}(void* __raw_env, int64_t __argc, uint64_t* __argv) {{",
                code_name
            ),
        );
        line(
            &mut lbuf,
            1,
            &format!(
                "if (__argc != {}) ram_fatal(\"function value called with the wrong number of arguments\");",
                ps.len()
            ),
        );
        let mut arg_names = Vec::new();
        for (i, (_, pt)) in ps.iter().enumerate() {
            let tmp = format!("__a{}", i);
            line(
                &mut lbuf,
                1,
                &format!(
                    "{} {} = {};",
                    pt.c_name(),
                    tmp,
                    decode_u64(*pt, &format!("__argv[{}]", i))
                ),
            );
            arg_names.push(tmp);
        }
        let mut call_args = String::from("(uint64_t*)__raw_env");
        for a in &arg_names {
            call_args.push_str(", ");
            call_args.push_str(a);
        }
        if ret == CType::Unit {
            line(&mut lbuf, 1, &format!("{}({});", typed_name, call_args));
            line(&mut lbuf, 1, "return 0;");
        } else {
            let rtmp = self.fresh("lret");
            line(
                &mut lbuf,
                1,
                &format!("{} {} = {}({});", ret.c_name(), rtmp, typed_name, call_args),
            );
            line(&mut lbuf, 1, &format!("return {};", store_u64(ret, &rtmp)));
        }
        line(&mut lbuf, 0, "}");
        self.pending_lambdas.push(lbuf);

        if captures.is_empty() {
            Ok((
                format!("ram_closure_new({}, 0, {})", code_name, ps.len()),
                fty,
            ))
        } else {
            let ename = self.fresh("env");
            let mut code = format!(
                "({{ uint64_t* {} = (uint64_t*)calloc({}, sizeof(uint64_t)); ",
                ename,
                captures.len()
            );
            for (i, (_, ty, expr)) in captures.iter().enumerate() {
                code.push_str(&format!("{}[{}] = {}; ", ename, i, store_u64(*ty, expr)));
            }
            code.push_str(&format!(
                "ram_closure_new({}, {}, {}); }})",
                code_name,
                ename,
                ps.len()
            ));
            Ok((code, fty))
        }
    }
}
