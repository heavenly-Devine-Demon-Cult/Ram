//! Tree-walking interpreter for RAM (`ram run`). Used for quick development
//! and testing. `ram build` instead compiles through C for native performance.
//!
//! The interpreter performs runtime checks that mirror the static rules of the
//! C backend: annotated types, function parameter/return types, immutable
//! bindings, assignment types and array element types. Programs that pass
//! `ram build` and `ram run` behave identically for all inputs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::*;
use crate::builtins;
use crate::match_check::{check_match, FieldKind, VariantShape};

/// Heap array value. Arrays are reference values: assigning or passing an array
/// shares the same underlying storage (like a handle), while the binding itself
/// is immutable unless declared `cara` / `let mut`.
#[derive(Debug, Clone)]
pub struct ArrVal {
    pub elem: Type,
    pub items: Vec<Value>,
}

/// String-keyed map value. Like arrays, maps are reference values; mutation
/// (`map_set`/`map_remove`/`map_clear`) is visible through every handle.
#[derive(Debug, Clone)]
pub struct MapVal {
    pub val: Type,
    pub entries: Vec<(String, Value)>,
}

/// Struct (record) value. Structs are value types: assigning or passing a
/// struct copies its fields (arrays stored inside still share their storage).
#[derive(Clone, Debug)]
pub struct StructVal {
    pub name: String,
    /// Type arguments for generic structs; empty for non-generic structs.
    pub type_args: Vec<Type>,
    pub fields: Vec<(String, Value)>,
}

/// Enum value: the enum type name, the variant name and the payload fields
/// (empty for a unit variant). Enum values are value types like structs.
#[derive(Clone, Debug)]
pub struct EnumVal {
    pub name: String,
    /// Type arguments for built-in `Option<T>`/`Result<T, E>` and user generic enums.
    pub type_args: Vec<Type>,
    pub variant: String,
    pub fields: Vec<Value>,
}

/// A first-class function value. Lambdas snapshot every visible local binding
/// at creation; named function references have no captures.
#[derive(Clone, Debug)]
pub struct ClosureVal {
    /// Parameters, return type, and body. For lambdas the name is `<lambda>`.
    pub func: FnDef,
    /// Captured bindings in snapshot order (immutable inside the closure).
    pub captures: Vec<(String, Value, Type)>,
}

#[derive(Clone, Debug)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
    Array(Rc<RefCell<ArrVal>>),
    /// String-keyed map value (reference value).
    Map(Rc<RefCell<MapVal>>),
    /// Tuple value. Tuples are immutable, so sharing the vector is not observable.
    Tuple(Vec<Value>),
    Struct(StructVal),
    Enum(EnumVal),
    Closure(Rc<ClosureVal>),
}

impl Value {
    fn display(&self) -> String {
        match self {
            Value::Int(i) => i.to_string(),
            Value::Float(f) => format!("{}", f),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.clone(),
            Value::Unit => "()".to_string(),
            Value::Array(a) => {
                let b = a.borrow();
                let parts: Vec<String> = b.items.iter().map(|v| v.display()).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Map(m) => {
                let b = m.borrow();
                let parts: Vec<String> = b
                    .entries
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v.display()))
                    .collect();
                format!("Map {{ {} }}", parts.join(", "))
            }
            Value::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(|v| v.display()).collect();
                if elems.len() == 1 {
                    format!("({},)", parts[0])
                } else {
                    format!("({})", parts.join(", "))
                }
            }
            Value::Struct(s) => {
                let parts: Vec<String> = s
                    .fields
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v.display()))
                    .collect();
                format!(
                    "{} {{ {} }}",
                    display_source_name(&s.name),
                    parts.join(", ")
                )
            }
            Value::Enum(e) => {
                let ename = display_source_name(&e.name);
                if e.fields.is_empty() {
                    format!("{}.{}", ename, e.variant)
                } else {
                    let parts: Vec<String> = e.fields.iter().map(|v| v.display()).collect();
                    format!("{}.{}({})", ename, e.variant, parts.join(", "))
                }
            }
            Value::Closure(_) => "<fn>".to_string(),
        }
    }

    fn type_of(&self) -> Type {
        match self {
            Value::Int(_) => Type::Int,
            Value::Float(_) => Type::Float,
            Value::Bool(_) => Type::Bool,
            Value::Str(_) => Type::Str,
            Value::Unit => Type::Unit,
            Value::Array(a) => Type::Array(Box::new(a.borrow().elem.clone())),
            Value::Map(m) => Type::Map(Box::new(m.borrow().val.clone())),
            Value::Tuple(elems) => Type::Tuple(elems.iter().map(|v| v.type_of()).collect()),
            Value::Struct(s) => {
                if s.type_args.is_empty() {
                    Type::Struct(s.name.clone())
                } else {
                    Type::Generic(s.name.clone(), s.type_args.clone())
                }
            }
            Value::Enum(e) => match (e.name.as_str(), e.type_args.as_slice()) {
                ("Option", [t]) => Type::Option(Box::new(t.clone())),
                ("Result", [ok, err]) => Type::Result(Box::new(ok.clone()), Box::new(err.clone())),
                _ if !e.type_args.is_empty() => Type::Generic(e.name.clone(), e.type_args.clone()),
                _ => Type::Struct(e.name.clone()),
            },
            Value::Closure(c) => {
                let params = c
                    .func
                    .params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(Type::Unit))
                    .collect();
                Type::Func(params, Box::new(c.func.ret.clone().unwrap_or(Type::Unit)))
            }
        }
    }

    fn ty_name(&self) -> String {
        type_name(&self.type_of())
    }
}

pub fn type_name(t: &Type) -> String {
    match t {
        Type::Int => "Int".to_string(),
        Type::Float => "Float".to_string(),
        Type::Bool => "Bool".to_string(),
        Type::Str => "Str".to_string(),
        Type::Unit => "Unit".to_string(),
        Type::Array(inner) => format!("[{}]", type_name(inner)),
        Type::Tuple(elems) => {
            let parts: Vec<String> = elems.iter().map(type_name).collect();
            if elems.len() == 1 {
                format!("({},)", parts[0])
            } else {
                format!("({})", parts.join(", "))
            }
        }
        Type::Struct(name) => strip_module_prefixes(name),
        Type::Generic(name, args) => format!(
            "{}<{}>",
            display_source_name(name),
            args.iter().map(type_name).collect::<Vec<_>>().join(", ")
        ),
        Type::Param(name) => name.clone(),
        Type::Option(inner) => format!("Option<{}>", type_name(inner)),
        Type::Result(ok, err) => format!("Result<{}, {}>", type_name(ok), type_name(err)),
        Type::Map(inner) => format!("Map<{}>", type_name(inner)),
        Type::Func(params, ret) => {
            let ps = params.iter().map(type_name).collect::<Vec<_>>().join(", ");
            if matches!(ret.as_ref(), Type::Unit) {
                format!("fn({})", ps)
            } else {
                format!("fn({}) -> {}", ps, type_name(ret))
            }
        }
    }
}

/// Index of `needle` in an array, or -1. Elements are compared structurally
/// the same way the native backend compares them (enums, structs and nested
/// arrays included).
fn array_search_index(
    arr: &Rc<RefCell<ArrVal>>,
    needle: &Value,
    line: usize,
    label: &str,
) -> Result<i64, EvalErr> {
    let b = arr.borrow();
    if needle.type_of() != b.elem {
        return err(format!(
            "{}: {} expects an element of type {} for this array, found {}",
            line,
            label,
            type_name(&b.elem),
            needle.ty_name()
        ));
    }
    Ok(match b.items.iter().position(|v| values_equal(v, needle)) {
        Some(i) => i as i64,
        None => -1,
    })
}

#[derive(Clone)]
struct Binding {
    value: Value,
    mutable: bool,
    ty: Type,
}

/// One lexical scope. Programs usually have only a handful of variables in a
/// scope, so a small vector beats a hash map and keeps lookup cache-friendly.
/// The most recent entry wins, which matches shadowing inside one scope.
#[derive(Default)]
struct Scope {
    vars: Vec<(String, Binding)>,
}

impl Scope {
    fn new() -> Self {
        Scope { vars: Vec::new() }
    }

    fn get(&self, name: &str) -> Option<&Binding> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, b)| b)
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut Binding> {
        self.vars
            .iter_mut()
            .rev()
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, b)| b)
    }

    fn contains_key(&self, name: &str) -> bool {
        self.vars.iter().any(|(n, _)| n.as_str() == name)
    }

    fn insert(&mut self, name: String, binding: Binding) {
        self.vars.push((name, binding));
    }
}

enum EvalErr {
    Error(String),
    Return(Value),
    Break(Option<String>),
    Continue(Option<String>),
}

/// A loop catches an unlabelled jump, or one naming that loop.
fn loop_jump_matches(jump: &Option<String>, loop_label: &Option<String>) -> bool {
    match jump {
        None => true,
        Some(name) => Some(name) == loop_label.as_ref(),
    }
}

fn loop_control_error(kind: &str, label: &Option<String>) -> String {
    match label {
        Some(name) => format!("`{}` target `{}` is not an enclosing loop", kind, name),
        None => format!("`{}` outside of a loop", kind),
    }
}

type EvalResult = Result<Value, EvalErr>;

fn err<T>(msg: impl Into<String>) -> Result<T, EvalErr> {
    Err(EvalErr::Error(msg.into()))
}

const MAX_DEPTH: usize = 1024;

pub struct Interp<'a> {
    fns: HashMap<&'a str, &'a FnDef>,
    structs: HashMap<String, Rc<StructDef>>,
    enums: HashMap<String, Rc<EnumDef>>,
    generic_structs: HashMap<String, StructDef>,
    generic_enums: HashMap<String, EnumDef>,
    mono_structs: RefCell<HashMap<String, Rc<StructDef>>>,
    mono_enums: RefCell<HashMap<String, Rc<EnumDef>>>,
    scopes: Vec<Scope>,
    depth: usize,
    /// Return types of active user-function calls, used for `?` and `return`.
    ret_stack: Vec<Type>,
    /// Command-line arguments after the program name (`args()` / `yukti()`).
    cli_args: Vec<String>,
}

