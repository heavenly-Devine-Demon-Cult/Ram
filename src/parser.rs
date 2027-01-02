//! Recursive-descent parser for RAM.

use crate::ast::*;
use crate::token::{describe, Tok, Token};

pub fn parse(toks: Vec<Token>) -> Result<Vec<Stmt>, String> {
    let mut p = Parser {
        toks,
        pos: 0,
        type_params: Vec::new(),
    };
    let mut stmts = Vec::new();
    while !p.at_eof() {
        // `extern "C" { ... }` expands to one extern FnDef per declaration.
        // Only top-level source positions may introduce foreign declarations.
        let save = p.pos;
        let is_pub = p.eat(&Tok::Pub);
        if p.is(&Tok::Extern) && !p.is_loop_label_start() {
            let line = p.peek().line;
            p.advance();
            stmts.extend(
                p.parse_extern_block(line, is_pub)?
                    .into_iter()
                    .map(Stmt::Fn),
            );
            continue;
        }
        p.pos = save;
        stmts.push(p.parse_stmt()?);
    }
    Ok(stmts)
}

/// Loop labels are normally identifiers. The new `extern`/`bahya` keyword is
/// also accepted as a label so programs using `bahya:` as a loop name still
/// parse; both spellings share the canonical label name `extern`.
fn label_name(k: &Tok) -> Option<String> {
    match k {
        Tok::Ident(name) => Some(name.clone()),
        Tok::Extern => Some("extern".to_string()),
        _ => None,
    }
}

