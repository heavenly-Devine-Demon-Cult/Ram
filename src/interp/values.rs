use super::*;

pub(crate) fn as_num(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

pub(crate) fn type_error<T>(op: BinOp, l: &Value, r: &Value, line: usize) -> Result<T, EvalErr> {
    err(format!(
        "{}: cannot apply `{}` to {} and {}",
        line,
        op.symbol(),
        l.ty_name(),
        r.ty_name()
    ))
}

pub(crate) fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        (Value::RawPtr(x), Value::RawPtr(y)) => x == y,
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
                && xb.len() == yb.len()
                && xb
                    .entries
                    .iter()
                    .all(|(k, v)| yb.get(k).map(|yv| values_equal(v, yv)).unwrap_or(false))
        }
        (Value::Tuple(x), Value::Tuple(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(u, v)| values_equal(u, v))
        }
        (Value::Closure(x), Value::Closure(y)) => Rc::ptr_eq(x, y),
        (Value::Dyn(x), Value::Dyn(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

pub(crate) fn enum_values_equal(a: &EnumVal, b: &EnumVal) -> bool {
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

pub(crate) fn compare_value_ord(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Some(x.cmp(y)),
        (Value::Float(x), Value::Float(y)) => x.partial_cmp(y),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        (Value::Str(x), Value::Str(y)) => Some(x.cmp(y)),
        (Value::Tuple(xs), Value::Tuple(ys)) => compare_tuple_elements(xs, ys),
        _ => None,
    }
}

pub(crate) fn compare_tuple_elements(xs: &[Value], ys: &[Value]) -> Option<std::cmp::Ordering> {
    for (x, y) in xs.iter().zip(ys.iter()) {
        let ord = compare_value_ord(x, y)?;
        if ord != std::cmp::Ordering::Equal {
            return Some(ord);
        }
    }
    Some(xs.len().cmp(&ys.len()))
}

pub(crate) fn apply_binary(op: BinOp, l: Value, r: Value, line: usize) -> EvalResult {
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
                Mod => Float(a % b),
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
        (RawPtr(a), RawPtr(b)) => {
            return match op {
                Eq => Ok(Bool(a == b)),
                Ne => Ok(Bool(a != b)),
                _ => type_error(op, &l, &r, line),
            };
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
        (Tuple(xs), Tuple(ys)) => {
            if l.type_of() != r.type_of() {
                return type_error(op, &l, &r, line);
            }
            return match op {
                Eq => Ok(Bool(values_equal(&l, &r))),
                Ne => Ok(Bool(!values_equal(&l, &r))),
                Lt | Le | Gt | Ge => match compare_tuple_elements(xs, ys) {
                    Some(ord) => Ok(Bool(match op {
                        Lt => ord == std::cmp::Ordering::Less,
                        Le => ord != std::cmp::Ordering::Greater,
                        Gt => ord == std::cmp::Ordering::Greater,
                        Ge => ord != std::cmp::Ordering::Less,
                        _ => unreachable!(),
                    })),
                    None => type_error(op, &l, &r, line),
                },
                _ => type_error(op, &l, &r, line),
            };
        }
        (Closure(_), Closure(_)) | (Dyn(_), Dyn(_)) => {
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
pub(crate) fn scalar_to_string(v: &Value) -> Option<String> {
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
pub(crate) fn format_template(tmpl: &str, parts: &[String], line: usize) -> Result<String, String> {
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
