//! Tree-walking interpreter for RAM (`ram run`). Used for quick development
//! and testing. `ram build` instead compiles through C for native performance.
//!
//! The interpreter performs runtime checks that mirror the static rules of the
//! C backend: annotated types, function parameter/return types, immutable
//! bindings and assignment types. Programs that pass `ram build` and `ram run`
//! behave identically for all inputs.

use std::collections::HashMap;

use crate::ast::*;
use crate::builtins;

#[derive(Clone, Debug)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
}

impl Value {
    fn display(&self) -> String {
        match self {
            Value::Int(i) => i.to_string(),
            Value::Float(f) => format!("{}", f),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.clone(),
            Value::Unit => "()".to_string(),
        }
    }

    fn type_of(&self) -> Type {
        match self {
            Value::Int(_) => Type::Int,
            Value::Float(_) => Type::Float,
            Value::Bool(_) => Type::Bool,
            Value::Str(_) => Type::Str,
            Value::Unit => Type::Unit,
        }
    }

    fn ty_name(&self) -> &'static str {
        type_name(self.type_of())
    }
}

pub fn type_name(t: Type) -> &'static str {
    match t {
        Type::Int => "Int",
        Type::Float => "Float",
        Type::Bool => "Bool",
        Type::Str => "Str",
        Type::Unit => "Unit",
    }
}

#[derive(Clone)]
struct Binding {
    value: Value,
    mutable: bool,
    ty: Type,
}

enum EvalErr {
    Error(String),
    Return(Value),
    Break,
    Continue,
}

type EvalResult = Result<Value, EvalErr>;

fn err<T>(msg: impl Into<String>) -> Result<T, EvalErr> {
    Err(EvalErr::Error(msg.into()))
}

const MAX_DEPTH: usize = 1024;

pub struct Interp<'a> {
    fns: HashMap<&'a str, &'a FnDef>,
    scopes: Vec<HashMap<String, Binding>>,
    depth: usize,
}

pub fn run(prog: &[Stmt]) -> Result<(), String> {
    let mut fns: HashMap<&str, &FnDef> = HashMap::new();
    for s in prog {
        if let Stmt::Fn(f) = s {
            if fns.contains_key(f.name.as_str()) {
                return Err(format!("{}: duplicate function `{}`", f.line, f.name));
            }
            fns.insert(f.name.as_str(), f);
        }
    }
    let mut it = Interp { fns, scopes: vec![HashMap::new()], depth: 0 };
    for s in prog {
        if matches!(s, Stmt::Fn(_)) {
            continue;
        }
        match it.exec_stmt(s) {
            Ok(()) => {}
            Err(EvalErr::Error(e)) => return Err(e),
            Err(EvalErr::Return(_)) => return Err("return outside of a function".into()),
            Err(EvalErr::Break) => return Err("`break` outside of a loop".into()),
            Err(EvalErr::Continue) => return Err("`continue` outside of a loop".into()),
        }
    }
    Ok(())
}

