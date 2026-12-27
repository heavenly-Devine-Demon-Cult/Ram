use super::*;

impl Cg {
    pub(crate) fn gen_program(&mut self, prog: &[Stmt]) -> Result<String, String> {
        // Emit all code first. While doing so, generic calls register concrete
        // instances and inferred Option/Result constructors register enum
        // instances, so helper/typedef emission afterwards sees every type.
        let mut body = String::new();
        for s in prog {
            if let Stmt::Fn(f) = s {
                if f.type_params.is_empty() && f.extern_abi.is_none() {
                    self.emit_fn(f, &mut body)?;
                    body.push('\n');
                }
            }
        }

        // Top-level statements become `main`.
        let mut main_buf = String::new();
        line(&mut main_buf, 0, "int main(int argc, char** argv) {");
        line(
            &mut main_buf,
            1,
            "ram_gc_init((char*)__builtin_frame_address(0) + 64);",
        );
        line(&mut main_buf, 1, "ram_argc = argc;");
        line(&mut main_buf, 1, "ram_argv = argv;");
        self.scopes.push(HashMap::new());
        self.loop_stack.clear();
        self.fn_ret = None;
        for s in prog {
            if !matches!(
                s,
                Stmt::Fn(_)
                    | Stmt::StructDef(_)
                    | Stmt::EnumDef(_)
                    | Stmt::TraitDef(_)
                    | Stmt::ImplDef(_)
            ) {
                self.emit_stmt(s, &mut main_buf, 1)?;
            }
        }
        self.scopes.pop();
        if !self.test_harness.is_empty() {
            line(&mut main_buf, 1, "if (argc > 1) {");
            for test_name in &self.test_harness.clone() {
                let info = self.fns.get(test_name).cloned().ok_or_else(|| {
                    format!(
                        "internal error: test function `{}` was not emitted",
                        test_name
                    )
                })?;
                line(
                    &mut main_buf,
                    2,
                    &format!("if (strcmp(argv[1], {}) == 0) {{", c_escape(test_name)),
                );
                match info.ret {
                    CType::Unit => {
                        line(&mut main_buf, 3, &format!("{}();", c_fn(test_name)));
                        line(&mut main_buf, 3, "return 0;");
                    }
                    CType::Enum(key) if key.starts_with("Result<") => {
                        let rtmp = self.fresh("testret");
                        line(
                            &mut main_buf,
                            3,
                            &format!("{} {} = {}();", info.ret.c_name(), rtmp, c_fn(test_name)),
                        );
                        line(&mut main_buf, 3, &format!("if ({}.tag != 0) {{", rtmp));
                        let err_val = decode_u64(CType::Str, &format!("{}.p0", rtmp));
                        line(
                            &mut main_buf,
                            4,
                            &format!("fprintf(stderr, \"test failed: %s\\n\", {});", err_val),
                        );
                        line(&mut main_buf, 4, "return 1;");
                        line(&mut main_buf, 3, "}");
                        line(&mut main_buf, 3, "return 0;");
                    }
                    other => {
                        return Err(format!(
                            "test function `{}` must return Unit or Result<_, Str>, found {}",
                            test_name,
                            other.name()
                        ));
                    }
                }
                line(&mut main_buf, 2, "}");
            }
            line(
                &mut main_buf,
                2,
                "fprintf(stderr, \"unknown test `%s`\\n\", argv[1]);",
            );
            line(&mut main_buf, 2, "return 2;");
            line(&mut main_buf, 1, "}");
        }
        line(&mut main_buf, 1, "return 0;");
        line(&mut main_buf, 0, "}");

        // Emit generic instances, including instances discovered by other
        // instances or by top-level code.
        let mut idx = 0;
        while idx < self.pending_instances.len() {
            let (key, f) = self.pending_instances[idx].clone();
            idx += 1;
            self.emit_fn_instance(&f, &key, &mut body)?;
            body.push('\n');
        }
        let mut pending_code = String::new();
        for w in &self.pending_wrappers {
            pending_code.push_str(w);
            pending_code.push('\n');
        }
        for l in &self.pending_lambdas {
            pending_code.push_str(l);
            pending_code.push('\n');
        }
        for v in &self.pending_vtables {
            pending_code.push_str(v);
            pending_code.push('\n');
        }

        let mut out = String::new();
        out.push_str(&header_for(self.platform));
        if !self.extern_fns.is_empty() {
            out.push_str("/* ---- extern \"C\" declarations ---- */\n");
            let mut foreign: Vec<String> = self.extern_fns.keys().cloned().collect();
            foreign.sort();
            for name in &foreign {
                let info = self.extern_fns[name].clone();
                let params = if info.params.is_empty() {
                    "void".to_string()
                } else {
                    info.params
                        .iter()
                        .enumerate()
                        .map(|(i, (_, ct))| extern_c_param(ct.c_name(), &format!("a{}", i), *ct))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                line(
                    &mut out,
                    0,
                    &format!("extern {} {}({});", info.ret.c_name(), info.symbol, params),
                );
            }
            out.push('\n');
        }
        self.emit_enum_typedefs(&mut out);
        self.emit_struct_typedefs(&mut out);
        self.emit_enum_helper_defs(&mut out)?;
        self.emit_struct_helper_defs(&mut out)?;

        // Forward declarations so functions (and generic instances) can call
        // each other in any order.
        let mut names: Vec<String> = self.fns.keys().cloned().collect();
        names.sort();
        for name in &names {
            let info = self.fns.get(name).unwrap().clone();
            line(
                &mut out,
                0,
                &format!(
                    "static {} {}({});",
                    info.ret.c_name(),
                    c_fn(name),
                    params_sig(&info)
                ),
            );
        }
        out.push('\n');
        out.push_str(&pending_code);
        out.push_str(&body);
        out.push_str(&main_buf);
        Ok(out)
    }

    pub(crate) fn enum_names_sorted(&self) -> Vec<String> {
        let mut names: Vec<String> = self.enums.keys().cloned().collect();
        names.sort();
        names
    }

    pub(crate) fn emit_enum_typedefs(&self, out: &mut String) {
        let names = self.enum_names_sorted();
        if names.is_empty() {
            return;
        }
        out.push_str("/* ---- enums ---- */\n");
        for name in &names {
            let info = &self.enums[name];
            let max_arity = info
                .variants
                .iter()
                .map(|v| v.fields.len())
                .max()
                .unwrap_or(0);
            let mut body = String::from("    int64_t tag;\n");
            for i in 0..max_arity {
                body.push_str(&format!("    uint64_t p{};\n", i));
            }
            let tag = enum_tag(name).c_name();
            line(out, 0, &format!("typedef struct {{\n{}}} {};", body, tag));
            line(
                out,
                0,
                &format!("static void {}({} v);", enum_print_fn(name), tag),
            );
            line(
                out,
                0,
                &format!("static bool {}({} a, {} b);", enum_eq_fn(name), tag, tag),
            );
            line(
                out,
                0,
                &format!("static void {}(RamArr* a);", enum_arr_print_fn(name)),
            );
            line(
                out,
                0,
                &format!(
                    "static int64_t {}(RamArr* a, {} v);",
                    enum_arr_index_fn(name),
                    tag
                ),
            );
        }
        out.push('\n');
    }

    pub(crate) fn emit_enum_helper_defs(&mut self, out: &mut String) -> Result<(), String> {
        let names = self.enum_names_sorted();
        for name in &names {
            let info = self.enums[name].clone();
            let tag = enum_tag(name).c_name();
            let eprint = enum_print_fn(name);
            line(out, 0, &format!("static void {}({} v) {{", eprint, tag));
            line(out, 1, "switch (v.tag) {");
            for (idx, v) in info.variants.iter().enumerate() {
                line(out, 2, &format!("case {}:", idx));
                if v.fields.is_empty() {
                    line(
                        out,
                        3,
                        &format!(
                            "printf(\"%s\", {}); break;",
                            c_escape(&format!(
                                "{}.{}",
                                display_source_name(enum_base_name(name)),
                                v.name
                            ))
                        ),
                    );
                } else {
                    line(
                        out,
                        3,
                        &format!(
                            "printf(\"%s\", {});",
                            c_escape(&format!(
                                "{}.{}(",
                                display_source_name(enum_base_name(name)),
                                v.name
                            ))
                        ),
                    );
                    for (i, ft) in v.fields.iter().enumerate() {
                        if i > 0 {
                            line(out, 3, "printf(\", \");");
                        }
                        let slot = format!("v.p{}", i);
                        let decoded = decode_u64(*ft, &slot);
                        let pc = self.print_code(*ft, &decoded);
                        line(out, 3, &pc);
                    }
                    line(out, 3, "printf(\")\"); break;");
                }
            }
            line(out, 1, "}");
            line(out, 0, "}");

            let eqf = enum_eq_fn(name);
            line(
                out,
                0,
                &format!("static bool {}({} a, {} b) {{", eqf, tag, tag),
            );
            line(out, 1, "if (a.tag != b.tag) return false;");
            line(out, 1, "switch (a.tag) {");
            for (idx, v) in info.variants.iter().enumerate() {
                line(out, 2, &format!("case {}:", idx));
                if v.fields.is_empty() {
                    line(out, 3, "return true;");
                } else {
                    let mut conds = Vec::new();
                    for (i, ft) in v.fields.iter().enumerate() {
                        let lhs = decode_u64(*ft, &format!("a.p{}", i));
                        let rhs = decode_u64(*ft, &format!("b.p{}", i));
                        conds.push(self.eq_code(*ft, &lhs, &rhs));
                    }
                    line(out, 3, &format!("return {};", conds.join(" && ")));
                }
            }
            line(out, 1, "}");
            line(out, 1, "return false;");
            line(out, 0, "}");

            line(
                out,
                0,
                &format!("static void {}(RamArr* a) {{", enum_arr_print_fn(name)),
            );
            line(out, 1, "printf(\"[\");");
            line(out, 1, "for (int64_t i = 0; i < a->len; i++) {");
            line(out, 2, "if (i) printf(\", \");");
            line(
                out,
                2,
                &format!("{} v = *(({}*)(uintptr_t)a->data[i]);", tag, tag),
            );
            line(out, 2, &format!("{}(v);", eprint));
            line(out, 1, "}");
            line(out, 1, "printf(\"]\");");
            line(out, 0, "}");

            let eidx = enum_arr_index_fn(name);
            line(
                out,
                0,
                &format!("static int64_t {}(RamArr* a, {} v) {{", eidx, tag),
            );
            line(out, 1, "for (int64_t i = 0; i < a->len; i++) {");
            line(
                out,
                2,
                &format!("{} x = *(({}*)(uintptr_t)a->data[i]);", tag, tag),
            );
            line(out, 2, &format!("if ({}(x, v)) return i;", eqf));
            line(out, 1, "}");
            line(out, 1, "return -1;");
            line(out, 0, "}");
        }
        out.push('\n');
        Ok(())
    }

    pub(crate) fn emit_struct_typedefs(&self, out: &mut String) {
        if self.struct_order.is_empty() {
            return;
        }
        out.push_str("/* ---- structs ---- */\n");
        for name in &self.struct_order {
            let info = &self.structs[name];
            let mut body = String::new();
            for (fname, ft) in &info.fields {
                body.push_str(&format!("    {} f_{};\n", ft.c_name(), mangle(fname)));
            }
            line(
                out,
                0,
                &format!(
                    "typedef struct {{\n{}}} {};",
                    body,
                    struct_tag(name).c_name()
                ),
            );
        }
        out.push('\n');
        for name in &self.struct_order {
            let tag = struct_tag(name).c_name();
            line(
                out,
                0,
                &format!("static void {}({} v);", struct_print_fn(name), tag),
            );
            line(
                out,
                0,
                &format!("static void ram_print_arr_s_{}(RamArr* a);", mangle(name)),
            );
            line(
                out,
                0,
                &format!("static bool {}({} a, {} b);", struct_eq_fn(name), tag, tag),
            );
        }
        out.push('\n');
    }

    pub(crate) fn emit_struct_helper_defs(&mut self, out: &mut String) -> Result<(), String> {
        for name in self.struct_order.clone() {
            let info = self.structs.get(&name).unwrap().clone();
            line(
                out,
                0,
                &format!(
                    "static void {}({} v) {{",
                    struct_print_fn(&name),
                    struct_tag(&name).c_name()
                ),
            );
            line(
                out,
                1,
                &format!(
                    "printf(\"%s\", {});",
                    c_escape(display_source_name(enum_base_name(&name)))
                ),
            );
            line(out, 1, "printf(\" { \");");
            for (i, (fname, ft)) in info.fields.iter().enumerate() {
                if i > 0 {
                    line(out, 1, "printf(\", \");");
                }
                line(
                    out,
                    1,
                    &format!("printf(\"%s\", {});", c_escape(&format!("{}: ", fname))),
                );
                let fe = c_field("v", fname);
                let pc = self.print_code(*ft, &fe);
                line(out, 1, &pc);
            }
            line(out, 1, "printf(\" }\");");
            line(out, 0, "}");
            out.push('\n');
        }
        for name in self.struct_order.clone() {
            let tag = struct_tag(&name).c_name();
            line(
                out,
                0,
                &format!(
                    "static void ram_print_arr_s_{}(RamArr* a) {{",
                    mangle(&name)
                ),
            );
            line(out, 1, "printf(\"[\");");
            line(out, 1, "for (int64_t i = 0; i < a->len; i++) {");
            line(out, 2, "if (i) printf(\", \");");
            line(
                out,
                2,
                &format!(
                    "{}(*({}*)(uintptr_t)a->data[i]);",
                    struct_print_fn(&name),
                    tag
                ),
            );
            line(out, 1, "}");
            line(out, 1, "printf(\"]\");");
            line(out, 0, "}");
            out.push('\n');
        }
        for name in self.struct_order.clone() {
            let info = self.structs.get(&name).unwrap().clone();
            let tag = struct_tag(&name).c_name();
            line(
                out,
                0,
                &format!(
                    "static bool {}({} a, {} b) {{",
                    struct_eq_fn(&name),
                    tag,
                    tag
                ),
            );
            let mut conds: Vec<String> = Vec::new();
            for (fname, ft) in &info.fields {
                let a = c_field("a", fname);
                let b = c_field("b", fname);
                conds.push(self.eq_code(*ft, &a, &b));
            }
            let cond = if conds.is_empty() {
                "true".to_string()
            } else {
                conds.join(" && ")
            };
            line(out, 1, &format!("return {};", cond));
            line(out, 0, "}");
            out.push('\n');
        }
        Ok(())
    }

    pub(crate) fn ctype_of(&mut self, t: &Type) -> Result<CType, String> {
        let mut stack = Vec::new();
        let resolved = {
            let mut ctx = TypeCtx {
                structs: &mut self.structs,
                struct_order: &mut self.struct_order,
                enums: &mut self.enums,
                generic_structs: &self.generic_structs,
                generic_enums: &self.generic_enums,
                origins: &mut self.origins,
                stack: &mut stack,
            };
            ctx.resolve(t)?
        };
        crate::interp::validate_dyn_type(&resolved, &self.traits, 0)?;
        to_ctype(&resolved, &self.structs, &mut self.enums)
    }

    /// Turn explicit or expected AST generic type arguments into a concrete
    /// specialized name (`base<arg1, arg2>`) and register the instance.
    pub(crate) fn specialize_generic_args(
        &mut self,
        base: &str,
        args: &[Type],
        is_enum: bool,
    ) -> Result<String, String> {
        let mut resolved = Vec::with_capacity(args.len());
        let mut stack = Vec::new();
        {
            let mut ctx = TypeCtx {
                structs: &mut self.structs,
                struct_order: &mut self.struct_order,
                enums: &mut self.enums,
                generic_structs: &self.generic_structs,
                generic_enums: &self.generic_enums,
                origins: &mut self.origins,
                stack: &mut stack,
            };
            for a in args {
                resolved.push(ctx.resolve(a)?);
            }
            let key = generic_key(base, &resolved);
            ctx.origins
                .entry(key)
                .or_insert_with(|| Type::Generic(base.to_string(), resolved.clone()));
            if is_enum {
                ctx.instantiate_enum(base, &resolved)?;
            } else {
                ctx.instantiate_struct(base, &resolved)?;
            }
        }
        Ok(generic_key(base, &resolved))
    }

    pub(crate) fn resolve_ast_type(&mut self, t: &Type) -> Result<Type, String> {
        let mut stack = Vec::new();
        let mut ctx = TypeCtx {
            structs: &mut self.structs,
            struct_order: &mut self.struct_order,
            enums: &mut self.enums,
            generic_structs: &self.generic_structs,
            generic_enums: &self.generic_enums,
            origins: &mut self.origins,
            stack: &mut stack,
        };
        ctx.resolve(t)
    }
}