/// Flatten a chain of `Ident.field.field` expressions into path segments.
/// Returns None for any other expression shape.
fn flatten_field_path(e: &Expr) -> Option<Vec<String>> {
    match e {
        Expr::Ident { name, .. } => Some(vec![name.clone()]),
        Expr::Field { target, field, .. } => {
            let mut path = flatten_field_path(target)?;
            path.push(field.clone());
            Some(path)
        }
        _ => None,
    }
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    /// Type parameters in scope while parsing a generic function signature/body.
    type_params: Vec<String>,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.toks[self.pos]
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek().kind, Tok::Eof)
    }

    fn advance(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if !matches!(t.kind, Tok::Eof) {
            self.pos += 1;
        }
        t
    }

    /// True when the current token starts `label: while` or `label: for`.
    /// `bahya`/`extern` is also accepted as a label so existing loops named
    /// `bahya:` keep working after the keyword was introduced for FFI blocks.
    fn is_loop_label_start(&self) -> bool {
        let is_colon = matches!(
            self.toks.get(self.pos + 1).map(|x| &x.kind),
            Some(Tok::Colon)
        );
        let loop_kw = self.toks.get(self.pos + 2).map(|x| &x.kind);
        label_name(&self.peek().kind).is_some()
            && is_colon
            && matches!(loop_kw, Some(Tok::While) | Some(Tok::For))
    }

    fn is(&self, k: &Tok) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(k)
    }

    fn eat(&mut self, k: &Tok) -> bool {
        if self.is(k) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn err<T>(&self, msg: &str) -> Result<T, String> {
        let t = self.peek();
        Err(format!("{}:{}: {}", t.line, t.col, msg))
    }

    fn expect(&mut self, k: &Tok, what: &str) -> Result<Token, String> {
        if self.is(k) {
            Ok(self.advance())
        } else {
            let t = self.peek();
            Err(format!(
                "{}:{}: expected {}, found {}",
                t.line,
                t.col,
                what,
                describe(&t.kind)
            ))
        }
    }

    /// Consume a statement terminator: an explicit `;`, or an implicit one
    /// when the next token starts on a later line (or closes the block/file).
    /// This lets RAM programs be written with or without semicolons.
    fn stmt_end(&mut self) -> Result<(), String> {
        if self.eat(&Tok::Semi) {
            return Ok(());
        }
        let prev_line = if self.pos > 0 {
            self.toks[self.pos - 1].line
        } else {
            0
        };
        let next = self.peek();
        if next.line > prev_line || matches!(next.kind, Tok::RBrace | Tok::Eof) {
            Ok(())
        } else {
            self.err("expected `;` or a newline after statement")
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<String, String> {
        match self.peek().kind.clone() {
            Tok::Ident(s) => {
                self.advance();
                Ok(s)
            }
            _ => {
                let t = self.peek();
                Err(format!(
                    "{}:{}: expected {}, found {}",
                    t.line,
                    t.col,
                    what,
                    describe(&t.kind)
                ))
            }
        }
    }

    /// Consume the contextual word `as` when it appears in an import/use
    /// declaration. `as` is not a reserved keyword elsewhere.
    fn eat_as(&mut self) -> bool {
        if let Tok::Ident(w) = &self.peek().kind {
            if w == "as" {
                self.advance();
                return true;
            }
        }
        false
    }

    fn is_contextual(&self, word: &str) -> bool {
        matches!(&self.peek().kind, Tok::Ident(s) if s == word)
    }

    /// True when the next token starts on a line after the previous token.
    fn at_line_end(&self) -> bool {
        let prev_line = if self.pos > 0 {
            self.toks[self.pos - 1].line
        } else {
            0
        };
        self.peek().line > prev_line
    }

    fn parse_type(&mut self) -> Result<Type, String> {
        if self.is(&Tok::LBracket) {
            self.advance();
            let inner = self.parse_type()?;
            self.expect(&Tok::RBracket, "`]`")?;
            return Ok(Type::Array(Box::new(inner)));
        }
        if self.is(&Tok::Fn) {
            self.advance();
            self.expect(&Tok::LParen, "`(` after `fn` in a function type")?;
            let mut params = Vec::new();
            if !self.is(&Tok::RParen) {
                loop {
                    params.push(self.parse_type()?);
                    if self.eat(&Tok::Comma) {
                        if self.is(&Tok::RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(&Tok::RParen, "`)`")?;
            let ret = if self.eat(&Tok::Arrow) {
                self.parse_type()?
            } else {
                Type::Unit
            };
            return Ok(Type::Func(params, Box::new(ret)));
        }
        if self.is(&Tok::LParen) {
            self.advance();
            if self.is(&Tok::RParen) {
                return self.err("empty tuple type `()` is not supported (use Unit)");
            }
            let first = self.parse_type()?;
            if !self.eat(&Tok::Comma) {
                self.expect(&Tok::RParen, "`)`")?;
                return Ok(first);
            }
            let mut elems = vec![first];
            while !self.is(&Tok::RParen) {
                elems.push(self.parse_type()?);
                if self.eat(&Tok::Comma) {
                    continue;
                }
                break;
            }
            self.expect(&Tok::RParen, "`)`")?;
            return Ok(Type::Tuple(elems));
        }
        let t = self.peek().clone();
        if let Tok::Ident(name) = &t.kind {
            if name == "dyn" || name == "prakara" || name == "prakāra" || name == "प्रकार"
            {
                let line = t.line;
                let col = t.col;
                self.advance();
                let mut trait_name = self.expect_ident("trait name after `dyn`/`prakara`")?;
                while self.eat(&Tok::Dot) {
                    let part = self.expect_ident("trait name after `.`")?;
                    trait_name.push('.');
                    trait_name.push_str(&part);
                }
                if self.is(&Tok::Lt) {
                    return Err(format!(
                        "{}:{}: generic or associated-type trait objects are not supported yet; `dyn` currently accepts a non-generic object-safe trait such as `dyn Display`",
                        line, col
                    ));
                }
                return Ok(Type::Dyn(trait_name));
            }
            if name == "Option" || name == "Result" {
                self.advance();
                if !self.eat(&Tok::Lt) {
                    return Err(format!(
                        "{}:{}: `{}` needs type arguments, e.g. `{}<...>`",
                        t.line, t.col, name, name
                    ));
                }
                let mut args = Vec::new();
                if self.is(&Tok::Gt) {
                    return self.err(&format!("`{}` needs at least one type argument", name));
                }
                loop {
                    args.push(self.parse_type()?);
                    if self.eat(&Tok::Comma) {
                        continue;
                    }
                    break;
                }
                self.expect(&Tok::Gt, "`>`")?;
                let want = if name == "Option" { 1 } else { 2 };
                if args.len() != want {
                    return Err(format!(
                        "{}:{}: `{}` expects {} type argument(s), got {}",
                        t.line,
                        t.col,
                        name,
                        want,
                        args.len()
                    ));
                }
                if name == "Option" {
                    return Ok(Type::Option(Box::new(args.remove(0))));
                }
                let err_ty = args.pop().unwrap();
                let ok_ty = args.pop().unwrap();
                return Ok(Type::Result(Box::new(ok_ty), Box::new(err_ty)));
            }
            if name == "Map" {
                let line = t.line;
                let col = t.col;
                self.advance();
                if !self.eat(&Tok::Lt) {
                    return Err(format!(
                        "{}:{}: `Map` needs one type argument, e.g. `Map<Int>`",
                        line, col
                    ));
                }
                let inner = self.parse_type()?;
                if self.eat(&Tok::Comma) {
                    return Err(format!(
                        "{}:{}: `Map` expects exactly 1 type argument (keys are always Str)",
                        line, col
                    ));
                }
                self.expect(&Tok::Gt, "`>`")?;
                return Ok(Type::Map(Box::new(inner)));
            }
            if name == "Iterator" {
                let line = t.line;
                let col = t.col;
                self.advance();
                if !self.eat(&Tok::Lt) {
                    return Err(format!(
                        "{}:{}: `Iterator` needs one type argument, e.g. `Iterator<Int>`",
                        line, col
                    ));
                }
                let inner = self.parse_type()?;
                if self.eat(&Tok::Comma) {
                    return Err(format!(
                        "{}:{}: `Iterator` expects exactly 1 type argument",
                        line, col
                    ));
                }
                self.expect(&Tok::Gt, "`>`")?;
                return Ok(Type::Iter(Box::new(inner)));
            }
            if self.type_params.iter().any(|p| p == name) {
                let name = name.clone();
                let double_colon = matches!(
                    self.toks.get(self.pos + 1).map(|t| &t.kind),
                    Some(Tok::Colon)
                ) && matches!(
                    self.toks.get(self.pos + 2).map(|t| &t.kind),
                    Some(Tok::Colon)
                );
                self.advance();
                if double_colon {
                    self.advance();
                    self.advance();
                    let assoc = self.expect_ident("associated type name after `::`")?;
                    return Ok(Type::Associated {
                        base: Box::new(Type::Param(name)),
                        name: assoc,
                    });
                }
                return Ok(Type::Param(name));
            }
        }
        if let Tok::Ident(mut name) = t.kind.clone() {
            self.advance();
            while self.eat(&Tok::Dot) {
                let part = self.expect_ident("type name after `.`")?;
                name.push('.');
                name.push_str(&part);
            }
            if self.eat(&Tok::Lt) {
                if self.is(&Tok::Gt) {
                    return self.err(&format!("`{}` needs at least one type argument", name));
                }
                let mut args = Vec::new();
                loop {
                    args.push(self.parse_type()?);
                    if self.eat(&Tok::Comma) {
                        if self.is(&Tok::Gt) {
                            break; // trailing comma allowed
                        }
                        continue;
                    }
                    break;
                }
                self.expect(&Tok::Gt, "`>`")?;
                return Ok(Type::Generic(name, args));
            }
            return Ok(Type::Struct(name));
        }
        let ty = match t.kind {
            Tok::TyInt => Type::Int,
            Tok::TyFloat => Type::Float,
            Tok::TyBool => Type::Bool,
            Tok::TyStr => Type::Str,
            Tok::TyUnit => Type::Unit,
            Tok::TyRawPtr => Type::RawPtr,
            _ => {
                return Err(format!(
                    "{}:{}: expected a type name (Int, Float, Bool, Str, Unit, RawPtr, a struct name, Option<T>, Result<T, E>, Map<V>, [T] or fn(...) -> T / purnanka, dashamsha, tarka, vakya, shunya, suchak), found {}",
                    t.line,
                    t.col,
                    describe(&t.kind)
                ))
            }
        };
        self.advance();
        Ok(ty)
    }

    // ---------------- statements ----------------

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let t = self.peek().clone();
        // `label: while ...` / `label: for ...` (a loop label).
        if let Some(label) = label_name(&t.kind) {
            if self.is_loop_label_start() {
                self.advance(); // label
                self.advance(); // colon
                let kw = self.peek().clone();
                match kw.kind {
                    Tok::While => {
                        self.advance();
                        return self.parse_while(Some(label), kw.line);
                    }
                    Tok::For => {
                        self.advance();
                        return self.parse_for(Some(label), kw.line);
                    }
                    _ => unreachable!(),
                }
            }
        }
        let is_pub = self.eat(&Tok::Pub);
        let t = self.peek().clone();
        if is_pub
            && !matches!(
                t.kind,
                Tok::Fn | Tok::Async | Tok::Struct | Tok::Enum | Tok::Trait
            )
        {
            return Err(format!(
                "{}:{}: `pub`/`prakasha` can only mark a function, struct or enum declaration (traits are also allowed)",
                t.line, t.col
            ));
        }
        if matches!(t.kind, Tok::Fn)
            && self
                .toks
                .get(self.pos + 1)
                .map(|next| matches!(next.kind, Tok::LParen))
                .unwrap_or(false)
        {
            // A statement may start with an anonymous function expression,
            // e.g. a block whose tail expression is a lambda. `fn (` cannot
            // begin a named function declaration.
            let expr = self.parse_expr()?;
            return if self.eat(&Tok::Semi) {
                Ok(Stmt::Expr { expr, semi: true })
            } else if self.is(&Tok::RBrace) || self.at_line_end() {
                Ok(Stmt::Expr { expr, semi: false })
            } else {
                self.err("expected newline or `;` after expression")
            };
        }
        match t.kind {
            Tok::Fn => {
                self.advance();
                self.parse_fn_def(t.line, is_pub, false).map(Stmt::Fn)
            }
            Tok::Async => {
                self.advance();
                if !self.eat(&Tok::Fn) {
                    return self.err("expected `fn`/`kriya` after `async`/`asamakalik`");
                }
                self.parse_fn_def(t.line, is_pub, true).map(Stmt::Fn)
            }
            Tok::Struct => {
                self.advance();
                self.parse_struct_def(t.line, is_pub).map(Stmt::StructDef)
            }
            Tok::Enum => {
                self.advance();
                self.parse_enum_def(t.line, is_pub).map(Stmt::EnumDef)
            }
            Tok::Trait => {
                self.advance();
                self.parse_trait_def(t.line, is_pub).map(Stmt::TraitDef)
            }
            Tok::Impl => {
                self.advance();
                self.parse_impl_def(t.line).map(Stmt::ImplDef)
            }
            Tok::Extern => Err(format!(
                "{}:{}: `extern`/`bahya` blocks are only allowed at the top level",
                t.line, t.col
            )),
            Tok::Import => {
                self.advance();
                let next = self.peek().clone();
                let path = match next.kind {
                    Tok::Str(s) => {
                        self.advance();
                        s
                    }
                    _ => {
                        return Err(format!(
                        "{}:{}: expected a string literal path after `import`/`agama`, found {}",
                        next.line,
                        next.col,
                        describe(&next.kind)
                    ))
                    }
                };
                let alias = if self.eat_as() {
                    Some(self.expect_ident("module alias after `as`")?)
                } else {
                    None
                };
                self.stmt_end()?;
                Ok(Stmt::Import {
                    path,
                    alias,
                    line: t.line,
                })
            }
            Tok::Use => {
                self.advance();
                let first = self.expect_ident("module or item name after `use`/`upayoga`")?;
                let mut path = vec![first];
                while self.eat(&Tok::Dot) {
                    path.push(self.expect_ident("name after `.`")?);
                }
                let alias = if self.eat_as() {
                    Some(self.expect_ident("alias name after `as`")?)
                } else {
                    None
                };
                self.stmt_end()?;
                Ok(Stmt::Use {
                    path,
                    alias,
                    line: t.line,
                })
            }
            Tok::Let => {
                self.advance();
                let mutable = self.eat(&Tok::Mut);
                self.parse_let(mutable, t.line)
            }
            Tok::Dhruva => {
                self.advance();
                self.parse_let(false, t.line)
            }
            Tok::Cara => {
                self.advance();
                self.parse_let(true, t.line)
            }
            Tok::While => {
                self.advance();
                self.parse_while(None, t.line)
            }
            Tok::For => {
                self.advance();
                self.parse_for(None, t.line)
            }
            Tok::Return => {
                self.advance();
                let v = if self.is(&Tok::Semi) || self.is(&Tok::RBrace) || self.at_line_end() {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.stmt_end()?;
                Ok(Stmt::Return(v))
            }
            Tok::Break => {
                self.advance();
                let label = self.parse_jump_label(t.line);
                self.stmt_end()?;
                Ok(Stmt::Break(label))
            }
            Tok::Continue => {
                self.advance();
                let label = self.parse_jump_label(t.line);
                self.stmt_end()?;
                Ok(Stmt::Continue(label))
            }
            Tok::LBrace => {
                let body = self.parse_block()?;
                Ok(Stmt::Block(body))
            }
            _ => {
                let expr = self.parse_expr()?;
                if self.eat(&Tok::Semi) {
                    Ok(Stmt::Expr { expr, semi: true })
                } else if self.is(&Tok::RBrace) {
                    // tail expression of a block: value of the block
                    Ok(Stmt::Expr { expr, semi: false })
                } else if self.at_line_end() {
                    // newline terminates the statement
                    Ok(Stmt::Expr { expr, semi: true })
                } else {
                    self.err("expected `;`, a newline or `}` after expression")
                }
            }
        }
    }

    /// Parse one function parameter. Simple parameters are `name: Type`;
    /// destructuring parameters start with a binding pattern such as
    /// `Point { x, y }: Point` or `(a, b): (Int, Int)`.
    fn parse_param(&mut self) -> Result<Param, String> {
        let receiver_mut = self.eat(&Tok::Mut) || self.eat(&Tok::Cara);
        let pat = self.parse_binding_pattern()?;
        let ty = if self.eat(&Tok::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        if receiver_mut {
            if !matches!(&pat, BindingPattern::Name(n) if n == "self") || ty.is_some() {
                return self.err("`mut`/`cara` is only valid on an untyped `self` receiver");
            }
        }
        Ok(match pat {
            BindingPattern::Name(name) => Param {
                name,
                pattern: None,
                ty,
                receiver_mut,
            },
            other => Param {
                name: String::new(),
                pattern: Some(other),
                ty,
                receiver_mut: false,
            },
        })
    }

    /// Parse `extern "C" { fn name(a: Int, ...) -> Ret ... }`. The leading
    /// `extern` token has already been consumed. Each declaration becomes a
    /// `FnDef` with `extern_abi`/`c_symbol` set and an empty body.
    fn parse_extern_block(&mut self, line: usize, is_pub: bool) -> Result<Vec<FnDef>, String> {
        let abi_tok = self.peek().clone();
        let abi = match abi_tok.kind {
            Tok::Str(s) => {
                self.advance();
                s
            }
            _ => {
                return Err(format!(
                    "{}:{}: expected a calling-convention string after `extern`/`bahya` (for example `extern \"C\" {{ ... }}`), found {}",
                    abi_tok.line,
                    abi_tok.col,
                    describe(&abi_tok.kind)
                ))
            }
        };
        if abi != "C" {
            return Err(format!(
                "{}:{}: unsupported calling convention `{}`; only `\"C\"` is supported",
                abi_tok.line, abi_tok.col, abi
            ));
        }
        self.expect(&Tok::LBrace, "`{` to open the extern block")?;
        let mut fns = Vec::new();
        while !self.is(&Tok::RBrace) {
            if self.at_eof() {
                return Err(format!(
                    "{}:{}: unterminated `extern \"C\"` block (missing `}}`)",
                    line, abi_tok.col
                ));
            }
            if self.eat(&Tok::Semi) || self.eat(&Tok::Comma) {
                continue;
            }
            let decl = self.peek().clone();
            if !self.eat(&Tok::Fn) {
                return Err(format!(
                    "{}:{}: expected `fn`/`kriya` declaration inside `extern \"C\"` block, found {}",
                    decl.line,
                    decl.col,
                    describe(&decl.kind)
                ));
            }
            let name = self.expect_ident("foreign function name")?;
            if self.is(&Tok::Lt) {
                return self.err("generic extern functions are not supported");
            }
            self.expect(&Tok::LParen, "`(` after foreign function name")?;
            let mut params = Vec::new();
            if !self.is(&Tok::RParen) {
                loop {
                    if self.eat(&Tok::Mut) || self.eat(&Tok::Cara) {
                        return self.err("extern functions cannot take `mut`/`cara` receivers");
                    }
                    let pname = self.expect_ident("extern parameter name")?;
                    self.expect(&Tok::Colon, "`:` and a C ABI type after the parameter name")?;
                    let ty = self.parse_type()?;
                    params.push(Param {
                        name: pname,
                        pattern: None,
                        ty: Some(ty),
                        receiver_mut: false,
                    });
                    if self.eat(&Tok::Comma) {
                        if self.is(&Tok::RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(&Tok::RParen, "`)` after extern parameters")?;
            let ret = if self.eat(&Tok::Arrow) {
                Some(self.parse_type()?)
            } else {
                None
            };
            if self.is(&Tok::LBrace) {
                return self
                    .err("extern declarations have no RAM body; call the foreign symbol directly");
            }
            // Declarations may be separated by a newline, `;` or `,`.
            if !(self.eat(&Tok::Semi) || self.eat(&Tok::Comma)) && !self.is(&Tok::RBrace) {
                let prev_line = if self.pos > 0 {
                    self.toks[self.pos - 1].line
                } else {
                    0
                };
                if self.peek().line <= prev_line {
                    return self
                        .err("expected a newline, `;`, `,` or `}` after extern declaration");
                }
            }
            fns.push(FnDef {
                name: name.clone(),
                is_pub,
                is_async: false,
                type_params: Vec::new(),
                bounds: Vec::new(),
                params,
                ret,
                body: Vec::new(),
                extern_abi: Some(abi.clone()),
                c_symbol: Some(name),
                line: decl.line,
            });
        }
        self.expect(&Tok::RBrace, "`}` to close the extern block")?;
        Ok(fns)
    }

    fn parse_fn_def(&mut self, line: usize, is_pub: bool, is_async: bool) -> Result<FnDef, String> {
        let name = self.expect_ident("function name")?;
        let (type_params, bounds) = self.parse_bounded_type_params()?;
        let outer = self.type_params.clone();
        let mut all_params = outer;
        all_params.extend(type_params.clone());
        let saved_type_params = std::mem::replace(&mut self.type_params, all_params);
        let parsed = (|| -> Result<FnDef, String> {
            self.expect(&Tok::LParen, "`(`")?;
            let mut params = Vec::new();
            if !self.is(&Tok::RParen) {
                loop {
                    params.push(self.parse_param()?);
                    if self.eat(&Tok::Comma) {
                        if self.is(&Tok::RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(&Tok::RParen, "`)`")?;
            let ret = if self.eat(&Tok::Arrow) {
                Some(self.parse_type()?)
            } else {
                None
            };
            let body = self.parse_block()?;
            Ok(FnDef {
                name,
                is_pub,
                is_async,
                type_params,
                bounds,
                params,
                ret,
                body,
                extern_abi: None,
                c_symbol: None,
                line,
            })
        })();
        self.type_params = saved_type_params;
        parsed
    }

    fn parse_trait_ref(&mut self) -> Result<TraitRef, String> {
        let mut name = self.expect_ident("trait name in type-parameter bound")?;
        while self.eat(&Tok::Dot) {
            let part = self.expect_ident("trait name after `.`")?;
            name.push('.');
            name.push_str(&part);
        }
        let mut args = Vec::new();
        let mut assoc = Vec::new();
        if self.eat(&Tok::Lt) {
            if self.is(&Tok::Gt) {
                return self.err(
                    "generic trait bound needs at least one type argument or associated binding",
                );
            }
            loop {
                // `Item = Int` associated-type binding vs a type argument.
                let is_binding = matches!(self.peek().kind, Tok::Ident(_))
                    && matches!(self.toks.get(self.pos + 1).map(|t| &t.kind), Some(Tok::Eq));
                if is_binding {
                    let n = self.expect_ident("associated type name")?;
                    self.expect(&Tok::Eq, "`=` in associated type binding")?;
                    let t = self.parse_type()?;
                    if assoc.iter().any(|(existing, _)| existing == &n) {
                        return self.err(&format!("duplicate associated type binding `{}`", n));
                    }
                    assoc.push((n, t));
                } else {
                    args.push(self.parse_type()?);
                }
                if self.eat(&Tok::Comma) {
                    if self.is(&Tok::Gt) {
                        break;
                    }
                    continue;
                }
                break;
            }
            self.expect(&Tok::Gt, "`>`")?;
        }
        Ok(TraitRef { name, args, assoc })
    }

    /// Parse `<T, U: Show + Convert<Str>>` for functions, traits and impl blocks.
    fn parse_bounded_type_params(
        &mut self,
    ) -> Result<(Vec<String>, Vec<(String, Vec<TraitRef>)>), String> {
        let mut type_params = Vec::new();
        let mut bounds = Vec::new();
        if !self.eat(&Tok::Lt) {
            return Ok((type_params, bounds));
        }
        if self.is(&Tok::Gt) {
            return self.err("generic declaration needs at least one type parameter");
        }
        loop {
            let p = self.expect_ident("type parameter name")?;
            if type_params.contains(&p) {
                return self.err(&format!("duplicate type parameter `{}`", p));
            }
            type_params.push(p.clone());
            let mut p_bounds: Vec<TraitRef> = Vec::new();
            if self.eat(&Tok::Colon) {
                loop {
                    let tr = self.parse_trait_ref()?;
                    if !p_bounds.iter().any(|b| b == &tr) {
                        p_bounds.push(tr);
                    }
                    if self.eat(&Tok::Plus) {
                        continue;
                    }
                    break;
                }
            }
            if !p_bounds.is_empty() {
                bounds.push((p, p_bounds));
            }
            if self.eat(&Tok::Comma) {
                if self.is(&Tok::Gt) {
                    break;
                }
                continue;
            }
            break;
        }
        self.expect(&Tok::Gt, "`>`")?;
        // Bound argument types were parsed before the new type-parameter names
        // were installed in `self.type_params`; reinterpret matching struct
        // names as type parameters now.
        let names: std::collections::HashSet<String> = type_params.iter().cloned().collect();
        let bounds = bounds
            .into_iter()
            .map(|(p, refs)| {
                let refs = refs
                    .into_iter()
                    .map(|tr| TraitRef {
                        name: tr.name,
                        args: tr
                            .args
                            .into_iter()
                            .map(|t| fix_param_type(t, &names))
                            .collect(),
                        assoc: tr
                            .assoc
                            .into_iter()
                            .map(|(n, t)| (n, fix_param_type(t, &names)))
                            .collect(),
                    })
                    .collect();
                (p, refs)
            })
            .collect();
        Ok((type_params, bounds))
    }

    fn parse_trait_def(&mut self, line: usize, is_pub: bool) -> Result<TraitDef, String> {
        let name = self.expect_ident("trait name")?;
        let (type_params, bounds) = self.parse_bounded_type_params()?;
        let mut active = vec!["Self".to_string()];
        active.extend(type_params.iter().cloned());
        let saved = std::mem::replace(&mut self.type_params, active);
        let parsed = (|| -> Result<(Vec<(String, usize)>, Vec<TraitMethodSig>), String> {
            self.expect(&Tok::LBrace, "`{` after trait name")?;
            let mut methods = Vec::new();
            let mut assoc_types = Vec::new();
            while !self.is(&Tok::RBrace) {
                if self.at_eof() {
                    return self.err("unexpected end of file: missing `}` after trait declaration");
                }
                if self.is_contextual("type") {
                    let aline = self.peek().line;
                    self.advance();
                    let aname = self.expect_ident("associated type name after `type`")?;
                    if assoc_types.iter().any(|(n, _)| n == &aname) {
                        return self.err(&format!("duplicate associated type `{}`", aname));
                    }
                    assoc_types.push((aname, aline));
                    let _ = self.eat(&Tok::Semi);
                    continue;
                }
                if !self.eat(&Tok::Fn) {
                    let t = self.peek().clone();
                    return Err(format!(
                        "{}:{}: expected a trait method signature (`fn`) or associated type (`type Name`) in trait declaration, found {}",
                        t.line,
                        t.col,
                        describe(&t.kind)
                    ));
                }
                let mline = self.peek().line;
                let mname = self.expect_ident("trait method name")?;
                if self.is(&Tok::Lt) {
                    return self.err("generic trait methods are not supported yet");
                }
                self.expect(&Tok::LParen, "`(` after trait method name")?;
                let mut params = Vec::new();
                if !self.is(&Tok::RParen) {
                    loop {
                        let receiver_mut = self.eat(&Tok::Mut) || self.eat(&Tok::Cara);
                        let pname = self.expect_ident("parameter name")?;
                        let ty = if self.eat(&Tok::Colon) {
                            Some(self.parse_type()?)
                        } else {
                            None
                        };
                        if receiver_mut && (pname != "self" || ty.is_some()) {
                            return self
                                .err("`mut`/`cara` is only valid on an untyped `self` receiver");
                        }
                        params.push(Param {
                            name: pname,
                            pattern: None,
                            ty,
                            receiver_mut,
                        });
                        if self.eat(&Tok::Comma) {
                            continue;
                        }
                        break;
                    }
                }
                self.expect(&Tok::RParen, "`)`")?;
                let ret = if self.eat(&Tok::Arrow) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                let body = if self.is(&Tok::LBrace) {
                    Some(self.parse_block()?)
                } else {
                    None
                };
                if params.first().map(|p| p.name.as_str()) != Some("self") || params[0].ty.is_some()
                {
                    return self.err(
                        "first trait method parameter must be `self` with no type annotation",
                    );
                }
                let had_semi = self.eat(&Tok::Semi);
                methods.push(TraitMethodSig {
                    name: mname,
                    params,
                    ret,
                    body,
                    line: mline,
                });
                if !self.is(&Tok::RBrace) && !had_semi && !self.at_line_end() {
                    if self.eat(&Tok::Comma) {
                        continue;
                    }
                    return self.err("expected a newline or `}` after trait method signature");
                }
            }
            self.expect(&Tok::RBrace, "`}`")?;
            Ok((assoc_types, methods))
        })();
        self.type_params = saved;
        let (assoc_types, methods) = parsed?;
        Ok(TraitDef {
            name,
            is_pub,
            type_params,
            bounds,
            assoc_types,
            methods,
            line,
        })
    }

    fn parse_impl_def(&mut self, line: usize) -> Result<ImplDef, String> {
        let (type_params, bounds) = self.parse_bounded_type_params()?;
        let mut outer = self.type_params.clone();
        outer.extend(type_params.clone());
        outer.push("Self".to_string());
        let saved = std::mem::replace(&mut self.type_params, outer);
        let parsed = (|| -> Result<ImplDef, String> {
            let saved_pos = self.pos;
            let mut try_trait: Option<(String, Vec<Type>)> = None;
            if let Some(Tok::Ident(_)) = self.toks.get(self.pos).map(|t| &t.kind) {
                let mut tname = self.expect_ident("trait name after `impl`")?;
                while self.eat(&Tok::Dot) {
                    let part = self.expect_ident("trait name after `.`")?;
                    tname.push('.');
                    tname.push_str(&part);
                }
                let mut targs = Vec::new();
                let mut valid = true;
                if self.eat(&Tok::Lt) {
                    if self.is(&Tok::Gt) {
                        valid = false;
                    } else {
                        loop {
                            match self.parse_type() {
                                Ok(ty) => targs.push(ty),
                                Err(_) => {
                                    valid = false;
                                    break;
                                }
                            }
                            if self.eat(&Tok::Comma) {
                                if self.is(&Tok::Gt) {
                                    break;
                                }
                                continue;
                            }
                            break;
                        }
                        if valid && !self.eat(&Tok::Gt) {
                            valid = false;
                        }
                    }
                }
                if valid && self.eat(&Tok::For) {
                    try_trait = Some((tname, targs));
                } else {
                    self.pos = saved_pos;
                }
            }
            let (trait_name, trait_args, target, inherent) =
                if let Some((tname, targs)) = try_trait {
                    let target = self.parse_type()?;
                    (tname, targs, target, false)
                } else {
                    let target = self.parse_type()?;
                    if !self.is(&Tok::LBrace) {
                        let t = self.peek().clone();
                        return Err(format!(
                            "{}:{}: expected `for` or `{{` after type in impl block, found {}",
                            t.line,
                            t.col,
                            describe(&t.kind)
                        ));
                    }
                    (String::new(), Vec::new(), target, true)
                };
            self.expect(&Tok::LBrace, "`{` after impl target type")?;
            let mut trait_assoc = Vec::new();
            let mut methods = Vec::new();
            while !self.is(&Tok::RBrace) {
                if self.at_eof() {
                    return self.err("unexpected end of file: missing `}` after impl block");
                }
                if self.is_contextual("type") {
                    if inherent {
                        return self.err("associated type bindings (`type Name = Type`) are only allowed in trait impl blocks");
                    }
                    let aline = self.peek().line;
                    self.advance();
                    let aname = self.expect_ident("associated type name after `type`")?;
                    self.expect(&Tok::Eq, "`=` in associated type binding")?;
                    let aty = self.parse_type()?;
                    let _ = self.eat(&Tok::Semi);
                    if trait_assoc.iter().any(|(n, _)| n == &aname) {
                        return self.err(&format!("duplicate associated type binding `{}`", aname));
                    }
                    trait_assoc.push((aname, aty));
                    if aline == 0 {
                        unreachable!();
                    }
                    continue;
                }
                if !self.eat(&Tok::Fn) {
                    let t = self.peek().clone();
                    return Err(format!(
                        "{}:{}: expected a method declaration (`fn`) or associated type binding (`type Name = Type`) in impl block, found {}",
                        t.line,
                        t.col,
                        describe(&t.kind)
                    ));
                }
                let mline = self.peek().line;
                let method = self.parse_fn_def(mline, false, false)?;
                if !method.type_params.is_empty() {
                    return self.err("generic methods inside impl blocks are not supported yet");
                }
                methods.push(method);
            }
            self.expect(&Tok::RBrace, "`}`")?;
            Ok(ImplDef {
                trait_name,
                trait_args,
                trait_assoc,
                type_params,
                bounds,
                target,
                methods,
                line,
            })
        })();
        self.type_params = saved;
        parsed
    }

    fn parse_struct_def(&mut self, line: usize, is_pub: bool) -> Result<StructDef, String> {
        let name = self.expect_ident("struct name")?;
        let type_params = self.parse_type_param_names()?;
        let saved = std::mem::replace(&mut self.type_params, type_params.clone());
        let parsed = (|| -> Result<Vec<(String, Type)>, String> {
            self.expect(&Tok::LBrace, "`{`")?;
            let mut fields = Vec::new();
            while !self.is(&Tok::RBrace) {
                if self.at_eof() {
                    return self.err("unexpected end of file: missing `}`");
                }
                let fname = self.expect_ident("field name")?;
                self.expect(&Tok::Colon, "`:`")?;
                let fty = self.parse_type()?;
                fields.push((fname, fty));
                if self.eat(&Tok::Comma) {
                    continue;
                }
                if self.is(&Tok::RBrace) {
                    break;
                }
                if self.at_line_end() {
                    continue; // newline separates fields
                }
                return self.err("expected `,`, a newline or `}` after struct field");
            }
            self.expect(&Tok::RBrace, "`}`")?;
            Ok(fields)
        })();
        self.type_params = saved;
        Ok(StructDef {
            name,
            is_pub,
            type_params,
            fields: parsed?,
            line,
        })
    }

    fn parse_enum_def(&mut self, line: usize, is_pub: bool) -> Result<EnumDef, String> {
        let name = self.expect_ident("enum name")?;
        let type_params = self.parse_type_param_names()?;
        let saved = std::mem::replace(&mut self.type_params, type_params.clone());
        let parsed = (|| -> Result<Vec<EnumVariant>, String> {
            self.expect(&Tok::LBrace, "`{`")?;
            let mut variants = Vec::new();
            while !self.is(&Tok::RBrace) {
                if self.at_eof() {
                    return self.err("unexpected end of file: missing `}`");
                }
                let vline = self.peek().line;
                let vname = self.expect_ident("variant name")?;
                let mut fields = Vec::new();
                if self.eat(&Tok::LParen) {
                    if !self.is(&Tok::RParen) {
                        loop {
                            fields.push(self.parse_type()?);
                            if self.eat(&Tok::Comma) {
                                if self.is(&Tok::RParen) {
                                    break; // trailing comma allowed
                                }
                                continue;
                            }
                            break;
                        }
                    }
                    self.expect(&Tok::RParen, "`)`")?;
                }
                variants.push(EnumVariant {
                    name: vname,
                    fields,
                    line: vline,
                });
                if self.eat(&Tok::Comma) {
                    continue;
                }
                if self.is(&Tok::RBrace) {
                    break;
                }
                if self.at_line_end() {
                    continue; // newline separates variants
                }
                return self.err("expected `,`, a newline or `}` after enum variant");
            }
            self.expect(&Tok::RBrace, "`}`")?;
            Ok(variants)
        })();
        self.type_params = saved;
        Ok(EnumDef {
            name,
            is_pub,
            type_params,
            variants: parsed?,
            line,
        })
    }

    fn parse_type_param_names(&mut self) -> Result<Vec<String>, String> {
        let mut type_params = Vec::new();
        if self.eat(&Tok::Lt) {
            if self.is(&Tok::Gt) {
                return self.err("generic declaration needs at least one type parameter");
            }
            loop {
                let p = self.expect_ident("type parameter name")?;
                if type_params.contains(&p) {
                    return self.err(&format!("duplicate type parameter `{}`", p));
                }
                type_params.push(p);
                if self.eat(&Tok::Comma) {
                    if self.is(&Tok::Gt) {
                        break;
                    }
                    continue;
                }
                break;
            }
            self.expect(&Tok::Gt, "`>`")?;
        }
        Ok(type_params)
    }

    fn parse_let(&mut self, mutable: bool, line: usize) -> Result<Stmt, String> {
        let is_pat = self.is(&Tok::LParen) || self.is_struct_pattern_start();
        if is_pat {
            let pattern = self.parse_binding_pattern()?;
            let ty = if self.eat(&Tok::Colon) {
                Some(self.parse_type()?)
            } else {
                None
            };
            self.expect(&Tok::Eq, "`=`")?;
            let value = self.parse_expr()?;
            self.stmt_end()?;
            return Ok(Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line,
            });
        }
        let name = self.expect_ident("variable name")?;
        let ty = if self.eat(&Tok::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&Tok::Eq, "`=`")?;
        let value = self.parse_expr()?;
        self.stmt_end()?;
        Ok(Stmt::Let {
            name,
            mutable,
            ty,
            value,
            line,
        })
    }

    /// True when the current position starts a `Type {` or `module.Type {`
    /// destructuring pattern (used to distinguish `let` patterns from names).
    fn is_struct_pattern_start(&self) -> bool {
        let mut pos = self.pos;
        if !matches!(self.toks.get(pos).map(|t| &t.kind), Some(Tok::Ident(_))) {
            return false;
        }
        pos += 1;
        while matches!(self.toks.get(pos).map(|t| &t.kind), Some(Tok::Dot))
            && matches!(self.toks.get(pos + 1).map(|t| &t.kind), Some(Tok::Ident(_)))
        {
            pos += 2;
        }
        if matches!(self.toks.get(pos).map(|t| &t.kind), Some(Tok::Lt)) {
            match self.scan_generic_close(pos) {
                Some(after) => pos = after,
                None => return false,
            }
        }
        matches!(self.toks.get(pos).map(|t| &t.kind), Some(Tok::LBrace))
    }

    /// Given the index of a `<`, scan a balanced type-argument list and return
    /// the index just after its closing `>`.
    fn scan_generic_close(&self, start: usize) -> Option<usize> {
        if !matches!(self.toks.get(start).map(|t| &t.kind), Some(Tok::Lt)) {
            return None;
        }
        let mut depth = 0usize;
        let mut i = start;
        while i < self.toks.len() {
            match self.toks[i].kind {
                Tok::Lt => depth += 1,
                Tok::Gt => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                Tok::Eof | Tok::Semi | Tok::LBrace | Tok::RBrace => return None,
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// True when the tokens after an already-consumed leading identifier form
    /// a generic base path followed by explicit type arguments and then `{`,
    /// `(` or `.`.
    fn generic_expr_after_name(&self) -> bool {
        let mut pos = self.pos;
        while matches!(self.toks.get(pos).map(|t| &t.kind), Some(Tok::Dot))
            && matches!(self.toks.get(pos + 1).map(|t| &t.kind), Some(Tok::Ident(_)))
        {
            pos += 2;
        }
        let after = match self.scan_generic_close(pos) {
            Some(a) => a,
            None => return false,
        };
        matches!(
            self.toks.get(after).map(|t| &t.kind),
            Some(Tok::LBrace) | Some(Tok::LParen) | Some(Tok::Dot)
        )
    }

    fn parse_binding_pattern(&mut self) -> Result<BindingPattern, String> {
        if self.eat(&Tok::LParen) {
            if self.is(&Tok::RParen) {
                return self.err("empty tuple pattern `()` is not supported");
            }
            let first = self.parse_binding_pattern()?;
            if !self.eat(&Tok::Comma) {
                self.expect(&Tok::RParen, "`)`")?;
                return Ok(first);
            }
            let mut elems = vec![first];
            while !self.is(&Tok::RParen) {
                elems.push(self.parse_binding_pattern()?);
                if self.eat(&Tok::Comma) {
                    continue;
                }
                break;
            }
            self.expect(&Tok::RParen, "`)`")?;
            return Ok(BindingPattern::Tuple(elems));
        }
        let t = self.peek().clone();
        let name = match &t.kind {
            Tok::Ident(s) => s.clone(),
            _ => {
                return Err(format!(
                    "{}:{}: expected a binding pattern (name, `_`, tuple pattern or Struct {{ field }}), found {}",
                    t.line,
                    t.col,
                    describe(&t.kind)
                ))
            }
        };
        self.advance();
        if name == "_" {
            return Ok(BindingPattern::Wildcard);
        }
        let mut type_name = name.clone();
        while self.is(&Tok::Dot) {
            self.advance();
            let part = self.expect_ident("type name after `.` in struct pattern")?;
            type_name.push('.');
            type_name.push_str(&part);
        }
        let mut type_args = Vec::new();
        if self.eat(&Tok::Lt) {
            if self.is(&Tok::Gt) {
                return self.err("generic struct pattern needs at least one type argument");
            }
            loop {
                type_args.push(self.parse_type()?);
                if self.eat(&Tok::Comma) {
                    if self.is(&Tok::Gt) {
                        break;
                    }
                    continue;
                }
                break;
            }
            self.expect(&Tok::Gt, "`>`")?;
        }
        if self.eat(&Tok::LBrace) {
            let mut fields = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            while !self.is(&Tok::RBrace) {
                if self.at_eof() {
                    return self.err("unexpected end of file: missing `}` in struct pattern");
                }
                let fname = self.expect_ident("field name in struct pattern")?;
                if fname == "_" {
                    return self.err("`_` cannot be used as a struct field name");
                }
                if seen.iter().any(|x| x == &fname) {
                    return Err(format!(
                        "{}:{}: duplicate field `{}` in struct pattern",
                        t.line, t.col, fname
                    ));
                }
                seen.push(fname.clone());
                let pat = if self.eat(&Tok::Colon) {
                    self.parse_binding_pattern()?
                } else {
                    BindingPattern::Name(fname.clone())
                };
                fields.push((fname, pat));
                if self.eat(&Tok::Comma) {
                    continue;
                }
                if self.is(&Tok::RBrace) {
                    break;
                }
                if self.at_line_end() {
                    continue;
                }
                return self.err("expected `,`, a newline or `}` after struct pattern field");
            }
            self.expect(&Tok::RBrace, "`}`")?;
            if fields.is_empty() {
                return Err(format!(
                    "{}:{}: struct pattern `{}` needs at least one field",
                    t.line, t.col, type_name
                ));
            }
            return Ok(BindingPattern::Struct {
                name: type_name,
                type_args,
                fields,
            });
        }
        if type_name != name {
            return Err(format!(
                "{}:{}: qualified name `{}` is only valid as a struct pattern with `{{ ... }}`",
                t.line, t.col, type_name
            ));
        }
        Ok(BindingPattern::Name(name))
    }

    fn parse_while(&mut self, label: Option<String>, line: usize) -> Result<Stmt, String> {
        let cond = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(Stmt::While {
            label,
            cond,
            body,
            line,
        })
    }

    fn parse_for(&mut self, label: Option<String>, line: usize) -> Result<Stmt, String> {
        let pat_pos = self.pos;
        let pattern = self.parse_binding_pattern()?;
        self.expect(&Tok::In, "`in`")?;
        let first = self.parse_expr()?;
        let iter = if self.eat(&Tok::DotDot) {
            let end = self.parse_expr()?;
            ForIter::Range { start: first, end }
        } else if self.eat(&Tok::DotDotEq) {
            let end = self.parse_expr()?;
            let inclusive_end = Expr::Binary {
                op: BinOp::Add,
                lhs: Box::new(end),
                rhs: Box::new(Expr::Int(1)),
                line,
            };
            ForIter::Range {
                start: first,
                end: inclusive_end,
            }
        } else {
            // `for x in array` (an array expression, not a range)
            ForIter::Array(first)
        };
        let mut body = self.parse_block()?;
        let var = match pattern {
            BindingPattern::Name(name) => name,
            BindingPattern::Wildcard => format!("__for_wc_{}_{}", line, pat_pos),
            other => {
                let tmp = format!("__for_pat_{}_{}", line, pat_pos);
                let let_stmt = Stmt::LetPat {
                    pattern: other,
                    mutable: false,
                    ty: None,
                    value: Expr::Ident {
                        name: tmp.clone(),
                        line,
                    },
                    line,
                };
                body.insert(0, let_stmt);
                tmp
            }
        };
        Ok(Stmt::For {
            label,
            var,
            iter,
            body,
            line,
        })
    }

    /// Optional label after `break`/`continue`, only when it sits on the same
    /// line (otherwise the next line starts a new statement).
    fn parse_jump_label(&mut self, kw_line: usize) -> Option<String> {
        if self.peek().line == kw_line {
            if let Some(name) = label_name(&self.peek().kind) {
                self.advance();
                return Some(name);
            }
        }
        None
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Tok::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        while !self.is(&Tok::RBrace) {
            if self.at_eof() {
                return self.err("unexpected end of file: missing `}`");
            }
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(stmts)
    }

    // ---------------- expressions ----------------

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_assign()
    }

    fn parse_assign(&mut self) -> Result<Expr, String> {
        let lhs = self.parse_pipe()?;
        let t = self.peek().clone();
        let op = match t.kind {
            Tok::Eq => Some(None),
            Tok::PlusEq => Some(Some(BinOp::Add)),
            Tok::MinusEq => Some(Some(BinOp::Sub)),
            Tok::StarEq => Some(Some(BinOp::Mul)),
            Tok::SlashEq => Some(Some(BinOp::Div)),
            Tok::PercentEq => Some(Some(BinOp::Mod)),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let value = self.parse_assign()?;
            match lhs {
                Expr::Ident { name, .. } => Ok(Expr::Assign {
                    name,
                    op,
                    value: Box::new(value),
                    line: t.line,
                }),
                Expr::Index { target, index, .. } => match *target {
                    Expr::Ident { name, .. } => Ok(Expr::IndexAssign {
                        name,
                        index,
                        op,
                        value: Box::new(value),
                        line: t.line,
                    }),
                    _ => Err(format!("{}:{}: invalid assignment target", t.line, t.col)),
                },
                Expr::Field { .. } => {
                    // Flatten `a.b.c` into a path rooted at a variable.
                    let mut path: Vec<String> = Vec::new();
                    let mut cur = lhs;
                    loop {
                        match cur {
                            Expr::Field { target, field, .. } => {
                                path.push(field);
                                cur = *target;
                            }
                            Expr::Ident { name, .. } => {
                                path.reverse();
                                return Ok(Expr::FieldAssign {
                                    name,
                                    path,
                                    op,
                                    value: Box::new(value),
                                    line: t.line,
                                });
                            }
                            _ => {
                                return Err(format!(
                                    "{}:{}: invalid assignment target (field assignment must start from a variable, e.g. `p.x = value`)",
                                    t.line, t.col
                                ))
                            }
                        }
                    }
                }
                _ => Err(format!("{}:{}: invalid assignment target", t.line, t.col)),
            }
        } else {
            Ok(lhs)
        }
    }

    fn parse_pipe(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_or()?;
        loop {
            let t = self.peek().clone();
            if self.eat(&Tok::PipeGt) {
                let rhs = self.parse_or()?;
                lhs = match rhs {
                    Expr::Call {
                        name,
                        type_args,
                        mut args,
                        line,
                    } => {
                        args.insert(0, lhs);
                        Expr::Call {
                            name,
                            type_args,
                            args,
                            line,
                        }
                    }
                    Expr::MethodCall {
                        receiver,
                        method,
                        mut args,
                        line,
                    } => {
                        args.insert(0, lhs);
                        Expr::MethodCall {
                            receiver,
                            method,
                            args,
                            line,
                        }
                    }
                    Expr::Ident { name, line } => Expr::Call {
                        name,
                        type_args: Vec::new(),
                        args: vec![lhs],
                        line,
                    },
                    Expr::Field {
                        target,
                        field,
                        line,
                    } => Expr::MethodCall {
                        receiver: target,
                        method: field,
                        args: vec![lhs],
                        line,
                    },
                    _ => {
                        return Err(format!(
                            "{}:{}: right-hand side of `|>` must be a function or call expression",
                            t.line, t.col
                        ))
                    }
                };
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        loop {
            let t = self.peek().clone();
            if self.eat(&Tok::OrOr) {
                let rhs = self.parse_and()?;
                lhs = Expr::Binary {
                    op: BinOp::Or,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    line: t.line,
                };
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_cmp()?;
        loop {
            let t = self.peek().clone();
            if self.eat(&Tok::AndAnd) {
                let rhs = self.parse_cmp()?;
                lhs = Expr::Binary {
                    op: BinOp::And,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    line: t.line,
                };
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let lhs = self.parse_add()?;
        let t = self.peek().clone();
        let op = match t.kind {
            Tok::EqEq => Some(BinOp::Eq),
            Tok::BangEq => Some(BinOp::Ne),
            Tok::Lt => Some(BinOp::Lt),
            Tok::LtEq => Some(BinOp::Le),
            Tok::Gt => Some(BinOp::Gt),
            Tok::GtEq => Some(BinOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let rhs = self.parse_add()?;
            Ok(Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                line: t.line,
            })
        } else {
            Ok(lhs)
        }
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_mul()?;
        loop {
            let t = self.peek().clone();
            let op = match t.kind {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                line: t.line,
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            let t = self.peek().clone();
            let op = match t.kind {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Mod,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                line: t.line,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        let t = self.peek().clone();
        match t.kind {
            Tok::Await => {
                self.advance();
                let e = self.parse_unary()?;
                Ok(Expr::Await {
                    expr: Box::new(e),
                    line: t.line,
                })
            }
            Tok::Minus => {
                self.advance();
                let e = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnOp::Neg,
                    expr: Box::new(e),
                    line: t.line,
                })
            }
            Tok::Bang => {
                self.advance();
                let e = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnOp::Not,
                    expr: Box::new(e),
                    line: t.line,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    /// Postfix indexing and field access: `expr[index]`, `expr.field`
    /// (also allows `f(x).field`, `a[0].x`, `[1,2][0]`, ...).
    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.is(&Tok::LBracket) {
                let t = self.peek().clone();
                self.advance();
                if self.eat(&Tok::DotDot) {
                    let end = if self.eat(&Tok::RBracket) {
                        None
                    } else {
                        let e = self.parse_expr()?;
                        self.expect(&Tok::RBracket, "`]`")?;
                        Some(Box::new(e))
                    };
                    expr = Expr::Slice {
                        target: Box::new(expr),
                        start: None,
                        end,
                        line: t.line,
                    };
                } else {
                    let start = self.parse_expr()?;
                    if self.eat(&Tok::DotDot) {
                        let end = if self.eat(&Tok::RBracket) {
                            None
                        } else {
                            let e = self.parse_expr()?;
                            self.expect(&Tok::RBracket, "`]`")?;
                            Some(Box::new(e))
                        };
                        expr = Expr::Slice {
                            target: Box::new(expr),
                            start: Some(Box::new(start)),
                            end,
                            line: t.line,
                        };
                    } else {
                        self.expect(&Tok::RBracket, "`]`")?;
                        expr = Expr::Index {
                            target: Box::new(expr),
                            index: Box::new(start),
                            line: t.line,
                        };
                    }
                }
            } else if self.is(&Tok::Dot) {
                let t = self.peek().clone();
                self.advance();
                if let Tok::Int(v) = self.peek().kind {
                    if v < 0 {
                        return self.err("tuple index must be non-negative");
                    }
                    self.advance();
                    expr = Expr::TupleIndex {
                        target: Box::new(expr),
                        index: v as usize,
                        line: t.line,
                    };
                } else {
                    let field = self.expect_ident("field name")?;
                    expr = Expr::Field {
                        target: Box::new(expr),
                        field,
                        line: t.line,
                    };
                }
            } else if self.is(&Tok::LParen) {
                // A `(` on a new line starts a new statement/match arm (often a
                // tuple pattern), not a call on the previous expression.
                let prev_line = if self.pos > 0 {
                    self.toks[self.pos - 1].line
                } else {
                    0
                };
                if self.peek().line > prev_line {
                    break;
                }
                // `Shape.Circle(2.0)` or `lib.make(2)`: keep the dotted path;
                // the module resolver decides whether it is an enum constructor
                // or a namespaced function call. Other callees (a lambda,
                // indexing result, chained call, ...) become first-class calls.
                let t = self.peek().clone();
                let path = flatten_field_path(&expr);
                self.advance(); // `(`
                let mut args = Vec::new();
                if !self.is(&Tok::RParen) {
                    loop {
                        args.push(self.parse_expr()?);
                        if self.eat(&Tok::Comma) {
                            if self.is(&Tok::RParen) {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                }
                self.expect(&Tok::RParen, "`)`")?;
                match path {
                    Some(mut segments) if segments.len() >= 2 => {
                        let variant = segments.pop().unwrap();
                        let enum_name = segments.join(".");
                        expr = Expr::EnumInit {
                            enum_name,
                            type_args: Vec::new(),
                            variant,
                            args,
                            line: t.line,
                        };
                    }
                    Some(mut segments) if segments.len() == 1 => {
                        let name = segments.pop().unwrap();
                        expr = Expr::Call {
                            name,
                            type_args: Vec::new(),
                            args,
                            line: t.line,
                        };
                    }
                    _ => {
                        expr = Expr::CallValue {
                            callee: Box::new(expr),
                            args,
                            line: t.line,
                        };
                    }
                }
            } else if let Tok::Question = self.peek().kind {
                let t = self.advance();
                expr = Expr::Try {
                    expr: Box::new(expr),
                    line: t.line,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    /// True when the upcoming tokens are `{ ident :`, the unambiguous start of
    /// a struct literal. Empty struct literals `Name {}` are intentionally not
    /// supported because they would collide with `if flag { ... }`.
    fn is_struct_literal_start(&self) -> bool {
        if !self.is(&Tok::LBrace) {
            return false;
        }
        let a = self.toks.get(self.pos + 1).map(|t| &t.kind);
        let b = self.toks.get(self.pos + 2).map(|t| &t.kind);
        (matches!(a, Some(Tok::Ident(_)))
            && matches!(b, Some(Tok::Colon) | Some(Tok::Comma)))
            || matches!(a, Some(Tok::DotDot))
    }

    /// Number of `.Name` segments in `Name.Name... { field:`, when the current
    /// token is the first `.` after an already-consumed leading name.
    fn qualified_struct_tail_len(&self) -> Option<usize> {
        let mut pos = self.pos;
        let mut count = 0usize;
        loop {
            if !matches!(self.toks.get(pos).map(|t| &t.kind), Some(Tok::Dot)) {
                break;
            }
            if !matches!(self.toks.get(pos + 1).map(|t| &t.kind), Some(Tok::Ident(_))) {
                return None;
            }
            pos += 2;
            count += 1;
        }
        if count == 0 {
            return None;
        }
        let a = self.toks.get(pos).map(|t| &t.kind);
        let b = self.toks.get(pos + 1).map(|t| &t.kind);
        let c = self.toks.get(pos + 2).map(|t| &t.kind);
        if matches!(a, Some(Tok::LBrace))
            && ((matches!(b, Some(Tok::Ident(_)))
                && matches!(c, Some(Tok::Colon) | Some(Tok::Comma)))
                || matches!(b, Some(Tok::DotDot)))
        {
            Some(count)
        } else {
            None
        }
    }

    /// Parse struct-literal fields (and optional trailing `..base`) after `{`.
    fn parse_struct_fields_after_brace(
        &mut self,
    ) -> Result<(Vec<(String, Expr)>, Option<Box<Expr>>), String> {
        let mut fields = Vec::new();
        let mut base: Option<Box<Expr>> = None;
        loop {
            if self.is(&Tok::RBrace) {
                break;
            }
            if self.eat(&Tok::DotDot) {
                let expr = self.parse_expr()?;
                base = Some(Box::new(expr));
                self.eat(&Tok::Comma);
                if !self.is(&Tok::RBrace) {
                    return self.err("expected `}` after struct update `..base`");
                }
                break;
            }
            let fline = self.peek().line;
            let fname = self.expect_ident("field name")?;
            let fval = if self.eat(&Tok::Colon) {
                self.parse_expr()?
            } else {
                Expr::Ident {
                    name: fname.clone(),
                    line: fline,
                }
            };
            fields.push((fname, fval));
            if self.eat(&Tok::Comma) {
                continue;
            }
            if self.is(&Tok::RBrace) {
                break;
            }
            if self.at_line_end() {
                continue;
            }
            return self.err("expected `,`, a newline or `}` after struct field");
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok((fields, base))
    }

    fn parse_fstr(&self, raw: &str, line: usize, col: usize) -> Result<Expr, String> {
        let chars: Vec<char> = raw.chars().collect();
        let mut i = 0usize;
        let mut lit = String::new();
        let mut parts: Vec<Expr> = Vec::new();
        while i < chars.len() {
            let ch = chars[i];
            if ch == '{' {
                if i + 1 < chars.len() && chars[i + 1] == '{' {
                    lit.push('{');
                    i += 2;
                    continue;
                }
                if !lit.is_empty() {
                    parts.push(Expr::Str(std::mem::take(&mut lit)));
                }
                i += 1;
                let expr_start = i;
                let mut depth = 1usize;
                while i < chars.len() && depth > 0 {
                    let c = chars[i];
                    if c == '"' {
                        i += 1;
                        while i < chars.len() {
                            let sc = chars[i];
                            i += 1;
                            if sc == '\\' && i < chars.len() {
                                i += 1;
                            } else if sc == '"' {
                                break;
                            }
                        }
                        continue;
                    }
                    if c == '{' {
                        depth += 1;
                    } else if c == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                if depth != 0 {
                    return Err(format!("{}:{}: unclosed `{{` in f-string literal", line, col));
                }
                let expr_src: String = chars[expr_start..i].iter().collect();
                i += 1; // skip closing `}`
                if expr_src.trim().is_empty() {
                    return Err(format!(
                        "{}:{}: empty interpolation `{{}}` in f-string literal",
                        line, col
                    ));
                }
                let sub_toks = crate::lexer::lex(&expr_src).map_err(|e| {
                    format!("{}:{}: invalid f-string expression: {}", line, col, e)
                })?;
                let mut sub_parser = Parser {
                    toks: sub_toks,
                    pos: 0,
                    type_params: self.type_params.clone(),
                };
                let expr = sub_parser.parse_expr().map_err(|e| {
                    format!("{}:{}: invalid f-string expression: {}", line, col, e)
                })?;
                if !sub_parser.at_eof() {
                    return Err(format!(
                        "{}:{}: unexpected token {} in f-string expression",
                        line,
                        col,
                        crate::token::describe(&sub_parser.peek().kind)
                    ));
                }
                parts.push(Expr::Call {
                    name: "to_str".to_string(),
                    type_args: Vec::new(),
                    args: vec![expr],
                    line,
                });
            } else if ch == '}' {
                if i + 1 < chars.len() && chars[i + 1] == '}' {
                    lit.push('}');
                    i += 2;
                    continue;
                }
                return Err(format!(
                    "{}:{}: unmatched `}}` in f-string literal (use `}}}}` for a literal brace)",
                    line, col
                ));
            } else {
                lit.push(ch);
                i += 1;
            }
        }
        if !lit.is_empty() {
            parts.push(Expr::Str(lit));
        }
        let mut iter = parts.into_iter();
        let Some(mut acc) = iter.next() else {
            return Ok(Expr::Str(String::new()));
        };
        for part in iter {
            acc = Expr::Binary {
                op: BinOp::Add,
                lhs: Box::new(acc),
                rhs: Box::new(part),
                line,
            };
        }
        Ok(acc)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let t = self.peek().clone();
        match t.kind {
            Tok::Int(v) => {
                self.advance();
                Ok(Expr::Int(v))
            }
            Tok::Float(v) => {
                self.advance();
                Ok(Expr::Float(v))
            }
            Tok::Str(s) => {
                self.advance();
                Ok(Expr::Str(s))
            }
            Tok::FStr(raw) => {
                self.advance();
                self.parse_fstr(&raw, t.line, t.col)
            }
            Tok::True => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            Tok::False => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            Tok::Ident(name) => {
                self.advance();
                // Explicit generic struct literal, enum constructor or call:
                // `Box<Int> { ... }`, `Maybe<Int>.Some(1)`, `id<Int>(1)`,
                // `m.Box<Int> { ... }`, `m.id<Int>(1)`.
                if name != "Map" && self.generic_expr_after_name() {
                    let mut base = name.clone();
                    while self.is(&Tok::Dot) {
                        self.advance();
                        let part = self.expect_ident("generic name after `.`")?;
                        base.push('.');
                        base.push_str(&part);
                    }
                    self.expect(&Tok::Lt, "`<`")?;
                    let mut type_args = Vec::new();
                    if self.is(&Tok::Gt) {
                        return self.err(&format!("`{}` needs type arguments", base));
                    }
                    loop {
                        type_args.push(self.parse_type()?);
                        if self.eat(&Tok::Comma) {
                            if self.is(&Tok::Gt) {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                    self.expect(&Tok::Gt, "`>`")?;
                    if self.is(&Tok::LBrace) {
                        self.advance();
                        let (fields, base_expr) = self.parse_struct_fields_after_brace()?;
                        return Ok(Expr::StructLit {
                            name: base,
                            type_args,
                            fields,
                            base: base_expr,
                            line: t.line,
                        });
                    }
                    if self.is(&Tok::LParen) {
                        self.advance();
                        let mut args = Vec::new();
                        if !self.is(&Tok::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if self.eat(&Tok::Comma) {
                                    if self.is(&Tok::RParen) {
                                        break;
                                    }
                                    continue;
                                }
                                break;
                            }
                        }
                        self.expect(&Tok::RParen, "`)`")?;
                        return Ok(Expr::Call {
                            name: base,
                            type_args,
                            args,
                            line: t.line,
                        });
                    }
                    self.expect(&Tok::Dot, "`.` before a variant name")?;
                    let variant = self.expect_ident("variant name")?;
                    let mut args = Vec::new();
                    if self.eat(&Tok::LParen) {
                        if !self.is(&Tok::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if self.eat(&Tok::Comma) {
                                    if self.is(&Tok::RParen) {
                                        break;
                                    }
                                    continue;
                                }
                                break;
                            }
                        }
                        self.expect(&Tok::RParen, "`)`")?;
                    }
                    return Ok(Expr::EnumInit {
                        enum_name: base,
                        type_args,
                        variant,
                        args,
                        line: t.line,
                    });
                }
                // `lib.Point { x: 1 }`: a module-qualified struct literal.
                if let Some(extra) = self.qualified_struct_tail_len() {
                    let mut full = name.clone();
                    for _ in 0..extra {
                        self.expect(&Tok::Dot, "`.` in qualified type name")?;
                        let part = self.expect_ident("type name after `.`")?;
                        full.push('.');
                        full.push_str(&part);
                    }
                    self.expect(&Tok::LBrace, "`{`")?;
                    let (fields, base) = self.parse_struct_fields_after_brace()?;
                    return Ok(Expr::StructLit {
                        name: full,
                        type_args: Vec::new(),
                        fields,
                        base,
                        line: t.line,
                    });
                }
                // `Map<Int>()` / `Map()`: empty map construction.
                if name == "Map" {
                    if matches!(self.peek().kind, Tok::Lt) {
                        let lt = self.advance();
                        let inner = self.parse_type()?;
                        if self.eat(&Tok::Comma) {
                            return Err(format!(
                                "{}:{}: `Map` expects exactly 1 type argument (keys are always Str)",
                                lt.line, lt.col
                            ));
                        }
                        self.expect(&Tok::Gt, "`>`")?;
                        self.expect(&Tok::LParen, "`(` after `Map<T>`")?;
                        if !self.is(&Tok::RParen) {
                            return self.err("`Map<T>()` takes no arguments");
                        }
                        self.expect(&Tok::RParen, "`)`")?;
                        return Ok(Expr::MapNew {
                            value_ty: Some(inner),
                            line: t.line,
                        });
                    }
                    if self.eat(&Tok::LParen) {
                        if !self.is(&Tok::RParen) {
                            return self.err("`Map()` takes no arguments");
                        }
                        self.expect(&Tok::RParen, "`)`")?;
                        return Ok(Expr::MapNew {
                            value_ty: None,
                            line: t.line,
                        });
                    }
                }
                // `Option<Int>.None`, `Result<Int, Str>.Ok(1)`: explicit type
                // arguments on a built-in enum constructor.
                if (name == "Option" || name == "Result") && matches!(self.peek().kind, Tok::Lt) {
                    let lt = self.advance();
                    let mut type_args = Vec::new();
                    if self.is(&Tok::Gt) {
                        return self.err(&format!("`{}` needs type arguments", name));
                    }
                    loop {
                        type_args.push(self.parse_type()?);
                        if self.eat(&Tok::Comma) {
                            continue;
                        }
                        break;
                    }
                    self.expect(&Tok::Gt, "`>`")?;
                    let want = if name == "Option" { 1 } else { 2 };
                    if type_args.len() != want {
                        return Err(format!(
                            "{}:{}: `{}` expects {} type argument(s), got {}",
                            lt.line,
                            lt.col,
                            name,
                            want,
                            type_args.len()
                        ));
                    }
                    self.expect(&Tok::Dot, "`.` before a variant name")?;
                    let variant = self.expect_ident("variant name")?;
                    let mut args = Vec::new();
                    if self.eat(&Tok::LParen) {
                        if !self.is(&Tok::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if self.eat(&Tok::Comma) {
                                    continue;
                                }
                                break;
                            }
                        }
                        self.expect(&Tok::RParen, "`)`")?;
                    }
                    return Ok(Expr::EnumInit {
                        enum_name: name,
                        type_args,
                        variant,
                        args,
                        line: t.line,
                    });
                }
                if self.eat(&Tok::LParen) {
                    let mut args = Vec::new();
                    if !self.is(&Tok::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if self.eat(&Tok::Comma) {
                                continue;
                            }
                            break;
                        }
                    }
                    self.expect(&Tok::RParen, "`)`")?;
                    Ok(Expr::Call {
                        name,
                        type_args: Vec::new(),
                        args,
                        line: t.line,
                    })
                } else if self.is_struct_literal_start() {
                    // `Point { x: 3, y: 4 }`: distinguished from `if flag { ... }`
                    // by requiring `{ ident :` immediately after the name.
                    self.advance(); // `{`
                    let (fields, base) = self.parse_struct_fields_after_brace()?;
                    Ok(Expr::StructLit {
                        name,
                        type_args: Vec::new(),
                        fields,
                        base,
                        line: t.line,
                    })
                } else {
                    Ok(Expr::Ident { name, line: t.line })
                }
            }
            Tok::LParen => {
                self.advance();
                if self.is(&Tok::RParen) {
                    return self
                        .err("empty tuple `()` is not supported (there is no Unit expression)");
                }
                let first = self.parse_expr()?;
                if self.eat(&Tok::Comma) {
                    let mut elems = vec![first];
                    while !self.is(&Tok::RParen) {
                        elems.push(self.parse_expr()?);
                        if self.eat(&Tok::Comma) {
                            continue;
                        }
                        break;
                    }
                    self.expect(&Tok::RParen, "`)`")?;
                    Ok(Expr::Tuple(elems))
                } else {
                    self.expect(&Tok::RParen, "`)`")?;
                    Ok(first)
                }
            }
            Tok::If => {
                self.advance();
                self.parse_if_expr()
            }
            Tok::Match => {
                self.advance();
                self.parse_match_expr(t.line)
            }
            Tok::Fn => {
                self.advance();
                self.parse_lambda_expr(t.line)
            }
            Tok::LBrace => {
                let body = self.parse_block()?;
                Ok(Expr::Block(body))
            }
            Tok::LBracket => {
                self.advance();
                let mut elems = Vec::new();
                if !self.is(&Tok::RBracket) {
                    loop {
                        elems.push(self.parse_expr()?);
                        if self.eat(&Tok::Comma) {
                            if self.is(&Tok::RBracket) {
                                break; // trailing comma allowed
                            }
                            continue;
                        }
                        break;
                    }
                }
                self.expect(&Tok::RBracket, "`]`")?;
                Ok(Expr::Array(elems))
            }
            _ => self.err(&format!(
                "expected an expression, found {}",
                describe(&t.kind)
            )),
        }
    }

    fn parse_lambda_expr(&mut self, line: usize) -> Result<Expr, String> {
        self.expect(&Tok::LParen, "`(` after `fn` in an anonymous function")?;
        let mut params = Vec::new();
        let mut prelude: Vec<Stmt> = Vec::new();
        let mut p_idx = 0usize;
        if !self.is(&Tok::RParen) {
            loop {
                let p_pos = self.pos;
                let pattern = self.parse_binding_pattern()?;
                let ty = if self.eat(&Tok::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                let pname = match pattern {
                    BindingPattern::Name(name) => name,
                    BindingPattern::Wildcard => format!("__lam_wc_{}_{}_{}", line, p_pos, p_idx),
                    other => {
                        let tmp = format!("__lam_pat_{}_{}_{}", line, p_pos, p_idx);
                        prelude.push(Stmt::LetPat {
                            pattern: other,
                            mutable: false,
                            ty: None,
                            value: Expr::Ident {
                                name: tmp.clone(),
                                line,
                            },
                            line,
                        });
                        tmp
                    }
                };
                p_idx += 1;
                params.push(Param {
                    name: pname,
                    pattern: None,
                    ty,
                    receiver_mut: false,
                });
                if self.eat(&Tok::Comma) {
                    if self.is(&Tok::RParen) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect(&Tok::RParen, "`)`")?;
        let ret = if self.eat(&Tok::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        let mut body = self.parse_block()?;
        if !prelude.is_empty() {
            prelude.extend(body);
            body = prelude;
        }
        Ok(Expr::Lambda {
            params,
            ret,
            body,
            line,
        })
    }

    fn parse_pattern(&mut self) -> Result<Pattern, String> {
        self.parse_pattern_impl(false)
    }

    fn parse_nested_pattern(&mut self) -> Result<Pattern, String> {
        self.parse_pattern_impl(true)
    }

    fn parse_pattern_impl(&mut self, nested: bool) -> Result<Pattern, String> {
        let first = self.parse_single_pattern(nested)?;
        let line = match &first {
            Pattern::Wildcard { line }
            | Pattern::Binding { line, .. }
            | Pattern::Literal { line, .. }
            | Pattern::Range { line, .. }
            | Pattern::Tuple { line, .. }
            | Pattern::Struct { line, .. }
            | Pattern::Variant { line, .. }
            | Pattern::Or { line, .. } => *line,
        };
        let mut alternatives = vec![first];
        while self.eat(&Tok::Pipe) {
            alternatives.push(self.parse_single_pattern(nested)?);
        }
        if alternatives.len() == 1 {
            Ok(alternatives.pop().unwrap())
        } else {
            Ok(Pattern::Or { alternatives, line })
        }
    }

    fn parse_scalar_number_literal(&mut self) -> Result<LiteralPattern, String> {
        let t = self.peek().clone();
        match t.kind {
            Tok::Int(n) => {
                self.advance();
                Ok(LiteralPattern::Int(n))
            }
            Tok::Float(f) => {
                self.advance();
                Ok(LiteralPattern::Float(f))
            }
            Tok::Minus => {
                self.advance();
                let nt = self.peek().clone();
                let value = match nt.kind {
                    Tok::Int(n) => LiteralPattern::Int(n.wrapping_neg()),
                    Tok::Float(f) => LiteralPattern::Float(-f),
                    _ => return self.err("expected a number after `-` in a range pattern"),
                };
                self.advance();
                Ok(value)
            }
            _ => self.err("expected a numeric literal for range pattern end"),
        }
    }

    fn parse_pattern_literal(&mut self, t: &Token) -> Result<Option<Pattern>, String> {
        let lit = match &t.kind {
            Tok::Int(n) => {
                self.advance();
                LiteralPattern::Int(*n)
            }
            Tok::Float(f) => {
                self.advance();
                LiteralPattern::Float(*f)
            }
            Tok::Str(st) => {
                self.advance();
                return Ok(Some(Pattern::Literal {
                    value: LiteralPattern::Str(st.clone()),
                    line: t.line,
                }));
            }
            Tok::True => {
                self.advance();
                return Ok(Some(Pattern::Literal {
                    value: LiteralPattern::Bool(true),
                    line: t.line,
                }));
            }
            Tok::False => {
                self.advance();
                return Ok(Some(Pattern::Literal {
                    value: LiteralPattern::Bool(false),
                    line: t.line,
                }));
            }
            Tok::Minus => {
                self.advance();
                let nt = self.peek().clone();
                let value = match nt.kind {
                    Tok::Int(n) => LiteralPattern::Int(n.wrapping_neg()),
                    Tok::Float(f) => LiteralPattern::Float(-f),
                    _ => return self.err("expected a number after `-` in a pattern literal"),
                };
                self.advance();
                value
            }
            _ => return Ok(None),
        };
        if self.eat(&Tok::DotDotEq) {
            let end = self.parse_scalar_number_literal()?;
            return Ok(Some(Pattern::Range {
                start: lit,
                end,
                inclusive: true,
                line: t.line,
            }));
        }
        if self.eat(&Tok::DotDot) {
            let end = self.parse_scalar_number_literal()?;
            return Ok(Some(Pattern::Range {
                start: lit,
                end,
                inclusive: false,
                line: t.line,
            }));
        }
        Ok(Some(Pattern::Literal {
            value: lit,
            line: t.line,
        }))
    }

    fn parse_single_pattern(&mut self, nested: bool) -> Result<Pattern, String> {
        let t = self.peek().clone();
        if self.eat(&Tok::LParen) {
            if self.is(&Tok::RParen) {
                return self.err("empty tuple pattern `()` is not supported");
            }
            let first = self.parse_nested_pattern()?;
            if !self.eat(&Tok::Comma) {
                self.expect(&Tok::RParen, "`)`")?;
                return Ok(first);
            }
            let mut elems = vec![first];
            while !self.is(&Tok::RParen) {
                elems.push(self.parse_nested_pattern()?);
                if self.eat(&Tok::Comma) {
                    continue;
                }
                break;
            }
            self.expect(&Tok::RParen, "`)`")?;
            return Ok(Pattern::Tuple {
                elems,
                line: t.line,
            });
        }
        if let Some(lit) = self.parse_pattern_literal(&t)? {
            return Ok(lit);
        }
        let name = match &t.kind {
            Tok::Ident(s) => {
                let s = s.clone();
                self.advance();
                s
            }
            _ => {
                return self.err(
                    "expected a pattern (`_`, a literal, tuple, struct, `Variant`, or `Enum.Variant`)",
                );
            }
        };
        if name == "_" {
            if self.is(&Tok::LParen) || self.is(&Tok::Dot) || self.is(&Tok::LBrace) {
                return self.err("`_` wildcard cannot have a variant path, fields or bindings");
            }
            return Ok(Pattern::Wildcard { line: t.line });
        }
        let mut segments = vec![name.clone()];
        while self.eat(&Tok::Dot) {
            segments.push(self.expect_ident("variant or type name")?);
        }
        let mut type_args = Vec::new();
        if self.is(&Tok::Lt) {
            self.advance();
            if self.is(&Tok::Gt) {
                return self.err("generic struct pattern needs at least one type argument");
            }
            loop {
                type_args.push(self.parse_type()?);
                if self.eat(&Tok::Comma) {
                    if self.is(&Tok::Gt) {
                        break;
                    }
                    continue;
                }
                break;
            }
            self.expect(&Tok::Gt, "`>`")?;
        }
        if self.eat(&Tok::LBrace) {
            let mut fields = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            while !self.is(&Tok::RBrace) {
                if self.at_eof() {
                    return self.err("unexpected end of file: missing `}` in struct pattern");
                }
                let fname = self.expect_ident("field name in struct pattern")?;
                if fname == "_" {
                    return self.err("`_` cannot be used as a struct field name");
                }
                if seen.iter().any(|x| x == &fname) {
                    return Err(format!(
                        "{}:{}: duplicate field `{}` in struct pattern",
                        t.line, t.col, fname
                    ));
                }
                seen.push(fname.clone());
                let pat = if self.eat(&Tok::Colon) {
                    self.parse_nested_pattern()?
                } else {
                    Pattern::Binding {
                        name: fname.clone(),
                        line: t.line,
                    }
                };
                fields.push((fname, pat));
                if self.eat(&Tok::Comma) {
                    continue;
                }
                if self.is(&Tok::RBrace) {
                    break;
                }
                if self.at_line_end() {
                    continue;
                }
                return self.err("expected `,`, a newline or `}` after struct pattern field");
            }
            self.expect(&Tok::RBrace, "`}`")?;
            return Ok(Pattern::Struct {
                name: segments.join("."),
                type_args,
                fields,
                line: t.line,
            });
        }
        if !type_args.is_empty() {
            return self.err(
                "generic pattern arguments are only valid on struct patterns `Name<...> { ... }`",
            );
        }
        if self.eat(&Tok::LParen) {
            let mut fields = Vec::new();
            if !self.is(&Tok::RParen) {
                loop {
                    fields.push(self.parse_nested_pattern()?);
                    if self.eat(&Tok::Comma) {
                        if self.is(&Tok::RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(&Tok::RParen, "`)`")?;
            let variant = segments.pop().unwrap();
            let enum_name = if segments.is_empty() {
                None
            } else {
                Some(segments.join("."))
            };
            return Ok(Pattern::Variant {
                enum_name,
                variant,
                fields,
                line: t.line,
            });
        }
        if segments.len() > 1 {
            let variant = segments.pop().unwrap();
            return Ok(Pattern::Variant {
                enum_name: Some(segments.join(".")),
                variant,
                fields: Vec::new(),
                line: t.line,
            });
        }
        if nested {
            Ok(Pattern::Binding { name, line: t.line })
        } else {
            Ok(Pattern::Variant {
                enum_name: None,
                variant: name,
                fields: Vec::new(),
                line: t.line,
            })
        }
    }

    fn parse_match_expr(&mut self, line: usize) -> Result<Expr, String> {
        let scrutinee = self.parse_expr()?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut arms = Vec::new();
        while !self.is(&Tok::RBrace) {
            if self.at_eof() {
                return self.err("unexpected end of file: missing `}`");
            }
            let pattern = self.parse_pattern()?;
            let guard = if self.eat(&Tok::If) {
                let guard_line = self.peek().line;
                Some((self.parse_expr()?, guard_line))
            } else {
                None
            };
            self.expect(&Tok::FatArrow, "`=>`")?;
            let body = self.parse_expr()?;
            arms.push(MatchArm {
                pattern,
                guard,
                body,
            });
            if self.eat(&Tok::Comma) {
                continue;
            }
            if self.is(&Tok::RBrace) {
                break;
            }
            if self.at_line_end() {
                continue;
            }
            return self.err("expected `,`, a newline or `}` after match arm");
        }
        self.expect(&Tok::RBrace, "`}`")?;
        if arms.is_empty() {
            return Err(format!(
                "{}:{}: match expression needs at least one arm",
                line,
                self.peek().col
            ));
        }
        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            line,
        })
    }

    fn parse_if_expr(&mut self) -> Result<Expr, String> {
        let cond = self.parse_expr()?;
        let then_body = self.parse_block()?;
        let else_branch = if self.eat(&Tok::Else) {
            if self.is(&Tok::If) {
                self.advance();
                Some(Box::new(self.parse_if_expr()?))
            } else {
                let b = self.parse_block()?;
                Some(Box::new(Expr::Block(b)))
            }
        } else {
            None
        };
        Ok(Expr::If {
            cond: Box::new(cond),
            then_body,
            else_branch,
        })
    }
}

fn fix_param_type(t: Type, names: &std::collections::HashSet<String>) -> Type {
    match t {
        Type::Struct(n) if names.contains(&n) => Type::Param(n),
        Type::Array(x) => Type::Array(Box::new(fix_param_type(*x, names))),
        Type::Tuple(xs) => Type::Tuple(xs.into_iter().map(|x| fix_param_type(x, names)).collect()),
        Type::Generic(n, xs) => Type::Generic(
            n,
            xs.into_iter().map(|x| fix_param_type(x, names)).collect(),
        ),
        Type::Option(x) => Type::Option(Box::new(fix_param_type(*x, names))),
        Type::Result(a, b) => Type::Result(
            Box::new(fix_param_type(*a, names)),
            Box::new(fix_param_type(*b, names)),
        ),
        Type::Map(x) => Type::Map(Box::new(fix_param_type(*x, names))),
        Type::Iter(x) => Type::Iter(Box::new(fix_param_type(*x, names))),
        Type::Dyn(n) => Type::Dyn(n),
        Type::Func(ps, r) => Type::Func(
            ps.into_iter().map(|x| fix_param_type(x, names)).collect(),
            Box::new(fix_param_type(*r, names)),
        ),
        Type::Associated { base, name } => Type::Associated {
            base: Box::new(fix_param_type(*base, names)),
            name,
        },
        other => other,
    }
}
