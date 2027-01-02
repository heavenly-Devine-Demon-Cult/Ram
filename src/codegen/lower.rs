use super::*;

/// Encode a typed value into a 64-bit array slot. Struct elements are stored as
/// a heap-allocated copy so arrays keep value semantics (reads and writes copy).
pub(crate) fn store_u64(ty: CType, code: &str) -> String {
    match ty {
        CType::Int => format!("((uint64_t)(int64_t)({}))", code),
        CType::Float => format!("ram_f2u({})", code),
        CType::Bool => format!("((uint64_t)(({}) ? 1 : 0))", code),
        CType::Str | CType::RawPtr => format!("((uint64_t)(uintptr_t)({}))", code),
        CType::Struct(n) => {
            let tag = struct_tag(n).c_name();
            format!(
                "(({{ {}* __ram_sp = ({}*)malloc(sizeof({})); if (!__ram_sp) ram_fatal(\"out of memory\"); *__ram_sp = ({}); (uint64_t)(uintptr_t)__ram_sp; }}))",
                tag, tag, tag, code
            )
        }
        CType::Enum(n) => {
            let tag = enum_tag(n).c_name();
            format!(
                "(({{ {}* __ram_ep = ({}*)malloc(sizeof({})); if (!__ram_ep) ram_fatal(\"out of memory\"); *__ram_ep = ({}); (uint64_t)(uintptr_t)__ram_ep; }}))",
                tag, tag, tag, code
            )
        }
        CType::ArrInt
        | CType::ArrFloat
        | CType::ArrBool
        | CType::ArrStr
        | CType::ArrStruct(_)
        | CType::ArrEnum(_)
        | CType::ArrNested(_)
        | CType::Map(_)
        | CType::Iter(_)
        | CType::Dyn(_)
        | CType::Tuple(_)
        | CType::Func(_, _) => format!("((uint64_t)(uintptr_t)({}))", code),
        _ => unreachable!("store_u64 called with non-element type"),
    }
}

/// Decode a raw 64-bit array slot into a value of type `ty`.
pub(crate) fn decode_u64(ty: CType, raw: &str) -> String {
    match ty {
        CType::Int => format!("((int64_t)({}))", raw),
        CType::Float => format!("ram_u2f({})", raw),
        CType::Bool => format!("(({}) != 0)", raw),
        CType::Str => format!("((const char*)(uintptr_t)({}))", raw),
        CType::RawPtr => format!("((void*)(uintptr_t)({}))", raw),
        CType::Struct(n) => format!("(*(({}*)(uintptr_t)({})))", struct_tag(n).c_name(), raw),
        CType::Enum(n) => format!("(*(({}*)(uintptr_t)({})))", enum_tag(n).c_name(), raw),
        CType::ArrInt
        | CType::ArrFloat
        | CType::ArrBool
        | CType::ArrStr
        | CType::ArrStruct(_)
        | CType::ArrEnum(_)
        | CType::ArrNested(_) => format!("((RamArr*)(uintptr_t)({}))", raw),
        CType::Map(_) => format!("((RamMap*)(uintptr_t)({}))", raw),
        CType::Iter(_) => format!("((RamIter*)(uintptr_t)({}))", raw),
        CType::Dyn(_) => format!("((RamDyn*)(uintptr_t)({}))", raw),
        CType::Tuple(_) => format!("((RamTuple*)(uintptr_t)({}))", raw),
        CType::Func(_, _) => format!("((RamClosure*)(uintptr_t)({}))", raw),
        _ => unreachable!("decode_u64 called with non-element type"),
    }
}

/// Decode an element from a bounds-checked array slot.
pub(crate) fn load_from(ty: CType, arr_expr: &str, idx_expr: &str) -> String {
    decode_u64(ty, &format!("ram_arr_get({}, {})", arr_expr, idx_expr))
}

/// Context for turning AST types into concrete C types. Generic user-defined
/// structs and enums are monomorphized on demand: each concrete argument list
/// gets its own entry in `structs` / `enums`, keyed by `Name<Arg1, Arg2>`.
pub(crate) struct TypeCtx<'a> {
    pub(crate) structs: &'a mut HashMap<String, StructInfo>,
    pub(crate) struct_order: &'a mut Vec<String>,
    pub(crate) enums: &'a mut HashMap<String, EnumInfo>,
    pub(crate) generic_structs: &'a HashMap<String, StructDef>,
    pub(crate) generic_enums: &'a HashMap<String, EnumDef>,
    pub(crate) origins: &'a mut HashMap<String, Type>,
    pub(crate) stack: &'a mut Vec<String>,
}

