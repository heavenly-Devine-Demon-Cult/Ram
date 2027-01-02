use super::*;

/// Walks the whole program (including functions that are never called) and
/// checks every `match` whose scrutinee type can be inferred. This makes the
/// interpreter reject non-exhaustive matches and unreachable arms up front,
/// matching the C backend's static checks.
pub(crate) struct MatchValidator<'p, 'm> {
    fns: &'m HashMap<&'p str, &'p FnDef>,
    structs: &'m HashMap<String, &'p StructDef>,
    enums: &'m HashMap<String, &'p EnumDef>,
    generic_structs: &'m HashMap<String, StructDef>,
    generic_enums: &'m HashMap<String, EnumDef>,
}

pub(crate) fn validate_matches<'p>(
    prog: &'p [Stmt],
    fns: &HashMap<&'p str, &'p FnDef>,
    structs: &HashMap<String, &'p StructDef>,
    enums: &HashMap<String, &'p EnumDef>,
    generic_structs: &HashMap<String, StructDef>,
    generic_enums: &HashMap<String, EnumDef>,
) -> Result<(), String> {
    let v = MatchValidator {
        fns,
        structs,
        enums,
        generic_structs,
        generic_enums,
    };
    v.validate_program(prog)
}

impl<'p, 'm> MatchTypes for MatchValidator<'p, 'm> {
    type Ty = Type;

    fn shape(&self, ty: &Type) -> TypeKind<Type> {
        match ty {
            Type::Int => TypeKind::Scalar(ScalarKind::Int),
            Type::Float => TypeKind::Scalar(ScalarKind::Float),
            Type::Bool => TypeKind::Scalar(ScalarKind::Bool),
            Type::Str => TypeKind::Scalar(ScalarKind::Str),
            Type::Tuple(elems) => TypeKind::Tuple(elems.clone()),
            Type::Option(inner) => TypeKind::Enum {
                name: "Option".to_string(),
                variants: vec![
                    ("Some".to_string(), vec![(**inner).clone()]),
                    ("None".to_string(), Vec::new()),
                ],
            },
            Type::Result(ok, err) => TypeKind::Enum {
                name: "Result".to_string(),
                variants: vec![
                    ("Ok".to_string(), vec![(**ok).clone()]),
                    ("Err".to_string(), vec![(**err).clone()]),
                ],
            },
            Type::Struct(n) => {
                if let Some(ed) = self.enums.get(n) {
                    TypeKind::Enum {
                        name: n.clone(),
                        variants: ed
                            .variants
                            .iter()
                            .map(|v| (v.name.clone(), v.fields.clone()))
                            .collect(),
                    }
                } else if let Some(sd) = self.structs.get(n) {
                    TypeKind::Struct {
                        name: n.clone(),
                        fields: sd.fields.clone(),
                    }
                } else {
                    TypeKind::Scalar(ScalarKind::Other)
                }
            }
            Type::Generic(n, args) => {
                if let Some(ed) = self.generic_enums.get(n) {
                    if ed.type_params.len() == args.len() {
                        let map: HashMap<String, Type> = ed
                            .type_params
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
                        return TypeKind::Enum {
                            name: n.clone(),
                            variants: ed
                                .variants
                                .iter()
                                .map(|v| {
                                    (
                                        v.name.clone(),
                                        v.fields.iter().map(|t| subst_type(t, &map)).collect(),
                                    )
                                })
                                .collect(),
                        };
                    }
                }
                if let Some(sd) = self.generic_structs.get(n) {
                    if sd.type_params.len() == args.len() {
                        let map: HashMap<String, Type> = sd
                            .type_params
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
                        return TypeKind::Struct {
                            name: n.clone(),
                            fields: sd
                                .fields
                                .iter()
                                .map(|(f, t)| (f.clone(), subst_type(t, &map)))
                                .collect(),
                        };
                    }
                }
                TypeKind::Scalar(ScalarKind::Other)
            }
            _ => TypeKind::Scalar(ScalarKind::Other),
        }
    }

    fn type_name(&self, ty: &Type) -> String {
        ty.display()
    }
}

