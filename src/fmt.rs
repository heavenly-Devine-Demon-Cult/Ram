//! Conservative, comment-preserving source formatter for RAM.
//!
//! The formatter normalizes indentation (four spaces), token spacing and
//! trailing whitespace while preserving keyword spelling, comments and string
//! literals. It never rewrites the token stream, so formatting cannot change
//! program meaning; `ram fmt --check` is intended for editor/CI use.

#[derive(Debug, Clone, PartialEq, Eq)]
enum FTok {
    Word(String),
    StrLit(String),
    Punct(String),
}

impl FTok {
    fn text(&self) -> &str {
        match self {
            FTok::Word(s) | FTok::StrLit(s) | FTok::Punct(s) => s,
        }
    }

    fn is_word_like(&self) -> bool {
        matches!(self, FTok::Word(_) | FTok::StrLit(_))
    }

    fn punct(&self, p: &str) -> bool {
        matches!(self, FTok::Punct(s) if s == p)
    }
}

#[derive(Debug, Default)]
struct LineScan {
    code: String,
    comment: String,
    open_string: bool,
    open_block: bool,
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric()
        || c == '_'
        || ('\u{0900}'..='\u{097F}').contains(&c)
        || c == '\u{200C}'
        || c == '\u{200D}'
}

fn scan_line(line: &str) -> LineScan {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    let n = chars.len();
    let mut in_string = false;
    while i < n {
        let c = chars[i];
        if in_string {
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            let code: String = chars[..i].iter().collect();
            let comment: String = chars[i..].iter().collect();
            return LineScan {
                code: code.trim_end().to_string(),
                comment: comment.trim_end().to_string(),
                open_string: false,
                open_block: false,
            };
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            let closed = chars[i + 2..]
                .windows(2)
                .any(|w| w[0] == '*' && w[1] == '/');
            if !closed {
                return LineScan {
                    open_string: false,
                    open_block: true,
                    ..LineScan::default()
                };
            }
            let code: String = chars[..i].iter().collect();
            let comment: String = chars[i..].iter().collect();
            return LineScan {
                code: code.trim_end().to_string(),
                comment: comment.trim_end().to_string(),
                open_string: false,
                open_block: false,
            };
        }
        i += 1;
    }
    if in_string {
        return LineScan {
            open_string: true,
            ..LineScan::default()
        };
    }
    LineScan {
        code: line.trim_end().to_string(),
        comment: String::new(),
        open_string: false,
        open_block: false,
    }
}

fn tokenize(code: &str) -> Result<Vec<FTok>, String> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let n = chars.len();
    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '"' {
            let start = i;
            i += 1;
            let mut closed = false;
            while i < n {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err("unterminated string literal".to_string());
            }
            out.push(FTok::StrLit(chars[start..i.min(n)].iter().collect()));
            continue;
        }
        if is_ident_char(c) {
            let start = i;
            while i < n && is_ident_char(chars[i]) {
                i += 1;
            }
            out.push(FTok::Word(chars[start..i].iter().collect()));
            continue;
        }
        let next = if i + 1 < n { Some(chars[i + 1]) } else { None };
        let two = match (c, next) {
            ('-', Some('>')) => Some("->"),
            ('.', Some('.')) => Some(".."),
            (':', Some(':')) => Some("::"),
            ('=', Some('=')) => Some("=="),
            ('=', Some('>')) => Some("=>"),
            ('!', Some('=')) => Some("!="),
            ('<', Some('=')) => Some("<="),
            ('>', Some('=')) => Some(">="),
            ('&', Some('&')) => Some("&&"),
            ('|', Some('|')) => Some("||"),
            ('+', Some('=')) => Some("+="),
            ('-', Some('=')) => Some("-="),
            ('*', Some('=')) => Some("*="),
            ('/', Some('=')) => Some("/="),
            ('%', Some('=')) => Some("%="),
            _ => None,
        };
        if let Some(op) = two {
            out.push(FTok::Punct(op.to_string()));
            i += 2;
            continue;
        }
        if "(){}[],:;.?+-*/%=!<>|".contains(c) {
            out.push(FTok::Punct(c.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("unexpected character `{}`", c));
    }
    Ok(out)
}

fn is_keyword_for_paren(word: &str) -> bool {
    matches!(
        word,
        "if" | "yadi"
            | "while"
            | "yavat"
            | "for"
            | "prati"
            | "match"
            | "milana"
            | "return"
            | "phala"
            | "in"
            | "madhye"
            | "else"
            | "anyatha"
            | "let"
            | "dhruva"
            | "cara"
            | "mut"
            | "await"
            | "pratiksha"
            | "pub"
            | "prakasha"
    )
}

