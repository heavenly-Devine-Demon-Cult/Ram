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
use crate::match_check::{check_match, pattern_bindings, MatchTypes, ScalarKind, TypeKind};

mod analyze;
mod call;
mod decl;
mod exec;
mod iter;
mod match_validate;
mod pattern;
mod state;
mod stdlib_call;
mod traits;
mod values;

pub(crate) use analyze::*;
pub use analyze::{run, run_test, static_validate, ReplSession};
pub(crate) use decl::*;
pub(crate) use match_validate::*;
pub(crate) use traits::{
    is_builtin_prelude_trait, trait_object_safety_error, validate_dyn_type, validate_traits,
};
pub(crate) use values::*;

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
/// `entries` keeps insertion order while `index` gives average O(1) key lookup.
/// Removing a key shifts `entries` and rebuilds the index, preserving order.
#[derive(Debug, Clone)]
pub struct MapVal {
    pub val: Type,
    pub entries: Vec<(String, Value)>,
    index: HashMap<String, usize>,
}

impl MapVal {
    pub(crate) fn new(val: Type) -> Self {
        Self {
            val,
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn rebuild_index(&mut self) {
        self.index.clear();
        for (i, (key, _)) in self.entries.iter().enumerate() {
            self.index.insert(key.clone(), i);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        self.index
            .get(key)
            .and_then(|&i| self.entries.get(i))
            .map(|(_, v)| v)
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub(crate) fn set(&mut self, key: String, value: Value) {
        if let Some(&i) = self.index.get(&key) {
            self.entries[i].1 = value;
        } else {
            let i = self.entries.len();
            self.index.insert(key.clone(), i);
            self.entries.push((key, value));
        }
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<Value> {
        let i = self.index.remove(key)?;
        let (_, value) = self.entries.remove(i);
        self.rebuild_index();
        Some(value)
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
}

/// Struct (record) value. Structs are value types: assigning or passing a
/// struct copies its fields (arrays stored inside still share their storage).
/// Lazy iterator value. Like arrays and maps, an iterator is a single-pass
/// reference handle shared by every copy of the value.
#[derive(Debug, Clone)]
pub struct IterVal {
    pub elem: Type,
    pub state: IterState,
}

#[derive(Debug, Clone)]
pub enum IterState {
    Array {
        arr: Rc<RefCell<ArrVal>>,
        idx: usize,
    },
    Str {
        chars: Vec<char>,
        idx: usize,
    },
    Map {
        map: Rc<RefCell<MapVal>>,
        idx: usize,
    },
    Range {
        cur: i64,
        end: i64,
    },
    MapFn {
        up: Rc<RefCell<IterVal>>,
        f: Rc<ClosureVal>,
    },
    Filter {
        up: Rc<RefCell<IterVal>>,
        pred: Rc<ClosureVal>,
    },
    Take {
        up: Rc<RefCell<IterVal>>,
        remaining: i64,
    },
    Skip {
        up: Rc<RefCell<IterVal>>,
        remaining: i64,
    },
    Zip {
        a: Rc<RefCell<IterVal>>,
        b: Rc<RefCell<IterVal>>,
    },
    Enumerate {
        up: Rc<RefCell<IterVal>>,
        idx: i64,
    },
    Chain {
        a: Rc<RefCell<IterVal>>,
        b: Rc<RefCell<IterVal>>,
        second: bool,
    },
    FlatMap {
        up: Rc<RefCell<IterVal>>,
        f: Rc<ClosureVal>,
        inner: Option<Rc<RefCell<ArrVal>>>,
        inner_idx: usize,
    },
}

/// Runtime trait-object handle. The boxed concrete value is shared, mirroring
/// the heap-boxed payload used by the native backend. Mutable receivers are
/// currently rejected by the object-safety rules.
#[derive(Clone, Debug)]
pub struct DynVal {
    pub trait_name: String,
    pub value: Value,
}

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
    /// Opaque native pointer handle. The interpreter does not call FFI, but
    /// conversions and equality behave like a machine-word pointer.
    RawPtr(usize),
    Array(Rc<RefCell<ArrVal>>),
    /// String-keyed map value (reference value).
    Map(Rc<RefCell<MapVal>>),
    /// Lazy iterator value (single-pass reference handle).
    Iter(Rc<RefCell<IterVal>>),
    /// Explicit trait-object value (`dyn Trait`).
    Dyn(Rc<RefCell<DynVal>>),
    /// Tuple value. Tuples are immutable, so sharing the vector is not observable.
    Tuple(Vec<Value>),
    Struct(StructVal),
    Enum(EnumVal),
    Closure(Rc<ClosureVal>),
}

impl Value {
    pub fn display(&self) -> String {
        match self {
            Value::Int(i) => i.to_string(),
            Value::Float(f) => format!("{}", f),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.clone(),
            Value::Unit => "()".to_string(),
            Value::RawPtr(p) => format!("0x{:x}", p),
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
            Value::Iter(_) => "<iterator>".to_string(),
            Value::Dyn(d) => format!("<dyn {}>", strip_module_prefixes(&d.borrow().trait_name)),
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

    pub(crate) fn type_of(&self) -> Type {
        match self {
            Value::Int(_) => Type::Int,
            Value::RawPtr(_) => Type::RawPtr,
            Value::Float(_) => Type::Float,
            Value::Bool(_) => Type::Bool,
            Value::Str(_) => Type::Str,
            Value::Unit => Type::Unit,
            Value::Array(a) => Type::Array(Box::new(a.borrow().elem.clone())),
            Value::Map(m) => Type::Map(Box::new(m.borrow().val.clone())),
            Value::Iter(it) => Type::Iter(Box::new(it.borrow().elem.clone())),
            Value::Dyn(d) => Type::Dyn(d.borrow().trait_name.clone()),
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

    pub(crate) fn ty_name(&self) -> String {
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
        Type::RawPtr => "RawPtr".to_string(),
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
        Type::Associated { base, name } => format!("{}::{}", type_name(base), name),
        Type::Option(inner) => format!("Option<{}>", type_name(inner)),
        Type::Result(ok, err) => format!("Result<{}, {}>", type_name(ok), type_name(err)),
        Type::Map(inner) => format!("Map<{}>", type_name(inner)),
        Type::Iter(inner) => format!("Iterator<{}>", type_name(inner)),
        Type::Dyn(trait_name) => format!("dyn {}", strip_module_prefixes(trait_name)),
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
pub(crate) fn array_search_index(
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

#[derive(Clone, Debug)]
pub(crate) enum ReceiverPlace {
    Var(String),
    Field { root: String, path: Vec<String> },
}

#[derive(Clone)]
pub(crate) struct Binding {
    pub(crate) value: Value,
    pub(crate) mutable: bool,
    pub(crate) ty: Type,
}

/// One lexical scope. Programs usually have only a handful of variables in a
/// scope, so a small vector beats a hash map and keeps lookup cache-friendly.
/// The most recent entry wins, which matches shadowing inside one scope.
#[derive(Default, Clone)]
pub(crate) struct Scope {
    pub(crate) vars: Vec<(String, Binding)>,
}

impl Scope {
    pub(crate) fn new() -> Self {
        Scope { vars: Vec::new() }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Binding> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, b)| b)
    }

    pub(crate) fn get_mut(&mut self, name: &str) -> Option<&mut Binding> {
        self.vars
            .iter_mut()
            .rev()
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, b)| b)
    }

    pub(crate) fn contains_key(&self, name: &str) -> bool {
        self.vars.iter().any(|(n, _)| n.as_str() == name)
    }

    pub(crate) fn insert(&mut self, name: String, binding: Binding) {
        self.vars.push((name, binding));
    }
}

pub(crate) enum EvalErr {
    Error(String),
    Return(Value),
    Break(Option<String>),
    Continue(Option<String>),
}

/// A loop catches an unlabelled jump, or one naming that loop.
pub(crate) fn loop_jump_matches(jump: &Option<String>, loop_label: &Option<String>) -> bool {
    match jump {
        None => true,
        Some(name) => Some(name) == loop_label.as_ref(),
    }
}

pub(crate) fn loop_control_error(kind: &str, label: &Option<String>) -> String {
    match label {
        Some(name) => format!("`{}` target `{}` is not an enclosing loop", kind, name),
        None => format!("`{}` outside of a loop", kind),
    }
}

type EvalResult = Result<Value, EvalErr>;

pub(crate) fn err<T>(msg: impl Into<String>) -> Result<T, EvalErr> {
    Err(EvalErr::Error(msg.into()))
}

pub(crate) const MAX_DEPTH: usize = 1024;

pub struct Interp<'a> {
    pub(crate) fns: HashMap<&'a str, &'a FnDef>,
    pub(crate) traits: HashMap<String, TraitDef>,
    pub(crate) impls: Vec<ImplDef>,
    pub(crate) structs: HashMap<String, Rc<StructDef>>,
    pub(crate) enums: HashMap<String, Rc<EnumDef>>,
    pub(crate) generic_structs: HashMap<String, StructDef>,
    pub(crate) generic_enums: HashMap<String, EnumDef>,
    pub(crate) mono_structs: RefCell<HashMap<String, Rc<StructDef>>>,
    pub(crate) mono_enums: RefCell<HashMap<String, Rc<EnumDef>>>,
    pub(crate) scopes: Vec<Scope>,
    pub(crate) depth: usize,
    /// Return types of active user-function calls, used for `?` and `return`.
    pub(crate) ret_stack: Vec<Type>,
    /// Command-line arguments after the program name (`args()` / `yukti()`).
    pub(crate) cli_args: Vec<String>,
    /// Declaration snapshot used to start fresh interpreter instances for
    /// `thread_spawn` workers.
    pub(crate) program: Vec<Stmt>,
}