impl<'a> TypeCtx<'a> {
    pub(crate) fn resolve(&mut self, t: &Type) -> Result<Type, String> {
        Ok(match t {
            Type::Int | Type::Float | Type::Bool | Type::Str | Type::Unit | Type::RawPtr => {
                t.clone()
            }
            Type::Struct(name) => Type::Struct(name.clone()),
            Type::Param(name) => Type::Param(name.clone()),
            Type::Associated { base, name } => Type::Associated {
                base: Box::new(self.resolve(base)?),
                name: name.clone(),
            },
            Type::Array(inner) => Type::Array(Box::new(self.resolve(inner)?)),
            Type::Tuple(elems) => Type::Tuple(
                elems
                    .iter()
                    .map(|e| self.resolve(e))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Type::Option(inner) => Type::Option(Box::new(self.resolve(inner)?)),
            Type::Result(ok, err) => {
                Type::Result(Box::new(self.resolve(ok)?), Box::new(self.resolve(err)?))
            }
            Type::Map(inner) => Type::Map(Box::new(self.resolve(inner)?)),
            Type::Iter(inner) => Type::Iter(Box::new(self.resolve(inner)?)),
            Type::Dyn(trait_name) => Type::Dyn(trait_name.clone()),
            Type::Func(params, ret) => Type::Func(
                params
                    .iter()
                    .map(|p| self.resolve(p))
                    .collect::<Result<Vec<_>, _>>()?,
                Box::new(self.resolve(ret)?),
            ),
            Type::Generic(base, args) => {
                let mut resolved = Vec::with_capacity(args.len());
                for a in args {
                    resolved.push(self.resolve(a)?);
                }
                let key = generic_key(base, &resolved);
                self.origins
                    .entry(key.clone())
                    .or_insert_with(|| Type::Generic(base.clone(), resolved.clone()));
                if self.generic_structs.contains_key(base) {
                    self.instantiate_struct(base, &resolved)?;
                    Type::Struct(key)
                } else if self.generic_enums.contains_key(base) {
                    self.instantiate_enum(base, &resolved)?;
                    Type::Struct(key)
                } else {
                    return Err(format!("unknown generic type `{}`", t.display()));
                }
            }
        })
    }

    pub(crate) fn instantiate_struct(&mut self, base: &str, args: &[Type]) -> Result<(), String> {
        let sd = self.generic_structs[base].clone();
        if sd.type_params.len() != args.len() {
            return Err(format!(
                "{}: generic struct `{}` expects {} type argument(s), got {}",
                sd.line,
                strip_module_prefixes(base),
                sd.type_params.len(),
                args.len()
            ));
        }
        let key = generic_key(base, args);
        if self.structs.contains_key(&key) {
            return Ok(());
        }
        if self.stack.iter().any(|k| k == &key) {
            return Err(format!(
                "recursive struct types are not supported (involving `{}`); use an enum or Option for indirection",
                display_source_name(base)
            ));
        }
        let map: HashMap<String, Type> = sd
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        self.stack.push(key.clone());
        let mut fields = Vec::new();
        for (fname, fty) in &sd.fields {
            let subst = subst_type(fty, &map);
            let resolved = self.resolve(&subst).map_err(|e| {
                format!(
                    "{}: struct `{}`, field `{}`: {}",
                    sd.line,
                    strip_module_prefixes(base),
                    fname,
                    e
                )
            })?;
            if matches!(resolved, Type::Unit) {
                return Err(format!(
                    "{}: field `{}` of struct `{}` cannot have type Unit",
                    sd.line,
                    fname,
                    strip_module_prefixes(base)
                ));
            }
            let ct = to_ctype(&resolved, self.structs, self.enums).map_err(|e| {
                format!(
                    "{}: struct `{}`, field `{}`: {}",
                    sd.line,
                    strip_module_prefixes(base),
                    fname,
                    e
                )
            })?;
            fields.push((fname.clone(), ct));
        }
        self.stack.pop();
        self.structs.insert(key.clone(), StructInfo { fields });
        if !self.struct_order.iter().any(|k| k == &key) {
            self.struct_order.push(key);
        }
        Ok(())
    }

    pub(crate) fn instantiate_enum(&mut self, base: &str, args: &[Type]) -> Result<(), String> {
        let ed = self.generic_enums[base].clone();
        if ed.type_params.len() != args.len() {
            return Err(format!(
                "{}: generic enum `{}` expects {} type argument(s), got {}",
                ed.line,
                strip_module_prefixes(base),
                ed.type_params.len(),
                args.len()
            ));
        }
        let key = generic_key(base, args);
        if self.enums.contains_key(&key) {
            return Ok(());
        }
        let map: HashMap<String, Type> = ed
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        // Insert a placeholder first so a recursive enum such as List<T> can
        // mention itself inside a payload (payloads are heap-boxed in slots).
        self.enums.insert(
            key.clone(),
            EnumInfo {
                variants: Vec::new(),
            },
        );
        let mut variants = Vec::new();
        for v in &ed.variants {
            let mut fields = Vec::new();
            for fty in &v.fields {
                let subst = subst_type(fty, &map);
                let resolved = self.resolve(&subst).map_err(|e| {
                    format!(
                        "{}: enum `{}`, variant `{}`: {}",
                        v.line,
                        strip_module_prefixes(base),
                        v.name,
                        e
                    )
                })?;
                if matches!(resolved, Type::Unit) {
                    return Err(format!(
                        "{}: enum `{}`, variant `{}`: payload field cannot have type Unit",
                        v.line,
                        strip_module_prefixes(base),
                        v.name
                    ));
                }
                let ct = to_ctype(&resolved, self.structs, self.enums).map_err(|e| {
                    format!(
                        "{}: enum `{}`, variant `{}`: {}",
                        v.line,
                        strip_module_prefixes(base),
                        v.name,
                        e
                    )
                })?;
                fields.push(ct);
            }
            variants.push(VariantInfo {
                name: v.name.clone(),
                fields,
            });
        }
        self.enums.insert(key, EnumInfo { variants });
        Ok(())
    }
}

pub(crate) fn generic_key(base: &str, args: &[Type]) -> String {
    format!(
        "{}<{}>",
        base,
        args.iter().map(|a| a.key()).collect::<Vec<_>>().join(", ")
    )
}

pub fn generate(prog: &[Stmt]) -> Result<String, String> {
    generate_for_platform(prog, crate::target::RuntimePlatform::host())
}

/// Generate C for a selected target platform runtime layer.
pub fn generate_for_platform(
    prog: &[Stmt],
    platform: crate::target::RuntimePlatform,
) -> Result<String, String> {
    generate_inner(prog, &[], platform)
}

/// Generate C for a test file whose `main` dispatches to one selected test
/// function named in argv[1]. This lets the test runner isolate failures in
/// separate native processes while compiling each test file once.
pub fn generate_test_harness(prog: &[Stmt], tests: &[String]) -> Result<String, String> {
    generate_inner(prog, tests, crate::target::RuntimePlatform::host())
}

fn generate_inner(
    prog: &[Stmt],
    tests: &[String],
    platform: crate::target::RuntimePlatform,
) -> Result<String, String> {
    // ---- collect top-level declarations ----
    let fn_map: HashMap<&str, &FnDef> = prog
        .iter()
        .filter_map(|s| match s {
            Stmt::Fn(f) => Some((f.name.as_str(), f)),
            _ => None,
        })
        .collect();
    let (traits, impls) = crate::interp::validate_traits(prog, &fn_map)?;
    let mut raw_enums: HashMap<String, &EnumDef> = HashMap::new();
    let mut generic_enums: HashMap<String, EnumDef> = HashMap::new();
    let mut all_enum_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for s in prog {
        if let Stmt::EnumDef(ed) = s {
            if ed.name == "Option" || ed.name == "Result" || ed.name == "Map" {
                return Err(format!(
                    "{}: `{}` is reserved for the built-in enum",
                    ed.line, ed.name
                ));
            }
            if !all_enum_names.insert(ed.name.clone()) {
                return Err(format!("{}: duplicate enum `{}`", ed.line, ed.name));
            }
            if ed.type_params.is_empty() {
                raw_enums.insert(ed.name.clone(), ed);
            } else {
                generic_enums.insert(ed.name.clone(), ed.clone());
            }
        }
    }
    let mut raw: HashMap<String, &StructDef> = HashMap::new();
    let mut generic_structs: HashMap<String, StructDef> = HashMap::new();
    let mut all_struct_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for s in prog {
        if let Stmt::StructDef(sd) = s {
            if sd.name == "Option" || sd.name == "Result" || sd.name == "Map" {
                return Err(format!(
                    "{}: `{}` is reserved for the built-in type",
                    sd.line, sd.name
                ));
            }
            if !all_struct_names.insert(sd.name.clone()) {
                return Err(format!("{}: duplicate struct `{}`", sd.line, sd.name));
            }
            if sd.type_params.is_empty() {
                raw.insert(sd.name.clone(), sd);
            } else {
                generic_structs.insert(sd.name.clone(), sd.clone());
            }
        }
    }
    for name in all_struct_names.intersection(&all_enum_names) {
        let line = raw_enums
            .get(name)
            .map(|e| e.line)
            .or_else(|| generic_enums.get(name).map(|e| e.line))
            .unwrap_or(0);
        return Err(format!(
            "{}: `{}` is defined as both a struct and an enum",
            line,
            strip_module_prefixes(name)
        ));
    }

    // --- lightweight validation of generic templates (full field checking
    // happens for every concrete instantiation) ---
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

    // Placeholders let mutually-referencing non-generic declarations resolve.
    let mut structs: HashMap<String, StructInfo> = raw
        .keys()
        .map(|n| (n.clone(), StructInfo { fields: Vec::new() }))
        .collect();
    let mut enum_registry: HashMap<String, EnumInfo> = raw_enums
        .keys()
        .map(|n| {
            (
                n.clone(),
                EnumInfo {
                    variants: Vec::new(),
                },
            )
        })
        .collect();
    let mut origins: HashMap<String, Type> = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut struct_order: Vec<String> = Vec::new();

    // ---- validate user enums and convert payload types ----
    let mut enum_names: Vec<String> = raw_enums.keys().cloned().collect();
    enum_names.sort();
    {
        let mut ctx = TypeCtx {
            structs: &mut structs,
            struct_order: &mut struct_order,
            enums: &mut enum_registry,
            generic_structs: &generic_structs,
            generic_enums: &generic_enums,
            origins: &mut origins,
            stack: &mut stack,
        };
        for name in &enum_names {
            let ed = raw_enums[name];
            if ed.variants.is_empty() {
                return Err(format!(
                    "{}: enum `{}` must have at least one variant",
                    ed.line,
                    strip_module_prefixes(name)
                ));
            }
            let mut seen = std::collections::HashSet::new();
            let mut variants = Vec::new();
            for v in &ed.variants {
                if !seen.insert(v.name.as_str()) {
                    return Err(format!(
                        "{}: duplicate variant `{}` in enum `{}`",
                        v.line,
                        v.name,
                        strip_module_prefixes(name)
                    ));
                }
                let mut fields = Vec::new();
                for fty in &v.fields {
                    let resolved = ctx.resolve(fty).map_err(|e| {
                        format!(
                            "{}: enum `{}`, variant `{}`: {}",
                            v.line,
                            strip_module_prefixes(name),
                            v.name,
                            e
                        )
                    })?;
                    if matches!(resolved, Type::Unit) {
                        return Err(format!(
                            "{}: enum `{}`, variant `{}`: payload field cannot have type Unit",
                            v.line,
                            strip_module_prefixes(name),
                            v.name
                        ));
                    }
                    let ct = to_ctype(&resolved, ctx.structs, ctx.enums).map_err(|e| {
                        format!(
                            "{}: enum `{}`, variant `{}`: {}",
                            v.line,
                            strip_module_prefixes(name),
                            v.name,
                            e
                        )
                    })?;
                    fields.push(ct);
                }
                variants.push(VariantInfo {
                    name: v.name.clone(),
                    fields,
                });
            }
            ctx.enums.insert(name.clone(), EnumInfo { variants });
        }

        // ---- validate non-generic structs and convert field types ----
        let mut snames: Vec<String> = raw.keys().cloned().collect();
        snames.sort();
        for name in &snames {
            let sd = raw[name];
            if sd.fields.is_empty() {
                return Err(format!(
                    "{}: struct `{}` must have at least one field",
                    sd.line,
                    strip_module_prefixes(name)
                ));
            }
            let mut seen = std::collections::HashSet::new();
            let mut fields = Vec::new();
            for (fname, fty) in &sd.fields {
                if !seen.insert(fname.as_str()) {
                    return Err(format!(
                        "{}: duplicate field `{}` in struct `{}`",
                        sd.line,
                        fname,
                        strip_module_prefixes(name)
                    ));
                }
                let resolved = ctx.resolve(fty).map_err(|e| {
                    format!(
                        "{}: struct `{}`, field `{}`: {}",
                        sd.line,
                        strip_module_prefixes(name),
                        fname,
                        e
                    )
                })?;
                if matches!(resolved, Type::Unit) {
                    return Err(format!(
                        "{}: field `{}` of struct `{}` cannot have type Unit",
                        sd.line,
                        fname,
                        strip_module_prefixes(name)
                    ));
                }
                let ct = to_ctype(&resolved, ctx.structs, ctx.enums).map_err(|e| {
                    format!(
                        "{}: struct `{}`, field `{}`: {}",
                        sd.line,
                        strip_module_prefixes(name),
                        fname,
                        e
                    )
                })?;
                fields.push((fname.clone(), ct));
            }
            ctx.structs.insert(name.clone(), StructInfo { fields });
        }
    }

    // Dependency order: structs nested by value must be typedef'd first.
    pub(crate) fn visit_struct(
        name: &str,
        structs: &HashMap<String, StructInfo>,
        state: &mut HashMap<String, u8>,
        order: &mut Vec<String>,
    ) -> Result<(), String> {
        match state.get(name).copied().unwrap_or(0) {
            1 => {
                return Err(format!(
                    "recursive struct types are not supported (involving `{}`)",
                    strip_module_prefixes(name)
                ))
            }
            2 => return Ok(()),
            _ => {}
        }
        state.insert(name.to_string(), 1);
        let info = &structs[name];
        for (_, ft) in &info.fields {
            if let CType::Struct(dep) = ft {
                visit_struct(dep, structs, state, order)?;
            }
        }
        state.insert(name.to_string(), 2);
        order.push(name.to_string());
        Ok(())
    }
    let mut all_structs: Vec<String> = structs.keys().cloned().collect();
    all_structs.sort();
    let mut order2: Vec<String> = Vec::new();
    let mut state: HashMap<String, u8> = HashMap::new();
    for n in &all_structs {
        visit_struct(n, &structs, &mut state, &mut order2)?;
    }
    struct_order = order2;

    // ---- collect function signatures ----
    // Generic functions are kept as AST templates and monomorphized on demand.
    let mut fns: HashMap<String, FnInfo> = HashMap::new();
    let mut extern_fns: HashMap<String, ExternFnInfo> = HashMap::new();
    let mut generic_fns: HashMap<String, FnDef> = HashMap::new();
    let mut seen_fns: std::collections::HashSet<String> = std::collections::HashSet::new();
    {
        let mut ctx = TypeCtx {
            structs: &mut structs,
            struct_order: &mut struct_order,
            enums: &mut enum_registry,
            generic_structs: &generic_structs,
            generic_enums: &generic_enums,
            origins: &mut origins,
            stack: &mut stack,
        };
        for s in prog {
            if let Stmt::Fn(f) = s {
                crate::interp::validate_async_signature(f)?;
                if !seen_fns.insert(f.name.clone()) {
                    return Err(format!(
                        "{}: duplicate function `{}`",
                        f.line,
                        strip_module_prefixes(&f.name)
                    ));
                }
                if let Some(abi) = &f.extern_abi {
                    let display = strip_module_prefixes(&f.name).to_string();
                    if abi != "C" {
                        return Err(format!(
                            "{}: unsupported calling convention `{}` for `{}` (only `\"C\"` is supported)",
                            f.line, abi, display
                        ));
                    }
                    if !f.type_params.is_empty() {
                        return Err(format!(
                            "{}: extern function `{}` cannot be generic",
                            f.line, display
                        ));
                    }
                    if f.params
                        .iter()
                        .any(|p| p.receiver_mut || p.pattern.is_some())
                    {
                        return Err(format!(
                            "{}: extern function `{}` only supports plain named parameters",
                            f.line, display
                        ));
                    }
                    let symbol = f
                        .c_symbol
                        .clone()
                        .unwrap_or_else(|| display_source_name(&f.name).to_string());
                    if !is_valid_c_symbol(&symbol) {
                        return Err(format!(
                            "{}: extern function `{}` needs an ASCII C identifier symbol name (got `{}`)",
                            f.line, display, symbol
                        ));
                    }
                    let mut params = Vec::new();
                    for (pi, p) in f.params.iter().enumerate() {
                        let t = p.ty.as_ref().ok_or_else(|| {
                            format!(
                                "{}: {} of extern function `{}` needs a C ABI type annotation",
                                f.line,
                                param_label(p, pi),
                                display
                            )
                        })?;
                        let resolved = ctx.resolve(t)?;
                        let ct = to_ctype(&resolved, ctx.structs, ctx.enums).map_err(|e| {
                            format!(
                                "{}: extern function `{}`, parameter `{}`: {}",
                                f.line, display, p.name, e
                            )
                        })?;
                        if !ffi_param_type_ok(ct) {
                            return Err(format!(
                                "{}: extern function `{}`, parameter `{}`: type {} is not supported at the C ABI boundary (supported: Int, Float, Bool, Str, RawPtr, or fn(...) callbacks with scalar parameters)",
                                f.line,
                                display,
                                p.name,
                                ct.name()
                            ));
                        }
                        params.push((p.name.clone(), ct));
                    }
                    let ret = match &f.ret {
                        Some(t) => {
                            let resolved = ctx.resolve(t)?;
                            to_ctype(&resolved, ctx.structs, ctx.enums).map_err(|e| {
                                format!(
                                    "{}: extern function `{}` return type: {}",
                                    f.line, display, e
                                )
                            })?
                        }
                        None => CType::Unit,
                    };
                    if !ffi_return_type_ok(ret) {
                        return Err(format!(
                            "{}: extern function `{}`: return type {} is not supported at the C ABI boundary (supported: Int, Float, Bool, Str, RawPtr or Unit)",
                            f.line,
                            display,
                            ret.name()
                        ));
                    }
                    extern_fns.insert(
                        f.name.clone(),
                        ExternFnInfo {
                            symbol,
                            params,
                            ret,
                        },
                    );
                    continue;
                }
                if !f.type_params.is_empty() {
                    for (pi, p) in f.params.iter().enumerate() {
                        if p.ty.is_none() {
                            return Err(format!(
                                "{}: {} of generic function `{}` needs a type annotation",
                                f.line,
                                param_label(p, pi),
                                strip_module_prefixes(&f.name)
                            ));
                        }
                    }
                    generic_fns.insert(f.name.clone(), f.clone());
                    continue;
                }
                let mut params = Vec::new();
                for (pi, p) in f.params.iter().enumerate() {
                    let ty = match &p.ty {
                        Some(t) => {
                            let resolved = ctx.resolve(t)?;
                            to_ctype(&resolved, ctx.structs, ctx.enums)?
                        }
                        None => {
                            return Err(format!(
                                "{}: {} of function `{}` needs a type annotation in compiled mode (e.g. `x: Int` or `x: purnanka`)",
                                f.line,
                                param_label(p, pi),
                                f.name
                            ))
                        }
                    };
                    params.push((cg_param_name(p, pi), ty));
                }
                let ret = match &f.ret {
                    Some(t) => {
                        let resolved = ctx.resolve(t)?;
                        to_ctype(&resolved, ctx.structs, ctx.enums)?
                    }
                    None => CType::Unit,
                };
                fns.insert(
                    f.name.clone(),
                    FnInfo {
                        params,
                        ret,
                        mutable_receiver: false,
                        is_async: f.is_async,
                    },
                );
            }
        }
    }
    let mut cg = Cg {
        fns,
        extern_fns,
        extern_callbacks: std::collections::HashSet::new(),
        thread_wrappers: std::collections::HashSet::new(),
        task_wrappers: std::collections::HashSet::new(),
        generic_fns,
        traits,
        impls,
        pending_instances: Vec::new(),
        pending_wrappers: Vec::new(),
        pending_lambdas: Vec::new(),
        pending_vtables: Vec::new(),
        generated_vtables: std::collections::HashSet::new(),
        named_wrappers: std::collections::HashSet::new(),
        generated_instances: std::collections::HashSet::new(),
        structs,
        struct_order,
        enums: enum_registry,
        generic_structs,
        generic_enums,
        origins,
        scopes: Vec::new(),
        loop_stack: Vec::new(),
        fn_ret: None,
        tmp: 0,
        test_harness: tests.to_vec(),
        platform,
    };
    cg.gen_program(prog)
}

pub(crate) struct Cg {
    /// Non-generic functions by source name, plus monomorphized generic
    /// instances keyed by their unique C function key.
    pub(crate) fns: HashMap<String, FnInfo>,
    /// Declarations from `extern "C"` blocks, keyed by canonical RAM name.
    pub(crate) extern_fns: HashMap<String, ExternFnInfo>,
    /// RAM function names for which a native C callback thunk was emitted.
    pub(crate) extern_callbacks: std::collections::HashSet<String>,
    /// Unit-returning worker functions already wrapped for `thread_spawn`.
    pub(crate) thread_wrappers: std::collections::HashSet<String>,
    /// Async functions whose task-entry wrapper and argument struct were emitted.
    pub(crate) task_wrappers: std::collections::HashSet<String>,
    pub(crate) generic_fns: HashMap<String, FnDef>,
    pub(crate) traits: HashMap<String, TraitDef>,
    pub(crate) impls: Vec<ImplDef>,
    /// Generic instances discovered during emission and emitted afterwards.
    pub(crate) pending_instances: Vec<(String, FnDef)>,
    /// Uniform-ABI wrappers for named functions used as values.
    pub(crate) pending_wrappers: Vec<String>,
    /// Anonymous function implementations and their uniform-ABI wrappers.
    pub(crate) pending_lambdas: Vec<String>,
    /// Vtable and uniform-ABI method thunks generated for `dyn Trait` coercions.
    pub(crate) pending_vtables: Vec<String>,
    pub(crate) generated_vtables: std::collections::HashSet<String>,
    pub(crate) named_wrappers: std::collections::HashSet<String>,
    pub(crate) generated_instances: std::collections::HashSet<String>,
    pub(crate) structs: HashMap<String, StructInfo>,
    pub(crate) struct_order: Vec<String>,
    /// User enums plus concrete built-in `Option<T>` / `Result<T, E>` instances
    /// and monomorphized generic enum instances.
    pub(crate) enums: HashMap<String, EnumInfo>,
    pub(crate) generic_structs: HashMap<String, StructDef>,
    pub(crate) generic_enums: HashMap<String, EnumDef>,
    /// Maps each concrete `Name<Args>` key back to its AST generic type so
    /// generic-function inference can recover the type arguments.
    pub(crate) origins: HashMap<String, Type>,
    pub(crate) scopes: Vec<HashMap<String, Var>>,
    pub(crate) loop_stack: Vec<LoopCtx>,
    pub(crate) fn_ret: Option<CType>,
    pub(crate) tmp: usize,
    /// When non-empty, `main` accepts a test name argument and dispatches to
    /// that zero-argument test function for the project test runner.
    pub(crate) test_harness: Vec<String>,
    /// Platform runtime layer emitted into this translation unit.
    pub(crate) platform: crate::target::RuntimePlatform,
}

/// C goto labels and optional RAM label for an enclosing loop.
pub(crate) struct LoopCtx {
    pub(crate) label: Option<String>,
    pub(crate) brk: String,
    pub(crate) cont: String,
}

/// Scalar types that cross the C ABI directly without conversion.
pub(crate) fn ffi_scalar_ok(ct: CType) -> bool {
    matches!(
        ct,
        CType::Int | CType::Float | CType::Bool | CType::Str | CType::RawPtr
    )
}

/// Callback signatures supported at the FFI boundary: contextless C function
/// pointers with scalar (non-string) parameters and scalar/Unit return.
pub(crate) fn ffi_callback_ok(ct: CType) -> bool {
    match ct {
        CType::Func(ps, ret) => {
            ps.iter()
                .all(|p| matches!(p, CType::Int | CType::Float | CType::Bool | CType::RawPtr))
                && matches!(
                    *ret,
                    CType::Int | CType::Float | CType::Bool | CType::RawPtr | CType::Unit
                )
        }
        _ => false,
    }
}

pub(crate) fn ffi_param_type_ok(ct: CType) -> bool {
    ffi_scalar_ok(ct) || ffi_callback_ok(ct)
}

pub(crate) fn ffi_return_type_ok(ct: CType) -> bool {
    ffi_scalar_ok(ct) || ct == CType::Unit
}

pub(crate) fn is_valid_c_symbol(s: &str) -> bool {
    const C_KEYWORDS: &[&str] = &[
        "auto",
        "break",
        "case",
        "char",
        "const",
        "continue",
        "default",
        "do",
        "double",
        "else",
        "enum",
        "extern",
        "float",
        "for",
        "goto",
        "if",
        "inline",
        "int",
        "long",
        "register",
        "restrict",
        "return",
        "short",
        "signed",
        "sizeof",
        "static",
        "struct",
        "switch",
        "typedef",
        "union",
        "unsigned",
        "void",
        "volatile",
        "while",
        "_Bool",
        "_Complex",
        "_Imaginary",
        "_Alignas",
        "_Alignof",
        "_Atomic",
        "_Generic",
        "_Noreturn",
        "_Static_assert",
        "_Thread_local",
    ];
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !C_KEYWORDS.contains(&s)
}

/// Render an extern C prototype parameter, including C function-pointer syntax
/// for `fn(...)` callback parameters.
pub(crate) fn extern_c_param(type_name: String, ptr_name: &str, ct: CType) -> String {
    match ct {
        CType::Func(ps, ret) => {
            let args = if ps.is_empty() {
                "void".to_string()
            } else {
                ps.iter().map(|p| p.c_name()).collect::<Vec<_>>().join(", ")
            };
            format!("{} (*{})({})", ret.c_name(), ptr_name, args)
        }
        _ => format!("{} {}", type_name, ptr_name),
    }
}

pub(crate) fn line(buf: &mut String, indent: usize, s: &str) {
    for _ in 0..indent {
        buf.push_str("    ");
    }
    buf.push_str(s);
    buf.push('\n');
}

// --- helpers detecting explicit `return` inside tail expressions ------------
// A tail `if`/block whose branches use `return` is emitted in statement form.
// (Limitation: mixing `return` in only some branches of a tail `if` is not
// supported yet; use either all-return branches or an expression-style tail.)

pub(crate) fn stmts_have_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(stmt_has_return)
}