fn is_operator_tok(t: &FTok) -> bool {
    matches!(
        t,
        FTok::Punct(s)
            if matches!(
                s.as_str(),
                "=" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "+" | "-" | "*" | "/" | "%"
                    | "&&" | "||" | "|" | "->" | "=>" | ".." | "+=" | "-=" | "*=" | "/=" | "%="
                    | "!"
            )
    )
}

fn is_unary_context(prev: Option<&FTok>) -> bool {
    let Some(p) = prev else {
        return true;
    };
    if is_operator_tok(p) {
        return true;
    }
    if matches!(p, FTok::Punct(s) if matches!(s.as_str(), "(" | "[" | "{" | "," | ":")) {
        return true;
    }
    matches!(
        p,
        FTok::Word(w)
            if matches!(
                w.as_str(),
                "return"
                    | "phala"
                    | "if"
                    | "yadi"
                    | "while"
                    | "yavat"
                    | "in"
                    | "madhye"
                    | "match"
                    | "milana"
                    | "await"
                    | "pratiksha"
                    | "else"
                    | "anyatha"
                    | "let"
                    | "dhruva"
                    | "cara"
                    | "mut"
                    | "pub"
                    | "prakasha"
            )
    )
}

fn space_before(prev: Option<&FTok>, curr: &FTok, prev_unary: bool) -> bool {
    let Some(p) = prev else {
        return false;
    };
    if prev_unary {
        return false;
    }
    if matches!(curr, FTok::Punct(s) if matches!(s.as_str(), "," | ";" | ":" | "::" | ")" | "]" | "." | ".." | "?"))
    {
        return false;
    }
    if curr.punct("(") {
        if let FTok::Word(w) = p {
            return is_keyword_for_paren(w);
        }
        if p.punct(")")
            || p.punct("]")
            || p.punct("?")
            || p.punct(".")
            || p.punct("(")
            || p.punct("[")
        {
            return false;
        }
        return true;
    }
    if curr.punct("[") {
        if let FTok::Word(w) = p {
            return is_keyword_for_paren(w);
        }
        if p.punct(")")
            || p.punct("]")
            || p.punct("?")
            || p.punct(".")
            || p.punct("(")
            || p.punct("[")
        {
            return false;
        }
        return true;
    }
    if curr.punct("{") {
        return !(p.punct("(") || p.punct("[") || p.punct("{") || p.punct("."));
    }
    if curr.punct("}") {
        return !(p.punct("{") || p.punct("(") || p.punct("[") || p.punct("."));
    }
    if p.punct(".") || p.punct("..") || p.punct("::") || p.punct("(") || p.punct("[") {
        return false;
    }
    if p.punct(",") || p.punct(":") {
        return true;
    }
    if p.punct("{") || p.punct("}") || p.punct(";") {
        return true;
    }
    if is_operator_tok(p) {
        return true;
    }
    if is_operator_tok(curr) {
        return true;
    }
    if p.punct(")") || p.punct("]") || p.punct("?") {
        return curr.is_word_like() || curr.punct("{");
    }
    if p.is_word_like() {
        return true;
    }
    true
}

fn render_tokens(tokens: &[FTok]) -> String {
    let mut out = String::new();
    let mut prev: Option<&FTok> = None;
    let mut prev_unary = false;
    for (idx, tok) in tokens.iter().enumerate() {
        let unary = (tok.punct("-") || tok.punct("+") || tok.punct("!"))
            && (idx == 0 || is_unary_context(prev));
        if space_before(prev, tok, prev_unary) {
            out.push(' ');
        }
        out.push_str(tok.text());
        prev = Some(tok);
        prev_unary = unary;
    }
    out
}

fn count_token(tokens: &[FTok], p: &str) -> i32 {
    tokens.iter().filter(|t| t.punct(p)).count() as i32
}

fn leading_count(tokens: &[FTok], p: &str) -> i32 {
    let mut n = 0;
    for t in tokens {
        if t.punct(p) {
            n += 1;
        } else {
            break;
        }
    }
    n
}