impl<'p, 'm> MatchValidator<'p, 'm> {
    pub(crate) fn validate_program(&self, prog: &'p [Stmt]) -> Result<(), String> {
        let mut env: Vec<HashMap<String, Type>> = vec![HashMap::new()];
        for s in prog {
            match s {
                Stmt::Fn(f) => self.validate_fn(f)?,
                Stmt::StructDef(_) | Stmt::EnumDef(_) | Stmt::Import { .. } | Stmt::Use { .. } => {}
                _ => self.validate_stmt(s, &mut env)?,
            }
        }
        Ok(())
    }

    pub(crate) fn validate_fn(&self, f: &FnDef) -> Result<(), String> {
        let mut env: Vec<HashMap<String, Type>> = vec![HashMap::new()];
        for p in &f.params {
            match &p.pattern {
                Some(pat) => {
                    let mut binds = Vec::new();
                    validate_pattern_types(pat, p.ty.as_ref(), self.structs, &mut binds)
                        .map_err(|e| format!("{}: {}", f.line, e))?;
                    for (name, ty) in binds {
                        if let Some(t) = ty {
                            env[0].insert(name, t);
                        }
                    }
                }
                None => {
                    if let Some(t) = &p.ty {
                        env[0].insert(p.name.clone(), t.clone());
                    }
                }
            }
        }
        self.validate_stmts(&f.body, &mut env)
    }

    pub(crate) fn validate_block(
        &self,
        stmts: &[Stmt],
        env: &mut Vec<HashMap<String, Type>>,
    ) -> Result<(), String> {
        env.push(HashMap::new());
        let r = self.validate_stmts(stmts, env);
        env.pop();
        r
    }

    pub(crate) fn validate_stmts(
        &self,
        stmts: &[Stmt],
        env: &mut Vec<HashMap<String, Type>>,
    ) -> Result<(), String> {
        for s in stmts {
            self.validate_stmt(s, env)?;
        }
        Ok(())
    }

