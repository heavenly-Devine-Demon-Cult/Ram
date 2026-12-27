use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CType {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    /// Opaque C pointer handle (`void*`), never dereferenced by RAM code.
    RawPtr,
    ArrInt,
    ArrFloat,
    ArrBool,
    ArrStr,
    ArrStruct(&'static str),
    ArrEnum(&'static str),
    /// Array whose element is itself an array (or another nested/reference value).
    ArrNested(&'static CType),
    /// Built-in string-keyed map with a statically known value type.
    Map(&'static CType),
    /// Built-in lazy iterator with a statically known item type (`RamIter*`).
    Iter(&'static CType),
    /// Explicit trait object (`dyn Trait`), represented as a heap handle.
    Dyn(&'static str),
    /// User-defined struct type; carries the source name (interned for the
    /// lifetime of the compiler process).
    Struct(&'static str),
    /// User-defined enum type (tag + payload slots).
    Enum(&'static str),
    /// Immutable tuple value. Elements are stored in a GC-managed RamTuple;
    /// the slice is leaked so CType can stay Copy.
    Tuple(&'static [CType]),
    /// First-class function value: parameters and return type, both leaked so
    /// CType can stay Copy. At runtime this is a GC-managed RamClosure pointer.
    Func(&'static [CType], &'static CType),
}

pub(crate) fn func_ct(params: Vec<CType>, ret: CType) -> CType {
    CType::Func(
        Box::leak(params.into_boxed_slice()),
        Box::leak(Box::new(ret)),
    )
}

pub(crate) fn struct_tag(name: &str) -> CType {
    CType::Struct(Box::leak(name.to_string().into_boxed_str()))
}

pub(crate) fn struct_print_fn(name: &str) -> String {
    format!("ram_print_s_{}", mangle(name))
}

pub(crate) fn struct_eq_fn(name: &str) -> String {
    format!("ram_eq_s_{}", mangle(name))
}

pub(crate) fn enum_tag(name: &str) -> CType {
    CType::Enum(Box::leak(name.to_string().into_boxed_str()))
}

pub(crate) fn enum_print_fn(name: &str) -> String {
    format!("ram_print_e_{}", mangle(name))
}

pub(crate) fn enum_eq_fn(name: &str) -> String {
    format!("ram_eq_e_{}", mangle(name))
}

pub(crate) fn enum_arr_index_fn(name: &str) -> String {
    format!("ram_arr_index_e_{}", mangle(name))
}

pub(crate) fn enum_arr_print_fn(name: &str) -> String {
    format!("ram_print_arr_e_{}", mangle(name))
}

pub(crate) fn c_int_lit(n: i64) -> String {
    if n == i64::MIN {
        "((int64_t)(-9223372036854775807LL - 1))".to_string()
    } else {
        format!("((int64_t){}LL)", n)
    }
}

pub(crate) fn c_float_lit(f: f64) -> String {
    if f.is_nan() {
        "(0.0/0.0)".to_string()
    } else if f.is_infinite() {
        if f.is_sign_negative() {
            "(-1.0/0.0)".to_string()
        } else {
            "(1.0/0.0)".to_string()
        }
    } else {
        format!("({:?})", f)
    }
}

/// C lvalue/field reference for a struct field (fields are `f_<mangled>` so
/// source field names never collide with C keywords).
pub(crate) fn c_field(base: &str, field: &str) -> String {
    format!("{}.f_{}", base, mangle(field))
}

impl CType {
    pub(crate) fn c_name(self) -> String {
        match self {
            CType::Int => "int64_t".to_string(),
            CType::Float => "double".to_string(),
            CType::Bool => "bool".to_string(),
            CType::Str => "const char*".to_string(),
            CType::Unit => "void".to_string(),
            CType::RawPtr => "void*".to_string(),
            CType::ArrInt
            | CType::ArrFloat
            | CType::ArrBool
            | CType::ArrStr
            | CType::ArrStruct(_)
            | CType::ArrEnum(_)
            | CType::ArrNested(_) => "RamArr*".to_string(),
            CType::Map(_) => "RamMap*".to_string(),
            CType::Iter(_) => "RamIter*".to_string(),
            CType::Dyn(_) => "RamDyn*".to_string(),
            CType::Struct(n) => format!("RamS_{}", mangle(n)),
            CType::Enum(n) => format!("RamE_{}", mangle(n)),
            CType::Tuple(_) => "RamTuple*".to_string(),
            CType::Func(_, _) => "RamClosure*".to_string(),
        }
    }

    pub(crate) fn name(self) -> String {
        match self {
            CType::Int => "Int".to_string(),
            CType::Float => "Float".to_string(),
            CType::Bool => "Bool".to_string(),
            CType::Str => "Str".to_string(),
            CType::Unit => "Unit".to_string(),
            CType::RawPtr => "RawPtr".to_string(),
            CType::ArrInt => "[Int]".to_string(),
            CType::ArrFloat => "[Float]".to_string(),
            CType::ArrBool => "[Bool]".to_string(),
            CType::ArrStr => "[Str]".to_string(),
            CType::ArrStruct(n) => format!("[{}]", n),
            CType::ArrEnum(n) => format!("[{}]", n),
            CType::ArrNested(inner) => format!("[{}]", inner.name()),
            CType::Map(inner) => format!("Map<{}>", inner.name()),
            CType::Iter(inner) => format!("Iterator<{}>", inner.name()),
            CType::Dyn(trait_name) => format!("dyn {}", strip_module_prefixes(trait_name)),
            CType::Struct(n) => n.to_string(),
            CType::Enum(n) => n.to_string(),
            CType::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(|t| t.name()).collect();
                if elems.len() == 1 {
                    format!("({},)", parts[0])
                } else {
                    format!("({})", parts.join(", "))
                }
            }
            CType::Func(params, ret) => {
                let ps = params
                    .iter()
                    .map(|t| t.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                if *ret == CType::Unit {
                    format!("fn({})", ps)
                } else {
                    format!("fn({}) -> {}", ps, ret.name())
                }
            }
        }
    }

    pub(crate) fn is_num(self) -> bool {
        matches!(self, CType::Int | CType::Float)
    }

    pub(crate) fn is_array(self) -> bool {
        matches!(
            self,
            CType::ArrInt
                | CType::ArrFloat
                | CType::ArrBool
                | CType::ArrStr
                | CType::ArrStruct(_)
                | CType::ArrEnum(_)
                | CType::ArrNested(_)
        )
    }

    /// Element type for array types.
    pub(crate) fn elem(self) -> Option<CType> {
        match self {
            CType::ArrInt => Some(CType::Int),
            CType::ArrFloat => Some(CType::Float),
            CType::ArrBool => Some(CType::Bool),
            CType::ArrStr => Some(CType::Str),
            CType::ArrStruct(n) => Some(CType::Struct(n)),
            CType::ArrEnum(n) => Some(CType::Enum(n)),
            CType::ArrNested(inner) => Some(*inner),
            _ => None,
        }
    }

    pub(crate) fn from_elem(e: CType) -> Option<CType> {
        match e {
            CType::Int => Some(CType::ArrInt),
            CType::Float => Some(CType::ArrFloat),
            CType::Bool => Some(CType::ArrBool),
            CType::Str => Some(CType::ArrStr),
            CType::Struct(n) => Some(CType::ArrStruct(n)),
            CType::Enum(n) => Some(CType::ArrEnum(n)),
            CType::ArrNested(_) => Some(CType::ArrNested(Box::leak(Box::new(e)))),
            CType::ArrInt
            | CType::ArrFloat
            | CType::ArrBool
            | CType::ArrStr
            | CType::ArrStruct(_)
            | CType::ArrEnum(_)
            | CType::Map(_)
            | CType::Iter(_)
            | CType::Dyn(_)
            | CType::Tuple(_)
            | CType::Func(_, _)
            | CType::RawPtr => Some(CType::ArrNested(Box::leak(Box::new(e)))),
            _ => None,
        }
    }

    pub(crate) fn default_value(self) -> String {
        match self {
            CType::Int => "((int64_t)0)".to_string(),
            CType::Float => "0.0".to_string(),
            CType::Bool => "false".to_string(),
            CType::Str => "\"\"".to_string(),
            CType::Unit => String::new(),
            CType::RawPtr => "((void*)0)".to_string(),
            CType::ArrInt
            | CType::ArrFloat
            | CType::ArrBool
            | CType::ArrStr
            | CType::ArrStruct(_)
            | CType::ArrEnum(_)
            | CType::ArrNested(_) => "((RamArr*)0)".to_string(),
            CType::Map(_) => "((RamMap*)0)".to_string(),
            CType::Iter(_) => "((RamIter*)0)".to_string(),
            CType::Dyn(_) => "((RamDyn*)0)".to_string(),
            CType::Struct(_) | CType::Enum(_) => format!("({}){{0}}", self.c_name()),
            CType::Tuple(_) => "((RamTuple*)0)".to_string(),
            CType::Func(_, _) => "((RamClosure*)0)".to_string(),
        }
    }
}

/// Convert an AST type into a backend type. `structs` only needs to contain the
/// declared struct names (its value type is irrelevant). Built-in `Option<T>`
/// and `Result<T, E>` are registered as concrete enum instances in `enums` on
/// demand, so their logical name (for example `Result<Int, Str>`) is also the
/// key used by typedefs, helpers and diagnostics.
pub(crate) fn to_ctype<K>(
    t: &Type,
    structs: &HashMap<String, K>,
    enums: &mut HashMap<String, EnumInfo>,
) -> Result<CType, String> {
    match t {
        Type::Int => Ok(CType::Int),
        Type::Float => Ok(CType::Float),
        Type::Bool => Ok(CType::Bool),
        Type::Str => Ok(CType::Str),
        Type::Unit => Ok(CType::Unit),
        Type::RawPtr => Ok(CType::RawPtr),
        Type::Array(inner) => {
            let inner_ct = to_ctype(inner, structs, enums)?;
            CType::from_elem(inner_ct).ok_or_else(|| {
                format!(
                    "arrays of {} are not supported in compiled mode yet",
                    inner_ct.name()
                )
            })
        }
        Type::Tuple(elems) => {
            let mut cts = Vec::with_capacity(elems.len());
            for e in elems {
                let ct = to_ctype(e, structs, enums)?;
                if ct == CType::Unit {
                    return Err("Unit cannot be a tuple element".to_string());
                }
                cts.push(ct);
            }
            Ok(CType::Tuple(Box::leak(cts.into_boxed_slice())))
        }
        Type::Struct(name) => {
            if structs.contains_key(name.as_str()) {
                Ok(struct_tag(name))
            } else if enums.contains_key(name.as_str()) {
                Ok(enum_tag(name))
            } else {
                Err(format!("unknown struct type `{}`", name))
            }
        }
        Type::Generic(name, args) => {
            let mut parts = Vec::new();
            for a in args {
                parts.push(a.key());
            }
            let key = format!("{}<{}>", name, parts.join(", "));
            if structs.contains_key(&key) || enums.contains_key(&key) {
                if enums.contains_key(&key) {
                    Ok(enum_tag(&key))
                } else {
                    Ok(struct_tag(&key))
                }
            } else {
                Err(format!("unknown generic type `{}`", t.display()))
            }
        }
        Type::Func(params, ret) => {
            let mut cps = Vec::with_capacity(params.len());
            for p in params {
                let cp = to_ctype(p, structs, enums)?;
                if cp == CType::Unit {
                    return Err("function parameter cannot have type Unit".to_string());
                }
                cps.push(cp);
            }
            let cr = to_ctype(ret, structs, enums)?;
            Ok(func_ct(cps, cr))
        }
        Type::Param(name) => Err(format!("unresolved generic type parameter `{}`", name)),
        Type::Associated { base, name } => Err(format!(
            "unresolved associated type projection `{}::{}`",
            base.display(),
            name
        )),
        Type::Option(inner) => {
            let it = to_ctype(inner, structs, enums)?;
            if it == CType::Unit {
                return Err(
                    "Option<Unit> is not supported (Unit cannot be stored in an enum)".to_string(),
                );
            }
            let name = t.key();
            if !enums.contains_key(&name) {
                enums.insert(
                    name.clone(),
                    EnumInfo {
                        variants: vec![
                            VariantInfo {
                                name: "Some".to_string(),
                                fields: vec![it],
                            },
                            VariantInfo {
                                name: "None".to_string(),
                                fields: vec![],
                            },
                        ],
                    },
                );
            }
            Ok(enum_tag(&name))
        }
        Type::Result(ok, err) => {
            let okt = to_ctype(ok, structs, enums)?;
            let errt = to_ctype(err, structs, enums)?;
            if okt == CType::Unit || errt == CType::Unit {
                return Err("Result payload types cannot be Unit".to_string());
            }
            let name = t.key();
            if !enums.contains_key(&name) {
                enums.insert(
                    name.clone(),
                    EnumInfo {
                        variants: vec![
                            VariantInfo {
                                name: "Ok".to_string(),
                                fields: vec![okt],
                            },
                            VariantInfo {
                                name: "Err".to_string(),
                                fields: vec![errt],
                            },
                        ],
                    },
                );
            }
            Ok(enum_tag(&name))
        }
        Type::Map(inner) => {
            let it = to_ctype(inner, structs, enums)?;
            if it == CType::Unit {
                return Err("Map<Unit> is not supported (map values cannot be Unit)".to_string());
            }
            Ok(CType::Map(Box::leak(Box::new(it))))
        }
        Type::Iter(inner) => {
            let it = to_ctype(inner, structs, enums)?;
            if it == CType::Unit {
                return Err(
                    "Iterator<Unit> is not supported (iterator items cannot be Unit)".to_string(),
                );
            }
            Ok(CType::Iter(Box::leak(Box::new(it))))
        }
        Type::Dyn(trait_name) => Ok(CType::Dyn(Box::leak(trait_name.clone().into_boxed_str()))),
    }
}

#[derive(Clone)]
pub(crate) struct Var {
    pub(crate) ty: CType,
    pub(crate) mutable: bool,
    /// For captured variables, a direct C expression reading the closure
    /// environment slot instead of a C local variable.
    pub(crate) c_expr: Option<String>,
}

impl Var {
    pub(crate) fn local(ty: CType, mutable: bool) -> Var {
        Var {
            ty,
            mutable,
            c_expr: None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct FnInfo {
    pub(crate) params: Vec<(String, CType)>,
    pub(crate) ret: CType,
    /// True when the first parameter is a `mut self` receiver passed by pointer.
    pub(crate) mutable_receiver: bool,
    /// True for `async fn`: a direct call spawns a task and returns an Int handle.
    pub(crate) is_async: bool,
}

/// A foreign C declaration collected from an `extern "C"` block.
#[derive(Clone)]
pub(crate) struct ExternFnInfo {
    pub(crate) symbol: String,
    pub(crate) params: Vec<(String, CType)>,
    pub(crate) ret: CType,
}

#[derive(Clone)]
pub(crate) struct StructInfo {
    pub(crate) fields: Vec<(String, CType)>,
}

#[derive(Clone)]
pub(crate) struct VariantInfo {
    pub(crate) name: String,
    pub(crate) fields: Vec<CType>,
}

#[derive(Clone)]
pub(crate) struct EnumInfo {
    pub(crate) variants: Vec<VariantInfo>,
}