/// Format a complete RAM source text. Returns the formatted text with a single
/// trailing newline (or an empty string for an empty/whitespace-only file).
pub fn format_source(src: &str) -> Result<String, String> {
    let mut out: Vec<String> = Vec::new();
    let mut pending_blank = false;
    let mut brace_depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    let mut in_string = false;
    let mut in_block = false;
    let lines: Vec<&str> = src
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut line_iter = lines.into_iter().peekable();
    // A trailing newline produces one final empty split item; ignore it.
    let mut physical_line = 0usize;
    while let Some(raw_line) = line_iter.next() {
        physical_line += 1;
        if line_iter.peek().is_none() && raw_line.is_empty() && src.ends_with('\n') {
            break;
        }
        if in_string {
            if pending_blank {
                out.push(String::new());
                pending_blank = false;
            }
            out.push(raw_line.to_string());
            let chars: Vec<char> = raw_line.chars().collect();
            let mut i = 0usize;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    in_string = false;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if in_block {
            if pending_blank {
                out.push(String::new());
                pending_blank = false;
            }
            out.push(raw_line.to_string());
            if raw_line.contains("*/") {
                in_block = false;
            }
            continue;
        }
        let scanned = scan_line(raw_line);
        if scanned.open_string || scanned.open_block {
            if pending_blank {
                out.push(String::new());
                pending_blank = false;
            }
            out.push(raw_line.to_string());
            in_string = scanned.open_string;
            in_block = scanned.open_block;
            continue;
        }
        let code = scanned.code.trim();
        let comment = scanned.comment.trim_end();
        if code.is_empty() && comment.is_empty() {
            if !out.is_empty() {
                pending_blank = true;
            }
            continue;
        }
        let tokens = tokenize(code).map_err(|e| format!("line {}: {}", physical_line, e))?;
        if pending_blank {
            out.push(String::new());
            pending_blank = false;
        }
        let leading_brace_closes = leading_count(&tokens, "}");
        let mut brace_indent = brace_depth - leading_brace_closes;
        if brace_indent < 0 {
            brace_indent = 0;
        }
        let mut cont_indent = if paren_depth > 0 { 1 } else { 0 };
        if leading_count(&tokens, ")") + leading_count(&tokens, "]") > 0 && cont_indent > 0 {
            cont_indent -= 1;
        }
        let indent = (brace_indent + cont_indent).max(0) as usize * 4;
        let mut line = " ".repeat(indent);
        let rendered = render_tokens(&tokens);
        if !rendered.is_empty() {
            line.push_str(&rendered);
        }
        if !comment.is_empty() {
            if !rendered.is_empty() {
                line.push(' ');
            }
            line.push_str(comment);
        }
        out.push(line);
        brace_depth += count_token(&tokens, "{") - count_token(&tokens, "}");
        if brace_depth < 0 {
            brace_depth = 0;
        }
        paren_depth += count_token(&tokens, "(") + count_token(&tokens, "[")
            - count_token(&tokens, ")")
            - count_token(&tokens, "]");
        if paren_depth < 0 {
            paren_depth = 0;
        }
    }
    while out.last().map(|l| l.is_empty()).unwrap_or(false) {
        out.pop();
    }
    if out.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!("{}\n", out.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer;
    use crate::token::Tok;

    fn kinds(src: &str) -> Vec<Tok> {
        lexer::lex(src)
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn formats_sample_and_preserves_tokens_and_comments() {
        let src = "// top\nfn  add( a:Int,b :Int)->Int{\n// inner\nlet s = \"a // b /* c */\"\nlet p:T::Item=t;\nlet t = \"multi\nline\"\nreturn a+b; // sum\n}\n";
        let formatted = format_source(src).unwrap();
        let expected = "// top\nfn add(a: Int, b: Int) -> Int {\n    // inner\n    let s = \"a // b /* c */\"\n    let p: T::Item = t;\nlet t = \"multi\nline\"\n    return a + b; // sum\n}\n";
        assert_eq!(formatted, expected);
        assert_eq!(format_source(&formatted).unwrap(), formatted);
        assert_eq!(kinds(src), kinds(&formatted));
    }

    #[test]
    fn formats_all_examples_idempotently_and_preserves_token_kinds() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|s| s.to_str()) != Some("ram") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let before = kinds(&src);
            let formatted = format_source(&src).unwrap_or_else(|e| {
                panic!("format failed for {}: {}", path.display(), e);
            });
            let after = kinds(&formatted);
            assert_eq!(
                before,
                after,
                "formatter changed tokens in {}",
                path.display()
            );
            let again = format_source(&formatted).unwrap();
            assert_eq!(
                formatted,
                again,
                "formatter is not idempotent for {}",
                path.display()
            );
            checked += 1;
        }
        assert!(checked > 0, "no examples found");
    }
}
