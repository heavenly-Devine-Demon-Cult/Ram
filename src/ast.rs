//! Abstract syntax tree for RAM.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    /// Opaque C pointer exposed to RAM as an untyped native handle (`RawPtr`/`Suchak`).
    RawPtr,
    Array(Box<Type>),
    /// Tuple type: `(Int, Str)` or the one-element `(Int,)`.
    Tuple(Vec<Type>),
    /// Named struct or enum type with no type arguments.
    Struct(String),
    /// User-defined generic struct or enum instantiation, e.g. `Box<Int>`.
    Generic(String, Vec<Type>),
    /// Built-in optional value: `Option<T>`.
    Option(Box<Type>),
    /// Built-in result value: `Result<T, E>`.
    Result(Box<Type>, Box<Type>),
    /// Built-in string-keyed map value: `Map<V>`.
    Map(Box<Type>),
    /// Built-in lazy iterator value: `Iterator<T>`.
    Iter(Box<Type>),
    /// Explicit runtime-polymorphic trait object: `dyn Trait`.
    Dyn(String),
    /// Function value type: `fn(Int, Str) -> Bool`. A missing `-> T` in source
    /// means Unit return type.
    Func(Vec<Type>, Box<Type>),
    /// A type parameter inside a generic function or trait, e.g. `T`.
    Param(String),
    /// Associated type projection, e.g. `Self::Item` or `I::Item`.
    Associated {
        base: Box<Type>,
        name: String,
    },
}

/// A reference to a trait, optionally with generic type arguments and
/// associated-type bindings, e.g. `Iterator<Item = Int>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitRef {
    pub name: String,
    pub args: Vec<Type>,
    pub assoc: Vec<(String, Type)>,
}

impl TraitRef {
    pub fn display(&self) -> String {
        if self.args.is_empty() && self.assoc.is_empty() {
            return strip_module_prefixes(&self.name);
        }
        let mut parts: Vec<String> = self.args.iter().map(|t| t.display()).collect();
        for (n, t) in &self.assoc {
            parts.push(format!("{} = {}", n, t.display()));
        }
        format!(
            "{}<{}>",
            strip_module_prefixes(&self.name),
            parts.join(", ")
        )
    }
}

