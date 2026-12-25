//! Abstract syntax tree for RAM.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    Array(Box<Type>),
    /// Tuple type: `(Int, Str)` or the one-element `(Int,)`.
    Tuple(Vec<Type>),
    Struct(String),
}

#[derive(Debug, Clone)]
pub struct StructDef {
    pub name: String,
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
    pub variants: Vec<EnumVariant>,
    pub line: usize,
}

/// One payload field in a variant pattern.
#[derive(Debug, Clone, PartialEq)]
pub enum PayloadPattern {
    /// `_` ignores the payload value.
    Wildcard,
    /// A binding name such as `n`.
    Binding(String),
    /// Literal payload patterns such as `0`, `"ok"`, `true` or `-1.5`.
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
}

/// A pattern in a `match` / `milana` arm.
#[derive(Debug, Clone)]
pub enum Pattern {
    /// `_` matches any enum value and binds nothing.
    Wildcard { line: usize },
    /// `Variant`, `Variant(a, 0)`, `Enum.Variant` or `Enum.Variant(a, "ok")`.
    Variant {
        enum_name: Option<String>,
        variant: String,
        fields: Vec<PayloadPattern>,
        line: usize,
    },
    /// Alternatives separated by `|`: `A.x | A.y`.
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
    pub name: String,
    pub ty: Option<Type>,
}

#[derive(Debug, Clone)]
pub struct FnDef {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    pub body: Vec<Stmt>,
    pub line: usize,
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
    Fn(FnDef),
    StructDef(StructDef),
    EnumDef(EnumDef),
    /// `import "path.ram"` / `agama "path.ram"`. Resolved by the file loader;
    /// only valid at the top level.
    Import {
        path: String,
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
    /// Struct literal: `Point { x: 3, y: 4 }`
    StructLit {
        name: String,
        fields: Vec<(String, Expr)>,
        line: usize,
    },
    /// Enum variant with payload: `Shape.Circle(2.0)`.
    EnumInit {
        enum_name: String,
        variant: String,
        args: Vec<Expr>,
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
        args: Vec<Expr>,
        line: usize,
    },
    /// Indexing expression: `arr[i]` or `s[i]`
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        line: usize,
    },
    /// Half-open slicing: `s[start..end]` or `arr[start..end]`
    Slice {
        target: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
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