/// Validates struct declarations: unique/known field names, no Unit fields,
/// and no recursive by-value struct cycles (the C backend cannot represent
/// those, so both modes reject them).
fn validate_structs(
    structs: &HashMap<String, &StructDef>,
    enums: &HashMap<String, &EnumDef>,
) -> Result<(), String> {
    fn collect_deps(t: &Type, enums: &HashMap<String, &EnumDef>, out: &mut Vec<String>) {
        match t {
            Type::Struct(n) if !enums.contains_key(n) => out.push(n.clone()),
            Type::Array(inner) | Type::Option(inner) | Type::Map(inner) => {
                collect_deps(inner, enums, out)
            }
            Type::Result(ok, err) => {
                collect_deps(ok, enums, out);
                collect_deps(err, enums, out);
            }
            Type::Tuple(elems) => {
                for inner in elems {
                    collect_deps(inner, enums, out);
                }
            }
            Type::Generic(_, args) => {
                for inner in args {
                    collect_deps(inner, enums, out);
                }
            }
            // A function value is a pointer behind a closure; it does not make
            // the enclosing struct recursive by value.
            Type::Func(_, _) => {}
            _ => {}
        }
    }
    fn has_unit(t: &Type) -> bool {
        match t {
            Type::Unit => true,
            Type::Array(i) | Type::Option(i) | Type::Map(i) => has_unit(i),
            Type::Result(a, b) => has_unit(a) || has_unit(b),
            Type::Tuple(elems) => elems.iter().any(has_unit),
            Type::Generic(_, args) => args.iter().any(has_unit),
            Type::Func(_, _) => false,
            _ => false,
        }
    }
    fn check_func_names(
        t: &Type,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
    ) -> Result<(), String> {
        match t {
            Type::Int | Type::Float | Type::Bool | Type::Str | Type::Unit => Ok(()),
            Type::Array(i) | Type::Option(i) | Type::Map(i) => check_func_names(i, structs, enums),
            Type::Result(a, b) => {
                check_func_names(a, structs, enums)?;
                check_func_names(b, structs, enums)
            }
            Type::Tuple(es) => {
                for e in es {
                    check_func_names(e, structs, enums)?;
                }
                Ok(())
            }
            Type::Struct(n) => {
                if structs.contains_key(n) || enums.contains_key(n) {
                    Ok(())
                } else {
                    Err(format!("unknown type `{}` in function type", n))
                }
            }
            Type::Generic(_, args) => {
                for a in args {
                    check_func_names(a, structs, enums)?;
                }
                Ok(())
            }
            Type::Func(ps, ret) => {
                for p in ps {
                    if matches!(p, Type::Unit) {
                        return Err("function parameter cannot have type Unit".to_string());
                    }
                    check_func_names(p, structs, enums)?;
                }
                if !matches!(ret.as_ref(), Type::Unit) {
                    check_func_names(ret, structs, enums)?;
                }
                Ok(())
            }
            Type::Param(_) => Ok(()),
        }
    }
    fn visit(
        name: &str,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
        state: &mut HashMap<String, u8>,
    ) -> Result<(), String> {
        match state.get(name).copied().unwrap_or(0) {
            1 => {
                return Err(format!(
                    "recursive struct types are not supported (involving `{}`)",
                    name
                ))
            }
            2 => return Ok(()),
            _ => {}
        }
        state.insert(name.to_string(), 1);
        let sd = structs[name];
        for (_, t) in &sd.fields {
            let mut ds = Vec::new();
            collect_deps(t, enums, &mut ds);
            for d in ds {
                if !structs.contains_key(&d) {
                    return Err(format!(
                        "{}: struct `{}` has a field of unknown struct type `{}`",
                        sd.line, sd.name, d
                    ));
                }
                visit(&d, structs, enums, state)?;
            }
        }
        state.insert(name.to_string(), 2);
        Ok(())
    }
    let mut state: HashMap<String, u8> = HashMap::new();
    for sd in structs.values() {
        if sd.fields.is_empty() {
            return Err(format!(
                "{}: struct `{}` must have at least one field",
                sd.line, sd.name
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for (fname, fty) in &sd.fields {
            if !seen.insert(fname.as_str()) {
                return Err(format!(
                    "{}: duplicate field `{}` in struct `{}`",
                    sd.line, fname, sd.name
                ));
            }
            if has_unit(fty) {
                return Err(format!(
                    "{}: field `{}` of struct `{}` cannot have type Unit",
                    sd.line, fname, sd.name
                ));
            }
            if let Type::Func(ps, ret) = fty {
                for pt in ps {
                    if matches!(pt, Type::Unit) {
                        return Err(format!(
                            "{}: field `{}` of struct `{}`: function parameter cannot have type Unit",
                            sd.line, fname, sd.name
                        ));
                    }
                    check_func_names(pt, structs, enums).map_err(|e| {
                        format!(
                            "{}: field `{}` of struct `{}`: {}",
                            sd.line, fname, sd.name, e
                        )
                    })?;
                }
                if !matches!(ret.as_ref(), Type::Unit) {
                    check_func_names(ret, structs, enums).map_err(|e| {
                        format!(
                            "{}: field `{}` of struct `{}`: {}",
                            sd.line, fname, sd.name, e
                        )
                    })?;
                }
            }
        }
        visit(sd.name.as_str(), structs, enums, &mut state)?;
    }
    Ok(())
}

/// Validates enum declarations: at least one variant, unique variant names,
/// and scalar payload fields only (Int, Float, Bool, Str).
fn validate_enums(
    structs: &HashMap<String, &StructDef>,
    enums: &HashMap<String, &EnumDef>,
) -> Result<(), String> {
    fn check_type(
        t: &Type,
        structs: &HashMap<String, &StructDef>,
        enums: &HashMap<String, &EnumDef>,
    ) -> Result<(), String> {
        match t {
            Type::Int | Type::Float | Type::Bool | Type::Str => Ok(()),
            Type::Unit => Err("payload field cannot have type Unit".to_string()),
            Type::Param(p) => Err(format!("unknown type `{}`", p)),
            Type::Func(params, ret) => {
                for p in params {
                    if matches!(p, Type::Unit) {
                        return Err("function parameter cannot have type Unit".to_string());
                    }
                    check_type(p, structs, enums)?;
                }
                if !matches!(ret.as_ref(), Type::Unit) {
                    check_type(ret, structs, enums)?;
                }
                Ok(())
            }
            Type::Generic(_, args) => {
                for a in args {
                    check_type(a, structs, enums)?;
                }
                Ok(())
            }
            Type::Struct(n) => {
                if structs.contains_key(n) || enums.contains_key(n) {
                    Ok(())
                } else {
                    Err(format!("unknown type `{}`", n))
                }
            }
            Type::Array(inner) | Type::Option(inner) => {
                if matches!(inner.as_ref(), Type::Unit) {
                    return Err("Option/array payload cannot contain Unit".to_string());
                }
                check_type(inner, structs, enums)
            }
            Type::Result(a, b) => {
                if matches!(a.as_ref(), Type::Unit) || matches!(b.as_ref(), Type::Unit) {
                    return Err("Result payload types cannot be Unit".to_string());
                }
                check_type(a, structs, enums)?;
                check_type(b, structs, enums)
            }
            Type::Map(inner) => {
                if matches!(inner.as_ref(), Type::Unit) {
                    return Err("Map element type cannot be Unit".to_string());
                }
                check_type(inner, structs, enums)
            }
            Type::Tuple(elems) => {
                for e in elems {
                    if matches!(e, Type::Unit) {
                        return Err("tuple payload cannot contain Unit".to_string());
                    }
                    check_type(e, structs, enums)?;
                }
                Ok(())
            }
        }
    }
    let mut names: Vec<&EnumDef> = enums.values().copied().collect();
    names.sort_by(|a, b| a.name.cmp(&b.name));
    for ed in names {
        if ed.variants.is_empty() {
            return Err(format!(
                "{}: enum `{}` must have at least one variant",
                ed.line, ed.name
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for v in &ed.variants {
            if !seen.insert(v.name.as_str()) {
                return Err(format!(
                    "{}: duplicate variant `{}` in enum `{}`",
                    v.line, v.name, ed.name
                ));
            }
            for fty in &v.fields {
                check_type(fty, structs, enums).map_err(|e| {
                    format!(
                        "{}: enum `{}`, variant `{}`: {}",
                        v.line, ed.name, v.name, e
                    )
                })?;
            }
        }
    }
    Ok(())
}

/// Variant shapes for user enums and for built-in Option/Result instances.
fn enum_variants_for(
    enums: &HashMap<String, &EnumDef>,
    name: &str,
    args: &[Type],
) -> Option<Vec<(String, Vec<Type>)>> {
    match (name, args) {
        ("Option", [t]) => Some(vec![
            ("Some".to_string(), vec![t.clone()]),
            ("None".to_string(), vec![]),
        ]),
        ("Result", [ok, err]) => Some(vec![
            ("Ok".to_string(), vec![ok.clone()]),
            ("Err".to_string(), vec![err.clone()]),
        ]),
        _ => enums.get(name).map(|ed| {
            ed.variants
                .iter()
                .map(|v| (v.name.clone(), v.fields.clone()))
                .collect()
        }),
    }
}

fn synthetic_enum_def(name: &str, args: &[Type]) -> Option<EnumDef> {
    let vs = match (name, args) {
        ("Option", [t]) => vec![
            EnumVariant {
                name: "Some".into(),
                fields: vec![t.clone()],
                line: 0,
            },
            EnumVariant {
                name: "None".into(),
                fields: vec![],
                line: 0,
            },
        ],
        ("Result", [ok, err]) => vec![
            EnumVariant {
                name: "Ok".into(),
                fields: vec![ok.clone()],
                line: 0,
            },
            EnumVariant {
                name: "Err".into(),
                fields: vec![err.clone()],
                line: 0,
            },
        ],
        _ => return None,
    };
    Some(EnumDef {
        name: name.to_string(),
        is_pub: false,
        type_params: Vec::new(),
        variants: vs,
        line: 0,
    })
}

/// Validate a built-in enum variant and return its payload field types.
fn builtin_variant_fields(
    enum_name: &str,
    variant: &str,
    concrete: &[Type],
    arg_count: usize,
    line: usize,
) -> Result<Vec<Type>, String> {
    let (fields, good): (Vec<Type>, bool) = match (enum_name, variant, concrete) {
        ("Option", "Some", [t]) => (vec![t.clone()], true),
        ("Option", "None", [_]) => (vec![], true),
        ("Result", "Ok", [ok, _]) => (vec![ok.clone()], true),
        ("Result", "Err", [_, err]) => (vec![err.clone()], true),
        ("Option", _, _) => {
            return Err(format!(
                "{}: `Option` has no variant `{}` (expected `Some` or `None`)",
                line, variant
            ))
        }
        ("Result", _, _) => {
            return Err(format!(
                "{}: `Result` has no variant `{}` (expected `Ok` or `Err`)",
                line, variant
            ))
        }
        _ => (vec![], false),
    };
    if !good {
        return Err(format!("{}: invalid built-in enum type", line));
    }
    if fields.len() != arg_count {
        return Err(format!(
            "{}: variant `{}.{}` expects {} value(s), got {}",
            line,
            enum_name,
            variant,
            fields.len(),
            arg_count
        ));
    }
    Ok(fields)
}

/// Resolve the concrete type arguments and payload field types of a built-in
/// `Option` / `Result` constructor. `args` are already evaluated.
fn resolve_builtin_init(
    enum_name: &str,
    type_args: &[Type],
    variant: &str,
    args: &[Value],
    expected: Option<&Type>,
    line: usize,
) -> Result<(Vec<Type>, Vec<Type>), String> {
    match enum_name {
        "Option" => {
            let t = if let [t] = type_args {
                t.clone()
            } else if let Some(Type::Option(t)) = expected {
                (**t).clone()
            } else if variant == "Some" && args.len() == 1 {
                args[0].type_of()
            } else {
                return Err(format!(
                    "{}: cannot infer the type of `Option.{}`; write `Option<Int>.{}` (for example `Option<Int>.None`) or add a type annotation",
                    line, variant, variant
                ));
            };
            if matches!(t, Type::Unit) {
                return Err(format!("{}: Option<Unit> is not supported", line));
            }
            let fields = match variant {
                "Some" => vec![t.clone()],
                "None" => vec![],
                _ => {
                    return Err(format!(
                        "{}: `Option` has no variant `{}` (expected `Some` or `None`)",
                        line, variant
                    ))
                }
            };
            if args.len() != fields.len() {
                return Err(format!(
                    "{}: variant `Option.{}` expects {} value(s), got {}",
                    line,
                    variant,
                    fields.len(),
                    args.len()
                ));
            }
            Ok((vec![t], fields))
        }
        "Result" => {
            let (ok, err) = if let [ok, err] = type_args {
                (ok.clone(), err.clone())
            } else if let Some(Type::Result(ok, err)) = expected {
                ((**ok).clone(), (**err).clone())
            } else {
                return Err(format!(
                    "{}: cannot infer the type of `Result.{}`; write `Result<T, E>.{}` (for example `Result<Int, Str>.Ok(1)`) or add a type annotation",
                    line, variant, variant
                ));
            };
            let fields = match variant {
                "Ok" => vec![ok.clone()],
                "Err" => vec![err.clone()],
                _ => {
                    return Err(format!(
                        "{}: `Result` has no variant `{}` (expected `Ok` or `Err`)",
                        line, variant
                    ))
                }
            };
            if args.len() != fields.len() {
                return Err(format!(
                    "{}: variant `Result.{}` expects {} value(s), got {}",
                    line,
                    variant,
                    fields.len(),
                    args.len()
                ));
            }
            Ok((vec![ok, err], fields))
        }
        _ => unreachable!("not a built-in enum"),
    }
}

/// Walks the whole program (including functions that are never called) and
/// checks every `match` whose scrutinee type can be inferred. This makes the
/// interpreter reject non-exhaustive matches and unreachable arms up front,
/// matching the C backend's static checks.
struct MatchValidator<'p, 'm> {
    fns: &'m HashMap<&'p str, &'p FnDef>,
    structs: &'m HashMap<String, &'p StructDef>,
    enums: &'m HashMap<String, &'p EnumDef>,
    generic_enums: &'m HashMap<String, EnumDef>,
}

fn validate_matches<'p>(
    prog: &'p [Stmt],
    fns: &HashMap<&'p str, &'p FnDef>,
    structs: &HashMap<String, &'p StructDef>,
    enums: &HashMap<String, &'p EnumDef>,
    generic_enums: &HashMap<String, EnumDef>,
) -> Result<(), String> {
    let v = MatchValidator {
        fns,
        structs,
        enums,
        generic_enums,
    };
    v.validate_program(prog)
}

impl<'p, 'm> MatchValidator<'p, 'm> {
    fn validate_program(&self, prog: &'p [Stmt]) -> Result<(), String> {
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

    fn validate_fn(&self, f: &FnDef) -> Result<(), String> {
        let mut env: Vec<HashMap<String, Type>> = vec![HashMap::new()];
        for p in &f.params {
            if let Some(t) = &p.ty {
                env[0].insert(p.name.clone(), t.clone());
            }
        }
        self.validate_stmts(&f.body, &mut env)
    }

    fn validate_block(
        &self,
        stmts: &[Stmt],
        env: &mut Vec<HashMap<String, Type>>,
    ) -> Result<(), String> {
        env.push(HashMap::new());
        let r = self.validate_stmts(stmts, env);
        env.pop();
        r
    }

    fn validate_stmts(
        &self,
        stmts: &[Stmt],
        env: &mut Vec<HashMap<String, Type>>,
    ) -> Result<(), String> {
        for s in stmts {
            self.validate_stmt(s, env)?;
        }
        Ok(())
    }

    fn validate_stmt(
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
            Stmt::StructDef(_) | Stmt::EnumDef(_) | Stmt::Import { .. } => Ok(()),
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

    fn validate_expr(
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
            Expr::StructLit { fields, .. } => {
                for (_, e) in fields {
                    self.validate_expr(e, env)?;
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
            Expr::Match {
                scrutinee,
                arms,
                line,
            } => {
                self.validate_expr(scrutinee, env)?;
                let enum_info: Option<(String, Vec<Type>)> = match self.infer_type(scrutinee, env) {
                    Some(Type::Struct(n)) if self.enums.contains_key(&n) => Some((n, vec![])),
                    Some(Type::Generic(n, args)) => Some((n, args)),
                    Some(Type::Option(t)) => Some(("Option".to_string(), vec![*t])),
                    Some(Type::Result(ok, err)) => Some(("Result".to_string(), vec![*ok, *err])),
                    _ => None,
                };
                let mut variants: Vec<(String, Vec<Type>)> = Vec::new();
                if let Some((en, args)) = &enum_info {
                    let generic_variants = self.generic_enums.get(en).and_then(|ed| {
                        if ed.type_params.len() != args.len() {
                            return None;
                        }
                        let map: HashMap<String, Type> = ed
                            .type_params
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
                        Some(
                            ed.variants
                                .iter()
                                .map(|v| {
                                    (
                                        v.name.clone(),
                                        v.fields.iter().map(|t| subst_type(t, &map)).collect(),
                                    )
                                })
                                .collect::<Vec<_>>(),
                        )
                    });
                    let found = enum_variants_for(self.enums, en, args).or(generic_variants);
                    if let Some(vs) = found {
                        variants = vs;
                        let shapes: Vec<VariantShape<'_>> = variants
                            .iter()
                            .map(|(n, fs)| VariantShape {
                                name: n.as_str(),
                                fields: fs.iter().map(enum_field_kind).collect(),
                            })
                            .collect();
                        check_match(en, &shapes, arms, *line)?;
                    }
                }
                let mut arm_result: Option<Type> = None;
                for arm in arms {
                    env.push(HashMap::new());
                    if let (
                        Some(_),
                        Pattern::Variant {
                            variant, fields, ..
                        },
                    ) = (&enum_info, &arm.pattern)
                    {
                        if let Some((_, vfields)) = variants.iter().find(|(n, _)| n == variant) {
                            for (i, fp) in fields.iter().enumerate() {
                                if let (PayloadPattern::Binding(name), Some(fty)) =
                                    (fp, vfields.get(i))
                                {
                                    env.last_mut().unwrap().insert(name.clone(), fty.clone());
                                }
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
                self.validate_expr(start, env)?;
                self.validate_expr(end, env)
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

    fn infer_type(&self, expr: &Expr, env: &[HashMap<String, Type>]) -> Option<Type> {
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
                    _ => None,
                }
            }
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

    fn infer_block(&self, stmts: &[Stmt], env: &[HashMap<String, Type>]) -> Option<Type> {
        match stmts.last()? {
            Stmt::Expr { expr, semi: false } => self.infer_type(expr, env),
            _ => None,
        }
    }
}

fn lookup_env_type(env: &[HashMap<String, Type>], name: &str) -> Option<Type> {
    for scope in env.iter().rev() {
        if let Some(t) = scope.get(name) {
            return Some(t.clone());
        }
    }
    None
}

/// Detect by-value recursive struct cycles, including generic structs such as
/// `struct Node<T> { next: Node<T> }`. Enums are heap-indirected and may recurse.
fn check_struct_cycles(
    structs: &HashMap<String, &StructDef>,
    enums: &HashMap<String, &EnumDef>,
    generic_structs: &HashMap<String, StructDef>,
    generic_enums: &HashMap<String, EnumDef>,
) -> Result<(), String> {
    fn walk(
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
            Type::Array(inner) | Type::Option(inner) | Type::Map(inner) => {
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

fn enum_names_all(
    enums: &HashMap<String, &EnumDef>,
    generic_enums: &HashMap<String, EnumDef>,
) -> Vec<String> {
    enums.keys().chain(generic_enums.keys()).cloned().collect()
}

struct Analysis<'p> {
    fns: HashMap<&'p str, &'p FnDef>,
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

fn analyze<'p>(prog: &'p [Stmt]) -> Result<Analysis<'p>, String> {
    let mut fns: HashMap<&str, &FnDef> = HashMap::new();
    let mut structs: HashMap<String, &StructDef> = HashMap::new();
    let mut enums: HashMap<String, &EnumDef> = HashMap::new();
    let mut generic_structs: HashMap<String, StructDef> = HashMap::new();
    let mut generic_enums: HashMap<String, EnumDef> = HashMap::new();
    for s in prog {
        match s {
            Stmt::Fn(f) => {
                if fns.contains_key(f.name.as_str()) {
                    return Err(format!("{}: duplicate function `{}`", f.line, f.name));
                }
                fns.insert(f.name.as_str(), f);
            }
            Stmt::StructDef(sd) => {
                if sd.name == "Option" || sd.name == "Result" || sd.name == "Map" {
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
                if ed.name == "Option" || ed.name == "Result" || ed.name == "Map" {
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
    validate_matches(prog, &fns, &structs, &enums, &generic_enums)?;
    Ok(Analysis {
        fns,
        structs,
        enums,
        generic_structs,
        generic_enums,
    })
}

pub fn run(prog: &[Stmt], cli_args: &[String]) -> Result<(), String> {
    let info = analyze(prog)?;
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
    };
    for s in prog {
        if matches!(s, Stmt::Fn(_) | Stmt::StructDef(_) | Stmt::EnumDef(_)) {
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

fn pattern_collect_names(p: &BindingPattern, out: &mut Vec<String>) -> Result<(), String> {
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

fn validate_pattern_types(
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

fn mono_type_key(name: &str, args: &[Type]) -> String {
    format!(
        "{}<{}>",
        name,
        args.iter().map(|a| a.key()).collect::<Vec<_>>().join(", ")
    )
}

impl<'a> Interp<'a> {
    /// Look up a concrete struct or instantiate a generic struct template on
    /// demand. The cache is keyed by the canonical `Name<Args>` spelling.
    fn struct_for(&self, name: &str, args: &[Type]) -> Option<Rc<StructDef>> {
        if args.is_empty() {
            return self.structs.get(name).cloned();
        }
        let key = mono_type_key(name, args);
        if let Some(sd) = self.mono_structs.borrow().get(&key) {
            return Some(sd.clone());
        }
        let tmpl = self.generic_structs.get(name)?;
        if tmpl.type_params.len() != args.len() {
            return None;
        }
        let map: HashMap<String, Type> = tmpl
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        let fields = tmpl
            .fields
            .iter()
            .map(|(n, t)| (n.clone(), subst_type(t, &map)))
            .collect();
        let sd = Rc::new(StructDef {
            name: key.clone(),
            is_pub: false,
            type_params: Vec::new(),
            fields,
            line: tmpl.line,
        });
        self.mono_structs.borrow_mut().insert(key, sd.clone());
        Some(sd)
    }

    /// Look up a non-generic enum, a built-in Option/Result, or instantiate a
    /// generic user enum template on demand.
    fn enum_for(&self, name: &str, args: &[Type]) -> Option<Rc<EnumDef>> {
        if name == "Option" || name == "Result" {
            return synthetic_enum_def(name, args).map(Rc::new);
        }
        if args.is_empty() {
            return self.enums.get(name).cloned();
        }
        let key = mono_type_key(name, args);
        if let Some(ed) = self.mono_enums.borrow().get(&key) {
            return Some(ed.clone());
        }
        let tmpl = self.generic_enums.get(name)?;
        if tmpl.type_params.len() != args.len() {
            return None;
        }
        let map: HashMap<String, Type> = tmpl
            .type_params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        let variants = tmpl
            .variants
            .iter()
            .map(|v| EnumVariant {
                name: v.name.clone(),
                fields: v.fields.iter().map(|t| subst_type(t, &map)).collect(),
                line: v.line,
            })
            .collect();
        let ed = Rc::new(EnumDef {
            name: key.clone(),
            is_pub: false,
            type_params: Vec::new(),
            variants,
            line: tmpl.line,
        });
        self.mono_enums.borrow_mut().insert(key, ed.clone());
        Some(ed)
    }

    fn collect_pattern_bindings(
        &self,
        pattern: &BindingPattern,
        value: &Value,
        ty: &Type,
        out: &mut Vec<(String, Value, Type)>,
        line: usize,
    ) -> Result<(), EvalErr> {
        match pattern {
            BindingPattern::Name(n) => {
                if matches!(value, Value::Unit) {
                    return err(format!("{}: cannot bind `{}` to a Unit value", line, n));
                }
                out.push((n.clone(), value.clone(), ty.clone()));
                Ok(())
            }
            BindingPattern::Wildcard => Ok(()),
            BindingPattern::Tuple(ps) => {
                let vals = match value {
                    Value::Tuple(vs) => vs,
                    other => {
                        return err(format!(
                            "{}: tuple pattern cannot destructure {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let tys = match ty {
                    Type::Tuple(ts) => ts,
                    other => {
                        return err(format!(
                            "{}: tuple pattern cannot destructure {}",
                            line,
                            type_name(other)
                        ))
                    }
                };
                if vals.len() != ps.len() || tys.len() != ps.len() {
                    return err(format!(
                        "{}: tuple pattern has {} element(s), value has {}",
                        line,
                        ps.len(),
                        vals.len()
                    ));
                }
                for (i, p) in ps.iter().enumerate() {
                    self.collect_pattern_bindings(p, &vals[i], &tys[i], out, line)?;
                }
                Ok(())
            }
            BindingPattern::Struct { name, fields, .. } => {
                let sv = match value {
                    Value::Struct(s) if &s.name == name => s,
                    other => {
                        return err(format!(
                            "{}: struct pattern `{}` cannot destructure {}",
                            line,
                            display_source_name(name),
                            other.ty_name()
                        ))
                    }
                };
                let sd = match self.struct_for(&sv.name, &sv.type_args) {
                    Some(sd) => sd,
                    None => {
                        return err(format!(
                            "{}: unknown struct `{}`",
                            line,
                            display_source_name(name)
                        ))
                    }
                };
                for (fname, p) in fields {
                    let fv = match sv.fields.iter().find(|(n, _)| n == fname) {
                        Some((_, v)) => v,
                        None => {
                            return err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line,
                                display_source_name(name),
                                fname
                            ))
                        }
                    };
                    let fty = sd
                        .fields
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| t.clone())
                        .unwrap();
                    self.collect_pattern_bindings(p, fv, &fty, out, line)?;
                }
                Ok(())
            }
        }
    }

    fn lookup_opt(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    fn lookup(&self, name: &str, line: usize) -> Result<Binding, EvalErr> {
        match self.lookup_opt(name) {
            Some(v) => Ok(v),
            None => err(format!("{}: undefined variable `{}`", line, name)),
        }
    }

    /// Snapshot every visible local binding, innermost first. Extra captures
    /// are harmless; the closure body only reads names it actually mentions.
    fn capture_visible(&self) -> Vec<(String, Value, Type)> {
        let mut seen = std::collections::HashSet::new();
        let mut caps = Vec::new();
        for scope in self.scopes.iter().rev() {
            for (name, b) in scope.vars.iter().rev() {
                if seen.insert(name.clone()) {
                    caps.push((name.clone(), b.value.clone(), b.ty.clone()));
                }
            }
        }
        caps
    }

    fn named_function_value(&self, f: &FnDef, line: usize) -> EvalResult {
        if !f.type_params.is_empty() {
            return err(format!(
                "{}: generic function `{}` cannot be used as a value; wrap it in a lambda or call it with explicit type arguments",
                line,
                display_source_name(&f.name)
            ));
        }
        let mut params = Vec::with_capacity(f.params.len());
        for p in &f.params {
            let ty = match &p.ty {
                Some(t) => t.clone(),
                None => {
                    return err(format!(
                        "{}: function `{}` parameter `{}` needs a type annotation to be used as a function value",
                        line,
                        display_source_name(&f.name),
                        p.name
                    ))
                }
            };
            params.push(Param {
                name: p.name.clone(),
                ty: Some(ty),
            });
        }
        let ret = f.ret.clone().unwrap_or(Type::Unit);
        let func = FnDef {
            name: f.name.clone(),
            is_pub: false,
            type_params: Vec::new(),
            params,
            ret: Some(ret),
            body: f.body.clone(),
            line: f.line,
        };
        Ok(Value::Closure(Rc::new(ClosureVal {
            func,
            captures: Vec::new(),
        })))
    }

    fn call_closure(
        &mut self,
        closure: Rc<ClosureVal>,
        args: Vec<Value>,
        line: usize,
    ) -> EvalResult {
        let name = if closure.func.name == "<lambda>" {
            "function value".to_string()
        } else {
            format!("function `{}`", display_source_name(&closure.func.name))
        };
        if args.len() != closure.func.params.len() {
            return err(format!(
                "{}: {} expects {} argument(s), got {}",
                line,
                name,
                closure.func.params.len(),
                args.len()
            ));
        }
        let captures = closure.captures.clone();
        let func = closure.func.clone();
        self.invoke_fn_with_captures(&func, &name, args, &captures, line)
    }

    fn expect_callback(
        &self,
        value: &Value,
        expected: &Type,
        label: &str,
        line: usize,
    ) -> Result<Rc<ClosureVal>, EvalErr> {
        match value {
            Value::Closure(c) => {
                let got = value.type_of();
                if &got != expected {
                    return err(format!(
                        "{}: `{}` expects a callback of type {}, found {}",
                        line,
                        label,
                        type_name(expected),
                        type_name(&got)
                    ));
                }
                Ok(c.clone())
            }
            other => err(format!(
                "{}: `{}` expects a function value, found {}",
                line,
                label,
                other.ty_name()
            )),
        }
    }

    fn declare(
        &mut self,
        name: String,
        value: Value,
        mutable: bool,
        ty: Type,
        line: usize,
    ) -> Result<(), EvalErr> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(&name) {
            return err(format!(
                "{}: variable `{}` is already defined in this scope",
                line, name
            ));
        }
        scope.insert(name, Binding { value, mutable, ty });
        Ok(())
    }

    fn assign(&mut self, name: &str, value: Value, line: usize) -> Result<(), EvalErr> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(b) = scope.get_mut(name) {
                if !b.mutable {
                    return err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line, name
                    ));
                }
                let vty = value.type_of();
                if vty != b.ty {
                    return err(format!(
                        "{}: cannot assign {} to variable `{}` of type {}",
                        line,
                        type_name(&vty),
                        name,
                        type_name(&b.ty)
                    ));
                }
                b.value = value;
                return Ok(());
            }
        }
        err(format!("{}: undefined variable `{}`", line, name))
    }

    // Executes a statement discarding any value.
    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<(), EvalErr> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line,
            } => {
                // Empty array literal takes its element type from the annotation.
                let v = if let Expr::Array(elems) = value {
                    if elems.is_empty() {
                        match ty {
                            Some(Type::Array(inner)) => {
                                Value::Array(Rc::new(RefCell::new(ArrVal {
                                    elem: inner.as_ref().clone(),
                                    items: Vec::new(),
                                })))
                            }
                            _ => {
                                return err(format!(
                                    "{}: empty array literal needs a type annotation, e.g. `[Int]`",
                                    line
                                ))
                            }
                        }
                    } else {
                        self.eval_expected(value, ty.as_ref())?
                    }
                } else {
                    self.eval_expected(value, ty.as_ref())?
                };
                if matches!(v, Value::Unit) {
                    return err(format!("{}: cannot bind `{}` to a Unit value", line, name));
                }
                let inferred = v.type_of();
                if let Some(t) = ty {
                    if inferred != *t {
                        return err(format!(
                            "{}: `{}` is annotated as {} but the value has type {}",
                            line,
                            name,
                            type_name(t),
                            v.ty_name()
                        ));
                    }
                }
                let bind_ty = ty.clone().unwrap_or(inferred);
                self.declare(name.clone(), v, *mutable, bind_ty, *line)
            }
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line,
            } => {
                let v = self.eval_expected(value, ty.as_ref())?;
                let inferred = v.type_of();
                if let Some(t) = ty {
                    if inferred != *t {
                        return err(format!(
                            "{}: pattern is annotated as {} but the value has type {}",
                            line,
                            type_name(t),
                            v.ty_name()
                        ));
                    }
                }
                let bind_ty = ty.clone().unwrap_or(inferred);
                let mut bindings = Vec::new();
                self.collect_pattern_bindings(pattern, &v, &bind_ty, &mut bindings, *line)?;
                for (name, val, bt) in bindings {
                    self.declare(name, val, *mutable, bt, *line)?;
                }
                Ok(())
            }
            Stmt::Fn(_) => Ok(()), // hoisted already
            Stmt::Import { line, .. } => err(format!(
                "{}: import is only allowed at the top level",
                line
            )),
            Stmt::Use { line, .. } => err(format!(
                "{}: `use`/`upayoga` is only allowed at the top level",
                line
            )),
            Stmt::StructDef(sd) => err(format!(
                "{}: nested struct definition `{}` is not supported (define structs at the top level)",
                sd.line, sd.name
            )),
            Stmt::EnumDef(ed) => err(format!(
                "{}: nested enum definition `{}` is not supported (define enums at the top level)",
                ed.line, ed.name
            )),
            Stmt::Expr { expr, .. } => {
                self.eval(expr)?;
                Ok(())
            }
            Stmt::Block(stmts) => {
                self.exec_block(stmts, true)?;
                Ok(())
            }
            Stmt::While {
                label,
                cond,
                body,
                line,
            } => {
                loop {
                    let c = self.eval(cond)?;
                    match c {
                        Value::Bool(true) => {}
                        Value::Bool(false) => break,
                        other => {
                            return err(format!(
                                "{}: `while` condition must be Bool, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    }
                    match self.exec_block(body, true) {
                        Ok(_) => {}
                        Err(EvalErr::Break(lbl)) => {
                            if loop_jump_matches(&lbl, label) {
                                break;
                            }
                            return Err(EvalErr::Break(lbl));
                        }
                        Err(EvalErr::Continue(lbl)) => {
                            if loop_jump_matches(&lbl, label) {
                                continue;
                            }
                            return Err(EvalErr::Continue(lbl));
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(())
            }
            Stmt::For {
                label,
                var,
                iter,
                body,
                line,
            } => {
                match iter {
                    ForIter::Range { start, end } => {
                        let s = self.eval(start)?;
                        let e = self.eval(end)?;
                        let (s, e) = match (s, e) {
                            (Value::Int(a), Value::Int(b)) => (a, b),
                            (a, b) => {
                                return err(format!(
                                    "{}: `for` range bounds must be Int, found {} and {}",
                                    line,
                                    a.ty_name(),
                                    b.ty_name()
                                ))
                            }
                        };
                        let mut i = s;
                        while i < e {
                            let mut scope = Scope::new();
                            scope.insert(
                                var.clone(),
                                Binding {
                                    value: Value::Int(i),
                                    mutable: false,
                                    ty: Type::Int,
                                },
                            );
                            self.scopes.push(scope);
                            let r = self.exec_block(body, false);
                            self.scopes.pop();
                            match r {
                                Ok(_) => {}
                                Err(EvalErr::Break(lbl)) => {
                                    if loop_jump_matches(&lbl, label) {
                                        break;
                                    }
                                    return Err(EvalErr::Break(lbl));
                                }
                                Err(EvalErr::Continue(lbl)) => {
                                    if !loop_jump_matches(&lbl, label) {
                                        return Err(EvalErr::Continue(lbl));
                                    }
                                }
                                Err(e) => return Err(e),
                            }
                            match i.checked_add(1) {
                                Some(n) => i = n,
                                None => break,
                            }
                        }
                        Ok(())
                    }
                    ForIter::Array(iter_expr) => {
                        let iterable = self.eval(iter_expr)?;
                        match iterable {
                            Value::Array(arr) => {
                                let elem_ty = { arr.borrow().elem.clone() };
                                let mut idx: usize = 0;
                                loop {
                                    // Re-read the length every iteration (live semantics,
                                    // identical to the native backend's loop condition).
                                    let item = {
                                        let b = arr.borrow();
                                        if idx >= b.items.len() {
                                            break;
                                        }
                                        b.items[idx].clone()
                                    };
                                    let mut scope = Scope::new();
                                    scope.insert(
                                        var.clone(),
                                        Binding {
                                            value: item,
                                            mutable: false,
                                            ty: elem_ty.clone(),
                                        },
                                    );
                                    self.scopes.push(scope);
                                    let r = self.exec_block(body, false);
                                    self.scopes.pop();
                                    match r {
                                        Ok(_) => {}
                                        Err(EvalErr::Break(lbl)) => {
                                            if loop_jump_matches(&lbl, label) {
                                                break;
                                            }
                                            return Err(EvalErr::Break(lbl));
                                        }
                                        Err(EvalErr::Continue(lbl)) => {
                                            if !loop_jump_matches(&lbl, label) {
                                                return Err(EvalErr::Continue(lbl));
                                            }
                                        }
                                        Err(e) => return Err(e),
                                    }
                                    idx += 1;
                                }
                                Ok(())
                            }
                            Value::Map(map) => {
                                let mut idx: usize = 0;
                                loop {
                                    let key = {
                                        let b = map.borrow();
                                        match b.entries.get(idx) {
                                            Some((k, _)) => k.clone(),
                                            None => break,
                                        }
                                    };
                                    let mut scope = Scope::new();
                                    scope.insert(
                                        var.clone(),
                                        Binding {
                                            value: Value::Str(key),
                                            mutable: false,
                                            ty: Type::Str,
                                        },
                                    );
                                    self.scopes.push(scope);
                                    let r = self.exec_block(body, false);
                                    self.scopes.pop();
                                    match r {
                                        Ok(_) => {}
                                        Err(EvalErr::Break(lbl)) => {
                                            if loop_jump_matches(&lbl, label) {
                                                break;
                                            }
                                            return Err(EvalErr::Break(lbl));
                                        }
                                        Err(EvalErr::Continue(lbl)) => {
                                            if !loop_jump_matches(&lbl, label) {
                                                return Err(EvalErr::Continue(lbl));
                                            }
                                        }
                                        Err(e) => return Err(e),
                                    }
                                    idx += 1;
                                }
                                Ok(())
                            }
                            Value::Str(s) => {
                                for ch in s.chars() {
                                    let mut scope = Scope::new();
                                    scope.insert(
                                        var.clone(),
                                        Binding {
                                            value: Value::Str(ch.to_string()),
                                            mutable: false,
                                            ty: Type::Str,
                                        },
                                    );
                                    self.scopes.push(scope);
                                    let r = self.exec_block(body, false);
                                    self.scopes.pop();
                                    match r {
                                        Ok(_) => {}
                                        Err(EvalErr::Break(lbl)) => {
                                            if loop_jump_matches(&lbl, label) {
                                                break;
                                            }
                                            return Err(EvalErr::Break(lbl));
                                        }
                                        Err(EvalErr::Continue(lbl)) => {
                                            if !loop_jump_matches(&lbl, label) {
                                                return Err(EvalErr::Continue(lbl));
                                            }
                                        }
                                        Err(e) => return Err(e),
                                    }
                                }
                                Ok(())
                            }
                            other => err(format!(
                                "{}: `for`/`prati` expects an array, a string, a Map or a range, found {}",
                                line,
                                other.ty_name()
                            )),
                        }
                    }
                }
            }
            Stmt::Return(opt) => {
                let expected = self.ret_stack.last().cloned();
                let v = match opt {
                    Some(e) => self.eval_expected(e, expected.as_ref())?,
                    None => Value::Unit,
                };
                Err(EvalErr::Return(v))
            }
            Stmt::Break(label) => Err(EvalErr::Break(label.clone())),
            Stmt::Continue(label) => Err(EvalErr::Continue(label.clone())),
        }
    }

    /// Executes a block. Returns the value of its tail expression (or Unit).
    fn exec_block(&mut self, stmts: &[Stmt], new_scope: bool) -> EvalResult {
        self.exec_block_expected(stmts, new_scope, None)
    }

    fn exec_block_expected(
        &mut self,
        stmts: &[Stmt],
        new_scope: bool,
        expected: Option<&Type>,
    ) -> EvalResult {
        if new_scope {
            self.scopes.push(Scope::new());
        }
        let n = stmts.len();
        let mut result = Value::Unit;
        let mut outcome: Result<(), EvalErr> = Ok(());
        for (i, stmt) in stmts.iter().enumerate() {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = stmt {
                    match self.eval_expected(expr, expected) {
                        Ok(v) => result = v,
                        Err(e) => outcome = Err(e),
                    }
                    break;
                }
            }
            if let Err(e) = self.exec_stmt(stmt) {
                outcome = Err(e);
                break;
            }
        }
        if new_scope {
            self.scopes.pop();
        }
        outcome?;
        Ok(result)
    }

    fn eval(&mut self, expr: &Expr) -> EvalResult {
        self.eval_expected(expr, None)
    }

    fn eval_expected(&mut self, expr: &Expr, expected: Option<&Type>) -> EvalResult {
        match expr {
            Expr::Int(v) => Ok(Value::Int(*v)),
            Expr::Float(v) => Ok(Value::Float(*v)),
            Expr::Bool(v) => Ok(Value::Bool(*v)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Array(elems) => {
                if elems.is_empty() {
                    return err("empty array literal needs a type annotation, e.g. `[Int]`");
                }
                let mut vals = Vec::with_capacity(elems.len());
                let mut elem: Option<Type> = match expected {
                    Some(Type::Array(inner)) => Some(inner.as_ref().clone()),
                    _ => None,
                };
                for e in elems {
                    let v = self.eval_expected(e, elem.as_ref())?;
                    let t = v.type_of();
                    match &elem {
                        None => {
                            if t == Type::Unit {
                                return err("array elements cannot be Unit");
                            }
                            elem = Some(t);
                        }
                        Some(et) => {
                            if *et != t {
                                return err(format!(
                                    "array elements must all have the same type: expected {}, found {}",
                                    type_name(et),
                                    type_name(&t)
                                ));
                            }
                        }
                    }
                    vals.push(v);
                }
                Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                    elem: elem.unwrap(),
                    items: vals,
                }))))
            }
            Expr::Tuple(elems) => {
                let expected_elems: Option<Vec<Type>> = match expected {
                    Some(Type::Tuple(ts)) if ts.len() == elems.len() => Some(ts.clone()),
                    _ => None,
                };
                let mut vals = Vec::with_capacity(elems.len());
                for (i, e) in elems.iter().enumerate() {
                    let v =
                        self.eval_expected(e, expected_elems.as_ref().and_then(|ts| ts.get(i)))?;
                    if matches!(v, Value::Unit) {
                        return err("tuple elements cannot be Unit");
                    }
                    vals.push(v);
                }
                Ok(Value::Tuple(vals))
            }
            Expr::StructLit {
                name,
                type_args,
                fields,
                line,
            } => {
                let concrete_args: Vec<Type> = if self.generic_structs.contains_key(name.as_str()) {
                    if !type_args.is_empty() {
                        type_args.clone()
                    } else if let Some(Type::Generic(base, args)) = expected {
                        if base == name {
                            args.clone()
                        } else {
                            return err(format!(
                                "{}: struct `{}` cannot be used where {} is expected",
                                line,
                                display_source_name(name),
                                type_name(expected.unwrap())
                            ));
                        }
                    } else {
                        return err(format!(
                            "{}: cannot infer type arguments for struct `{}`; write `{}<...> {{ ... }}` or add a type annotation",
                            line,
                            display_source_name(name),
                            display_source_name(name)
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return err(format!(
                            "{}: struct `{}` does not take type arguments",
                            line,
                            display_source_name(name)
                        ));
                    }
                    Vec::new()
                };
                let sd = match self.struct_for(name, &concrete_args) {
                    Some(s) => s,
                    None => {
                        return err(format!(
                            "{}: unknown struct `{}` (or wrong number of type arguments)",
                            line,
                            display_source_name(name)
                        ))
                    }
                };
                // Check the supplied field names before evaluating values.
                let mut seen: Vec<&str> = Vec::new();
                for (fname, _) in fields {
                    if !sd.fields.iter().any(|(d, _)| d == fname) {
                        return err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, name, fname
                        ));
                    }
                    if seen.contains(&fname.as_str()) {
                        return err(format!(
                            "{}: field `{}` given more than once in `{}` literal",
                            line, fname, name
                        ));
                    }
                    seen.push(fname.as_str());
                }
                for (dname, _) in &sd.fields {
                    if !seen.contains(&dname.as_str()) {
                        return err(format!(
                            "{}: missing field `{}` in `{}` literal",
                            line, dname, name
                        ));
                    }
                }
                // Evaluate values in source order, using each declared field
                // type as the expected type for `Option.None` / `Result.Ok`.
                let mut given: Vec<(String, Value)> = Vec::new();
                for (fname, fexpr) in fields {
                    let expected_fty = sd.fields.iter().find(|(n, _)| n == fname).map(|(_, t)| t);
                    let v = self.eval_expected(fexpr, expected_fty)?;
                    given.push((fname.clone(), v));
                }
                // Store in definition order and check field types.
                let mut out_fields = Vec::new();
                for (dname, dty) in &sd.fields {
                    let v = given
                        .iter()
                        .find(|(n, _)| n == dname)
                        .map(|(_, v)| v.clone())
                        .unwrap();
                    let vt = v.type_of();
                    if vt != *dty {
                        return err(format!(
                            "{}: field `{}` of struct `{}` expects {}, found {}",
                            line,
                            dname,
                            name,
                            type_name(dty),
                            type_name(&vt)
                        ));
                    }
                    out_fields.push((dname.clone(), v));
                }
                Ok(Value::Struct(StructVal {
                    name: name.clone(),
                    type_args: concrete_args,
                    fields: out_fields,
                }))
            }
            Expr::EnumInit {
                enum_name,
                type_args,
                variant,
                args,
                line,
            } => {
                if enum_name == "Option" || enum_name == "Result" {
                    // Resolve concrete type arguments from explicit syntax or
                    // the expected type before evaluating payloads, so nested
                    // `Option.None` values inherit the right type.
                    let known: Option<Vec<Type>> = if !type_args.is_empty() {
                        Some(type_args.clone())
                    } else {
                        match (enum_name.as_str(), expected) {
                            ("Option", Some(Type::Option(t))) => Some(vec![(**t).clone()]),
                            ("Result", Some(Type::Result(ok, err))) => {
                                Some(vec![(**ok).clone(), (**err).clone()])
                            }
                            _ => None,
                        }
                    };
                    let (concrete_args, fields, vals) = if let Some(concrete) = known {
                        let fields = builtin_variant_fields(
                            enum_name,
                            variant,
                            &concrete,
                            args.len(),
                            *line,
                        )
                        .map_err(EvalErr::Error)?;
                        let mut vals = Vec::with_capacity(args.len());
                        for (a, ft) in args.iter().zip(fields.iter()) {
                            vals.push(self.eval_expected(a, Some(ft))?);
                        }
                        (concrete, fields, vals)
                    } else if enum_name == "Option" && variant == "Some" && args.len() == 1 {
                        let v = self.eval(&args[0])?;
                        let t = v.type_of();
                        if t == Type::Unit {
                            return err(format!(
                                "{}: value for `Option.Some` cannot be Unit",
                                line
                            ));
                        }
                        (vec![t.clone()], vec![t], vec![v])
                    } else {
                        if enum_name == "Option" {
                            return err(format!(
                                "{}: cannot infer the type of `Option.{}`; write `Option<Int>.{}` (for example `Option<Int>.None`) or add a type annotation",
                                line, variant, variant
                            ));
                        }
                        return err(format!(
                            "{}: cannot infer the type of `Result.{}`; write `Result<T, E>.{}` (for example `Result<Int, Str>.Ok(1)`) or add a type annotation",
                            line, variant, variant
                        ));
                    };
                    for (i, (v, ft)) in vals.iter().zip(fields.iter()).enumerate() {
                        let vt = v.type_of();
                        if vt != *ft {
                            return err(format!(
                                "{}: value for `{}.{}` field {} expects {}, found {}",
                                line,
                                enum_name,
                                variant,
                                i + 1,
                                type_name(ft),
                                type_name(&vt)
                            ));
                        }
                    }
                    return Ok(Value::Enum(EnumVal {
                        name: enum_name.clone(),
                        type_args: concrete_args,
                        variant: variant.clone(),
                        fields: vals,
                    }));
                }
                let concrete_args: Vec<Type> = if self
                    .generic_enums
                    .contains_key(enum_name.as_str())
                {
                    if !type_args.is_empty() {
                        type_args.clone()
                    } else if let Some(Type::Generic(base, args)) = expected {
                        if base == enum_name {
                            args.clone()
                        } else {
                            return err(format!(
                                "{}: enum `{}` cannot be used where {} is expected",
                                line,
                                display_source_name(enum_name),
                                type_name(expected.unwrap())
                            ));
                        }
                    } else {
                        return err(format!(
                            "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                            line,
                            display_source_name(enum_name),
                            display_source_name(enum_name),
                            variant
                        ));
                    }
                } else {
                    if !type_args.is_empty() {
                        return err(format!(
                            "{}: enum `{}` does not take type arguments",
                            line,
                            display_source_name(enum_name)
                        ));
                    }
                    Vec::new()
                };
                let ed = match self.enum_for(enum_name, &concrete_args) {
                    Some(e) => e,
                    None => {
                        return err(format!(
                            "{}: unknown enum `{}` (or wrong number of type arguments)",
                            line,
                            display_source_name(enum_name)
                        ))
                    }
                };
                let vd = match ed.variants.iter().find(|v| &v.name == variant) {
                    Some(v) => v,
                    None => {
                        return err(format!(
                            "{}: enum `{}` has no variant `{}`",
                            line, enum_name, variant
                        ))
                    }
                };
                if args.len() != vd.fields.len() {
                    return err(format!(
                        "{}: variant `{}.{}` expects {} value(s), got {}",
                        line,
                        enum_name,
                        variant,
                        vd.fields.len(),
                        args.len()
                    ));
                }
                // Evaluate arguments in source order, using field types as
                // expected types so `Option.None` payloads work.
                let mut vals = Vec::with_capacity(args.len());
                for (a, ft) in args.iter().zip(vd.fields.iter()) {
                    vals.push(self.eval_expected(a, Some(ft))?);
                }
                for (i, (v, expected)) in vals.iter().zip(vd.fields.iter()).enumerate() {
                    let vt = v.type_of();
                    if vt != *expected {
                        return err(format!(
                            "{}: value for `{}.{}` field {} expects {}, found {}",
                            line,
                            enum_name,
                            variant,
                            i + 1,
                            type_name(expected),
                            type_name(&vt)
                        ));
                    }
                }
                Ok(Value::Enum(EnumVal {
                    name: enum_name.clone(),
                    type_args: concrete_args,
                    variant: variant.clone(),
                    fields: vals,
                }))
            }
            Expr::Match {
                scrutinee,
                arms,
                line,
            } => {
                let sv = self.eval(scrutinee)?;
                let ev = match sv {
                    Value::Enum(e) => e,
                    other => {
                        return err(format!(
                            "{}: `match`/`milana` expects an enum value, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let ed: Rc<EnumDef> = match self.enum_for(&ev.name, &ev.type_args) {
                    Some(e) => e,
                    None => {
                        return err(format!(
                            "{}: unknown enum `{}` (or invalid type arguments)",
                            line,
                            display_source_name(&ev.name)
                        ))
                    }
                };
                // Validate every arm and require exhaustive coverage before running.
                let shapes: Vec<VariantShape<'_>> = ed
                    .variants
                    .iter()
                    .map(|v| VariantShape {
                        name: &v.name,
                        fields: v.fields.iter().map(enum_field_kind).collect(),
                    })
                    .collect();
                if let Err(e) = check_match(enum_base_name(&ev.name), &shapes, arms, *line) {
                    return err(e);
                }
                for arm in arms {
                    let mut bound: Vec<(String, Value, Type)> = Vec::new();
                    let matched = match_enum_pattern(&arm.pattern, &ev, &ed, &mut bound);
                    if matched {
                        let mut scope = Scope::new();
                        for (name, val, ty) in bound {
                            scope.insert(
                                name,
                                Binding {
                                    value: val,
                                    mutable: false,
                                    ty,
                                },
                            );
                        }
                        self.scopes.push(scope);
                        let guard_ok: Result<bool, EvalErr> = match &arm.guard {
                            None => Ok(true),
                            Some((g, gline)) => match self.eval(g) {
                                Ok(Value::Bool(b)) => Ok(b),
                                Ok(other) => err(format!(
                                    "{}: `match` guard must be Bool, found {}",
                                    gline,
                                    other.ty_name()
                                )),
                                Err(e) => Err(e),
                            },
                        };
                        match guard_ok {
                            Ok(true) => {
                                let r = self.eval_expected(&arm.body, expected);
                                self.scopes.pop();
                                return r;
                            }
                            Ok(false) => {
                                self.scopes.pop();
                            }
                            Err(e) => {
                                self.scopes.pop();
                                return Err(e);
                            }
                        }
                    }
                }
                err(format!("{}: no match arm matched", line))
            }
            Expr::Field {
                target,
                field,
                line,
            } => {
                // `Option.None` / `Result...`: a built-in unit variant with no payload.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if name == "Option" || name == "Result" {
                        if field != "None" {
                            return err(format!(
                                "{}: `{}.{}` needs payload arguments or is not a unit variant (use `{}.{}(...)` or explicit type arguments)",
                                line, name, field, name, field
                            ));
                        }
                        let (concrete_args, _fields) =
                            resolve_builtin_init(name, &[], field, &[], expected, *line)
                                .map_err(EvalErr::Error)?;
                        let _ = iline;
                        return Ok(Value::Enum(EnumVal {
                            name: name.clone(),
                            type_args: concrete_args,
                            variant: field.clone(),
                            fields: Vec::new(),
                        }));
                    }
                }
                // `Maybe<Int>.None` is normally an EnumInit; also allow the
                // inferred form `Maybe.None` when the expected type supplies args.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if self.generic_enums.contains_key(name.as_str()) {
                        let args = match expected {
                            Some(Type::Generic(base, args)) if base == name => args.clone(),
                            _ => {
                                return err(format!(
                                    "{}: cannot infer type arguments for enum `{}`; write `{}<...>.{}` or add a type annotation",
                                    line,
                                    display_source_name(name),
                                    display_source_name(name),
                                    field
                                ))
                            }
                        };
                        let ed = match self.enum_for(name, &args) {
                            Some(e) => e,
                            None => {
                                return err(format!(
                                    "{}: enum `{}` has wrong number of type arguments",
                                    iline,
                                    display_source_name(name)
                                ))
                            }
                        };
                        let vd = match ed.variants.iter().find(|v| &v.name == field) {
                            Some(v) => v,
                            None => {
                                return err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    iline,
                                    display_source_name(name),
                                    field
                                ))
                            }
                        };
                        if !vd.fields.is_empty() {
                            return err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line,
                                display_source_name(name),
                                field,
                                vd.fields.len()
                            ));
                        }
                        return Ok(Value::Enum(EnumVal {
                            name: name.clone(),
                            type_args: args,
                            variant: field.clone(),
                            fields: Vec::new(),
                        }));
                    }
                }
                // `Color.Red`: a unit enum variant when the target names an enum.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if let Some(ed) = self.enums.get(name.as_str()) {
                        let ed = ed.clone();
                        let vd = match ed.variants.iter().find(|v| &v.name == field) {
                            Some(v) => v,
                            None => {
                                return err(format!(
                                    "{}: enum `{}` has no variant `{}`",
                                    iline, name, field
                                ))
                            }
                        };
                        if !vd.fields.is_empty() {
                            return err(format!(
                                "{}: variant `{}.{}` expects {} value(s)",
                                line,
                                name,
                                field,
                                vd.fields.len()
                            ));
                        }
                        return Ok(Value::Enum(EnumVal {
                            name: name.clone(),
                            type_args: Vec::new(),
                            variant: field.clone(),
                            fields: Vec::new(),
                        }));
                    }
                }
                let tv = self.eval(target)?;
                match tv {
                    Value::Struct(s) => match s.fields.iter().find(|(n, _)| n == field) {
                        Some((_, v)) => Ok(v.clone()),
                        None => err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, s.name, field
                        )),
                    },
                    other => err(format!(
                        "{}: cannot access field `{}` on a value of type {}",
                        line,
                        field,
                        other.ty_name()
                    )),
                }
            }
            Expr::TupleIndex {
                target,
                index,
                line,
            } => {
                let tv = self.eval(target)?;
                match tv {
                    Value::Tuple(elems) => match elems.get(*index) {
                        Some(v) => Ok(v.clone()),
                        None => err(format!(
                            "{}: tuple index .{} out of range for tuple of length {}",
                            line,
                            index,
                            elems.len()
                        )),
                    },
                    other => err(format!(
                        "{}: cannot access tuple field .{} on a value of type {}",
                        line,
                        index,
                        other.ty_name()
                    )),
                }
            }
            Expr::FieldAssign {
                name,
                path,
                op,
                value,
                line,
            } => {
                let binding = self.lookup(name, *line)?;
                if !binding.mutable {
                    return err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line, name
                    ));
                }
                let mut root = match binding.value {
                    Value::Struct(s) => s,
                    other => {
                        return err(format!(
                            "{}: cannot assign a field of a value of type {} (only structs support `var.field = value`)",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                // Walk intermediate struct fields; they must all be structs.
                let mut cur = &mut root;
                for seg in &path[..path.len() - 1] {
                    let idx = match cur.fields.iter().position(|(n, _)| n == seg) {
                        Some(i) => i,
                        None => {
                            return err(format!(
                                "{}: struct `{}` has no field `{}`",
                                line, cur.name, seg
                            ))
                        }
                    };
                    cur = match &mut cur.fields[idx].1 {
                        Value::Struct(s) => s,
                        other => {
                            return err(format!(
                                "{}: cannot assign field `{}` on a value of type {} (not a struct)",
                                line,
                                seg,
                                other.ty_name()
                            ))
                        }
                    };
                }
                let field = path.last().unwrap().clone();
                let owner = cur.name.clone();
                let idx = match cur.fields.iter().position(|(n, _)| n == &field) {
                    Some(i) => i,
                    None => {
                        return err(format!(
                            "{}: struct `{}` has no field `{}`",
                            line, owner, field
                        ))
                    }
                };
                let old = cur.fields[idx].1.clone();
                let newv = match op {
                    None => self.eval(value)?,
                    Some(bop) => {
                        let rhs = self.eval(value)?;
                        apply_binary(*bop, old, rhs, *line)?
                    }
                };
                let dty = {
                    let sd = match self.struct_for(&cur.name, &cur.type_args) {
                        Some(sd) => sd,
                        None => {
                            return err(format!(
                                "{}: unknown struct `{}`",
                                line,
                                display_source_name(&owner)
                            ))
                        }
                    };
                    sd.fields
                        .iter()
                        .find(|(n, _)| n == &field)
                        .map(|(_, t)| t.clone())
                        .unwrap()
                };
                let nty = newv.type_of();
                if nty != dty {
                    return err(format!(
                        "{}: cannot store {} in field `{}` of type {}",
                        line,
                        type_name(&nty),
                        field,
                        type_name(&dty)
                    ));
                }
                cur.fields[idx].1 = newv.clone();
                self.assign(name, Value::Struct(root), *line)?;
                Ok(newv)
            }
            Expr::Ident { name, line } => {
                if let Some(b) = self.lookup_opt(name) {
                    return Ok(b.value);
                }
                if let Some(f) = self.fns.get(name.as_str()).copied() {
                    return self.named_function_value(f, *line);
                }
                err(format!("{}: undefined variable `{}`", line, name))
            }
            Expr::Unary { op, expr, line } => {
                let v = self.eval(expr)?;
                match (op, v) {
                    (UnOp::Neg, Value::Int(i)) => Ok(Value::Int(i.wrapping_neg())),
                    (UnOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                    (UnOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (op, v) => err(format!(
                        "{}: cannot apply unary `{}` to {}",
                        line,
                        match op {
                            UnOp::Neg => "-",
                            UnOp::Not => "!",
                        },
                        v.ty_name()
                    )),
                }
            }
            Expr::Binary { op, lhs, rhs, line } => {
                // short-circuit logical operators
                if matches!(op, BinOp::And | BinOp::Or) {
                    let l = self.eval(lhs)?;
                    let lb = match l {
                        Value::Bool(b) => b,
                        other => {
                            return err(format!(
                                "{}: `{}` requires Bool operands, found {}",
                                line,
                                op.symbol(),
                                other.ty_name()
                            ))
                        }
                    };
                    if matches!(op, BinOp::And) && !lb {
                        return Ok(Value::Bool(false));
                    }
                    if matches!(op, BinOp::Or) && lb {
                        return Ok(Value::Bool(true));
                    }
                    let r = self.eval(rhs)?;
                    return match r {
                        Value::Bool(b) => Ok(Value::Bool(b)),
                        other => err(format!(
                            "{}: `{}` requires Bool operands, found {}",
                            line,
                            op.symbol(),
                            other.ty_name()
                        )),
                    };
                }
                let l = self.eval(lhs)?;
                let r = self.eval(rhs)?;
                apply_binary(*op, l, r, *line)
            }
            Expr::Call {
                name,
                type_args,
                args,
                line,
            } => {
                // `push`/`pop` mutate their array in place; the array must be
                // held in a mutable variable.
                let canon = if self.fns.contains_key(name.as_str()) {
                    None
                } else {
                    builtins::canonical(name)
                };
                if matches!(canon, Some("push") | Some("pop")) {
                    match args.first() {
                        Some(Expr::Ident {
                            name: var,
                            line: vline,
                        }) => {
                            let b = self.lookup(var, *vline)?;
                            if !b.mutable {
                                return err(format!(
                                    "{}: `push`/`pop` need a mutable array variable (declare it with `let mut`/`cara`)",
                                    line
                                ));
                            }
                            if !matches!(b.value, Value::Array(_)) {
                                return err(format!(
                                    "{}: `push`/`pop` expect an array, found {}",
                                    line,
                                    b.value.ty_name()
                                ));
                            }
                        }
                        _ => {
                            return err(format!(
                                "{}: first argument to `push`/`pop` must be an array variable",
                                line
                            ))
                        }
                    }
                }
                if matches!(
                    canon,
                    Some("map_set") | Some("map_remove") | Some("map_clear")
                ) {
                    match args.first() {
                        Some(Expr::Ident {
                            name: var,
                            line: vline,
                        }) => {
                            let b = self.lookup(var, *vline)?;
                            if !b.mutable {
                                return err(format!(
                                    "{}: `{}` needs a mutable Map variable (declare it with `let mut`/`cara`)",
                                    line,
                                    canon.unwrap()
                                ));
                            }
                            if !matches!(b.value, Value::Map(_)) {
                                return err(format!(
                                    "{}: `{}` expects a Map, found {}",
                                    line,
                                    canon.unwrap(),
                                    b.value.ty_name()
                                ));
                            }
                        }
                        _ => {
                            return err(format!(
                                "{}: first argument to `{}` must be a Map variable",
                                line,
                                canon.unwrap()
                            ))
                        }
                    }
                }
                // For non-generic user functions, pass declared parameter
                // types as expected types so `Option.None` / `Result` literals
                // can infer their type arguments.
                let expected_params: Option<Vec<Option<Type>>> =
                    self.fns.get(name.as_str()).map(|f| {
                        if f.type_params.is_empty() {
                            f.params.iter().map(|p| p.ty.clone()).collect()
                        } else if !type_args.is_empty() && type_args.len() == f.type_params.len() {
                            let map: HashMap<String, Type> = f
                                .type_params
                                .iter()
                                .cloned()
                                .zip(type_args.iter().cloned())
                                .collect();
                            f.params
                                .iter()
                                .map(|p| p.ty.as_ref().map(|t| subst_type(t, &map)))
                                .collect()
                        } else {
                            vec![None; args.len()]
                        }
                    });
                let mut vals = Vec::with_capacity(args.len());
                for (i, a) in args.iter().enumerate() {
                    let exp = expected_params
                        .as_ref()
                        .and_then(|v| v.get(i).cloned().flatten());
                    vals.push(self.eval_expected(a, exp.as_ref())?);
                }
                self.call(name, type_args, vals, *line)
            }
            Expr::CallValue { callee, args, line } => {
                let callee_val = self.eval(callee)?;
                let closure = match callee_val {
                    Value::Closure(c) => c,
                    other => {
                        return err(format!(
                            "{}: this expression has type {} and is not callable",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                if args.len() != closure.func.params.len() {
                    return err(format!(
                        "{}: function value expects {} argument(s), got {}",
                        line,
                        closure.func.params.len(),
                        args.len()
                    ));
                }
                let expected_ps: Vec<Option<Type>> =
                    closure.func.params.iter().map(|p| p.ty.clone()).collect();
                let mut vals = Vec::with_capacity(args.len());
                for (a, exp) in args.iter().zip(expected_ps.iter()) {
                    vals.push(self.eval_expected(a, exp.as_ref())?);
                }
                self.call_closure(closure, vals, *line)
            }
            Expr::Lambda {
                params,
                ret,
                body,
                line,
            } => {
                let mut ps = Vec::with_capacity(params.len());
                let mut seen = std::collections::HashSet::new();
                for p in params {
                    if !seen.insert(p.name.clone()) {
                        return err(format!(
                            "{}: duplicate parameter `{}` in anonymous function",
                            line, p.name
                        ));
                    }
                    let ty = match &p.ty {
                        Some(t) => t.clone(),
                        None => {
                            return err(format!(
                                "{}: lambda parameter `{}` needs a type annotation, e.g. `{}: Int`",
                                line, p.name, p.name
                            ))
                        }
                    };
                    if matches!(ty, Type::Unit) {
                        return err(format!(
                            "{}: lambda parameter `{}` cannot have type Unit",
                            line, p.name
                        ));
                    }
                    ps.push(Param {
                        name: p.name.clone(),
                        ty: Some(ty),
                    });
                }
                let ret_ty = ret.clone().unwrap_or(Type::Unit);
                let fty = Type::Func(
                    ps.iter().map(|p| p.ty.clone().unwrap()).collect(),
                    Box::new(ret_ty.clone()),
                );
                if let Some(exp) = expected {
                    if *exp != fty {
                        return err(format!(
                            "{}: anonymous function has type {} but {} was expected",
                            line,
                            type_name(&fty),
                            type_name(exp)
                        ));
                    }
                }
                let func = FnDef {
                    name: "<lambda>".to_string(),
                    is_pub: false,
                    type_params: Vec::new(),
                    params: ps,
                    ret: Some(ret_ty),
                    body: body.clone(),
                    line: *line,
                };
                let captures = self.capture_visible();
                Ok(Value::Closure(Rc::new(ClosureVal { func, captures })))
            }
            Expr::Index {
                target,
                index,
                line,
            } => {
                let target_val = self.eval(target)?;
                let idx = self.eval(index)?;
                let i = match idx {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: index must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                match target_val {
                    Value::Array(a) => {
                        let b = a.borrow();
                        if i < 0 || (i as usize) >= b.items.len() {
                            return err(format!(
                                "{}: index out of bounds: index {}, length {}",
                                line,
                                i,
                                b.items.len()
                            ));
                        }
                        Ok(b.items[i as usize].clone())
                    }
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        if i < 0 || (i as usize) >= chars.len() {
                            return err(format!(
                                "{}: index out of bounds: index {}, length {}",
                                line,
                                i,
                                chars.len()
                            ));
                        }
                        Ok(Value::Str(chars[i as usize].to_string()))
                    }
                    other => err(format!(
                        "{}: cannot index a value of type {}",
                        line,
                        other.ty_name()
                    )),
                }
            }
            Expr::Slice {
                target,
                start,
                end,
                line,
            } => {
                let target_val = self.eval(target)?;
                let sv = self.eval(start)?;
                let ev = self.eval(end)?;
                let a = match sv {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: slice bounds must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let b = match ev {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: slice bounds must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let check = |len: usize| -> Result<(usize, usize), EvalErr> {
                    if a < 0 || b < a || b > len as i64 {
                        return err(format!(
                            "{}: slice range out of bounds: {}..{}, length {}",
                            line, a, b, len
                        ));
                    }
                    Ok((a as usize, b as usize))
                };
                match target_val {
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        let (lo, hi) = check(chars.len())?;
                        Ok(Value::Str(chars[lo..hi].iter().collect()))
                    }
                    Value::Array(arr) => {
                        let (lo, hi, elem) = {
                            let br = arr.borrow();
                            let (lo, hi) = check(br.items.len())?;
                            (lo, hi, br.elem.clone())
                        };
                        let items: Vec<Value> = {
                            let br = arr.borrow();
                            br.items[lo..hi].to_vec()
                        };
                        Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))))
                    }
                    other => err(format!(
                        "{}: cannot slice a value of type {}",
                        line,
                        other.ty_name()
                    )),
                }
            }
            Expr::Assign {
                name,
                op,
                value,
                line,
            } => {
                let old = self.lookup(name, *line)?;
                let newv = match op {
                    None => self.eval(value)?,
                    Some(bop) => {
                        let rhs = self.eval(value)?;
                        apply_binary(*bop, old.value, rhs, *line)?
                    }
                };
                self.assign(name, newv.clone(), *line)?;
                Ok(newv)
            }
            Expr::IndexAssign {
                name,
                index,
                op,
                value,
                line,
            } => {
                let binding = self.lookup(name, *line)?;
                if !binding.mutable {
                    return err(format!(
                        "{}: cannot assign to immutable variable `{}` (declare it with `let mut`/`cara`)",
                        line, name
                    ));
                }
                let arr = match binding.value {
                    Value::Array(a) => a,
                    other => {
                        return err(format!(
                            "{}: cannot index-assign a value of type {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let iv = self.eval(index)?;
                let i = match iv {
                    Value::Int(i) => i,
                    other => {
                        return err(format!(
                            "{}: array index must be Int, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                let (len, old, elem_ty) = {
                    let b = arr.borrow();
                    let old = if i >= 0 && (i as usize) < b.items.len() {
                        Some(b.items[i as usize].clone())
                    } else {
                        None
                    };
                    (b.items.len(), old, b.elem.clone())
                };
                let old = match old {
                    Some(v) => v,
                    None => {
                        return err(format!(
                            "{}: index out of bounds: index {}, length {}",
                            line, i, len
                        ))
                    }
                };
                let newv = match op {
                    None => self.eval(value)?,
                    Some(bop) => {
                        let rhs = self.eval(value)?;
                        apply_binary(*bop, old, rhs, *line)?
                    }
                };
                let nty = newv.type_of();
                if nty != elem_ty {
                    return err(format!(
                        "{}: cannot store {} in array of {}",
                        line,
                        type_name(&nty),
                        type_name(&elem_ty)
                    ));
                }
                arr.borrow_mut().items[i as usize] = newv.clone();
                Ok(newv)
            }
            Expr::MapNew { value_ty, line } => {
                let inner = match value_ty {
                    Some(t) => t.clone(),
                    None => match expected {
                        Some(Type::Map(inner)) => inner.as_ref().clone(),
                        _ => {
                            return err(format!(
                                "{}: cannot infer the Map value type; write `Map<Int>()` or add a type annotation",
                                line
                            ))
                        }
                    },
                };
                if matches!(inner, Type::Unit) {
                    return err(format!("{}: Map value type cannot be Unit", line));
                }
                Ok(Value::Map(Rc::new(RefCell::new(MapVal {
                    val: inner,
                    entries: Vec::new(),
                }))))
            }
            Expr::Try { expr, line } => {
                let ret = match self.ret_stack.last().cloned() {
                    Some(t) => t,
                    None => {
                        return err(format!("{}: `?` can only be used inside a function", line))
                    }
                };
                // The operand must have the same Option/Result type as the
                // enclosing function's return type, so it can be returned early.
                let v = self.eval_expected(expr, Some(&ret))?;
                let vty = v.type_of();
                let ev = match v {
                    Value::Enum(e) => e,
                    other => {
                        return err(format!(
                            "{}: `?` expects Option or Result, found {}",
                            line,
                            other.ty_name()
                        ))
                    }
                };
                match &ret {
                    Type::Option(t) => {
                        if ev.name != "Option"
                            || ev.type_args.len() != 1
                            || &ev.type_args[0] != t.as_ref()
                        {
                            return err(format!(
                                "{}: `?` operand has type {}, but function returns {}",
                                line,
                                type_name(&vty),
                                type_name(&ret)
                            ));
                        }
                        match ev.variant.as_str() {
                            "Some" => Ok(ev.fields.into_iter().next().unwrap()),
                            "None" => Err(EvalErr::Return(Value::Enum(ev))),
                            _ => err(format!("{}: invalid Option variant", line)),
                        }
                    }
                    Type::Result(ok, err_ty) => {
                        let expected_args = [ok.as_ref().clone(), err_ty.as_ref().clone()];
                        if ev.name != "Result" || ev.type_args != expected_args {
                            return err(format!(
                                "{}: `?` operand does not have the function's Result type {}",
                                line,
                                type_name(&ret)
                            ));
                        }
                        match ev.variant.as_str() {
                            "Ok" => Ok(ev.fields.into_iter().next().unwrap()),
                            "Err" => Err(EvalErr::Return(Value::Enum(ev))),
                            _ => err(format!("{}: invalid Result variant", line)),
                        }
                    }
                    other => err(format!(
                        "{}: `?` can only be used in a function returning Option or Result, not {}",
                        line,
                        type_name(other)
                    )),
                }
            }
            Expr::If {
                cond,
                then_body,
                else_branch,
            } => {
                let c = self.eval(cond)?;
                match c {
                    Value::Bool(true) => self.exec_block_expected(then_body, true, expected),
                    Value::Bool(false) => match else_branch {
                        Some(e) => self.eval_expected(e, expected),
                        None => Ok(Value::Unit),
                    },
                    other => err(format!(
                        "`if` condition must be Bool, found {}",
                        other.ty_name()
                    )),
                }
            }
            Expr::Block(stmts) => self.exec_block_expected(stmts, true, expected),
        }
    }

    fn call(
        &mut self,
        name: &str,
        type_args: &[Type],
        args: Vec<Value>,
        line: usize,
    ) -> EvalResult {
        if !type_args.is_empty()
            && !self
                .fns
                .get(name)
                .map(|f| !f.type_params.is_empty())
                .unwrap_or(false)
        {
            return err(format!(
                "{}: function `{}` is not generic and does not take type arguments",
                line,
                display_source_name(name)
            ));
        }
        // Builtins (user functions may shadow them). English, Sanskrit ASCII,
        // IAST and Devanagari spellings resolve to the same canonical builtin.
        let canon = if self.fns.contains_key(name) || self.lookup_opt(name).is_some() {
            None
        } else {
            builtins::canonical(name)
        };
        if let Some(canon) = canon {
            match canon {
                "print" | "println" => {
                    let mut out = String::new();
                    for a in &args {
                        out.push_str(&a.display());
                    }
                    if canon == "println" {
                        println!("{}", out);
                    } else {
                        print!("{}", out);
                    }
                    return Ok(Value::Unit);
                }
                "map" | "filter" | "reduce" | "sort_by" => {
                    let label = match canon {
                        "map" => "map/pratyek_parivartay",
                        "filter" => "filter/pratyek_chayana",
                        "reduce" => "reduce/sankalan",
                        _ => "sort_by/kramay_anusar",
                    };
                    let need = if canon == "reduce" { 3 } else { 2 };
                    if args.len() != need {
                        return err(format!(
                            "{}: `{}` expects {} arguments, got {}",
                            line,
                            label,
                            need,
                            args.len()
                        ));
                    }
                    let arr = match &args[0] {
                        Value::Array(a) => a.clone(),
                        other => {
                            return err(format!(
                                "{}: `{}` expects an array as its first argument, found {}",
                                line,
                                label,
                                other.ty_name()
                            ))
                        }
                    };
                    let elem = arr.borrow().elem.clone();
                    if canon == "sort_by" {
                        let expected =
                            Type::Func(vec![elem.clone(), elem.clone()], Box::new(Type::Int));
                        let clo = self.expect_callback(&args[1], &expected, label, line)?;
                        let mut items = arr.borrow().items.clone();
                        let len = items.len();
                        let mut i = 1usize;
                        while i < len {
                            let key = items[i].clone();
                            let mut j = i;
                            while j > 0 {
                                let cmp = self.call_closure(
                                    clo.clone(),
                                    vec![items[j - 1].clone(), key.clone()],
                                    line,
                                )?;
                                let c = match cmp {
                                    Value::Int(c) => c,
                                    other => {
                                        return err(format!(
                                            "{}: `{}` comparator must return Int, found {}",
                                            line,
                                            label,
                                            other.ty_name()
                                        ))
                                    }
                                };
                                if c <= 0 {
                                    break;
                                }
                                items[j] = items[j - 1].clone();
                                j -= 1;
                            }
                            items[j] = key;
                            i += 1;
                        }
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                    }
                    if canon == "reduce" {
                        let init = args[1].clone();
                        let acc_ty = init.type_of();
                        let expected = Type::Func(
                            vec![acc_ty.clone(), elem.clone()],
                            Box::new(acc_ty.clone()),
                        );
                        let clo = self.expect_callback(&args[2], &expected, label, line)?;
                        let mut acc = init;
                        let mut i = 0usize;
                        loop {
                            let item = {
                                let b = arr.borrow();
                                b.items.get(i).cloned()
                            };
                            let Some(item) = item else { break };
                            acc = self.call_closure(clo.clone(), vec![acc, item], line)?;
                            i += 1;
                        }
                        return Ok(acc);
                    }
                    if canon == "map" {
                        let ret_ty = match args[1].type_of() {
                            Type::Func(ps, r) if ps.len() == 1 && ps[0] == elem => *r,
                            other => {
                                return err(format!(
                                    "{}: `{}` expects a callback of type fn({}) -> ?, found {}",
                                    line,
                                    label,
                                    type_name(&elem),
                                    type_name(&other)
                                ))
                            }
                        };
                        if matches!(ret_ty, Type::Unit) {
                            return err(format!(
                                "{}: `{}` callback cannot return Unit",
                                line, label
                            ));
                        }
                        let expected = Type::Func(vec![elem.clone()], Box::new(ret_ty.clone()));
                        let clo = self.expect_callback(&args[1], &expected, label, line)?;
                        let mut out = Vec::new();
                        let mut i = 0usize;
                        loop {
                            let item = {
                                let b = arr.borrow();
                                b.items.get(i).cloned()
                            };
                            let Some(item) = item else { break };
                            out.push(self.call_closure(clo.clone(), vec![item], line)?);
                            i += 1;
                        }
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                            elem: ret_ty,
                            items: out,
                        }))));
                    }
                    // filter
                    let expected = Type::Func(vec![elem.clone()], Box::new(Type::Bool));
                    let clo = self.expect_callback(&args[1], &expected, label, line)?;
                    let mut out = Vec::new();
                    let mut i = 0usize;
                    loop {
                        let item = {
                            let b = arr.borrow();
                            b.items.get(i).cloned()
                        };
                        let Some(item) = item else { break };
                        let keep = self.call_closure(clo.clone(), vec![item.clone()], line)?;
                        match keep {
                            Value::Bool(true) => out.push(item),
                            Value::Bool(false) => {}
                            other => {
                                return err(format!(
                                    "{}: `{}` callback must return Bool, found {}",
                                    line,
                                    label,
                                    other.ty_name()
                                ))
                            }
                        }
                        i += 1;
                    }
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem,
                        items: out,
                    }))));
                }
                "len" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `len`/`maap` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
                        Value::Array(a) => Ok(Value::Int(a.borrow().items.len() as i64)),
                        Value::Map(m) => Ok(Value::Int(m.borrow().entries.len() as i64)),
                        other => err(format!(
                            "{}: `len`/`maap` expects a Str/vakya, an array or a Map, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "abs" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `abs`/`shuddha` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(i) => Ok(Value::Int(i.wrapping_abs())),
                        Value::Float(f) => Ok(Value::Float(f.abs())),
                        other => err(format!(
                            "{}: `abs`/`shuddha` expects a number, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "sqrt" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `sqrt`/`vargamula` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(i) => Ok(Value::Float((*i as f64).sqrt())),
                        Value::Float(f) => Ok(Value::Float(f.sqrt())),
                        other => err(format!(
                            "{}: `sqrt`/`vargamula` expects a number, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "push" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `push`/`yojay` expects 2 arguments (array, value), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Array(a) => {
                            let elem_ty = a.borrow().elem.clone();
                            let vty = args[1].type_of();
                            if vty != elem_ty {
                                return err(format!(
                                    "{}: cannot push {} into array of {}",
                                    line,
                                    type_name(&vty),
                                    type_name(&elem_ty)
                                ));
                            }
                            a.borrow_mut().items.push(args[1].clone());
                            Ok(Value::Unit)
                        }
                        other => err(format!(
                            "{}: `push`/`yojay` expects an array, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "pop" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `pop`/`apanay` expects 1 argument (array), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Array(a) => match a.borrow_mut().items.pop() {
                            Some(v) => Ok(v),
                            None => err(format!("{}: `pop`/`apanay` from empty array", line)),
                        },
                        other => err(format!(
                            "{}: `pop`/`apanay` expects an array, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "args" => {
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `args`/`yukti` expects 0 arguments, got {}",
                            line,
                            args.len()
                        ));
                    }
                    let items: Vec<Value> = self
                        .cli_args
                        .iter()
                        .map(|s| Value::Str(s.clone()))
                        .collect();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem: Type::Str,
                        items,
                    }))));
                }
                "read_line" => {
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `read_line`/`patha_pankti` expects 0 arguments, got {}",
                            line,
                            args.len()
                        ));
                    }
                    let mut buf = String::new();
                    match std::io::stdin().read_line(&mut buf) {
                        Ok(_) => {
                            if buf.ends_with('\n') {
                                buf.pop();
                                if buf.ends_with('\r') {
                                    buf.pop();
                                }
                            }
                            return Ok(Value::Str(buf));
                        }
                        Err(e) => {
                            return err(format!("{}: cannot read line from stdin: {}", line, e))
                        }
                    }
                }
                "read_file" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `read_file`/`patha_patra` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `read_file`/`patha_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::fs::read_to_string(&path) {
                        Ok(text) => Ok(Value::Str(text)),
                        Err(e) => err(format!("{}: cannot read file `{}`: {}", line, path, e)),
                    };
                }
                "write_file" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `write_file`/`likh_patra` expects 2 arguments (path, text), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `write_file`/`likh_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let text = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `write_file`/`likh_patra` expects Str text, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::fs::write(&path, text.as_bytes()) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot write file `{}`: {}", line, path, e)),
                    };
                }
                "to_str" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_str`/`vakya_kuru` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(i) => Ok(Value::Str(i.to_string())),
                        Value::Float(f) => Ok(Value::Str(format!("{}", f))),
                        Value::Bool(b) => {
                            Ok(Value::Str(if *b { "true" } else { "false" }.to_string()))
                        }
                        Value::Str(s) => Ok(Value::Str(s.clone())),
                        other => err(format!(
                            "{}: `to_str`/`vakya_kuru` expects Int, Float, Bool or Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "to_int" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_int`/`purnanka_kuru` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => match s.trim().parse::<i64>() {
                            Ok(i) => Ok(Value::Int(i)),
                            Err(_) => err(format!("{}: cannot convert `{}` to Int", line, s)),
                        },
                        other => err(format!(
                            "{}: `to_int`/`purnanka_kuru` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "to_float" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_float`/`dashamsha_kuru` expects 1 argument, got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => match s.trim().parse::<f64>() {
                            Ok(f) => Ok(Value::Float(f)),
                            Err(_) => err(format!("{}: cannot convert `{}` to Float", line, s)),
                        },
                        other => err(format!(
                            "{}: `to_float`/`dashamsha_kuru` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "exit" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `exit`/`nirgama` expects 1 argument (code), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Int(code) => std::process::exit(*code as i32),
                        other => err(format!(
                            "{}: `exit`/`nirgama` expects an Int code, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "split" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `split`/`vibhaj` expects 2 arguments (string, separator), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let s = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `split`/`vibhaj` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let sep = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `split`/`vibhaj` expects a Str separator, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let pieces: Vec<String> = if sep.is_empty() {
                        s.chars().map(|c| c.to_string()).collect()
                    } else {
                        s.split(sep.as_str()).map(|p| p.to_string()).collect()
                    };
                    let items: Vec<Value> = pieces.into_iter().map(Value::Str).collect();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem: Type::Str,
                        items,
                    }))));
                }
                "join" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `join`/`sanyojay` expects 2 arguments (array of Str, separator), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let pieces: Vec<String> = match &args[0] {
                        Value::Array(a) if a.borrow().elem == Type::Str => a
                            .borrow()
                            .items
                            .iter()
                            .map(|v| match v {
                                Value::Str(s) => s.clone(),
                                _ => String::new(),
                            })
                            .collect(),
                        other => {
                            return err(format!(
                                "{}: `join`/`sanyojay` expects an array of Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let sep = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `join`/`sanyojay` expects a Str separator, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return Ok(Value::Str(pieces.join(&sep)));
                }
                "trim" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `trim`/`shodhay` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Str(
                            s.trim_matches(|c: char| c.is_ascii_whitespace())
                                .to_string(),
                        )),
                        other => err(format!(
                            "{}: `trim`/`shodhay` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "trim_start" | "trim_end" => {
                    let (label, is_start) = if canon == "trim_start" {
                        ("`trim_start`/`adi_shodhay`", true)
                    } else {
                        ("`trim_end`/`anta_shodhay`", false)
                    };
                    if args.len() != 1 {
                        return err(format!(
                            "{}: {} expects 1 argument (string), got {}",
                            line,
                            label,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => {
                            let is_ws = |c: char| c.is_ascii_whitespace();
                            let out = if is_start {
                                s.trim_start_matches(is_ws)
                            } else {
                                s.trim_end_matches(is_ws)
                            };
                            Ok(Value::Str(out.to_string()))
                        }
                        other => err(format!(
                            "{}: {} expects a Str, found {}",
                            line,
                            label,
                            other.ty_name()
                        )),
                    };
                }
                "repeat" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `repeat`/`punaravritti` expects 2 arguments (string, count), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let s = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `repeat`/`punaravritti` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let n = match &args[1] {
                        Value::Int(n) => *n,
                        other => {
                            return err(format!(
                                "{}: `repeat`/`punaravritti` expects an Int count, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    if n < 0 {
                        return err(format!(
                            "{}: repeat count must be non-negative, got {}",
                            line, n
                        ));
                    }
                    let n = n as usize;
                    let total = match s.len().checked_mul(n) {
                        Some(t) if t <= isize::MAX as usize => t,
                        _ => {
                            return err(format!(
                                "{}: repeat result is too large ({} bytes x {})",
                                line,
                                s.len(),
                                n
                            ))
                        }
                    };
                    let mut out = String::new();
                    if out.try_reserve_exact(total).is_err() {
                        return err(format!(
                            "{}: repeat result is too large or out of memory ({} bytes)",
                            line, total
                        ));
                    }
                    for _ in 0..n {
                        out.push_str(&s);
                    }
                    return Ok(Value::Str(out));
                }
                "contains" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `contains`/`antargata` expects 2 arguments (string and substring, or array and element), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(sub)) => {
                            Ok(Value::Bool(s.contains(sub.as_str())))
                        }
                        (Value::Array(a), needle) => {
                            let idx =
                                array_search_index(a, needle, line, "`contains`/`antargata`")?;
                            Ok(Value::Bool(idx >= 0))
                        }
                        (Value::Str(_), b) => err(format!(
                            "{}: `contains`/`antargata` expects Str arguments, found {}",
                            line,
                            b.ty_name()
                        )),
                        (a, _) => err(format!(
                            "{}: `contains`/`antargata` expects a Str or an array as its first argument, found {}",
                            line,
                            a.ty_name()
                        )),
                    };
                }
                "replace" => {
                    if args.len() != 3 {
                        return err(format!(
                            "{}: `replace`/`parivartay` expects 3 arguments (string, old, new), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let s = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `replace`/`parivartay` expects a Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let old = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `replace`/`parivartay` expects a Str to replace, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let neu = match &args[2] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `replace`/`parivartay` expects a replacement Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return Ok(Value::Str(s.replace(old.as_str(), neu.as_str())));
                }
                "index_of" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `index_of`/`suchi` expects 2 arguments (string and substring, or array and element), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(sub)) => {
                            Ok(Value::Int(match s.find(sub.as_str()) {
                                Some(byte_idx) => s[..byte_idx].chars().count() as i64,
                                None => -1,
                            }))
                        }
                        (Value::Array(a), needle) => {
                            let idx = array_search_index(a, needle, line, "`index_of`/`suchi`")?;
                            Ok(Value::Int(idx))
                        }
                        (Value::Str(_), b) => err(format!(
                            "{}: `index_of`/`suchi` expects Str arguments, found {}",
                            line,
                            b.ty_name()
                        )),
                        (a, _) => err(format!(
                            "{}: `index_of`/`suchi` expects a Str or an array as its first argument, found {}",
                            line,
                            a.ty_name()
                        )),
                    };
                }
                "fmt" => {
                    if args.is_empty() {
                        return err(format!(
                            "{}: `fmt`/`samskara` expects at least 1 argument (template), got 0",
                            line
                        ));
                    }
                    let tmpl = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `fmt`/`samskara` expects a Str template, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut parts: Vec<String> = Vec::new();
                    for v in &args[1..] {
                        match scalar_to_string(v) {
                            Some(s) => parts.push(s),
                            None => {
                                return err(format!(
                                    "{}: `fmt`/`samskara` expects Int, Float, Bool or Str values, found {}",
                                    line,
                                    v.ty_name()
                                ))
                            }
                        }
                    }
                    return match format_template(&tmpl, &parts, line) {
                        Ok(s) => Ok(Value::Str(s)),
                        Err(e) => Err(EvalErr::Error(e)),
                    };
                }
                "starts_with" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `starts_with`/`purvapada` expects 2 arguments (string, prefix), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(p)) => {
                            Ok(Value::Bool(s.starts_with(p.as_str())))
                        }
                        (a, b) => {
                            let bad = if !matches!(a, Value::Str(_)) { a } else { b };
                            err(format!(
                                "{}: `starts_with`/`purvapada` expects Str arguments, found {}",
                                line,
                                bad.ty_name()
                            ))
                        }
                    };
                }
                "ends_with" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `ends_with`/`uttarapada` expects 2 arguments (string, suffix), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match (&args[0], &args[1]) {
                        (Value::Str(s), Value::Str(p)) => Ok(Value::Bool(s.ends_with(p.as_str()))),
                        (a, b) => {
                            let bad = if !matches!(a, Value::Str(_)) { a } else { b };
                            err(format!(
                                "{}: `ends_with`/`uttarapada` expects Str arguments, found {}",
                                line,
                                bad.ty_name()
                            ))
                        }
                    };
                }
                "file_exists" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `file_exists`/`patra_asti` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(p) => Ok(Value::Bool(std::path::Path::new(p).is_file())),
                        other => err(format!(
                            "{}: `file_exists`/`patra_asti` expects a Str path, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "append_file" => {
                    use std::io::Write;
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `append_file`/`sanyojay_patra` expects 2 arguments (path, text), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `append_file`/`sanyojay_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let text = match &args[1] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `append_file`/`sanyojay_patra` expects Str text, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut f = match std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                    {
                        Ok(f) => f,
                        Err(e) => {
                            return err(format!(
                                "{}: cannot append to file `{}`: {}",
                                line, path, e
                            ))
                        }
                    };
                    return match f.write_all(text.as_bytes()) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot append to file `{}`: {}", line, path, e)),
                    };
                }
                "remove_file" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `remove_file`/`apanay_patra` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `remove_file`/`apanay_patra` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::fs::remove_file(&path) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot remove file `{}`: {}", line, path, e)),
                    };
                }
                "floor" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `floor`/`bhumi` expects 1 argument (Float), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Float(f) => Ok(Value::Int(f.floor() as i64)),
                        other => err(format!(
                            "{}: `floor`/`bhumi` expects a Float, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "ceil" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `ceil`/`vitana` expects 1 argument (Float), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Float(f) => Ok(Value::Int(f.ceil() as i64)),
                        other => err(format!(
                            "{}: `ceil`/`vitana` expects a Float, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "round" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `round`/`vritta` expects 1 argument (Float), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Float(f) => Ok(Value::Int(f.round() as i64)),
                        other => err(format!(
                            "{}: `round`/`vritta` expects a Float, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "min" | "max" => {
                    let label = if canon == "min" {
                        "`min`/`nyunatama`"
                    } else {
                        "`max`/`adhikatama`"
                    };
                    if args.len() != 2 {
                        return err(format!(
                            "{}: {} expects 2 arguments (Int or Float), got {}",
                            line,
                            label,
                            args.len()
                        ));
                    }
                    let is_min = canon == "min";
                    return match (&args[0], &args[1]) {
                        (Value::Int(a), Value::Int(b)) => Ok(Value::Int(if is_min {
                            if a < b {
                                *a
                            } else {
                                *b
                            }
                        } else if a > b {
                            *a
                        } else {
                            *b
                        })),
                        (a, b) => {
                            let fa = match a {
                                Value::Int(i) => *i as f64,
                                Value::Float(f) => *f,
                                other => {
                                    return err(format!(
                                        "{}: {} expects Int or Float values, found {}",
                                        line,
                                        label,
                                        other.ty_name()
                                    ))
                                }
                            };
                            let fb = match b {
                                Value::Int(i) => *i as f64,
                                Value::Float(f) => *f,
                                other => {
                                    return err(format!(
                                        "{}: {} expects Int or Float values, found {}",
                                        line,
                                        label,
                                        other.ty_name()
                                    ))
                                }
                            };
                            Ok(Value::Float(if is_min {
                                if fa < fb {
                                    fa
                                } else {
                                    fb
                                }
                            } else if fa > fb {
                                fa
                            } else {
                                fb
                            }))
                        }
                    };
                }
                "sort" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `sort`/`kramay` expects 1 argument (array), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let arr = match &args[0] {
                        Value::Array(a) => a,
                        other => {
                            return err(format!(
                                "{}: `sort`/`kramay` expects an array, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let elem = arr.borrow().elem.clone();
                    let mut items = arr.borrow().items.clone();
                    match &elem {
                        Type::Int => items.sort_by(|a, b| match (a, b) {
                            (Value::Int(x), Value::Int(y)) => x.cmp(y),
                            _ => std::cmp::Ordering::Equal,
                        }),
                        Type::Float => items.sort_by(|a, b| match (a, b) {
                            (Value::Float(x), Value::Float(y)) => match (x.is_nan(), y.is_nan()) {
                                (true, true) => std::cmp::Ordering::Equal,
                                (true, false) => std::cmp::Ordering::Greater,
                                (false, true) => std::cmp::Ordering::Less,
                                _ => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal),
                            },
                            _ => std::cmp::Ordering::Equal,
                        }),
                        Type::Str => items.sort_by(|a, b| match (a, b) {
                            (Value::Str(x), Value::Str(y)) => x.cmp(y),
                            _ => std::cmp::Ordering::Equal,
                        }),
                        other => {
                            return err(format!(
                            "{}: `sort`/`kramay` expects an array of Int, Float or Str, found [{}]",
                            line,
                            type_name(other)
                        ))
                        }
                    }
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                }
                "reverse" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `reverse`/`viparyay` expects 1 argument (array), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let arr = match &args[0] {
                        Value::Array(a) => a,
                        other => {
                            return err(format!(
                                "{}: `reverse`/`viparyay` expects an array, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let elem = arr.borrow().elem.clone();
                    let mut items = arr.borrow().items.clone();
                    items.reverse();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                }
                "is_int" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `is_int`/`purnanka_asti` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Bool(s.trim().parse::<i64>().is_ok())),
                        other => err(format!(
                            "{}: `is_int`/`purnanka_asti` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "is_float" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `is_float`/`dashamsha_asti` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Bool(s.trim().parse::<f64>().is_ok())),
                        other => err(format!(
                            "{}: `is_float`/`dashamsha_asti` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "read_all" => {
                    use std::io::Read;
                    if !args.is_empty() {
                        return err(format!(
                            "{}: `read_all`/`patha_sarvam` expects 0 arguments, got {}",
                            line,
                            args.len()
                        ));
                    }
                    let mut buf = String::new();
                    return match std::io::stdin().read_to_string(&mut buf) {
                        Ok(_) => Ok(Value::Str(buf)),
                        Err(e) => err(format!("{}: cannot read standard input: {}", line, e)),
                    };
                }
                "read_lines" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `read_lines`/`patha_panktayah` expects 1 argument (path), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `read_lines`/`patha_panktayah` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let text = match std::fs::read_to_string(&path) {
                        Ok(t) => t,
                        Err(e) => {
                            return err(format!("{}: cannot read file `{}`: {}", line, path, e))
                        }
                    };
                    let bytes = text.as_bytes();
                    let mut items = Vec::new();
                    let mut start = 0usize;
                    for i in 0..bytes.len() {
                        if bytes[i] == b'\n' {
                            let mut end = i;
                            if end > start && bytes[end - 1] == b'\r' {
                                end -= 1;
                            }
                            items.push(Value::Str(text[start..end].to_string()));
                            start = i + 1;
                        }
                    }
                    if start < bytes.len() {
                        let mut end = bytes.len();
                        if end > start && bytes[end - 1] == b'\r' {
                            end -= 1;
                        }
                        items.push(Value::Str(text[start..end].to_string()));
                    }
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                        elem: Type::Str,
                        items,
                    }))));
                }
                "env" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `env`/`paryavarana` expects 1 argument (name), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let name = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `env`/`paryavarana` expects a Str name, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return match std::env::var(&name) {
                        Ok(v) => Ok(Value::Str(v)),
                        Err(std::env::VarError::NotPresent) => Ok(Value::Str(String::new())),
                        Err(std::env::VarError::NotUnicode(_)) => err(format!(
                            "{}: environment variable `{}` is not valid UTF-8",
                            line, name
                        )),
                    };
                }
                "env_exists" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `env_exists`/`paryavarana_asti` expects 1 argument (name), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(name) => Ok(Value::Bool(std::env::var_os(name).is_some())),
                        other => err(format!(
                            "{}: `env_exists`/`paryavarana_asti` expects a Str name, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "write_lines" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `write_lines`/`likh_panktayah` expects 2 arguments (path, lines), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let path = match &args[0] {
                        Value::Str(s) => s.clone(),
                        other => {
                            return err(format!(
                                "{}: `write_lines`/`likh_panktayah` expects a Str path, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let items = match &args[1] {
                        Value::Array(a) => {
                            let b = a.borrow();
                            if b.elem != Type::Str {
                                return err(format!(
                                    "{}: `write_lines`/`likh_panktayah` expects a [Str] array of lines, found [{}]",
                                    line,
                                    type_name(&b.elem)
                                ));
                            }
                            b.items.clone()
                        }
                        other => {
                            return err(format!(
                                "{}: `write_lines`/`likh_panktayah` expects a [Str] array of lines, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut out = String::new();
                    for v in &items {
                        if let Value::Str(s) = v {
                            out.push_str(s);
                            out.push('\n');
                        }
                    }
                    return match std::fs::write(&path, out) {
                        Ok(()) => Ok(Value::Unit),
                        Err(e) => err(format!("{}: cannot write file `{}`: {}", line, path, e)),
                    };
                }
                "to_upper" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_upper`/`maha_akshara` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Str(s.to_ascii_uppercase())),
                        other => err(format!(
                            "{}: `to_upper`/`maha_akshara` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "to_lower" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `to_lower`/`laghu_akshara` expects 1 argument (string), got {}",
                            line,
                            args.len()
                        ));
                    }
                    return match &args[0] {
                        Value::Str(s) => Ok(Value::Str(s.to_ascii_lowercase())),
                        other => err(format!(
                            "{}: `to_lower`/`laghu_akshara` expects a Str, found {}",
                            line,
                            other.ty_name()
                        )),
                    };
                }
                "map_set" => {
                    if args.len() != 3 {
                        return err(format!(
                            "{}: `map_set` expects 3 arguments (map, key, value), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m.clone(),
                        other => {
                            return err(format!(
                                "{}: `map_set` expects a Map, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let key = match &args[1] {
                        Value::Str(k) => k.clone(),
                        other => {
                            return err(format!(
                                "{}: `map_set` key must be Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let val = args[2].clone();
                    let mut b = m.borrow_mut();
                    if val.type_of() != b.val {
                        let expected = type_name(&b.val);
                        return err(format!(
                            "{}: `map_set` expects a value of type {}, found {}",
                            line,
                            expected,
                            val.ty_name()
                        ));
                    }
                    if let Some((_, slot)) = b.entries.iter_mut().find(|(k, _)| k == &key) {
                        *slot = val;
                    } else {
                        b.entries.push((key, val));
                    }
                    return Ok(Value::Unit);
                }
                "map_get" | "map_remove" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `{}` expects 2 arguments (map, key), got {}",
                            line,
                            canon,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m.clone(),
                        other => {
                            return err(format!(
                                "{}: `{}` expects a Map, found {}",
                                line,
                                canon,
                                other.ty_name()
                            ))
                        }
                    };
                    let key = match &args[1] {
                        Value::Str(k) => k.clone(),
                        other => {
                            return err(format!(
                                "{}: `{}` key must be Str, found {}",
                                line,
                                canon,
                                other.ty_name()
                            ))
                        }
                    };
                    let mut b = m.borrow_mut();
                    let found = if canon == "map_remove" {
                        match b.entries.iter().position(|(k, _)| k == &key) {
                            Some(i) => Some(b.entries.remove(i).1),
                            None => None,
                        }
                    } else {
                        b.entries
                            .iter()
                            .find(|(k, _)| k == &key)
                            .map(|(_, v)| v.clone())
                    };
                    let inner = b.val.clone();
                    drop(b);
                    let ev = match found {
                        Some(v) => EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![inner],
                            variant: "Some".to_string(),
                            fields: vec![v],
                        },
                        None => EnumVal {
                            name: "Option".to_string(),
                            type_args: vec![inner],
                            variant: "None".to_string(),
                            fields: Vec::new(),
                        },
                    };
                    return Ok(Value::Enum(ev));
                }
                "map_has" => {
                    if args.len() != 2 {
                        return err(format!(
                            "{}: `map_has` expects 2 arguments (map, key), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m,
                        other => {
                            return err(format!(
                                "{}: `map_has` expects a Map, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    let key = match &args[1] {
                        Value::Str(k) => k,
                        other => {
                            return err(format!(
                                "{}: `map_has` key must be Str, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    return Ok(Value::Bool(
                        m.borrow().entries.iter().any(|(k, _)| k == key),
                    ));
                }
                "map_keys" | "map_values" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `{}` expects 1 argument (map), got {}",
                            line,
                            canon,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m,
                        other => {
                            return err(format!(
                                "{}: `{}` expects a Map, found {}",
                                line,
                                canon,
                                other.ty_name()
                            ))
                        }
                    };
                    let b = m.borrow();
                    if canon == "map_keys" {
                        let items = b
                            .entries
                            .iter()
                            .map(|(k, _)| Value::Str(k.clone()))
                            .collect();
                        return Ok(Value::Array(Rc::new(RefCell::new(ArrVal {
                            elem: Type::Str,
                            items,
                        }))));
                    }
                    let elem = b.val.clone();
                    let items = b.entries.iter().map(|(_, v)| v.clone()).collect();
                    return Ok(Value::Array(Rc::new(RefCell::new(ArrVal { elem, items }))));
                }
                "map_clear" => {
                    if args.len() != 1 {
                        return err(format!(
                            "{}: `map_clear` expects 1 argument (map), got {}",
                            line,
                            args.len()
                        ));
                    }
                    let m = match &args[0] {
                        Value::Map(m) => m,
                        other => {
                            return err(format!(
                                "{}: `map_clear` expects a Map, found {}",
                                line,
                                other.ty_name()
                            ))
                        }
                    };
                    m.borrow_mut().entries.clear();
                    return Ok(Value::Unit);
                }
                _ => {}
            }
        }

        if !self.fns.contains_key(name) {
            if let Some(b) = self.lookup_opt(name) {
                return match b.value {
                    Value::Closure(c) => self.call_closure(c, args, line),
                    other => err(format!(
                        "{}: `{}` has type {} and is not callable",
                        line,
                        name,
                        other.ty_name()
                    )),
                };
            }
        }
        let f = match self.fns.get(name) {
            Some(f) => *f,
            None => return err(format!("{}: undefined function `{}`", line, name)),
        };
        if args.len() != f.params.len() {
            return err(format!(
                "{}: function `{}` expects {} argument(s), got {}",
                line,
                name,
                f.params.len(),
                args.len()
            ));
        }
        if !f.type_params.is_empty() {
            // Infer the concrete type arguments from the evaluated arguments,
            // substitute them into the function, and run that instance.
            let mut map: HashMap<String, Type> = HashMap::new();
            if !type_args.is_empty() {
                if type_args.len() != f.type_params.len() {
                    return err(format!(
                        "{}: generic function `{}` expects {} type argument(s), got {}",
                        line,
                        display_source_name(name),
                        f.type_params.len(),
                        type_args.len()
                    ));
                }
                for (tp, t) in f.type_params.iter().zip(type_args.iter()) {
                    map.insert(tp.clone(), t.clone());
                }
            }
            for (p, a) in f.params.iter().zip(args.iter()) {
                let pt = match &p.ty {
                    Some(t) => t,
                    None => {
                        return err(format!(
                            "{}: generic function `{}` needs a type annotation on parameter `{}`",
                            line, name, p.name
                        ))
                    }
                };
                unify_type(pt, &a.type_of(), &mut map).map_err(|e| {
                    EvalErr::Error(format!(
                        "{}: argument of type {} passed to parameter `{}` of function `{}`: {}",
                        line,
                        a.ty_name(),
                        p.name,
                        name,
                        e
                    ))
                })?;
            }
            let missing: Vec<&str> = f
                .type_params
                .iter()
                .filter(|tp| !map.contains_key(*tp))
                .map(|s| s.as_str())
                .collect();
            if !missing.is_empty() {
                return err(format!(
                    "{}: cannot infer type parameter(s) {} for function `{}`; use a parameter whose type mentions them",
                    line,
                    missing.iter().map(|m| format!("`{}`", m)).collect::<Vec<_>>().join(", "),
                    name
                ));
            }
            let concrete = subst_fn_def(f, &map);
            return self.invoke_fn_with_captures(&concrete, name, args, &[], line);
        }
        self.invoke_fn_with_captures(f, name, args, &[], line)
    }

    fn invoke_fn_with_captures(
        &mut self,
        f: &FnDef,
        name: &str,
        args: Vec<Value>,
        captures: &[(String, Value, Type)],
        line: usize,
    ) -> EvalResult {
        if self.depth >= MAX_DEPTH {
            return err(format!("{}: maximum recursion depth exceeded", line));
        }
        let mut scope = Scope::new();
        for (p, a) in f.params.iter().zip(args) {
            let ty = match &p.ty {
                Some(t) => {
                    let at = a.type_of();
                    if at != *t {
                        return err(format!(
                            "{}: argument of type {} passed to parameter `{}` of function `{}`, which expects {}",
                            line,
                            type_name(&at),
                            p.name,
                            name,
                            type_name(t)
                        ));
                    }
                    t.clone()
                }
                None => a.type_of(),
            };
            scope.insert(
                p.name.clone(),
                Binding {
                    value: a,
                    mutable: false,
                    ty,
                },
            );
        }
        let expected_ret = f.ret.clone().unwrap_or(Type::Unit);
        let pushed_caps = !captures.is_empty();
        if pushed_caps {
            let mut cap_scope = Scope::new();
            for (n, v, t) in captures {
                cap_scope.insert(
                    n.clone(),
                    Binding {
                        value: v.clone(),
                        mutable: false,
                        ty: t.clone(),
                    },
                );
            }
            self.scopes.push(cap_scope);
        }
        self.scopes.push(scope);
        self.depth += 1;
        self.ret_stack.push(expected_ret.clone());
        let r = self.exec_block_expected(&f.body, false, Some(&expected_ret));
        self.ret_stack.pop();
        self.depth -= 1;
        self.scopes.pop();
        if pushed_caps {
            self.scopes.pop();
        }
        let got = match r {
            Ok(v) => v,
            Err(EvalErr::Return(v)) => v,
            Err(EvalErr::Break(lbl)) => {
                return err(format!("{}: {}", line, loop_control_error("break", &lbl)))
            }
            Err(EvalErr::Continue(lbl)) => {
                return err(format!(
                    "{}: {}",
                    line,
                    loop_control_error("continue", &lbl)
                ))
            }
            Err(EvalErr::Error(e)) => return Err(EvalErr::Error(e)),
        };
        let got_ty = got.type_of();
        if got_ty != expected_ret {
            return err(format!(
                "{}: function `{}` returns {} but produced {}",
                line,
                name,
                type_name(&expected_ret),
                type_name(&got_ty)
            ));
        }
        Ok(got)
    }
}

fn as_num(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

fn type_error<T>(op: BinOp, l: &Value, r: &Value, line: usize) -> Result<T, EvalErr> {
    err(format!(
        "{}: cannot apply `{}` to {} and {}",
        line,
        op.symbol(),
        l.ty_name(),
        r.ty_name()
    ))
}

fn enum_field_kind(t: &Type) -> FieldKind {
    match t {
        Type::Int => FieldKind::Int,
        Type::Float => FieldKind::Float,
        Type::Bool => FieldKind::Bool,
        Type::Str => FieldKind::Str,
        _ => FieldKind::NonScalar,
    }
}

fn match_enum_pattern(
    pattern: &Pattern,
    ev: &EnumVal,
    ed: &EnumDef,
    bound: &mut Vec<(String, Value, Type)>,
) -> bool {
    match pattern {
        Pattern::Wildcard { .. } => true,
        Pattern::Variant {
            variant, fields, ..
        } => {
            if &ev.variant != variant {
                return false;
            }
            let vd = ed
                .variants
                .iter()
                .find(|v| &v.name == variant)
                .expect("validated variant");
            let before = bound.len();
            for (i, fp) in fields.iter().enumerate() {
                let val = &ev.fields[i];
                match fp {
                    PayloadPattern::Wildcard => {}
                    PayloadPattern::Binding(name) => {
                        bound.push((name.clone(), val.clone(), vd.fields[i].clone()));
                    }
                    PayloadPattern::Int(n) => {
                        if !matches!(val, Value::Int(x) if x == n) {
                            bound.truncate(before);
                            return false;
                        }
                    }
                    PayloadPattern::Float(f) => {
                        if !matches!(val, Value::Float(x) if x == f) {
                            bound.truncate(before);
                            return false;
                        }
                    }
                    PayloadPattern::Bool(b) => {
                        if !matches!(val, Value::Bool(x) if x == b) {
                            bound.truncate(before);
                            return false;
                        }
                    }
                    PayloadPattern::Str(s) => {
                        if !matches!(val, Value::Str(x) if x == s) {
                            bound.truncate(before);
                            return false;
                        }
                    }
                }
            }
            true
        }
        Pattern::Or { alternatives, .. } => alternatives
            .iter()
            .any(|alt| match_enum_pattern(alt, ev, ed, bound)),
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        (Value::Enum(x), Value::Enum(y)) => enum_values_equal(x, y),
        (Value::Struct(x), Value::Struct(y)) => {
            x.name == y.name
                && x.type_args == y.type_args
                && x.fields.len() == y.fields.len()
                && x.fields
                    .iter()
                    .zip(y.fields.iter())
                    .all(|((xn, xv), (yn, yv))| xn == yn && values_equal(xv, yv))
        }
        (Value::Array(x), Value::Array(y)) => {
            let xb = x.borrow();
            let yb = y.borrow();
            xb.elem == yb.elem
                && xb.items.len() == yb.items.len()
                && xb
                    .items
                    .iter()
                    .zip(yb.items.iter())
                    .all(|(u, v)| values_equal(u, v))
        }
        (Value::Map(x), Value::Map(y)) => {
            let xb = x.borrow();
            let yb = y.borrow();
            xb.val == yb.val
                && xb.entries.len() == yb.entries.len()
                && xb.entries.iter().all(|(k, v)| {
                    yb.entries
                        .iter()
                        .find(|(yk, _)| yk == k)
                        .map(|(_, yv)| values_equal(v, yv))
                        .unwrap_or(false)
                })
        }
        (Value::Tuple(x), Value::Tuple(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(u, v)| values_equal(u, v))
        }
        (Value::Closure(x), Value::Closure(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

fn enum_values_equal(a: &EnumVal, b: &EnumVal) -> bool {
    if a.name != b.name
        || a.type_args != b.type_args
        || a.variant != b.variant
        || a.fields.len() != b.fields.len()
    {
        return false;
    }
    a.fields
        .iter()
        .zip(b.fields.iter())
        .all(|(x, y)| values_equal(x, y))
}

fn apply_binary(op: BinOp, l: Value, r: Value, line: usize) -> EvalResult {
    use BinOp::*;
    use Value::*;

    match (&l, &r) {
        (Str(a), Str(b)) => {
            return match op {
                Add => Ok(Str(format!("{}{}", a, b))),
                Eq => Ok(Bool(a == b)),
                Ne => Ok(Bool(a != b)),
                Lt => Ok(Bool(a < b)),
                Le => Ok(Bool(a <= b)),
                Gt => Ok(Bool(a > b)),
                Ge => Ok(Bool(a >= b)),
                _ => type_error(op, &l, &r, line),
            };
        }
        (Bool(a), Bool(b)) => {
            return match op {
                Eq => Ok(Bool(a == b)),
                Ne => Ok(Bool(a != b)),
                _ => type_error(op, &l, &r, line),
            };
        }
        (Int(a), Int(b)) => {
            let res = match op {
                Add => Int(a.wrapping_add(*b)),
                Sub => Int(a.wrapping_sub(*b)),
                Mul => Int(a.wrapping_mul(*b)),
                Div => {
                    if *b == 0 {
                        return err(format!("{}: division by zero", line));
                    }
                    Int(a.wrapping_div(*b))
                }
                Mod => {
                    if *b == 0 {
                        return err(format!("{}: remainder by zero", line));
                    }
                    Int(a.wrapping_rem(*b))
                }
                Eq => Bool(a == b),
                Ne => Bool(a != b),
                Lt => Bool(a < b),
                Le => Bool(a <= b),
                Gt => Bool(a > b),
                Ge => Bool(a >= b),
                And | Or => return type_error(op, &l, &r, line),
            };
            return Ok(res);
        }
        (Int(_), Float(_)) | (Float(_), Int(_)) | (Float(_), Float(_)) => {
            let a = as_num(&l).unwrap();
            let b = as_num(&r).unwrap();
            let res = match op {
                Add => Float(a + b),
                Sub => Float(a - b),
                Mul => Float(a * b),
                Div => Float(a / b),
                Mod => return type_error(op, &l, &r, line),
                Eq => Bool(a == b),
                Ne => Bool(a != b),
                Lt => Bool(a < b),
                Le => Bool(a <= b),
                Gt => Bool(a > b),
                Ge => Bool(a >= b),
                And | Or => return type_error(op, &l, &r, line),
            };
            return Ok(res);
        }
        (Enum(a), Enum(b)) => {
            if a.name != b.name || a.type_args != b.type_args {
                return type_error(op, &l, &r, line);
            }
            let equal = enum_values_equal(a, b);
            return match op {
                Eq => Ok(Bool(equal)),
                Ne => Ok(Bool(!equal)),
                _ => type_error(op, &l, &r, line),
            };
        }
        (Struct(a), Struct(b)) => {
            if a.name != b.name {
                return type_error(op, &l, &r, line);
            }
            let equal = values_equal(&l, &r);
            return match op {
                Eq => Ok(Bool(equal)),
                Ne => Ok(Bool(!equal)),
                _ => type_error(op, &l, &r, line),
            };
        }
        (Array(_), Array(_)) | (Map(_), Map(_)) => {
            if l.type_of() != r.type_of() {
                return type_error(op, &l, &r, line);
            }
            let equal = values_equal(&l, &r);
            return match op {
                Eq => Ok(Bool(equal)),
                Ne => Ok(Bool(!equal)),
                _ => type_error(op, &l, &r, line),
            };
        }
        (Tuple(_), Tuple(_)) => {
            if l.type_of() != r.type_of() {
                return type_error(op, &l, &r, line);
            }
            let equal = values_equal(&l, &r);
            return match op {
                Eq => Ok(Bool(equal)),
                Ne => Ok(Bool(!equal)),
                _ => type_error(op, &l, &r, line),
            };
        }
        (Closure(_), Closure(_)) => {
            if l.type_of() != r.type_of() {
                return type_error(op, &l, &r, line);
            }
            let equal = values_equal(&l, &r);
            return match op {
                Eq => Ok(Bool(equal)),
                Ne => Ok(Bool(!equal)),
                _ => type_error(op, &l, &r, line),
            };
        }
        _ => {}
    }
    type_error(op, &l, &r, line)
}

/// String form of a scalar value (the same set accepted by `to_str`).
fn scalar_to_string(v: &Value) -> Option<String> {
    match v {
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(format!("{}", f)),
        Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_string()),
        Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

/// Template expansion for `fmt`: `{}` takes arguments in order, `{N}` picks
/// argument N (0-based), `{{` / `}}` are literal braces, and every argument
/// must be used.
fn format_template(tmpl: &str, parts: &[String], line: usize) -> Result<String, String> {
    let chars: Vec<char> = tmpl.chars().collect();
    let mut out = String::new();
    let mut used = vec![false; parts.len()];
    let mut next = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' {
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                out.push('{');
                i += 2;
                continue;
            }
            let mut j = i + 1;
            let mut idx: Option<usize> = None;
            if j < chars.len() && chars[j] == '}' {
                idx = Some(next);
                next += 1;
                j += 1;
            } else {
                let start = j;
                let mut v: usize = 0;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    let d = chars[j] as usize - '0' as usize;
                    v = v.saturating_mul(10).saturating_add(d);
                    j += 1;
                }
                if j > start && j < chars.len() && chars[j] == '}' {
                    idx = Some(v);
                    j += 1;
                }
            }
            let Some(k) = idx else {
                return Err(format!(
                    "{}: invalid format placeholder in format string",
                    line
                ));
            };
            if k >= parts.len() {
                return Err(format!(
                    "{}: not enough arguments for format placeholder",
                    line
                ));
            }
            out.push_str(&parts[k]);
            used[k] = true;
            i = j;
        } else if c == '}' {
            if i + 1 < chars.len() && chars[i + 1] == '}' {
                out.push('}');
                i += 2;
                continue;
            }
            return Err(format!("{}: unmatched `}}` in format string", line));
        } else {
            out.push(c);
            i += 1;
        }
    }
    for (k, u) in used.iter().enumerate() {
        if !*u {
            return Err(format!("{}: format argument {} is never used", line, k + 1));
        }
    }
    Ok(out)
}