#[derive(Debug, Clone)]
pub struct StructDef {
    pub name: String,
    /// Whether this declaration is exported to other modules (`pub`/`prakasha`).
    pub is_pub: bool,
    /// Generic type parameters, e.g. `["T"]` for `struct Box<T> { ... }`.
    pub type_params: Vec<String>,
    pub fields: Vec<(String, Type)>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct EnumVariant {
    pub name: String,
    pub fields: Vec<Type>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct EnumDef {
    pub name: String,
    /// Whether this declaration is exported to other modules (`pub`/`prakasha`).
    pub is_pub: bool,
    /// Generic type parameters, e.g. `["T"]` for `enum Maybe<T> { ... }`.
    pub type_params: Vec<String>,
    pub variants: Vec<EnumVariant>,
    pub line: usize,
}

/// A scalar literal in a pattern.
#[derive(Debug, Clone)]
pub enum LiteralPattern {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
}

/// A pattern in a `match` / `milana` arm. Patterns nest arbitrarily: enum
/// payloads, tuple elements and struct fields can themselves be literal,
/// binding, wildcard, tuple, struct, enum or or-patterns.
#[derive(Debug, Clone)]
pub enum Pattern {
    /// `_` matches any value and binds nothing.
    Wildcard { line: usize },
    /// A named binding inside a nested pattern. At the top level a bare name
    /// stays a legacy enum pattern and is reinterpreted as a binding when the
    /// scrutinee is not an enum.
    Binding { name: String, line: usize },
    /// Scalar literal: `0`, `-1.5`, `"ok"`, `true` or `false`.
    Literal { value: LiteralPattern, line: usize },
    /// Numeric range pattern: `0..=9`, `10..20`, `-5.0..=5.0`.
    Range {
        start: LiteralPattern,
        end: LiteralPattern,
        inclusive: bool,
        line: usize,
    },
    /// Tuple pattern: `(a, Some(x), _)`.
    Tuple { elems: Vec<Pattern>, line: usize },
    /// Struct pattern: `Point { x, y: py }` or `Box<Int> { value }`.
    Struct {
        name: String,
        type_args: Vec<Type>,
        fields: Vec<(String, Pattern)>,
        line: usize,
    },
    /// Variant pattern: `Variant`, `Variant(a, 0)`, `Enum.Variant` or
    /// `Enum.Variant(Point { x, y })`.
    Variant {
        enum_name: Option<String>,
        variant: String,
        fields: Vec<Pattern>,
        line: usize,
    },
    /// Alternatives separated by `|`: `A.x | A.y`, `Some(1 | 2)`.
    Or {
        alternatives: Vec<Pattern>,
        line: usize,
    },
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    /// Optional `if cond` guard and the line where `if` appeared.
    pub guard: Option<(Expr, usize)>,
    pub body: Expr,
}

#[derive(Debug, Clone)]
pub struct Param {
    /// Simple binding name when `pattern` is `None`; empty for a destructured
    /// parameter (diagnostics use `param_label`).
    pub name: String,
    /// Optional irrefutable destructuring pattern for a function parameter.
    pub pattern: Option<BindingPattern>,
    pub ty: Option<Type>,
    /// True for `mut self` / `cara self` method receivers.
    pub receiver_mut: bool,
}

/// Human-readable label for a function parameter, used in diagnostics.
pub fn param_label(p: &Param, index: usize) -> String {
    if p.pattern.is_none() {
        format!("`{}`", p.name)
    } else {
        format!("parameter {}", index + 1)
    }
}

#[derive(Debug, Clone)]
pub struct FnDef {
    pub name: String,
    /// Whether this declaration is exported to other modules (`pub`/`prakasha`).
    pub is_pub: bool,
    /// `async fn` / `asamakalik kriya`: calling this function starts an async task.
    pub is_async: bool,
    pub type_params: Vec<String>,
    /// Trait bounds on type parameters, e.g. `T: Show + Debug`.
    pub bounds: Vec<(String, Vec<TraitRef>)>,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    pub body: Vec<Stmt>,
    /// `Some("C")` for a declaration parsed from an `extern "C" { ... }` block.
    pub extern_abi: Option<String>,
    /// Original C symbol name for extern declarations (module canonicalization
    /// changes `name`, but the linker symbol must stay exact).
    pub c_symbol: Option<String>,
    pub line: usize,
}

/// One required method in a trait declaration.
#[derive(Debug, Clone)]
pub struct TraitMethodSig {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    /// Optional default body. Impls may omit methods that have a default.
    pub body: Option<Vec<Stmt>>,
    pub line: usize,
}

/// Build the function body for a trait's default method before substituting
/// `Self` and any generic impl parameters with concrete types.
pub fn trait_default_fn(sig: &TraitMethodSig, target: &Type) -> FnDef {
    let params = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| Param {
            name: p.name.clone(),
            pattern: p.pattern.clone(),
            ty: if i == 0 {
                Some(target.clone())
            } else {
                p.ty.clone()
            },
            receiver_mut: p.receiver_mut,
        })
        .collect();
    FnDef {
        name: sig.name.clone(),
        is_pub: false,
        is_async: false,
        type_params: Vec::new(),
        bounds: Vec::new(),
        params,
        ret: sig.ret.clone(),
        body: sig.body.clone().unwrap_or_default(),
        extern_abi: None,
        c_symbol: None,
        line: sig.line,
    }
}

/// A named behavioural interface: `trait Show { fn show(self) -> Str }`.
#[derive(Debug, Clone)]
pub struct TraitDef {
    pub name: String,
    pub is_pub: bool,
    /// Generic type parameters declared on the trait, e.g. `T` in `Convert<T>`.
    pub type_params: Vec<String>,
    /// Bounds on the trait's own type parameters.
    pub bounds: Vec<(String, Vec<TraitRef>)>,
    /// Required associated type names (with source lines).
    pub assoc_types: Vec<(String, usize)>,
    pub methods: Vec<TraitMethodSig>,
    pub line: usize,
}

/// An implementation of a trait for a concrete or generic type:
/// `impl Show for Point { fn show(self) -> Str { ... } }`.
#[derive(Debug, Clone)]
pub struct ImplDef {
    pub trait_name: String,
    /// Concrete trait type arguments after `Convert<...>`.
    pub trait_args: Vec<Type>,
    /// Associated type bindings declared inside the impl (`type Item = Int`).
    pub trait_assoc: Vec<(String, Type)>,
    pub type_params: Vec<String>,
    pub bounds: Vec<(String, Vec<TraitRef>)>,
    pub target: Type,
    pub methods: Vec<FnDef>,
    pub line: usize,
}

/// Binding pattern used by destructuring `let` statements.
#[derive(Debug, Clone)]
pub enum BindingPattern {
    /// A binding name, or `_` for a wildcard.
    Name(String),
    Wildcard,
    /// `(a, b)` / `(a, (b, c))`.
    Tuple(Vec<BindingPattern>),
    /// `Point { x, y: py }`.
    Struct {
        name: String,
        type_args: Vec<Type>,
        fields: Vec<(String, BindingPattern)>,
    },
}

/// What a `for ... in` loop iterates over.
#[derive(Debug, Clone)]
pub enum ForIter {
    /// `for x in start..end`
    Range { start: Expr, end: Expr },
    /// `for x in array`
    Array(Expr),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<Type>,
        value: Expr,
        line: usize,
    },
    /// Destructuring `let`: `let (a, b) = pair`, `let Point { x, y } = p`.
    LetPat {
        pattern: BindingPattern,
        mutable: bool,
        ty: Option<Type>,
        value: Expr,
        line: usize,
    },
    Fn(FnDef),
    StructDef(StructDef),
    EnumDef(EnumDef),
    TraitDef(TraitDef),
    ImplDef(ImplDef),
    /// `import "path.ram"` / `agama "path.ram"`, optionally `as alias`.
    /// Resolved by the file loader; only valid at the top level.
    Import {
        path: String,
        alias: Option<String>,
        line: usize,
    },
    /// `use alias.item [as name]` or `use alias as name`; top-level only.
    Use {
        path: Vec<String>,
        alias: Option<String>,
        line: usize,
    },
    Expr {
        expr: Expr,
        semi: bool,
    },
    While {
        label: Option<String>,
        cond: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    For {
        label: Option<String>,
        var: String,
        iter: ForIter,
        body: Vec<Stmt>,
        line: usize,
    },
    Return(Option<Expr>),
    /// `break` / `viram`, optionally naming an enclosing loop label.
    Break(Option<String>),
    /// `continue` / `punah`, optionally naming an enclosing loop label.
    Continue(Option<String>),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Mod => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    /// Array literal: `[1, 2, 3]`
    Array(Vec<Expr>),
    /// Tuple literal: `(a, b)` or one-element `(a,)`.
    Tuple(Vec<Expr>),
    /// Struct literal: `Point { x: 3, y: 4 }` or `Point { x: 3, ..other }`
    StructLit {
        name: String,
        type_args: Vec<Type>,
        fields: Vec<(String, Expr)>,
        base: Option<Box<Expr>>,
        line: usize,
    },
    /// Enum variant with payload: `Shape.Circle(2.0)`.
    EnumInit {
        enum_name: String,
        /// Explicit type arguments, e.g. `Option<Int>.None` or `Result<Int, Str>.Ok(1)`.
        type_args: Vec<Type>,
        variant: String,
        args: Vec<Expr>,
        line: usize,
    },
    /// `Map<Int>()` or `Map()`: a new empty map (value type explicit or from context).
    MapNew {
        value_ty: Option<Type>,
        line: usize,
    },
    /// `expr?`: unwrap `Option.Some` / `Result.Ok`, or return `Option.None` / `Result.Err` early.
    Try {
        expr: Box<Expr>,
        line: usize,
    },
    /// `await expr` / `pratiksha expr`: wait for an async task handle and yield its Int result.
    Await {
        expr: Box<Expr>,
        line: usize,
    },
    /// Pattern matching expression: `match x { Variant(a) => ..., _ => ... }`.
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        line: usize,
    },
    /// Field access: `p.x`
    Field {
        target: Box<Expr>,
        field: String,
        line: usize,
    },
    /// Tuple element access: `t.0`, `t.1`.
    TupleIndex {
        target: Box<Expr>,
        index: usize,
        line: usize,
    },
    /// Assignment to a struct field path: `p.x = v`, `p.x += v`, `a.b.c = v`.
    /// `path` runs from the root binding to the final field, e.g. `["a", "x"]`.
    FieldAssign {
        name: String,
        path: Vec<String>,
        op: Option<BinOp>,
        value: Box<Expr>,
        line: usize,
    },
    Ident {
        name: String,
        line: usize,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
        line: usize,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        line: usize,
    },
    Call {
        name: String,
        type_args: Vec<Type>,
        args: Vec<Expr>,
        line: usize,
    },
    /// Method call `receiver.method(args...)`. The method may be a function
    /// field or a statically dispatched trait implementation.
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<Expr>,
        line: usize,
    },
    /// Explicit trait-qualified call `Trait.method(receiver, args...)`.
    TraitCall {
        trait_name: String,
        trait_args: Vec<Type>,
        trait_assoc: Vec<(String, Type)>,
        method: String,
        args: Vec<Expr>,
        line: usize,
    },
    /// Call on an arbitrary function-valued expression, e.g. `make_adder(2)(3)`
    /// or `(fn(x: Int) -> Int { x })(1)`.
    CallValue {
        callee: Box<Expr>,
        args: Vec<Expr>,
        line: usize,
    },
    /// Anonymous function / closure expression:
    /// `fn(x: Int) -> Int { x + 1 }`. Captures are snapshots by value.
    Lambda {
        params: Vec<Param>,
        ret: Option<Type>,
        body: Vec<Stmt>,
        line: usize,
    },
    /// Indexing expression: `arr[i]` or `s[i]`
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        line: usize,
    },
    /// Half-open slicing: `s[start..end]`, `s[..end]`, `s[start..]`, `s[..]`
    Slice {
        target: Box<Expr>,
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
        line: usize,
    },
    Assign {
        name: String,
        op: Option<BinOp>,
        value: Box<Expr>,
        line: usize,
    },
    /// Assignment to an array element: `arr[i] = value` / `arr[i] += value`
    IndexAssign {
        name: String,
        index: Box<Expr>,
        op: Option<BinOp>,
        value: Box<Expr>,
        line: usize,
    },
    If {
        cond: Box<Expr>,
        then_body: Vec<Stmt>,
        else_branch: Option<Box<Expr>>,
    },
    Block(Vec<Stmt>),
}

// ---- shared type helpers -------------------------------------------------

use std::collections::HashMap;