pub(crate) fn stmt_has_return(s: &Stmt) -> bool {
    match s {
        Stmt::Return(_) => true,
        Stmt::Fn(_)
        | Stmt::StructDef(_)
        | Stmt::EnumDef(_)
        | Stmt::TraitDef(_)
        | Stmt::ImplDef(_)
        | Stmt::Import { .. }
        | Stmt::Use { .. } => false,
        Stmt::Let { value, .. } | Stmt::LetPat { value, .. } => expr_has_return(value),
        Stmt::Expr { expr, .. } => expr_has_return(expr),
        Stmt::While { cond, body, .. } => expr_has_return(cond) || stmts_have_return(body),
        Stmt::For { iter, body, .. } => {
            let iter_ret = match iter {
                ForIter::Range { start, end } => expr_has_return(start) || expr_has_return(end),
                ForIter::Array(e) => expr_has_return(e),
            };
            iter_ret || stmts_have_return(body)
        }
        Stmt::Block(stmts) => stmts_have_return(stmts),
        Stmt::Break(_) | Stmt::Continue(_) => false,
    }
}

pub(crate) fn expr_has_return(e: &Expr) -> bool {
    match e {
        Expr::Try { expr, .. } | Expr::Await { expr, .. } | Expr::Unary { expr, .. } => {
            expr_has_return(expr)
        }
        Expr::Binary { lhs, rhs, .. } => expr_has_return(lhs) || expr_has_return(rhs),
        Expr::Call { args, .. } => args.iter().any(expr_has_return),
        Expr::MethodCall { receiver, args, .. } => {
            expr_has_return(receiver) || args.iter().any(expr_has_return)
        }
        Expr::TraitCall { args, .. } => args.iter().any(expr_has_return),
        Expr::CallValue { callee, args, .. } => {
            expr_has_return(callee) || args.iter().any(expr_has_return)
        }
        // A return inside a lambda belongs to the lambda, not the enclosing fn.
        Expr::Lambda { .. } => false,
        Expr::Array(elems) | Expr::Tuple(elems) => elems.iter().any(expr_has_return),
        Expr::Index { target, index, .. } => expr_has_return(target) || expr_has_return(index),
        Expr::Slice {
            target, start, end, ..
        } => {
            expr_has_return(target)
                || start.as_deref().map(expr_has_return).unwrap_or(false)
                || end.as_deref().map(expr_has_return).unwrap_or(false)
        }
        Expr::StructLit { fields, base, .. } => {
            fields.iter().any(|(_, e)| expr_has_return(e))
                || base.as_ref().is_some_and(|b| expr_has_return(b))
        }
        Expr::EnumInit { args, .. } => args.iter().any(expr_has_return),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            expr_has_return(scrutinee)
                || arms.iter().any(|a| {
                    a.guard
                        .as_ref()
                        .map(|(g, _)| expr_has_return(g))
                        .unwrap_or(false)
                        || expr_has_return(&a.body)
                })
        }
        Expr::Field { target, .. } | Expr::TupleIndex { target, .. } => expr_has_return(target),
        Expr::FieldAssign { value, .. } => expr_has_return(value),
        Expr::Assign { value, .. } => expr_has_return(value),
        Expr::IndexAssign { index, value, .. } => expr_has_return(index) || expr_has_return(value),
        Expr::If {
            cond,
            then_body,
            else_branch,
        } => {
            expr_has_return(cond)
                || stmts_have_return(then_body)
                || else_branch.as_deref().map(expr_has_return).unwrap_or(false)
        }
        Expr::Block(stmts) => stmts_have_return(stmts),
        _ => false,
    }
}

