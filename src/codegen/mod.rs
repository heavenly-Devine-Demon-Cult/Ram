//! C backend for RAM: emits portable GNU C11 that is compiled with clang/gcc.
//! The backend is split into type lowering, the embedded C runtime, program
//! preparation, statement/expression emission and builtin call emission.

use std::collections::HashMap;

use crate::ast::*;
use crate::builtins;
use crate::match_check::{check_match, pattern_line, FieldKind, VariantShape};

mod ctype;
mod runtime;
mod lower;
mod program;
mod functions;
mod stmt;
mod expr;
mod calls;

pub(crate) use ctype::*;
pub(crate) use runtime::*;
pub(crate) use lower::*;

pub use lower::generate;