impl Type {
    /// Canonical internal spelling used as part of built-in enum instance
    /// names (`Option<$m1$Point>`), preserving module prefixes.
    pub fn key(&self) -> String {
        match self {
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::Str => "Str".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::RawPtr => "RawPtr".to_string(),
            Type::Array(inner) => format!("[{}]", inner.key()),
            Type::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(|t| t.key()).collect();
                if elems.len() == 1 {
                    format!("({},)", parts[0])
                } else {
                    format!("({})", parts.join(", "))
                }
            }
            Type::Struct(n) | Type::Param(n) => n.clone(),
            Type::Associated { base, name } => format!("{}::{}", base.key(), name),
            Type::Generic(n, args) => format!(
                "{}<{}>",
                n,
                args.iter().map(|t| t.key()).collect::<Vec<_>>().join(", ")
            ),
            Type::Option(inner) => format!("Option<{}>", inner.key()),
            Type::Result(ok, err) => format!("Result<{}, {}>", ok.key(), err.key()),
            Type::Map(inner) => format!("Map<{}>", inner.key()),
            Type::Iter(inner) => format!("Iterator<{}>", inner.key()),
            Type::Dyn(trait_name) => format!("dyn {}", strip_module_prefixes(trait_name)),
            Type::Func(params, ret) => format!(
                "fn({}) -> {}",
                params
                    .iter()
                    .map(|t| t.key())
                    .collect::<Vec<_>>()
                    .join(", "),
                ret.key()
            ),
        }
    }

    /// Human-readable source spelling used in diagnostics.
    pub fn display(&self) -> String {
        match self {
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::Str => "Str".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::RawPtr => "RawPtr".to_string(),
            Type::Array(inner) => format!("[{}]", inner.display()),
            Type::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(|t| t.display()).collect();
                if elems.len() == 1 {
                    format!("({},)", parts[0])
                } else {
                    format!("({})", parts.join(", "))
                }
            }
            Type::Struct(n) => strip_module_prefixes(n),
            Type::Generic(n, args) => format!(
                "{}<{}>",
                display_source_name(n),
                args.iter()
                    .map(|t| t.display())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Type::Param(n) => n.clone(),
            Type::Associated { base, name } => format!("{}::{}", base.display(), name),
            Type::Option(inner) => format!("Option<{}>", inner.display()),
            Type::Result(ok, err) => format!("Result<{}, {}>", ok.display(), err.display()),
            Type::Map(inner) => format!("Map<{}>", inner.display()),
            Type::Iter(inner) => format!("Iterator<{}>", inner.display()),
            Type::Dyn(trait_name) => format!("dyn {}", strip_module_prefixes(trait_name)),
            Type::Func(params, ret) => {
                let ps = params
                    .iter()
                    .map(|t| t.display())
                    .collect::<Vec<_>>()
                    .join(", ");
                if matches!(ret.as_ref(), Type::Unit) {
                    format!("fn({})", ps)
                } else {
                    format!("fn({}) -> {}", ps, ret.display())
                }
            }
        }
    }
}

/// Associated-type values provided by the built-in iterator protocol for
/// built-in collection and iterator types. User-defined impls are searched
/// separately; this table makes the standard library types satisfy bounds such
/// as `I: Iterator<Item = Int>` without synthetic impl declarations.
pub fn builtin_trait_assoc(ty: &Type, trait_name: &str, assoc_name: &str) -> Option<Type> {
    let trait_name = strip_module_prefixes(trait_name);
    match (trait_name.as_str(), ty) {
        ("Iterator", Type::Iter(inner)) if assoc_name == "Item" => Some((**inner).clone()),
        ("IntoIterator", Type::Iter(inner)) if assoc_name == "Item" => Some((**inner).clone()),
        ("IntoIterator", Type::Iter(inner)) if assoc_name == "IntoIter" => {
            Some(Type::Iter(inner.clone()))
        }
        ("IntoIterator", Type::Array(inner)) if assoc_name == "Item" => Some((**inner).clone()),
        ("IntoIterator", Type::Array(inner)) if assoc_name == "IntoIter" => {
            Some(Type::Iter(inner.clone()))
        }
        ("IntoIterator", Type::Str) if assoc_name == "Item" => Some(Type::Str),
        ("IntoIterator", Type::Str) if assoc_name == "IntoIter" => {
            Some(Type::Iter(Box::new(Type::Str)))
        }
        ("IntoIterator", Type::Map(inner)) if assoc_name == "Item" => {
            Some(Type::Tuple(vec![Type::Str, (**inner).clone()]))
        }
        ("IntoIterator", Type::Map(inner)) if assoc_name == "IntoIter" => {
            Some(Type::Iter(Box::new(Type::Tuple(vec![
                Type::Str,
                (**inner).clone(),
            ]))))
        }
        _ => None,
    }
}

pub fn builtin_implements_trait(ty: &Type, tref: &TraitRef) -> bool {
    let trait_name = strip_module_prefixes(&tref.name);
    let applies = match trait_name.as_str() {
        "Iterator" => matches!(ty, Type::Iter(_)),
        "IntoIterator" => matches!(
            ty,
            Type::Iter(_) | Type::Array(_) | Type::Str | Type::Map(_)
        ),
        _ => false,
    };
    if !applies || !tref.args.is_empty() {
        return false;
    }
    tref.assoc.iter().all(|(name, want)| {
        let mut scratch = HashMap::new();
        match builtin_trait_assoc(ty, &tref.name, name) {
            Some(got) => unify_type(want, &got, &mut scratch).is_ok(),
            None => false,
        }
    })
}

/// Strip the internal module prefix from a canonical declaration name.
/// Module implementation names look like `$m3$Point`; diagnostics and printing
/// should show just `Point`. Ordinary names pass through unchanged.
pub fn display_source_name(name: &str) -> &str {
    if let Some(rest) = name.strip_prefix('$') {
        if let Some(pos) = rest.find('$') {
            return &rest[pos + 1..];
        }
    }
    name
}