    pub(crate) fn validate_stmt(
        &self,
        stmt: &Stmt,
        env: &mut Vec<HashMap<String, Type>>,
    ) -> Result<(), String> {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                // An annotation gives the expected type for `Option.None` etc.
                if ty.is_some() {
                    self.validate_expr(value, env)?;
                } else {
                    self.validate_expr(value, env)?;
                }
                let bind_ty = ty.clone().or_else(|| self.infer_type(value, env));
                if let Some(t) = bind_ty {
                    env.last_mut().unwrap().insert(name.clone(), t);
                }
                Ok(())
            }
            Stmt::LetPat {
                pattern,
                ty,
                value,
                line,
                ..
            } => {
                self.validate_expr(value, env)?;
                let vt = ty.clone().or_else(|| self.infer_type(value, env));
                let mut names = Vec::new();
                pattern_collect_names(pattern, &mut names)
                    .map_err(|e| format!("{}: {}", line, e))?;
                let mut bindings = Vec::new();
                validate_pattern_types(pattern, vt.as_ref(), &self.structs, &mut bindings)
                    .map_err(|e| format!("{}: {}", line, e))?;
                for (n, t) in bindings {
                    if let Some(t) = t {
                        env.last_mut().unwrap().insert(n, t);
                    }
                }
                Ok(())
            }
            Stmt::Fn(f) => self.validate_fn(f),
            Stmt::ImplDef(im) => {
                for m in &im.methods {
                    self.validate_fn(m)?;
                }
                Ok(())
            }
            Stmt::TraitDef(_) | Stmt::StructDef(_) | Stmt::EnumDef(_) | Stmt::Import { .. } => {
                Ok(())
            }
            Stmt::Use { line, .. } => Err(format!(
                "{}: `use`/`upayoga` is only allowed at the top level",
                line
            )),
            Stmt::Expr { expr, .. } => self.validate_expr(expr, env),
            Stmt::While { cond, body, .. } => {
                self.validate_expr(cond, env)?;
                self.validate_block(body, env)
            }
            Stmt::For {
                var, iter, body, ..
            } => {
                let var_ty = match iter {
                    ForIter::Range { start, end } => {
                        self.validate_expr(start, env)?;
                        self.validate_expr(end, env)?;
                        Some(Type::Int)
                    }
                    ForIter::Array(e) => {
                        self.validate_expr(e, env)?;
                        match self.infer_type(e, env) {
                            Some(Type::Array(inner)) => Some(*inner),
                            Some(Type::Str) => Some(Type::Str),
                            Some(Type::Map(_)) => Some(Type::Str),
                            _ => None,
                        }
                    }
                };
                env.push(HashMap::new());
                if let Some(t) = var_ty {
                    env.last_mut().unwrap().insert(var.clone(), t);
                }
                let r = self.validate_stmts(body, env);
                env.pop();
                r
            }
            Stmt::Return(Some(e)) => self.validate_expr(e, env),
            Stmt::Return(None) | Stmt::Break(_) | Stmt::Continue(_) => Ok(()),
            Stmt::Block(stmts) => self.validate_block(stmts, env),
        }
    }

    pub(crate) fn validate_expr(
        &self,
        expr: &Expr,
        env: &mut Vec<HashMap<String, Type>>,
    ) -> Result<(), String> {
        match expr {
            Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Str(_) | Expr::Ident { .. } => {
                Ok(())
            }
            Expr::Array(elems) => {
                for e in elems {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::Tuple(elems) => {
                for e in elems {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::StructLit { fields, base, .. } => {
                for (_, e) in fields {
                    self.validate_expr(e, env)?;
                }
                if let Some(b) = base {
                    self.validate_expr(b, env)?;
                }
                Ok(())
            }
            Expr::EnumInit { args, .. } => {
                for e in args {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::MapNew { .. } => Ok(()),
            Expr::Try { expr, .. } => self.validate_expr(expr, env),
            Expr::Await { expr, line } => {
                self.validate_expr(expr, env)?;
                if let Some(ty) = self.infer_type(expr, env) {
                    if ty != Type::Int {
                        return Err(format!(
                            "{}: `await`/`pratiksha` expects an Int async task handle, found {}",
                            line,
                            type_name(&ty)
                        ));
                    }
                }
                Ok(())
            }
            Expr::Match {
                scrutinee,
                arms,
                line,
            } => {
                self.validate_expr(scrutinee, env)?;
                let scrut_ty = self.infer_type(scrutinee, env);
                if let Some(ty) = &scrut_ty {
                    check_match(self, ty, arms, *line)?;
                }
                let mut arm_result: Option<Type> = None;
                for arm in arms {
                    env.push(HashMap::new());
                    if let Some(ty) = &scrut_ty {
                        if let Ok(bindings) = pattern_bindings(self, ty, &arm.pattern) {
                            for (name, bty) in bindings {
                                env.last_mut().unwrap().insert(name, bty);
                            }
                        }
                    }
                    let mut checked = Ok(());
                    if let Some((g, gline)) = &arm.guard {
                        checked = self.validate_expr(g, env);
                        if checked.is_ok() {
                            if let Some(gt) = self.infer_type(g, env) {
                                if gt != Type::Bool {
                                    checked = Err(format!(
                                        "{}: `match` guard must be Bool, found {}",
                                        gline,
                                        type_name(&gt)
                                    ));
                                }
                            }
                        }
                    }
                    if checked.is_ok() {
                        checked = self.validate_expr(&arm.body, env);
                    }
                    if checked.is_ok() {
                        if let Some(bt) = self.infer_type(&arm.body, env) {
                            match &arm_result {
                                None => arm_result = Some(bt),
                                Some(prev) if *prev == bt => {}
                                Some(prev) => {
                                    checked = Err(format!(
                                        "`match` arms have different types: {} and {}",
                                        type_name(prev),
                                        type_name(&bt)
                                    ));
                                }
                            }
                        }
                    }
                    env.pop();
                    checked?;
                }
                Ok(())
            }
            Expr::Field { target, .. } => self.validate_expr(target, env),
            Expr::TupleIndex { target, .. } => self.validate_expr(target, env),
            Expr::Unary { expr, .. } => self.validate_expr(expr, env),
            Expr::Binary { lhs, rhs, .. } => {
                self.validate_expr(lhs, env)?;
                self.validate_expr(rhs, env)
            }
            Expr::Call { args, .. } => {
                for e in args {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::MethodCall { receiver, args, .. } => {
                self.validate_expr(receiver, env)?;
                for a in args {
                    self.validate_expr(a, env)?;
                }
                Ok(())
            }
            Expr::TraitCall { args, .. } => {
                for a in args {
                    self.validate_expr(a, env)?;
                }
                Ok(())
            }
            Expr::CallValue { callee, args, .. } => {
                self.validate_expr(callee, env)?;
                for e in args {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::Lambda { params, body, .. } => {
                let mut scope = HashMap::new();
                for p in params {
                    if let Some(t) = &p.ty {
                        scope.insert(p.name.clone(), t.clone());
                    }
                }
                env.push(scope);
                let r = self.validate_stmts(body, env);
                env.pop();
                r
            }
            Expr::Index { target, index, .. } => {
                self.validate_expr(target, env)?;
                self.validate_expr(index, env)
            }
            Expr::Slice {
                target, start, end, ..
            } => {
                self.validate_expr(target, env)?;
                if let Some(s) = start {
                    self.validate_expr(s, env)?;
                }
                if let Some(e) = end {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::Assign { value, .. } => self.validate_expr(value, env),
            Expr::FieldAssign { value, .. } => self.validate_expr(value, env),
            Expr::IndexAssign { index, value, .. } => {
                self.validate_expr(index, env)?;
                self.validate_expr(value, env)
            }
            Expr::If {
                cond,
                then_body,
                else_branch,
            } => {
                self.validate_expr(cond, env)?;
                self.validate_block(then_body, env)?;
                if let Some(e) = else_branch {
                    self.validate_expr(e, env)?;
                }
                Ok(())
            }
            Expr::Block(stmts) => self.validate_block(stmts, env),
        }
    }

    pub(crate) fn infer_type(&self, expr: &Expr, env: &[HashMap<String, Type>]) -> Option<Type> {
        match expr {
            Expr::Int(_) => Some(Type::Int),
            Expr::Float(_) => Some(Type::Float),
            Expr::Bool(_) => Some(Type::Bool),
            Expr::Str(_) => Some(Type::Str),
            Expr::Array(elems) => {
                let first = self.infer_type(elems.first()?, env)?;
                for e in elems.iter().skip(1) {
                    if self.infer_type(e, env)? != first {
                        return None;
                    }
                }
                Some(Type::Array(Box::new(first)))
            }
            Expr::Tuple(elems) => {
                let mut tys = Vec::with_capacity(elems.len());
                for e in elems {
                    tys.push(self.infer_type(e, env)?);
                }
                Some(Type::Tuple(tys))
            }
            Expr::StructLit {
                name, type_args, ..
            } => {
                if type_args.is_empty() {
                    Some(Type::Struct(name.clone()))
                } else {
                    Some(Type::Generic(name.clone(), type_args.clone()))
                }
            }
            Expr::EnumInit {
                enum_name,
                type_args,
                args,
                ..
            } => {
                if enum_name == "Option" || enum_name == "Result" {
                    if !type_args.is_empty() {
                        return match (enum_name.as_str(), type_args.as_slice()) {
                            ("Option", [t]) => Some(Type::Option(Box::new(t.clone()))),
                            ("Result", [ok, err]) => {
                                Some(Type::Result(Box::new(ok.clone()), Box::new(err.clone())))
                            }
                            _ => None,
                        };
                    }
                    if enum_name == "Option" && args.len() == 1 {
                        let t = self.infer_type(&args[0], env)?;
                        return Some(Type::Option(Box::new(t)));
                    }
                    return None;
                }
                if type_args.is_empty() {
                    Some(Type::Struct(enum_name.clone()))
                } else {
                    Some(Type::Generic(enum_name.clone(), type_args.clone()))
                }
            }
            Expr::MapNew { value_ty, .. } => value_ty.clone().map(|t| Type::Map(Box::new(t))),
            Expr::Await { .. } => Some(Type::Int),
            Expr::Try { expr, .. } => match self.infer_type(expr, env)? {
                Type::Option(inner) => Some(*inner),
                Type::Result(ok, _) => Some(*ok),
                _ => None,
            },
            Expr::Match { arms, .. } => {
                let mut result: Option<Type> = None;
                for arm in arms {
                    let t = self.infer_type(&arm.body, env)?;
                    match &result {
                        None => result = Some(t),
                        Some(prev) if *prev == t => {}
                        Some(_) => return None,
                    }
                }
                result
            }
            Expr::Field { target, field, .. } => {
                if let Expr::Ident { name, .. } = target.as_ref() {
                    if let Some(ed) = self.enums.get(name) {
                        if ed.variants.iter().any(|v| &v.name == field) {
                            return Some(Type::Struct(name.clone()));
                        }
                    }
                }
                match self.infer_type(target, env) {
                    Some(Type::Struct(sname)) => {
                        if let Some(sd) = self.structs.get(&sname) {
                            if let Some((_, fty)) = sd.fields.iter().find(|(n, _)| n == field) {
                                return Some(fty.clone());
                            }
                        }
                    }
                    Some(Type::Generic(sname, args)) => {
                        if let Some(sd) = self.structs.get(&sname) {
                            if let Some((_, fty)) = sd.fields.iter().find(|(n, _)| n == field) {
                                let map: HashMap<String, Type> = sd
                                    .type_params
                                    .iter()
                                    .cloned()
                                    .zip(args.iter().cloned())
                                    .collect();
                                return Some(subst_type(fty, &map));
                            }
                        }
                    }
                    _ => {}
                }
                None
            }
            Expr::TupleIndex { target, index, .. } => match self.infer_type(target, env)? {
                Type::Tuple(elems) => elems.get(*index).cloned(),
                _ => None,
            },
            Expr::Ident { name, .. } => {
                if let Some(t) = lookup_env_type(env, name) {
                    return Some(t);
                }
                if let Some(f) = self.fns.get(name.as_str()) {
                    if f.type_params.is_empty() {
                        let mut ps = Vec::with_capacity(f.params.len());
                        for p in &f.params {
                            ps.push(p.ty.clone()?);
                        }
                        return Some(Type::Func(
                            ps,
                            Box::new(f.ret.clone().unwrap_or(Type::Unit)),
                        ));
                    }
                }
                None
            }
            Expr::Unary { op, expr, .. } => match op {
                UnOp::Not => Some(Type::Bool),
                UnOp::Neg => self.infer_type(expr, env),
            },
            Expr::Binary { op, lhs, rhs, .. } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => Some(Type::Bool),
                _ => {
                    let l = self.infer_type(lhs, env)?;
                    let r = self.infer_type(rhs, env)?;
                    if l == r {
                        Some(l)
                    } else {
                        None
                    }
                }
            },
            Expr::Call {
                name,
                type_args,
                args,
                ..
            } => {
                if let Some(f) = self.fns.get(name.as_str()) {
                    if f.type_params.is_empty() {
                        return f.ret.clone();
                    }
                    let mut map = HashMap::new();
                    if !type_args.is_empty() {
                        if type_args.len() != f.type_params.len() {
                            return None;
                        }
                        for (tp, t) in f.type_params.iter().zip(type_args.iter()) {
                            map.insert(tp.clone(), t.clone());
                        }
                    }
                    for (p, a) in f.params.iter().zip(args.iter()) {
                        let pt = p.ty.as_ref()?;
                        let at = self.infer_type(a, env)?;
                        unify_type(pt, &at, &mut map).ok()?;
                    }
                    return f.ret.as_ref().map(|t| subst_type(t, &map));
                }
                if let Some(Type::Func(_, ret)) = lookup_env_type(env, name) {
                    return Some(*ret);
                }
                match builtins::canonical(name)? {
                    "map_get" | "map_remove" => {
                        let first = self.infer_type(args.first()?, env)?;
                        match first {
                            Type::Map(inner) => Some(Type::Option(inner)),
                            _ => None,
                        }
                    }
                    "map_values" => {
                        let first = self.infer_type(args.first()?, env)?;
                        match first {
                            Type::Map(inner) => Some(Type::Array(inner)),
                            _ => None,
                        }
                    }
                    "map_keys" => Some(Type::Array(Box::new(Type::Str))),
                    "map_has" => Some(Type::Bool),
                    "map_set" | "map_clear" => Some(Type::Unit),
                    "map" => {
                        let arr = self.infer_type(args.first()?, env)?;
                        let elem = match arr {
                            Type::Array(e) => *e,
                            _ => return None,
                        };
                        let fty = self.infer_type(args.get(1)?, env)?;
                        match fty {
                            Type::Func(ps, ret)
                                if ps.len() == 1 && ps[0] == elem && *ret != Type::Unit =>
                            {
                                Some(Type::Array(ret))
                            }
                            _ => None,
                        }
                    }
                    "filter" => {
                        let arr = self.infer_type(args.first()?, env)?;
                        let elem = match &arr {
                            Type::Array(e) => (**e).clone(),
                            _ => return None,
                        };
                        let fty = self.infer_type(args.get(1)?, env)?;
                        match fty {
                            Type::Func(ps, ret)
                                if ps.len() == 1 && ps[0] == elem && *ret == Type::Bool =>
                            {
                                Some(arr)
                            }
                            _ => None,
                        }
                    }
                    "reduce" => self.infer_type(args.get(1)?, env),
                    "sort_by" => {
                        let arr = self.infer_type(args.first()?, env)?;
                        let elem = match &arr {
                            Type::Array(e) => (**e).clone(),
                            _ => return None,
                        };
                        let fty = self.infer_type(args.get(1)?, env)?;
                        match fty {
                            Type::Func(ps, ret)
                                if ps.len() == 2
                                    && ps[0] == elem
                                    && ps[1] == elem
                                    && *ret == Type::Int =>
                            {
                                Some(arr)
                            }
                            _ => None,
                        }
                    }
                    "thread_spawn" | "thread_join" | "channel_new" | "mutex_new" | "atomic_new"
                    | "atomic_load" | "atomic_add" | "atomic_sub" | "atomic_exchange" => {
                        Some(Type::Int)
                    }
                    "channel_send" | "channel_close" | "mutex_lock" | "mutex_unlock"
                    | "atomic_store" | "term_leave_raw" | "term_write" | "gui_window_destroy" => {
                        Some(Type::Unit)
                    }
                    "channel_try_send"
                    | "channel_is_closed"
                    | "mutex_try_lock"
                    | "atomic_compare_exchange"
                    | "term_is_tty"
                    | "term_enter_raw"
                    | "task_cancel"
                    | "task_is_cancelled"
                    | "gui_window_set_title"
                    | "gui_request_redraw"
                    | "gui_clipboard_set"
                    | "gui_inject_event" => Some(Type::Bool),
                    "channel_recv" | "channel_try_recv" | "term_read_byte"
                    | "task_await_timeout" | "task_try_await" => {
                        Some(Type::Option(Box::new(Type::Int)))
                    }
                    "term_size" | "gui_window_size" => {
                        Some(Type::Tuple(vec![Type::Int, Type::Int]))
                    }
                    "gui_window_scale" => Some(Type::Float),
                    "gui_platform" | "gui_clipboard_get" => Some(Type::Str),
                    "gui_window_create" => {
                        Some(Type::Result(Box::new(Type::Int), Box::new(Type::Str)))
                    }
                    "gui_window_resize" | "gui_present" => {
                        Some(Type::Result(Box::new(Type::Bool), Box::new(Type::Str)))
                    }
                    "gui_poll_event" => Some(Type::Tuple(vec![
                        Type::Int,
                        Type::Int,
                        Type::Int,
                        Type::Int,
                        Type::Int,
                    ])),
                    _ => None,
                }
            }
            Expr::MethodCall { .. } | Expr::TraitCall { .. } => None,
            Expr::CallValue { callee, .. } => match self.infer_type(callee, env)? {
                Type::Func(_, ret) => Some(*ret),
                _ => None,
            },
            Expr::Lambda { params, ret, .. } => {
                let mut tys = Vec::with_capacity(params.len());
                for p in params {
                    tys.push(p.ty.clone()?);
                }
                Some(Type::Func(tys, Box::new(ret.clone().unwrap_or(Type::Unit))))
            }
            Expr::Index { target, .. } => match self.infer_type(target, env)? {
                Type::Array(inner) => Some(*inner),
                Type::Map(inner) => Some(Type::Option(inner)),
                Type::Str => Some(Type::Str),
                _ => None,
            },
            Expr::Slice { target, .. } => self.infer_type(target, env),
            Expr::Assign { .. } | Expr::FieldAssign { .. } | Expr::IndexAssign { .. } => {
                Some(Type::Unit)
            }
            Expr::If {
                then_body,
                else_branch,
                ..
            } => {
                let t = self.infer_block(then_body, env)?;
                let e = self.infer_type(else_branch.as_ref()?, env)?;
                if t == e {
                    Some(t)
                } else {
                    None
                }
            }
            Expr::Block(stmts) => self.infer_block(stmts, env),
        }
    }

    pub(crate) fn infer_block(
        &self,
        stmts: &[Stmt],
        env: &[HashMap<String, Type>],
    ) -> Option<Type> {
        match stmts.last()? {
            Stmt::Expr { expr, semi: false } => self.infer_type(expr, env),
            _ => None,
        }
    }
}

pub(crate) fn lookup_env_type(env: &[HashMap<String, Type>], name: &str) -> Option<Type> {
    for scope in env.iter().rev() {
        if let Some(t) = scope.get(name) {
            return Some(t.clone());
        }
    }
    None
}

/// Detect by-value recursive struct cycles, including generic structs such as
/// `struct Node<T> { next: Node<T> }`. Enums are heap-indirected and may recurse.
pub(crate) fn check_struct_cycles(
    structs: &HashMap<String, &StructDef>,
    enums: &HashMap<String, &EnumDef>,
    generic_structs: &HashMap<String, StructDef>,
    generic_enums: &HashMap<String, EnumDef>,
) -> Result<(), String> {
    pub(crate) fn walk(
        t: &Type,
        stack: &mut Vec<String>,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
        generic_structs: &HashMap<String, StructDef>,
        generic_enums: &HashMap<String, EnumDef>,
    ) -> Result<(), String> {
        match t {
            Type::Struct(n) => {
                if enums.contains_key(n) {
                    return Ok(());
                }
                if let Some(sd) = structs.get(n) {
                    let sd = *sd;
                    if stack.iter().any(|k| k == n) {
                        return Err(format!(
                            "recursive struct types are not supported (involving `{}`); use an enum for indirection",
                            strip_module_prefixes(n)
                        ));
                    }
                    stack.push(n.clone());
                    let fields = sd.fields.clone();
                    for (_, fty) in fields {
                        walk(&fty, stack, structs, enums, generic_structs, generic_enums)?;
                    }
                    stack.pop();
                }
                Ok(())
            }
            Type::Generic(base, args) => {
                if generic_enums.contains_key(base) {
                    return Ok(());
                }
                if let Some(tmpl) = generic_structs.get(base) {
                    if tmpl.type_params.len() != args.len() {
                        // Arity errors are reported by the backends / runtime.
                        return Ok(());
                    }
                    let key = mono_type_key(base, args);
                    if stack.iter().any(|k| k == &key) {
                        return Err(format!(
                            "recursive struct types are not supported (involving `{}`); use an enum for indirection",
                            display_source_name(base)
                        ));
                    }
                    let map: HashMap<String, Type> = tmpl
                        .type_params
                        .iter()
                        .cloned()
                        .zip(args.iter().cloned())
                        .collect();
                    stack.push(key);
                    let fields: Vec<Type> = tmpl
                        .fields
                        .iter()
                        .map(|(_, fty)| subst_type(fty, &map))
                        .collect();
                    for fty in fields {
                        walk(&fty, stack, structs, enums, generic_structs, generic_enums)?;
                    }
                    stack.pop();
                }
                Ok(())
            }
            Type::Array(inner) | Type::Option(inner) | Type::Map(inner) | Type::Iter(inner) => {
                walk(inner, stack, structs, enums, generic_structs, generic_enums)
            }
            Type::Result(a, b) => {
                walk(a, stack, structs, enums, generic_structs, generic_enums)?;
                walk(b, stack, structs, enums, generic_structs, generic_enums)
            }
            Type::Tuple(ts) => {
                for x in ts {
                    walk(x, stack, structs, enums, generic_structs, generic_enums)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    let mut stack = Vec::new();
    let mut names: Vec<&String> = structs.keys().collect();
    names.sort();
    for n in names {
        walk(
            &Type::Struct(n.clone()),
            &mut stack,
            structs,
            enums,
            generic_structs,
            generic_enums,
        )?;
    }
    let mut gnames: Vec<&String> = generic_structs.keys().collect();
    gnames.sort();
    for n in gnames {
        let arity = generic_structs[n].type_params.len();
        let args = vec![Type::Int; arity];
        walk(
            &Type::Generic(n.clone(), args),
            &mut stack,
            structs,
            enums,
            generic_structs,
            generic_enums,
        )?;
    }
    Ok(())
}

pub(crate) fn enum_names_all(
    enums: &HashMap<String, &EnumDef>,
    generic_enums: &HashMap<String, EnumDef>,
) -> Vec<String> {
    enums.keys().chain(generic_enums.keys()).cloned().collect()
}
