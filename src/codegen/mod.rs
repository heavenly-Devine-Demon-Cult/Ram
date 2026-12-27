//! C backend for RAM: emits portable GNU C11 that is compiled with clang/gcc.
//! The backend is split into type lowering, the embedded C runtime, program
//! preparation, statement/expression emission and builtin call emission.

use std::collections::HashMap;

use crate::ast::*;
use crate::builtins;
use crate::match_check::{check_match, pattern_bindings, pattern_line};

mod calls;
mod ctype;
mod expr;
mod functions;
mod iter;
mod lower;
mod methods;
mod pattern;
mod program;
mod runtime;
mod stdlib_calls;
mod stmt;
mod traits;

pub(crate) use ctype::*;
pub(crate) use lower::*;
pub(crate) use pattern::*;
pub(crate) use runtime::*;
pub(crate) use traits::operator_trait_info;

pub use lower::generate;