/// Remove every internal `$mN$` module prefix from a type spelling, keeping
/// generic arguments readable in diagnostics (e.g. `Box<$m1$Point>` -> `Box<Point>`).
pub fn strip_module_prefixes(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            if let Some(rel) = chars[i + 1..].iter().position(|&c| c == '$') {
                let j = i + 1 + rel;
                let inner: String = chars[i + 1..j].iter().collect();
                let looks_like_module = inner.starts_with('m')
                    && inner.len() > 1
                    && inner[1..].chars().all(|c| c.is_ascii_digit());
                if looks_like_module {
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Source enum base name (before `<...>`) for a logical enum instance name.
pub fn enum_base_name(name: &str) -> &str {
    match name.find('<') {
        Some(i) => &name[..i],
        None => name,
    }
}

/// True when `name` is a concrete built-in enum instance (`Option<T>` or `Result<T, E>`).
pub fn is_builtin_enum_instance(name: &str) -> bool {
    name.starts_with("Option<") || name.starts_with("Result<")
}

pub fn subst_type(t: &Type, map: &HashMap<String, Type>) -> Type {
    match t {
        Type::Param(n) => map
            .get(n)
            .cloned()
            .unwrap_or_else(|| Type::Param(n.clone())),
        Type::Associated { base, name } => {
            let b = subst_type(base, map);
            if let Type::Param(ref p) = b {
                if let Some(t) = map.get(&format!("{}::{}", p, name)) {
                    return t.clone();
                }
            }
            Type::Associated {
                base: Box::new(b),
                name: name.clone(),
            }
        }
        Type::Array(inner) => Type::Array(Box::new(subst_type(inner, map))),
        Type::Tuple(elems) => Type::Tuple(elems.iter().map(|e| subst_type(e, map)).collect()),
        Type::Generic(name, args) => Type::Generic(
            name.clone(),
            args.iter().map(|a| subst_type(a, map)).collect(),
        ),
        Type::Option(inner) => Type::Option(Box::new(subst_type(inner, map))),
        Type::Result(ok, err) => Type::Result(
            Box::new(subst_type(ok, map)),
            Box::new(subst_type(err, map)),
        ),
        Type::Map(inner) => Type::Map(Box::new(subst_type(inner, map))),
        Type::Iter(inner) => Type::Iter(Box::new(subst_type(inner, map))),
        Type::Dyn(trait_name) => Type::Dyn(trait_name.clone()),
        Type::Func(params, ret) => Type::Func(
            params.iter().map(|t| subst_type(t, map)).collect(),
            Box::new(subst_type(ret, map)),
        ),
        other => other.clone(),
    }
}

/// Match a declared parameter type containing type parameters against a
/// concrete argument type, filling `map`. Non-generic parts must match exactly.
pub fn unify_type(
    pattern: &Type,
    actual: &Type,
    map: &mut HashMap<String, Type>,
) -> Result<(), String> {
    match pattern {
        Type::Param(name) => match map.get(name) {
            Some(bound) if bound != actual => Err(format!(
                "type parameter `{}` cannot be both {} and {}",
                name,
                bound.display(),
                actual.display()
            )),
            Some(_) => Ok(()),
            None => {
                map.insert(name.clone(), actual.clone());
                Ok(())
            }
        },
        Type::Array(p) => match actual {
            Type::Array(a) => unify_type(p, a, map),
            _ => Err(format!(
                "expected [{}], found {}",
                p.display(),
                actual.display()
            )),
        },
        Type::Tuple(ps) => match actual {
            Type::Tuple(as_) if ps.len() == as_.len() => {
                for (p, a) in ps.iter().zip(as_.iter()) {
                    unify_type(p, a, map)?;
                }
                Ok(())
            }
            _ => Err(format!(
                "expected {}, found {}",
                pattern.display(),
                actual.display()
            )),
        },
        Type::Option(p) => match actual {
            Type::Option(a) => unify_type(p, a, map),
            _ => Err(format!(
                "expected Option<{}>, found {}",
                p.display(),
                actual.display()
            )),
        },
        Type::Result(pok, perr) => match actual {
            Type::Result(aok, aerr) => {
                unify_type(pok, aok, map)?;
                unify_type(perr, aerr, map)
            }
            _ => Err(format!(
                "expected Result<{}, {}>, found {}",
                pok.display(),
                perr.display(),
                actual.display()
            )),
        },
        Type::Map(p) => match actual {
            Type::Map(a) => unify_type(p, a, map),
            _ => Err(format!(
                "expected Map<{}>, found {}",
                p.display(),
                actual.display()
            )),
        },
        Type::Iter(p) => match actual {
            Type::Iter(a) => unify_type(p, a, map),
            _ => Err(format!(
                "expected Iterator<{}>, found {}",
                p.display(),
                actual.display()
            )),
        },
        Type::Dyn(p) => match actual {
            Type::Dyn(a) if p == a => Ok(()),
            _ => Err(format!(
                "expected dyn {}, found {}",
                strip_module_prefixes(p),
                actual.display()
            )),
        },
        Type::Func(pps, pret) => match actual {
            Type::Func(aps, aret) if pps.len() == aps.len() => {
                for (p, a) in pps.iter().zip(aps.iter()) {
                    unify_type(p, a, map)?;
                }
                unify_type(pret, aret, map)
            }
            _ => Err(format!(
                "expected {}, found {}",
                pattern.display(),
                actual.display()
            )),
        },
        Type::Associated { base: pb, name: pn } => match actual {
            Type::Associated { base: ab, name: an } if pn == an => unify_type(pb, ab, map),
            _ => Err(format!(
                "expected {}, found {}",
                pattern.display(),
                actual.display()
            )),
        },
        Type::Generic(pn, pargs) => match actual {
            Type::Generic(an, aargs) if pn == an && pargs.len() == aargs.len() => {
                for (p, a) in pargs.iter().zip(aargs.iter()) {
                    unify_type(p, a, map)?;
                }
                Ok(())
            }
            _ => Err(format!(
                "expected {}, found {}",
                pattern.display(),
                actual.display()
            )),
        },
        _ => {
            if pattern == actual {
                Ok(())
            } else {
                Err(format!(
                    "expected {}, found {}",
                    pattern.display(),
                    actual.display()
                ))
            }
        }
    }
}

fn subst_enum_init(enum_name: &str, type_args: &[Type], map: &HashMap<String, Type>) -> Vec<Type> {
    let _ = enum_name;
    type_args.iter().map(|t| subst_type(t, map)).collect()
}

pub fn subst_expr(e: &Expr, map: &HashMap<String, Type>) -> Expr {
    if map.is_empty() {
        return e.clone();
    }
    match e {
        Expr::Array(es) => Expr::Array(es.iter().map(|x| subst_expr(x, map)).collect()),
        Expr::Tuple(es) => Expr::Tuple(es.iter().map(|x| subst_expr(x, map)).collect()),
        Expr::StructLit {
            name,
            type_args,
            fields,
            base,
            line,
        } => {
            let new_fields = fields
                .iter()
                .map(|(n, x)| (n.clone(), subst_expr(x, map)))
                .collect();
            let new_base = base.as_ref().map(|b| Box::new(subst_expr(b, map)));
            let mut new_name = name.clone();
            let mut new_type_args: Vec<Type> =
                type_args.iter().map(|t| subst_type(t, map)).collect();
            if let Some(target_ty) = map.get(name) {
                match target_ty {
                    Type::Struct(real_name) => {
                        new_name = real_name.clone();
                    }
                    Type::Generic(real_name, real_args) => {
                        new_name = real_name.clone();
                        if new_type_args.is_empty() {
                            new_type_args = real_args.clone();
                        }
                    }
                    _ => {}
                }
            }
            Expr::StructLit {
                name: new_name,
                type_args: new_type_args,
                fields: new_fields,
                base: new_base,
                line: *line,
            }
        }
        Expr::EnumInit {
            enum_name,
            type_args,
            variant,
            args,
            line,
        } => Expr::EnumInit {
            enum_name: enum_name.clone(),
            type_args: subst_enum_init(enum_name, type_args, map),
            variant: variant.clone(),
            args: args.iter().map(|x| subst_expr(x, map)).collect(),
            line: *line,
        },
        Expr::MapNew { value_ty, line } => Expr::MapNew {
            value_ty: value_ty.as_ref().map(|t| subst_type(t, map)),
            line: *line,
        },
        Expr::Match {
            scrutinee,
            arms,
            line,
        } => Expr::Match {
            scrutinee: Box::new(subst_expr(scrutinee, map)),
            arms: arms
                .iter()
                .map(|a| MatchArm {
                    pattern: a.pattern.clone(),
                    guard: a.guard.as_ref().map(|(g, l)| (subst_expr(g, map), *l)),
                    body: subst_expr(&a.body, map),
                })
                .collect(),
            line: *line,
        },
        Expr::Field {
            target,
            field,
            line,
        } => Expr::Field {
            target: Box::new(subst_expr(target, map)),
            field: field.clone(),
            line: *line,
        },
        Expr::TupleIndex {
            target,
            index,
            line,
        } => Expr::TupleIndex {
            target: Box::new(subst_expr(target, map)),
            index: *index,
            line: *line,
        },
        Expr::FieldAssign {
            name,
            path,
            op,
            value,
            line,
        } => Expr::FieldAssign {
            name: name.clone(),
            path: path.clone(),
            op: *op,
            value: Box::new(subst_expr(value, map)),
            line: *line,
        },
        Expr::Unary { op, expr, line } => Expr::Unary {
            op: *op,
            expr: Box::new(subst_expr(expr, map)),
            line: *line,
        },
        Expr::Binary { op, lhs, rhs, line } => Expr::Binary {
            op: *op,
            lhs: Box::new(subst_expr(lhs, map)),
            rhs: Box::new(subst_expr(rhs, map)),
            line: *line,
        },
        Expr::Call {
            name,
            type_args,
            args,
            line,
        } => Expr::Call {
            name: name.clone(),
            type_args: type_args.iter().map(|t| subst_type(t, map)).collect(),
            args: args.iter().map(|x| subst_expr(x, map)).collect(),
            line: *line,
        },
        Expr::MethodCall {
            receiver,
            method,
            args,
            line,
        } => Expr::MethodCall {
            receiver: Box::new(subst_expr(receiver, map)),
            method: method.clone(),
            args: args.iter().map(|x| subst_expr(x, map)).collect(),
            line: *line,
        },
        Expr::TraitCall {
            trait_name,
            trait_args,
            trait_assoc,
            method,
            args,
            line,
        } => Expr::TraitCall {
            trait_name: trait_name.clone(),
            trait_args: trait_args.iter().map(|t| subst_type(t, map)).collect(),
            trait_assoc: trait_assoc
                .iter()
                .map(|(n, t)| (n.clone(), subst_type(t, map)))
                .collect(),
            method: method.clone(),
            args: args.iter().map(|x| subst_expr(x, map)).collect(),
            line: *line,
        },
        Expr::CallValue { callee, args, line } => Expr::CallValue {
            callee: Box::new(subst_expr(callee, map)),
            args: args.iter().map(|x| subst_expr(x, map)).collect(),
            line: *line,
        },
        Expr::Lambda {
            params,
            ret,
            body,
            line,
        } => Expr::Lambda {
            params: params
                .iter()
                .map(|p| Param {
                    name: p.name.clone(),
                    pattern: p.pattern.as_ref().map(|q| subst_binding_pattern(q, map)),
                    ty: p.ty.as_ref().map(|t| subst_type(t, map)),
                    receiver_mut: p.receiver_mut,
                })
                .collect(),
            ret: ret.as_ref().map(|t| subst_type(t, map)),
            body: subst_stmts(body, map),
            line: *line,
        },
        Expr::Index {
            target,
            index,
            line,
        } => Expr::Index {
            target: Box::new(subst_expr(target, map)),
            index: Box::new(subst_expr(index, map)),
            line: *line,
        },
        Expr::Slice {
            target,
            start,
            end,
            line,
        } => Expr::Slice {
            target: Box::new(subst_expr(target, map)),
            start: start.as_ref().map(|e| Box::new(subst_expr(e, map))),
            end: end.as_ref().map(|e| Box::new(subst_expr(e, map))),
            line: *line,
        },
        Expr::Assign {
            name,
            op,
            value,
            line,
        } => Expr::Assign {
            name: name.clone(),
            op: *op,
            value: Box::new(subst_expr(value, map)),
            line: *line,
        },
        Expr::IndexAssign {
            name,
            index,
            op,
            value,
            line,
        } => Expr::IndexAssign {
            name: name.clone(),
            index: Box::new(subst_expr(index, map)),
            op: *op,
            value: Box::new(subst_expr(value, map)),
            line: *line,
        },
        Expr::If {
            cond,
            then_body,
            else_branch,
        } => Expr::If {
            cond: Box::new(subst_expr(cond, map)),
            then_body: subst_stmts(then_body, map),
            else_branch: else_branch.as_ref().map(|b| Box::new(subst_expr(b, map))),
        },
        Expr::Block(stmts) => Expr::Block(subst_stmts(stmts, map)),
        Expr::Try { expr, line } => Expr::Try {
            expr: Box::new(subst_expr(expr, map)),
            line: *line,
        },
        other => other.clone(),
    }
}

pub fn subst_stmts(stmts: &[Stmt], map: &HashMap<String, Type>) -> Vec<Stmt> {
    if map.is_empty() {
        return stmts.to_vec();
    }
    stmts
        .iter()
        .map(|s| match s {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line,
            } => Stmt::Let {
                name: name.clone(),
                mutable: *mutable,
                ty: ty.as_ref().map(|t| subst_type(t, map)),
                value: subst_expr(value, map),
                line: *line,
            },
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line,
            } => Stmt::LetPat {
                pattern: subst_binding_pattern(pattern, map),
                mutable: *mutable,
                ty: ty.as_ref().map(|t| subst_type(t, map)),
                value: subst_expr(value, map),
                line: *line,
            },
            Stmt::Expr { expr, semi } => Stmt::Expr {
                expr: subst_expr(expr, map),
                semi: *semi,
            },
            Stmt::While {
                label,
                cond,
                body,
                line,
            } => Stmt::While {
                label: label.clone(),
                cond: subst_expr(cond, map),
                body: subst_stmts(body, map),
                line: *line,
            },
            Stmt::For {
                label,
                var,
                iter,
                body,
                line,
            } => Stmt::For {
                label: label.clone(),
                var: var.clone(),
                iter: match iter {
                    ForIter::Range { start, end } => ForIter::Range {
                        start: subst_expr(start, map),
                        end: subst_expr(end, map),
                    },
                    ForIter::Array(e) => ForIter::Array(subst_expr(e, map)),
                },
                body: subst_stmts(body, map),
                line: *line,
            },
            Stmt::Return(Some(e)) => Stmt::Return(Some(subst_expr(e, map))),
            Stmt::Block(body) => Stmt::Block(subst_stmts(body, map)),
            other => other.clone(),
        })
        .collect()
}

fn subst_binding_pattern(p: &BindingPattern, map: &HashMap<String, Type>) -> BindingPattern {
    match p {
        BindingPattern::Name(n) => BindingPattern::Name(n.clone()),
        BindingPattern::Wildcard => BindingPattern::Wildcard,
        BindingPattern::Tuple(ps) => {
            BindingPattern::Tuple(ps.iter().map(|q| subst_binding_pattern(q, map)).collect())
        }
        BindingPattern::Struct {
            name,
            type_args,
            fields,
        } => BindingPattern::Struct {
            name: name.clone(),
            type_args: type_args.iter().map(|t| subst_type(t, map)).collect(),
            fields: fields
                .iter()
                .map(|(n, q)| (n.clone(), subst_binding_pattern(q, map)))
                .collect(),
        },
    }
}

/// Whether a type contains an associated projection such as `I::Item`.
pub fn type_contains_associated(t: &Type) -> bool {
    match t {
        Type::Associated { .. } => true,
        Type::Array(x) | Type::Option(x) | Type::Map(x) | Type::Iter(x) => {
            type_contains_associated(x)
        }
        Type::Dyn(_) => false,
        Type::Tuple(xs) | Type::Generic(_, xs) => xs.iter().any(type_contains_associated),
        Type::Result(a, b) => type_contains_associated(a) || type_contains_associated(b),
        Type::Func(ps, r) => ps.iter().any(type_contains_associated) || type_contains_associated(r),
        _ => false,
    }
}

pub fn subst_trait_ref(tr: &TraitRef, map: &HashMap<String, Type>) -> TraitRef {
    TraitRef {
        name: tr.name.clone(),
        args: tr.args.iter().map(|t| subst_type(t, map)).collect(),
        assoc: tr
            .assoc
            .iter()
            .map(|(n, t)| (n.clone(), subst_type(t, map)))
            .collect(),
    }
}

/// Resolve associated-type projections like `RangeIter::Item` once the base
/// has become a concrete type. Generic impl targets are matched and their
/// associated bindings instantiated.
pub fn normalize_assoc_type(t: &Type, impls: &[ImplDef]) -> Result<Type, String> {
    match t {
        Type::Associated { base, name } => {
            let b = normalize_assoc_type(base, impls)?;
            if let Type::Param(n) = &b {
                return Err(format!(
                    "unresolved associated type projection `{}::{}`",
                    n, name
                ));
            }
            let mut results: Vec<Type> = Vec::new();
            for im in impls {
                let mut map = HashMap::new();
                if unify_type(&im.target, &b, &mut map).is_ok() {
                    if let Some((_, at)) = im.trait_assoc.iter().find(|(n, _)| n == name) {
                        let concrete = subst_type(at, &map);
                        let norm = normalize_assoc_type(&concrete, impls)?;
                        if !results.contains(&norm) {
                            results.push(norm);
                        }
                    }
                }
            }
            match results.len() {
                0 => Err(format!(
                    "no associated type `{}` found for {}",
                    name,
                    b.display()
                )),
                1 => Ok(results.remove(0)),
                _ => Err(format!(
                    "ambiguous associated type `{}` for {}",
                    name,
                    b.display()
                )),
            }
        }
        Type::Array(inner) => Ok(Type::Array(Box::new(normalize_assoc_type(inner, impls)?))),
        Type::Tuple(xs) => xs
            .iter()
            .map(|x| normalize_assoc_type(x, impls))
            .collect::<Result<Vec<_>, _>>()
            .map(Type::Tuple),
        Type::Generic(n, args) => Ok(Type::Generic(
            n.clone(),
            args.iter()
                .map(|x| normalize_assoc_type(x, impls))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        Type::Option(inner) => Ok(Type::Option(Box::new(normalize_assoc_type(inner, impls)?))),
        Type::Result(a, b) => Ok(Type::Result(
            Box::new(normalize_assoc_type(a, impls)?),
            Box::new(normalize_assoc_type(b, impls)?),
        )),
        Type::Map(inner) => Ok(Type::Map(Box::new(normalize_assoc_type(inner, impls)?))),
        Type::Iter(inner) => Ok(Type::Iter(Box::new(normalize_assoc_type(inner, impls)?))),
        Type::Dyn(trait_name) => Ok(Type::Dyn(trait_name.clone())),
        Type::Func(ps, ret) => Ok(Type::Func(
            ps.iter()
                .map(|x| normalize_assoc_type(x, impls))
                .collect::<Result<Vec<_>, _>>()?,
            Box::new(normalize_assoc_type(ret, impls)?),
        )),
        other => Ok(other.clone()),
    }
}

/// Normalize associated projections throughout a specialized function and
/// remove any now-concrete type parameters from its signature.
pub fn normalize_assoc_fn(f: &FnDef, impls: &[ImplDef]) -> Result<FnDef, String> {
    let mut out = f.clone();
    for p in &mut out.params {
        if let Some(t) = &mut p.ty {
            *t = normalize_assoc_type(t, impls)?;
        }
    }
    if let Some(r) = &mut out.ret {
        *r = normalize_assoc_type(r, impls)?;
    }
    // Body annotations/expressions can also mention projections.
    out.body = normalize_assoc_stmts(&f.body, impls)?;
    Ok(out)
}

fn normalize_assoc_expr(e: &Expr, impls: &[ImplDef]) -> Result<Expr, String> {
    Ok(match e {
        Expr::Call {
            name,
            type_args,
            args,
            line,
        } => Expr::Call {
            name: name.clone(),
            type_args: type_args
                .iter()
                .map(|t| normalize_assoc_type(t, impls))
                .collect::<Result<Vec<_>, _>>()?,
            args: args
                .iter()
                .map(|a| normalize_assoc_expr(a, impls))
                .collect::<Result<Vec<_>, _>>()?,
            line: *line,
        },
        Expr::MethodCall {
            receiver,
            method,
            args,
            line,
        } => Expr::MethodCall {
            receiver: Box::new(normalize_assoc_expr(receiver, impls)?),
            method: method.clone(),
            args: args
                .iter()
                .map(|a| normalize_assoc_expr(a, impls))
                .collect::<Result<Vec<_>, _>>()?,
            line: *line,
        },
        Expr::TraitCall {
            trait_name,
            trait_args,
            trait_assoc,
            method,
            args,
            line,
        } => Expr::TraitCall {
            trait_name: trait_name.clone(),
            trait_args: trait_args
                .iter()
                .map(|t| normalize_assoc_type(t, impls))
                .collect::<Result<Vec<_>, _>>()?,
            trait_assoc: trait_assoc
                .iter()
                .map(|(n, t)| {
                    Ok::<(String, Type), String>((n.clone(), normalize_assoc_type(t, impls)?))
                })
                .collect::<Result<Vec<_>, _>>()?,
            method: method.clone(),
            args: args
                .iter()
                .map(|a| normalize_assoc_expr(a, impls))
                .collect::<Result<Vec<_>, _>>()?,
            line: *line,
        },
        Expr::CallValue { callee, args, line } => Expr::CallValue {
            callee: Box::new(normalize_assoc_expr(callee, impls)?),
            args: args
                .iter()
                .map(|a| normalize_assoc_expr(a, impls))
                .collect::<Result<Vec<_>, _>>()?,
            line: *line,
        },
        Expr::Array(xs) => Expr::Array(
            xs.iter()
                .map(|x| normalize_assoc_expr(x, impls))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Expr::Tuple(xs) => Expr::Tuple(
            xs.iter()
                .map(|x| normalize_assoc_expr(x, impls))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Expr::StructLit {
            name,
            type_args,
            fields,
            base,
            line,
        } => Expr::StructLit {
            name: name.clone(),
            type_args: type_args
                .iter()
                .map(|t| normalize_assoc_type(t, impls))
                .collect::<Result<Vec<_>, _>>()?,
            fields: fields
                .iter()
                .map(|(n, x)| -> Result<(String, Expr), String> {
                    Ok((n.clone(), normalize_assoc_expr(x, impls)?))
                })
                .collect::<Result<Vec<_>, String>>()?,
            base: base
                .as_ref()
                .map(|b| normalize_assoc_expr(b, impls).map(Box::new))
                .transpose()?,
            line: *line,
        },
        Expr::EnumInit {
            enum_name,
            type_args,
            variant,
            args,
            line,
        } => Expr::EnumInit {
            enum_name: enum_name.clone(),
            type_args: type_args
                .iter()
                .map(|t| normalize_assoc_type(t, impls))
                .collect::<Result<Vec<_>, _>>()?,
            variant: variant.clone(),
            args: args
                .iter()
                .map(|a| normalize_assoc_expr(a, impls))
                .collect::<Result<Vec<_>, _>>()?,
            line: *line,
        },
        Expr::MapNew { value_ty, line } => Expr::MapNew {
            value_ty: match value_ty {
                Some(t) => Some(normalize_assoc_type(t, impls)?),
                None => None,
            },
            line: *line,
        },
        Expr::Match {
            scrutinee,
            arms,
            line,
        } => Expr::Match {
            scrutinee: Box::new(normalize_assoc_expr(scrutinee, impls)?),
            arms: arms
                .iter()
                .map(|a| -> Result<MatchArm, String> {
                    Ok(MatchArm {
                        pattern: a.pattern.clone(),
                        guard: match &a.guard {
                            Some((g, l)) => Some((normalize_assoc_expr(g, impls)?, *l)),
                            None => None,
                        },
                        body: normalize_assoc_expr(&a.body, impls)?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?,
            line: *line,
        },
        Expr::Field {
            target,
            field,
            line,
        } => Expr::Field {
            target: Box::new(normalize_assoc_expr(target, impls)?),
            field: field.clone(),
            line: *line,
        },
        Expr::TupleIndex {
            target,
            index,
            line,
        } => Expr::TupleIndex {
            target: Box::new(normalize_assoc_expr(target, impls)?),
            index: *index,
            line: *line,
        },
        Expr::Index {
            target,
            index,
            line,
        } => Expr::Index {
            target: Box::new(normalize_assoc_expr(target, impls)?),
            index: Box::new(normalize_assoc_expr(index, impls)?),
            line: *line,
        },
        Expr::Slice {
            target,
            start,
            end,
            line,
        } => Expr::Slice {
            target: Box::new(normalize_assoc_expr(target, impls)?),
            start: match start {
                Some(e) => Some(Box::new(normalize_assoc_expr(e, impls)?)),
                None => None,
            },
            end: match end {
                Some(e) => Some(Box::new(normalize_assoc_expr(e, impls)?)),
                None => None,
            },
            line: *line,
        },
        Expr::Assign {
            name,
            op,
            value,
            line,
        } => Expr::Assign {
            name: name.clone(),
            op: *op,
            value: Box::new(normalize_assoc_expr(value, impls)?),
            line: *line,
        },
        Expr::IndexAssign {
            name,
            index,
            op,
            value,
            line,
        } => Expr::IndexAssign {
            name: name.clone(),
            index: Box::new(normalize_assoc_expr(index, impls)?),
            op: *op,
            value: Box::new(normalize_assoc_expr(value, impls)?),
            line: *line,
        },
        Expr::FieldAssign {
            name,
            path,
            op,
            value,
            line,
        } => Expr::FieldAssign {
            name: name.clone(),
            path: path.clone(),
            op: *op,
            value: Box::new(normalize_assoc_expr(value, impls)?),
            line: *line,
        },
        Expr::Unary { op, expr, line } => Expr::Unary {
            op: *op,
            expr: Box::new(normalize_assoc_expr(expr, impls)?),
            line: *line,
        },
        Expr::Binary { op, lhs, rhs, line } => Expr::Binary {
            op: *op,
            lhs: Box::new(normalize_assoc_expr(lhs, impls)?),
            rhs: Box::new(normalize_assoc_expr(rhs, impls)?),
            line: *line,
        },
        Expr::Try { expr, line } => Expr::Try {
            expr: Box::new(normalize_assoc_expr(expr, impls)?),
            line: *line,
        },
        Expr::If {
            cond,
            then_body,
            else_branch,
        } => Expr::If {
            cond: Box::new(normalize_assoc_expr(cond, impls)?),
            then_body: normalize_assoc_stmts(then_body, impls)?,
            else_branch: match else_branch {
                Some(b) => Some(Box::new(normalize_assoc_expr(b, impls)?)),
                None => None,
            },
        },
        Expr::Block(stmts) => Expr::Block(normalize_assoc_stmts(stmts, impls)?),
        Expr::Lambda {
            params,
            ret,
            body,
            line,
        } => Expr::Lambda {
            params: params
                .iter()
                .map(|p| -> Result<Param, String> {
                    Ok(Param {
                        name: p.name.clone(),
                        pattern: p.pattern.clone(),
                        ty: match &p.ty {
                            Some(t) => Some(normalize_assoc_type(t, impls)?),
                            None => None,
                        },
                        receiver_mut: p.receiver_mut,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?,
            ret: match ret {
                Some(t) => Some(normalize_assoc_type(t, impls)?),
                None => None,
            },
            body: normalize_assoc_stmts(body, impls)?,
            line: *line,
        },
        other => other.clone(),
    })
}

fn normalize_assoc_stmts(stmts: &[Stmt], impls: &[ImplDef]) -> Result<Vec<Stmt>, String> {
    let mut out = Vec::with_capacity(stmts.len());
    for st in stmts {
        out.push(match st {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line,
            } => Stmt::Let {
                name: name.clone(),
                mutable: *mutable,
                ty: match ty {
                    Some(t) => Some(normalize_assoc_type(t, impls)?),
                    None => None,
                },
                value: normalize_assoc_expr(value, impls)?,
                line: *line,
            },
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line,
            } => Stmt::LetPat {
                pattern: pattern.clone(),
                mutable: *mutable,
                ty: match ty {
                    Some(t) => Some(normalize_assoc_type(t, impls)?),
                    None => None,
                },
                value: normalize_assoc_expr(value, impls)?,
                line: *line,
            },
            Stmt::Expr { expr, semi } => Stmt::Expr {
                expr: normalize_assoc_expr(expr, impls)?,
                semi: *semi,
            },
            Stmt::Return(Some(e)) => Stmt::Return(Some(normalize_assoc_expr(e, impls)?)),
            Stmt::While {
                label,
                cond,
                body,
                line,
            } => Stmt::While {
                label: label.clone(),
                cond: normalize_assoc_expr(cond, impls)?,
                body: normalize_assoc_stmts(body, impls)?,
                line: *line,
            },
            Stmt::For {
                label,
                var,
                iter,
                body,
                line,
            } => Stmt::For {
                label: label.clone(),
                var: var.clone(),
                iter: match iter {
                    ForIter::Range { start, end } => ForIter::Range {
                        start: normalize_assoc_expr(start, impls)?,
                        end: normalize_assoc_expr(end, impls)?,
                    },
                    ForIter::Array(e) => ForIter::Array(normalize_assoc_expr(e, impls)?),
                },
                body: normalize_assoc_stmts(body, impls)?,
                line: *line,
            },
            Stmt::Block(body) => Stmt::Block(normalize_assoc_stmts(body, impls)?),
            other => other.clone(),
        });
    }
    Ok(out)
}

pub fn subst_fn_def(f: &FnDef, map: &HashMap<String, Type>) -> FnDef {
    FnDef {
        name: f.name.clone(),
        is_pub: f.is_pub,
        is_async: f.is_async,
        type_params: Vec::new(),
        bounds: Vec::new(),
        params: f
            .params
            .iter()
            .map(|p| Param {
                name: p.name.clone(),
                pattern: p.pattern.as_ref().map(|q| subst_binding_pattern(q, map)),
                ty: p.ty.as_ref().map(|t| subst_type(t, map)),
                receiver_mut: p.receiver_mut,
            })
            .collect(),
        ret: f.ret.as_ref().map(|t| subst_type(t, map)),
        body: subst_stmts(&f.body, map),
        extern_abi: f.extern_abi.clone(),
        c_symbol: f.c_symbol.clone(),
        line: f.line,
    }
}

/// Rewrite `receiver.method(...)` calls inside a generic function so that a
/// receiver whose declared type is a bounded type parameter prefers the bound
/// trait. This keeps method calls unambiguous when several traits declare the
/// same method name.
pub fn prefer_bound_method_calls(f: &FnDef, traits: &HashMap<String, TraitDef>) -> FnDef {
    if f.bounds.is_empty() {
        return f.clone();
    }
    let mut scopes: Vec<HashMap<String, Type>> = vec![HashMap::new()];
    for p in &f.params {
        if let Some(t) = &p.ty {
            scopes.last_mut().unwrap().insert(p.name.clone(), t.clone());
        }
    }
    let mut out = f.clone();
    for st in &mut out.body {
        rewrite_bound_stmt(st, &mut scopes, &f.bounds, traits);
    }
    out
}

fn bound_trait_for_method(
    ty: &Type,
    method: &str,
    bounds: &[(String, Vec<TraitRef>)],
    traits: &HashMap<String, TraitDef>,
) -> Option<TraitRef> {
    let Type::Param(param) = ty else { return None };
    let mut found: Option<TraitRef> = None;
    for (p, refs) in bounds {
        if p != param {
            continue;
        }
        for tr in refs {
            let n = &tr.name;
            if let Some(td) = traits.get(n) {
                if td.methods.iter().any(|m| m.name == method) {
                    if let Some(prev) = &found {
                        if prev != tr {
                            // Ambiguous bounds are left to normal resolution.
                            return None;
                        }
                    } else {
                        found = Some(tr.clone());
                    }
                }
            }
        }
    }
    found
}

fn rewrite_bound_expr(
    e: &mut Expr,
    scopes: &mut Vec<HashMap<String, Type>>,
    bounds: &[(String, Vec<TraitRef>)],
    traits: &HashMap<String, TraitDef>,
) {
    match e {
        Expr::Array(xs) | Expr::Tuple(xs) => {
            for x in xs {
                rewrite_bound_expr(x, scopes, bounds, traits);
            }
        }
        Expr::StructLit { fields, base, .. } => {
            for (_, x) in fields {
                rewrite_bound_expr(x, scopes, bounds, traits);
            }
            if let Some(b) = base {
                rewrite_bound_expr(b, scopes, bounds, traits);
            }
        }
        Expr::EnumInit { args, .. }
        | Expr::Call { args, .. }
        | Expr::TraitCall { args, .. }
        | Expr::CallValue { args, .. } => {
            for x in args {
                rewrite_bound_expr(x, scopes, bounds, traits);
            }
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            line,
        } => {
            rewrite_bound_expr(receiver, scopes, bounds, traits);
            for x in args.iter_mut() {
                rewrite_bound_expr(x, scopes, bounds, traits);
            }
            let ty = if let Expr::Ident { name, .. } = receiver.as_ref() {
                scopes.iter().rev().find_map(|s| s.get(name)).cloned()
            } else {
                None
            };
            if let Some(ty) = ty {
                if let Some(tref) = bound_trait_for_method(&ty, method, bounds, traits) {
                    let mut call_args = vec![(**receiver).clone()];
                    call_args.append(args);
                    *e = Expr::TraitCall {
                        trait_name: tref.name,
                        trait_args: tref.args,
                        trait_assoc: tref.assoc,
                        method: method.clone(),
                        args: call_args,
                        line: *line,
                    };
                }
            }
        }
        Expr::Field { target, .. } => {
            rewrite_bound_expr(target, scopes, bounds, traits);
        }
        Expr::TupleIndex { target, .. } | Expr::FieldAssign { value: target, .. } => {
            rewrite_bound_expr(target, scopes, bounds, traits);
        }
        Expr::Try { expr, .. } | Expr::Unary { expr, .. } => {
            rewrite_bound_expr(expr, scopes, bounds, traits);
        }
        Expr::Binary { lhs, rhs, .. } => {
            rewrite_bound_expr(lhs, scopes, bounds, traits);
            rewrite_bound_expr(rhs, scopes, bounds, traits);
        }
        Expr::Lambda { body, .. } => {
            scopes.push(HashMap::new());
            for st in body {
                rewrite_bound_stmt(st, scopes, bounds, traits);
            }
            scopes.pop();
        }
        Expr::Index { target, index, .. } => {
            rewrite_bound_expr(target, scopes, bounds, traits);
            rewrite_bound_expr(index, scopes, bounds, traits);
        }
        Expr::Slice {
            target, start, end, ..
        } => {
            rewrite_bound_expr(target, scopes, bounds, traits);
            if let Some(s) = start {
                rewrite_bound_expr(s, scopes, bounds, traits);
            }
            if let Some(e) = end {
                rewrite_bound_expr(e, scopes, bounds, traits);
            }
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            rewrite_bound_expr(scrutinee, scopes, bounds, traits);
            for arm in arms {
                scopes.push(HashMap::new());
                if let Some((g, _)) = &mut arm.guard {
                    rewrite_bound_expr(g, scopes, bounds, traits);
                }
                rewrite_bound_expr(&mut arm.body, scopes, bounds, traits);
                scopes.pop();
            }
        }
        Expr::If {
            cond,
            then_body,
            else_branch,
        } => {
            rewrite_bound_expr(cond, scopes, bounds, traits);
            scopes.push(HashMap::new());
            for st in then_body {
                rewrite_bound_stmt(st, scopes, bounds, traits);
            }
            scopes.pop();
            if let Some(inner) = else_branch {
                rewrite_bound_expr(inner, scopes, bounds, traits);
            }
        }
        Expr::Block(stmts) => {
            scopes.push(HashMap::new());
            for st in stmts {
                rewrite_bound_stmt(st, scopes, bounds, traits);
            }
            scopes.pop();
        }
        _ => {}
    }
}

fn rewrite_bound_stmt(
    st: &mut Stmt,
    scopes: &mut Vec<HashMap<String, Type>>,
    bounds: &[(String, Vec<TraitRef>)],
    traits: &HashMap<String, TraitDef>,
) {
    match st {
        Stmt::Let {
            name, ty, value, ..
        } => {
            rewrite_bound_expr(value, scopes, bounds, traits);
            if let Some(t) = ty {
                scopes.last_mut().unwrap().insert(name.clone(), t.clone());
            }
        }
        Stmt::LetPat { value, .. } => rewrite_bound_expr(value, scopes, bounds, traits),
        Stmt::Expr { expr, .. } => rewrite_bound_expr(expr, scopes, bounds, traits),
        Stmt::Return(Some(e)) => rewrite_bound_expr(e, scopes, bounds, traits),
        Stmt::While { cond, body, .. } => {
            rewrite_bound_expr(cond, scopes, bounds, traits);
            scopes.push(HashMap::new());
            for s in body {
                rewrite_bound_stmt(s, scopes, bounds, traits);
            }
            scopes.pop();
        }
        Stmt::For { iter, body, .. } => {
            match iter {
                ForIter::Range { start, end } => {
                    rewrite_bound_expr(start, scopes, bounds, traits);
                    rewrite_bound_expr(end, scopes, bounds, traits);
                }
                ForIter::Array(e) => rewrite_bound_expr(e, scopes, bounds, traits),
            }
            scopes.push(HashMap::new());
            for s in body {
                rewrite_bound_stmt(s, scopes, bounds, traits);
            }
            scopes.pop();
        }
        Stmt::Block(body) => {
            scopes.push(HashMap::new());
            for s in body {
                rewrite_bound_stmt(s, scopes, bounds, traits);
            }
            scopes.pop();
        }
        _ => {}
    }
}
