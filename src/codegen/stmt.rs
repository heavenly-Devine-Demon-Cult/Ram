use super::*;

impl Cg {
    /// Finds the C label for `break`/`continue`, honouring an optional RAM loop label.
    pub(crate) fn resolve_jump(
        &self,
        label: &Option<String>,
        kind: &str,
        pick: impl Fn(&LoopCtx) -> &str,
    ) -> Result<String, String> {
        match label {
            None => match self.loop_stack.last() {
                Some(ctx) => Ok(pick(ctx).to_string()),
                None => Err(format!("`{}` outside of a loop", kind)),
            },
            Some(name) => match self
                .loop_stack
                .iter()
                .rev()
                .find(|ctx| ctx.label.as_deref() == Some(name.as_str()))
            {
                Some(ctx) => Ok(pick(ctx).to_string()),
                None => Err(format!(
                    "`{}` target `{}` is not an enclosing loop",
                    kind, name
                )),
            },
        }
    }

    // ---------------- statements ----------------

    /// Emit local declarations for an irrefutable destructuring pattern.
    /// `value_expr` is evaluated once (materialized in a temp for compound
    /// patterns) before any binding is declared.
    pub(crate) fn emit_bind_pattern(
        &mut self,
        pattern: &BindingPattern,
        value_expr: String,
        ty: CType,
        mutable: bool,
        line_no: usize,
        buf: &mut String,
        ind: usize,
    ) -> Result<(), String> {
        match pattern {
            BindingPattern::Name(name) => {
                if ty == CType::Unit {
                    return Err(format!(
                        "{}: cannot bind `{}` to a Unit value",
                        line_no, name
                    ));
                }
                self.declare_var(name, Var::local(ty, mutable), line_no)?;
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", ty.c_name(), c_var(name), value_expr),
                );
                Ok(())
            }
            BindingPattern::Wildcard => Ok(()),
            BindingPattern::Tuple(ps) => {
                let elems = match ty {
                    CType::Tuple(elems) => elems,
                    other => {
                        return Err(format!(
                            "{}: tuple pattern cannot destructure value of type {}",
                            line_no,
                            other.name()
                        ))
                    }
                };
                if elems.len() != ps.len() {
                    return Err(format!(
                        "{}: tuple pattern has {} element(s) but value type {} has {}",
                        line_no,
                        ps.len(),
                        ty.name(),
                        elems.len()
                    ));
                }
                let ttmp = self.fresh("let_t");
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", ty.c_name(), ttmp, value_expr),
                );
                for (i, pat) in ps.iter().enumerate() {
                    let elem = elems[i];
                    let raw = format!("ram_tuple_get({}, {})", ttmp, i);
                    let val = decode_u64(elem, &raw);
                    self.emit_bind_pattern(pat, val, elem, mutable, line_no, buf, ind)?;
                }
                Ok(())
            }
            BindingPattern::Struct { name, fields, .. } => {
                let sname = match ty {
                    CType::Struct(n) => n,
                    other => {
                        return Err(format!(
                            "{}: struct pattern `{}` cannot destructure value of type {}",
                            line_no,
                            display_source_name(name),
                            other.name()
                        ))
                    }
                };
                if enum_base_name(sname) != name {
                    return Err(format!(
                        "{}: struct pattern `{}` cannot destructure value of type {}",
                        line_no,
                        display_source_name(name),
                        strip_module_prefixes(sname)
                    ));
                }
                let info = self
                    .structs
                    .get(sname)
                    .cloned()
                    .ok_or_else(|| format!("{}: unknown struct `{}`", line_no, name))?;
                let stmp = self.fresh("let_s");
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", ty.c_name(), stmp, value_expr),
                );
                for (fname, pat) in fields {
                    let fty = match info.fields.iter().find(|(n, _)| n == fname) {
                        Some((_, t)) => *t,
                        None => {
                            return Err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line_no, name, fname
                            ))
                        }
                    };
                    let fexpr = c_field(&stmp, fname);
                    self.emit_bind_pattern(pat, fexpr, fty, mutable, line_no, buf, ind)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn emit_stmt(
        &mut self,
        stmt: &Stmt,
        buf: &mut String,
        ind: usize,
    ) -> Result<(), String> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line: line_no,
                ..
            } => {
                if let Some(t) = ty {
                    crate::interp::validate_dyn_type(t, &self.traits, *line_no)?;
                }
                // Empty array literal: element type comes from the annotation.
                if let Expr::Array(elems) = value {
                    if elems.is_empty() {
                        let ct = match ty {
                            Some(t) => {
                                let ct = self.ctype_of(t)?;
                                if ct.elem().is_none() {
                                    return Err(format!(
                                        "{}: `{}` is annotated as {}, which cannot be initialised with an array literal",
                                        line_no,
                                        name,
                                        ct.name()
                                    ));
                                }
                                ct
                            }
                            None => {
                                return Err(format!(
                                    "{}: empty array literal needs a type annotation, e.g. `[Int]`",
                                    line_no
                                ))
                            }
                        };
                        self.declare_var(
                            name,
                            Var::local(ct, *mutable),
                            *line_no,
                        )?;
                        line(
                            buf,
                            ind,
                            &format!("{} {} = ram_arr_new(0);", ct.c_name(), c_var(name)),
                        );
                        return Ok(());
                    }
                }
                let ann_ty = match ty {
                    Some(t) => Some(self.ctype_of(t)?),
                    None => None,
                };
                let (code, vt) = self.emit_expr_expected(value, ann_ty)?;
                let final_ty = match ann_ty {
                    Some(ct) => {
                        if ct != vt {
                            return Err(format!(
                                "{}: `{}` is annotated as {} but the value has type {}",
                                line_no,
                                name,
                                ct.name(),
                                vt.name()
                            ));
                        }
                        ct
                    }
                    None => vt,
                };
                if final_ty == CType::Unit {
                    return Err(format!(
                        "{}: cannot bind `{}` to a Unit value",
                        line_no, name
                    ));
                }
                self.declare_var(
                    name,
                    Var::local(final_ty, *mutable),
                    *line_no,
                )?;
                line(
                    buf,
                    ind,
                    &format!("{} {} = {};", final_ty.c_name(), c_var(name), code),
                );
                Ok(())
            }
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line: line_no,
                ..
            } => {
                let ann_ty = match ty {
                    Some(t) => Some(self.ctype_of(t)?),
                    None => None,
                };
                let (code, vt) = self.emit_expr_expected(value, ann_ty)?;
                let final_ty = match ann_ty {
                    Some(ct) => {
                        if ct != vt {
                            return Err(format!(
                                "{}: pattern is annotated as {} but the value has type {}",
                                line_no,
                                ct.name(),
                                vt.name()
                            ));
                        }
                        ct
                    }
                    None => vt,
                };
                if final_ty == CType::Unit {
                    return Err(format!(
                        "{}: cannot destructure a Unit value",
                        line_no
                    ));
                }
                self.emit_bind_pattern(pattern, code, final_ty, *mutable, *line_no, buf, ind)
            }
            Stmt::TraitDef(td) => Err(format!(
                "{}: nested trait `{}` is not supported (define traits at the top level)",
                td.line, td.name
            )),
            Stmt::ImplDef(im) => Err(format!(
                "{}: impl blocks must be at the top level",
                im.line
            )),
            Stmt::Fn(f) => Err(format!(
                "{}: nested function `{}` is not supported yet (define functions at the top level)",
                f.line, f.name
            )),
            Stmt::Use { line, .. } => Err(format!(
                "{}: `use`/`upayoga` is only allowed at the top level",
                line
            )),
            Stmt::Import { line, .. } => Err(format!(
                "{}: import is only allowed at the top level",
                line
            )),
            Stmt::StructDef(sd) => Err(format!(
                "{}: nested struct definition `{}` is not supported (define structs at the top level)",
                sd.line, sd.name
            )),
            Stmt::EnumDef(ed) => Err(format!(
                "{}: nested enum definition `{}` is not supported (define enums at the top level)",
                ed.line, ed.name
            )),
            Stmt::Expr { expr, .. } => match expr {
                Expr::If {
                    cond,
                    then_body,
                    else_branch,
                } => self.emit_if_stmt(cond, then_body, else_branch.as_deref(), buf, ind),
                Expr::Block(stmts) => {
                    line(buf, ind, "{");
                    self.scopes.push(HashMap::new());
                    for s in stmts {
                        self.emit_stmt(s, buf, ind + 1)?;
                    }
                    self.scopes.pop();
                    line(buf, ind, "}");
                    Ok(())
                }
                _ => {
                    let (code, _) = self.emit_expr(expr)?;
                    line(buf, ind, &format!("(void)({});", code));
                    Ok(())
                }
            },
            Stmt::While {
                label,
                cond,
                body,
                line: line_no,
            } => {
                let (c, ct) = self.emit_expr(cond)?;
                if ct != CType::Bool {
                    return Err(format!(
                        "{}: `while` condition must be Bool, found {}",
                        line_no,
                        ct.name()
                    ));
                }
                let brk = self.fresh("brk");
                let cont = self.fresh("cont");
                self.loop_stack.push(LoopCtx {
                    label: label.clone(),
                    brk: brk.clone(),
                    cont: cont.clone(),
                });
                line(buf, ind, &format!("while ({}) {{", c));
                self.scopes.push(HashMap::new());
                for s in body {
                    self.emit_stmt(s, buf, ind + 1)?;
                }
                line(buf, ind + 1, &format!("{}: ;", cont));
                self.scopes.pop();
                self.loop_stack.pop();
                line(buf, ind, "}");
                line(buf, ind, &format!("{}: ;", brk));
                Ok(())
            }
            Stmt::For {
                label,
                var,
                iter,
                body,
                line: line_no,
            } => match iter {
                ForIter::Range { start, end } => {
                    let (s, st) = self.emit_expr(start)?;
                    let (e, et) = self.emit_expr(end)?;
                    if st != CType::Int || et != CType::Int {
                        return Err(format!(
                            "{}: `for` range bounds must be Int, found {} and {}",
                            line_no,
                            st.name(),
                            et.name()
                        ));
                    }
                    line(
                        buf,
                        ind,
                        &format!(
                            "for (int64_t {} = {}; {} < {}; {}++) {{",
                            c_var(var),
                            s,
                            c_var(var),
                            e,
                            c_var(var)
                        ),
                    );
                    let brk = self.fresh("brk");
                    let cont = self.fresh("cont");
                    self.loop_stack.push(LoopCtx {
                        label: label.clone(),
                        brk: brk.clone(),
                        cont: cont.clone(),
                    });
                    self.scopes.push(HashMap::new());
                    self.declare_var(
                        var,
                        Var::local(CType::Int, false),
                        *line_no,
                    )?;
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
                ForIter::Array(iter_expr) => {
                    let (ac, at) = self.emit_expr(iter_expr)?;
                    if matches!(at, CType::Map(_)) {
                        let mtmp = self.fresh("map");
                        let itmp = self.fresh("i");
                        line(buf, ind, &format!("RamMap* {} = {};", mtmp, ac));
                        line(
                            buf,
                            ind,
                            &format!(
                                "for (int64_t {} = 0; {} < {}->len; {}++) {{",
                                itmp, itmp, mtmp, itmp
                            ),
                        );
                        let brk = self.fresh("brk");
                        let cont = self.fresh("cont");
                        self.loop_stack.push(LoopCtx {
                            label: label.clone(),
                            brk: brk.clone(),
                            cont: cont.clone(),
                        });
                        self.scopes.push(HashMap::new());
                        self.declare_var(
                            var,
                            Var::local(CType::Str, false),
                            *line_no,
                        )?;
                        line(
                            buf,
                            ind + 1,
                            &format!(
                                "const char* {} = {}->data[{}].key;",
                                c_var(var),
                                mtmp,
                                itmp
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
                        return Ok(());
                    }
                    if at == CType::Str {
                        let stmp = self.fresh("s");
                        let itmp = self.fresh("i");
                        line(buf, ind, &format!("const char* {} = {};", stmp, ac));
                        line(
                            buf,
                            ind,
                            &format!(
                                "for (int64_t {} = 0; {} < ram_str_len({}); {}++) {{",
                                itmp, itmp, stmp, itmp
                            ),
                        );
                        let brk = self.fresh("brk");
                        let cont = self.fresh("cont");
                        self.loop_stack.push(LoopCtx {
                            label: label.clone(),
                            brk: brk.clone(),
                            cont: cont.clone(),
                        });
                        self.scopes.push(HashMap::new());
                        self.declare_var(
                            var,
                            Var::local(CType::Str, false),
                            *line_no,
                        )?;
                        line(
                            buf,
                            ind + 1,
                            &format!(
                                "const char* {} = ram_str_at({}, {});",
                                c_var(var),
                                stmp,
                                itmp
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
                        return Ok(());
                    }
                    if let CType::Iter(elem) = at {
                        let it = self.fresh("it");
                        line(buf, ind, &format!("RamIter* {} = {};", it, ac));
                        self.emit_for_iter_var(
                            buf, ind, label, var, body, &it, *elem, *line_no,
                        )?;
                        return Ok(());
                    }
                    if at.elem().is_none() {
                        let into_ref = TraitRef {
                            name: "IntoIterator".to_string(),
                            args: Vec::new(),
                            assoc: Vec::new(),
                        };
                        let ast_ty = self.ctype_to_ast(at)?;
                        if !self.type_implements_cg(&ast_ty, &into_ref, 0) {
                            return Err(format!(
                                "{}: `for`/`prati` expects an array, a string, a Map or a range, found {}; Iterator and IntoIterator values are also accepted",
                                line_no,
                                at.name()
                            ));
                        }
                        let (into_code, into_ret) = self.emit_trait_method_code(
                            Some(&into_ref),
                            "into_iter",
                            &ac,
                            at,
                            &[],
                            *line_no,
                        )?;
                        let it = self.fresh("it");
                        line(
                            buf,
                            ind,
                            &format!("{} {} = {};", into_ret.c_name(), it, into_code),
                        );
                        if let CType::Iter(elem) = into_ret {
                            self.emit_for_iter_var(
                                buf, ind, label, var, body, &it, *elem, *line_no,
                            )?;
                            return Ok(());
                        }
                        let iter_ref = TraitRef {
                            name: "Iterator".to_string(),
                            args: Vec::new(),
                            assoc: Vec::new(),
                        };
                        let (next_code, next_ret) = self.emit_trait_method_code(
                            Some(&iter_ref),
                            "next",
                            &it,
                            into_ret,
                            &[],
                            *line_no,
                        )?;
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
                        let info = self.enums.get(opt_name).ok_or_else(|| {
                            format!("{}: missing Option type info `{}`", line_no, opt_name)
                        })?;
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
                        let brk = self.fresh("brk");
                        let cont = self.fresh("cont");
                        line(buf, ind, "for (;;) {");
                        let opt = self.fresh("opt");
                        line(
                            buf,
                            ind + 1,
                            &format!("{} {} = {};", next_ret.c_name(), opt, next_code),
                        );
                        line(buf, ind + 1, &format!("if ({}.tag != 0) break;", opt));
                        self.loop_stack.push(LoopCtx {
                            label: label.clone(),
                            brk: brk.clone(),
                            cont: cont.clone(),
                        });
                        self.scopes.push(HashMap::new());
                        self.declare_var(var, Var::local(elem, false), *line_no)?;
                        line(
                            buf,
                            ind + 1,
                            &format!(
                                "{} {} = {};",
                                elem.c_name(),
                                c_var(var),
                                decode_u64(elem, &format!("{}.p0", opt))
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
                        return Ok(());
                    }
                    let elem = at.elem().ok_or_else(|| {
                        format!(
                            "{}: `for`/`prati` expects an array, a string, a Map or a range, found {}; Iterator and IntoIterator values are also accepted",
                            line_no,
                            at.name()
                        )
                    })?;
                    let atmp = self.fresh("arr");
                    let itmp = self.fresh("i");
                    line(buf, ind, &format!("RamArr* {} = {};", atmp, ac));
                    line(
                        buf,
                        ind,
                        &format!(
                            "for (int64_t {} = 0; {} < {}->len; {}++) {{",
                            itmp, itmp, atmp, itmp
                        ),
                    );
                    let brk = self.fresh("brk");
                    let cont = self.fresh("cont");
                    self.loop_stack.push(LoopCtx {
                        label: label.clone(),
                        brk: brk.clone(),
                        cont: cont.clone(),
                    });
                    self.scopes.push(HashMap::new());
                    self.declare_var(
                        var,
                        Var::local(elem, false),
                        *line_no,
                    )?;
                    line(
                        buf,
                        ind + 1,
                        &format!(
                            "{} {} = {};",
                            elem.c_name(),
                            c_var(var),
                            load_from(elem, &atmp, &itmp)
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
            },
            Stmt::Return(opt) => {
                let ret = match self.fn_ret {
                    Some(r) => r,
                    None => return Err("`return` outside of a function".into()),
                };
                match opt {
                    Some(e) => {
                        let (c, t) = self.emit_expr_expected(e, Some(ret))?;
                        if ret == CType::Unit {
                            return Err(
                                "cannot return a value from a function with no return type".into(),
                            );
                        }
                        if t != ret {
                            return Err(format!(
                                "return type mismatch: function returns {}, got {}",
                                ret.name(),
                                t.name()
                            ));
                        }
                        line(buf, ind, &format!("return {};", c));
                    }
                    None => {
                        if ret != CType::Unit {
                            return Err(format!(
                                "function must return a value of type {}",
                                ret.name()
                            ));
                        }
                        line(buf, ind, "return;");
                    }
                }
                Ok(())
            }
            Stmt::Break(label) => {
                let target = self.resolve_jump(label, "break", |ctx| &ctx.brk)?;
                line(buf, ind, &format!("goto {};", target));
                Ok(())
            }
            Stmt::Continue(label) => {
                let target = self.resolve_jump(label, "continue", |ctx| &ctx.cont)?;
                line(buf, ind, &format!("goto {};", target));
                Ok(())
            }
            Stmt::Block(stmts) => {
                line(buf, ind, "{");
                self.scopes.push(HashMap::new());
                for s in stmts {
                    self.emit_stmt(s, buf, ind + 1)?;
                }
                self.scopes.pop();
                line(buf, ind, "}");
                Ok(())
            }
        }
    }

    pub(crate) fn emit_if_stmt(
        &mut self,
        cond: &Expr,
        then_body: &[Stmt],
        else_branch: Option<&Expr>,
        buf: &mut String,
        ind: usize,
    ) -> Result<(), String> {
        let (c, ct) = self.emit_expr(cond)?;
        if ct != CType::Bool {
            return Err(format!("`if` condition must be Bool, found {}", ct.name()));
        }
        line(buf, ind, &format!("if ({}) {{", c));
        self.scopes.push(HashMap::new());
        for s in then_body {
            self.emit_stmt(s, buf, ind + 1)?;
        }
        self.scopes.pop();
        if let Some(eb) = else_branch {
            line(buf, ind, "} else {");
            self.scopes.push(HashMap::new());
            match eb {
                Expr::If {
                    cond: c2,
                    then_body: t2,
                    else_branch: e2,
                } => {
                    self.emit_if_stmt(c2, t2, e2.as_deref(), buf, ind + 1)?;
                }
                Expr::Block(stmts) => {
                    for s in stmts {
                        self.emit_stmt(s, buf, ind + 1)?;
                    }
                }
                other => {
                    let (code, _) = self.emit_expr(other)?;
                    line(buf, ind + 1, &format!("(void)({});", code));
                }
            }
            self.scopes.pop();
        }
        line(buf, ind, "}");
        Ok(())
    }

    // ---------------- expressions ----------------

    /// Return the concrete built-in enum type for `Option<T>` / `Result<T, E>`
    /// given already-converted payload types, registering its variant info.
    pub(crate) fn builtin_enum_ct(&mut self, base: &str, args: &[CType]) -> CType {
        let name = match (base, args) {
            ("Option", [t]) => format!("Option<{}>", t.name()),
            ("Result", [ok, err]) => format!("Result<{}, {}>", ok.name(), err.name()),
            _ => unreachable!("invalid built-in enum type arguments"),
        };
        if !self.enums.contains_key(&name) {
            let variants = match (base, args) {
                ("Option", [t]) => vec![
                    VariantInfo {
                        name: "Some".into(),
                        fields: vec![*t],
                    },
                    VariantInfo {
                        name: "None".into(),
                        fields: vec![],
                    },
                ],
                ("Result", [ok, err]) => vec![
                    VariantInfo {
                        name: "Ok".into(),
                        fields: vec![*ok],
                    },
                    VariantInfo {
                        name: "Err".into(),
                        fields: vec![*err],
                    },
                ],
                _ => unreachable!(),
            };
            self.enums.insert(name.clone(), EnumInfo { variants });
        }
        enum_tag(&name)
    }

    /// Recover an AST type from a backend type so generic parameters can be
    /// inferred from argument values.
    pub(crate) fn ctype_to_ast(&self, t: CType) -> Result<Type, String> {
        Ok(match t {
            CType::Int => Type::Int,
            CType::Float => Type::Float,
            CType::Bool => Type::Bool,
            CType::Str => Type::Str,
            CType::Unit => Type::Unit,
            CType::Struct(n) => {
                if let Some(t) = self.origins.get(n) {
                    t.clone()
                } else {
                    Type::Struct(n.to_string())
                }
            }
            CType::Enum(n) => {
                if let Some(t) = self.origins.get(n) {
                    t.clone()
                } else if is_builtin_enum_instance(n) {
                    let info = self.enums.get(n).ok_or_else(|| {
                        format!("internal error: missing built-in enum info `{}`", n)
                    })?;
                    let base = enum_base_name(n);
                    if base == "Option" {
                        Type::Option(Box::new(self.ctype_to_ast(info.variants[0].fields[0])?))
                    } else if base == "Result" {
                        Type::Result(
                            Box::new(self.ctype_to_ast(info.variants[0].fields[0])?),
                            Box::new(self.ctype_to_ast(info.variants[1].fields[0])?),
                        )
                    } else {
                        Type::Struct(n.to_string())
                    }
                } else {
                    Type::Struct(n.to_string())
                }
            }
            CType::Tuple(elems) => {
                let mut out = Vec::new();
                for e in elems {
                    out.push(self.ctype_to_ast(*e)?);
                }
                Type::Tuple(out)
            }
            CType::Map(inner) => Type::Map(Box::new(self.ctype_to_ast(*inner)?)),
            CType::Iter(inner) => Type::Iter(Box::new(self.ctype_to_ast(*inner)?)),
            CType::Dyn(trait_name) => Type::Dyn(trait_name.to_string()),
            CType::Func(params, ret) => {
                let mut ps = Vec::with_capacity(params.len());
                for p in params {
                    ps.push(self.ctype_to_ast(*p)?);
                }
                Type::Func(ps, Box::new(self.ctype_to_ast(*ret)?))
            }
            _ if t.is_array() => Type::Array(Box::new(self.ctype_to_ast(t.elem().unwrap())?)),
            _ => return Err(format!("cannot map type {} back to source type", t.name())),
        })
    }
}