impl<'a> Interp<'a> {
    fn lookup(&self, name: &str, line: usize) -> Result<Binding, EvalErr> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Ok(v.clone());
            }
        }
        err(format!("{}: undefined variable `{}`", line, name))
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
                if value.type_of() != b.ty {
                    return err(format!(
                        "{}: cannot assign {} to variable `{}` of type {}",
                        line,
                        value.ty_name(),
                        name,
                        type_name(b.ty)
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
            Stmt::Let { name, mutable, ty, value, line } => {
                let v = self.eval(value)?;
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
                            type_name(*t),
                            v.ty_name()
                        ));
                    }
                }
                self.declare(name.clone(), v, *mutable, ty.unwrap_or(inferred), *line)
            }
            Stmt::Fn(_) => Ok(()), // hoisted already
            Stmt::Expr { expr, .. } => {
                self.eval(expr)?;
                Ok(())
            }
            Stmt::Block(stmts) => {
                self.exec_block(stmts, true)?;
                Ok(())
            }
            Stmt::While { cond, body, line } => {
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
                        Err(EvalErr::Break) => break,
                        Err(EvalErr::Continue) => continue,
                        Err(e) => return Err(e),
                    }
                }
                Ok(())
            }
            Stmt::For { var, start, end, body, line } => {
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
                    let mut scope = HashMap::new();
                    scope.insert(
                        var.clone(),
                        Binding { value: Value::Int(i), mutable: false, ty: Type::Int },
                    );
                    self.scopes.push(scope);
                    let r = self.exec_block(body, false);
                    self.scopes.pop();
                    match r {
                        Ok(_) => {}
                        Err(EvalErr::Break) => break,
                        Err(EvalErr::Continue) => {}
                        Err(e) => return Err(e),
                    }
                    match i.checked_add(1) {
                        Some(n) => i = n,
                        None => break,
                    }
                }
                Ok(())
            }
            Stmt::Return(opt) => {
                let v = match opt {
                    Some(e) => self.eval(e)?,
                    None => Value::Unit,
                };
                Err(EvalErr::Return(v))
            }
            Stmt::Break => Err(EvalErr::Break),
            Stmt::Continue => Err(EvalErr::Continue),
        }
    }

    /// Executes a block. Returns the value of its tail expression (or Unit).
    fn exec_block(&mut self, stmts: &[Stmt], new_scope: bool) -> EvalResult {
        if new_scope {
            self.scopes.push(HashMap::new());
        }
        let n = stmts.len();
        let mut result = Value::Unit;
        let mut outcome: Result<(), EvalErr> = Ok(());
        for (i, stmt) in stmts.iter().enumerate() {
            if i + 1 == n {
                if let Stmt::Expr { expr, semi: false } = stmt {
                    match self.eval(expr) {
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
        match expr {
            Expr::Int(v) => Ok(Value::Int(*v)),
            Expr::Float(v) => Ok(Value::Float(*v)),
            Expr::Bool(v) => Ok(Value::Bool(*v)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Ident { name, line } => Ok(self.lookup(name, *line)?.value),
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
            Expr::Call { name, args, line } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval(a)?);
                }
                self.call(name, vals, *line)
            }
            Expr::Assign { name, op, value, line } => {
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
            Expr::If { cond, then_body, else_branch } => {
                let c = self.eval(cond)?;
                match c {
                    Value::Bool(true) => self.exec_block(then_body, true),
                    Value::Bool(false) => match else_branch {
                        Some(e) => self.eval(e),
                        None => Ok(Value::Unit),
                    },
                    other => err(format!("`if` condition must be Bool, found {}", other.ty_name())),
                }
            }
            Expr::Block(stmts) => self.exec_block(stmts, true),
        }
    }

    fn call(&mut self, name: &str, args: Vec<Value>, line: usize) -> EvalResult {
        // Builtins (user functions may shadow them). Both English and Sanskrit
        // spellings resolve to the same canonical builtin.
        let canon = if self.fns.contains_key(name) {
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
                        other => err(format!(
                            "{}: `len`/`maap` expects a Str/vakya, found {}",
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
                _ => {}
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
        if self.depth >= MAX_DEPTH {
            return err(format!("{}: maximum recursion depth exceeded", line));
        }
        let mut scope = HashMap::new();
        for (p, a) in f.params.iter().zip(args) {
            let ty = match p.ty {
                Some(t) => {
                    if a.type_of() != t {
                        return err(format!(
                            "{}: argument of type {} passed to parameter `{}` of function `{}`, which expects {}",
                            line,
                            a.ty_name(),
                            p.name,
                            name,
                            type_name(t)
                        ));
                    }
                    t
                }
                None => a.type_of(),
            };
            scope.insert(p.name.clone(), Binding { value: a, mutable: false, ty });
        }
        self.scopes.push(scope);
        self.depth += 1;
        let r = self.exec_block(&f.body, false);
        self.depth -= 1;
        self.scopes.pop();
        let got = match r {
            Ok(v) => v,
            Err(EvalErr::Return(v)) => v,
            Err(EvalErr::Break) => return err(format!("{}: `break` outside of a loop", line)),
            Err(EvalErr::Continue) => return err(format!("{}: `continue` outside of a loop", line)),
            Err(EvalErr::Error(e)) => return Err(EvalErr::Error(e)),
        };
        let expected_ret = f.ret.unwrap_or(Type::Unit);
        if got.type_of() != expected_ret {
            return err(format!(
                "{}: function `{}` returns {} but produced {}",
                line,
                name,
                type_name(expected_ret),
                got.ty_name()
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
        _ => {}
    }
    type_error(op, &l, &r, line)
}