pub(crate) fn params_sig(info: &FnInfo) -> String {
    if info.params.is_empty() {
        "void".to_string()
    } else {
        info.params
            .iter()
            .enumerate()
            .map(|(i, (n, t))| {
                if i == 0 && info.mutable_receiver {
                    format!("{}* {}_ptr", t.c_name(), c_var(n))
                } else {
                    format!("{} {}", t.c_name(), c_var(n))
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Encode a RAM identifier into a safe C identifier fragment. Non-ASCII
/// characters (for example Devanagari identifiers) are hex-escaped so the
/// generated C stays portable across compilers.
pub(crate) fn mangle(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push_str(&format!("_u{:x}_", ch as u32));
        }
    }
    out
}

pub(crate) fn c_var(name: &str) -> String {
    format!("v_{}", mangle(name))
}

pub(crate) fn c_fn(name: &str) -> String {
    format!("ram_{}", mangle(name))
}

pub(crate) fn c_escape(s: &str) -> String {
    let mut out: Vec<u8> = vec![b'"'];
    for b in s.bytes() {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\t' => out.extend_from_slice(b"\\t"),
            b'\r' => out.extend_from_slice(b"\\r"),
            0..=0x1f | 0x7f => {
                out.extend_from_slice(format!("\\{:03o}", b).as_bytes());
            }
            _ => out.push(b),
        }
    }
    out.push(b'"');
    String::from_utf8(out).unwrap_or_else(|_| "\"\"".to_string())
}
