//! Hand-written lexer for RAM. Turns source text into a token stream.
//! Errors are formatted as "line:col: message".
//!
//! Bilingual by construction: identifiers are looked up in the keyword lexicon,
//! which maps English, Sanskrit ASCII and Devanagari forms to the same canonical
//! token kinds. Everything above this layer is language-neutral.

use crate::lexicon;
use crate::token::{Tok, Token};

/// Decimal digit value, accepting ASCII 0-9 and Devanagari ०-९ (U+0966..U+096F).
fn digit_val(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '\u{0966}'..='\u{096F}' => Some(c as u32 - 0x0966),
        _ => None,
    }
}

/// Devanagari block (letters, vowel signs, virama, digits, etc.).
fn is_devanagari(c: char) -> bool {
    ('\u{0900}'..='\u{097F}').contains(&c)
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || (is_devanagari(c) && digit_val(c).is_none())
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_devanagari(c) || c == '\u{200C}' || c == '\u{200D}'
}

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut toks: Vec<Token> = Vec::new();

    while i < chars.len() {
        let c = chars[i];

        // whitespace
        if c == '\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            col += 1;
            continue;
        }

        // line comment
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        // block comment
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let (sl, sc) = (line, col);
            i += 2;
            col += 2;
            let mut closed = false;
            while i + 1 < chars.len() {
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    col += 2;
                    closed = true;
                    break;
                }
                if chars[i] == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                i += 1;
            }
            if !closed {
                return Err(format!("{}:{}: unterminated block comment", sl, sc));
            }
            continue;
        }

        let sl = line;
        let sc = col;

        // number literal (ASCII or Devanagari digits)
        if digit_val(c).is_some() {
            let mut digits = String::new();
            while i < chars.len() {
                match digit_val(chars[i]) {
                    Some(d) => {
                        digits.push(char::from_digit(d, 10).unwrap());
                        i += 1;
                        col += 1;
                    }
                    None => break,
                }
            }
            // After a dot, digits are tuple indexes, not a float literal:
            // `t.0.1` must lex as `t` `.` `0` `.` `1`. Otherwise `0.1`
            // would be read as one Float token.
            let after_dot = matches!(toks.last().map(|t| &t.kind), Some(Tok::Dot));
            let mut is_float = false;
            if !after_dot
                && i + 1 < chars.len()
                && chars[i] == '.'
                && digit_val(chars[i + 1]).is_some()
            {
                is_float = true;
                digits.push('.');
                i += 1;
                col += 1;
                while i < chars.len() {
                    match digit_val(chars[i]) {
                        Some(d) => {
                            digits.push(char::from_digit(d, 10).unwrap());
                            i += 1;
                            col += 1;
                        }
                        None => break,
                    }
                }
            }
            let kind = if is_float {
                Tok::Float(
                    digits
                        .parse::<f64>()
                        .map_err(|e| format!("{}:{}: invalid float literal: {}", sl, sc, e))?,
                )
            } else {
                Tok::Int(
                    digits
                        .parse::<i64>()
                        .map_err(|e| format!("{}:{}: invalid integer literal: {}", sl, sc, e))?,
                )
            };
            toks.push(Token {
                kind,
                line: sl,
                col: sc,
            });
            continue;
        }

        // f"..." formatted / interpolated string literal (must run before identifier lexing)
        if c == 'f' && i + 1 < chars.len() && chars[i + 1] == '"' {
            let (sl, sc) = (line, col);
            i += 2;
            col += 2;
            let mut s = String::new();
            let mut closed = false;
            let mut brace_depth = 0usize;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '"' && brace_depth == 0 {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if brace_depth == 0 && ch == '\\' {
                    let (el, ec) = (line, col);
                    i += 1;
                    col += 1;
                    if i >= chars.len() {
                        break;
                    }
                    let esc = chars[i];
                    let out = match esc {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        '\\' => '\\',
                        '"' => '"',
                        other => {
                            return Err(format!(
                                "{}:{}: unknown escape sequence `\\{}`",
                                el, ec, other
                            ))
                        }
                    };
                    s.push(out);
                    i += 1;
                    col += 1;
                } else {
                    if ch == '{' {
                        if brace_depth == 0 && i + 1 < chars.len() && chars[i + 1] == '{' {
                            s.push('{');
                            s.push('{');
                            i += 2;
                            col += 2;
                            continue;
                        }
                        brace_depth += 1;
                    } else if ch == '}' {
                        if brace_depth == 0 && i + 1 < chars.len() && chars[i + 1] == '}' {
                            s.push('}');
                            s.push('}');
                            i += 2;
                            col += 2;
                            continue;
                        }
                        if brace_depth > 0 {
                            brace_depth -= 1;
                        }
                    } else if ch == '"' && brace_depth > 0 {
                        // Copy nested string literal inside {...} verbatim.
                        s.push(ch);
                        i += 1;
                        col += 1;
                        while i < chars.len() {
                            let sc_ch = chars[i];
                            s.push(sc_ch);
                            if sc_ch == '\n' {
                                line += 1;
                                col = 1;
                            } else {
                                col += 1;
                            }
                            i += 1;
                            if sc_ch == '\\' && i < chars.len() {
                                let esc_ch = chars[i];
                                s.push(esc_ch);
                                if esc_ch == '\n' {
                                    line += 1;
                                    col = 1;
                                } else {
                                    col += 1;
                                }
                                i += 1;
                            } else if sc_ch == '"' {
                                break;
                            }
                        }
                        continue;
                    }
                    if ch == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    s.push(ch);
                    i += 1;
                }
            }
            if !closed {
                return Err(format!("{}:{}: unterminated f-string literal", sl, sc));
            }
            toks.push(Token {
                kind: Tok::FStr(s),
                line: sl,
                col: sc,
            });
            continue;
        }

        // identifier / keyword (bilingual lookup)
        if is_ident_start(c) {
            let start = i;
            while i < chars.len() && is_ident_continue(chars[i]) {
                i += 1;
                col += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = lexicon::lookup(&word).unwrap_or(Tok::Ident(word));
            toks.push(Token {
                kind,
                line: sl,
                col: sc,
            });
            continue;
        }

        // string literal
        if c == '"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '"' {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if ch == '\\' {
                    let (el, ec) = (line, col);
                    i += 1;
                    col += 1;
                    if i >= chars.len() {
                        break;
                    }
                    let esc = chars[i];
                    let out = match esc {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        '\\' => '\\',
                        '"' => '"',
                        other => {
                            return Err(format!(
                                "{}:{}: unknown escape sequence `\\{}`",
                                el, ec, other
                            ))
                        }
                    };
                    s.push(out);
                    i += 1;
                    col += 1;
                } else {
                    if ch == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    s.push(ch);
                    i += 1;
                }
            }
            if !closed {
                return Err(format!("{}:{}: unterminated string literal", sl, sc));
            }
            toks.push(Token {
                kind: Tok::Str(s),
                line: sl,
                col: sc,
            });
            continue;
        }

        // operators / punctuation (three- and two-char first)
        let next = if i + 1 < chars.len() {
            Some(chars[i + 1])
        } else {
            None
        };
        let next2 = if i + 2 < chars.len() {
            Some(chars[i + 2])
        } else {
            None
        };
        let (kind, len): (Tok, usize) = match (c, next) {
            ('-', Some('>')) => (Tok::Arrow, 2),
            ('.', Some('.')) if next2 == Some('=') => (Tok::DotDotEq, 3),
            ('.', Some('.')) => (Tok::DotDot, 2),
            ('.', _) => (Tok::Dot, 1),
            ('=', Some('=')) => (Tok::EqEq, 2),
            ('=', Some('>')) => (Tok::FatArrow, 2),
            ('=', _) => (Tok::Eq, 1),
            ('!', Some('=')) => (Tok::BangEq, 2),
            ('!', _) => (Tok::Bang, 1),
            ('<', Some('=')) => (Tok::LtEq, 2),
            ('<', _) => (Tok::Lt, 1),
            ('>', Some('=')) => (Tok::GtEq, 2),
            ('>', _) => (Tok::Gt, 1),
            ('&', Some('&')) => (Tok::AndAnd, 2),
            ('|', Some('|')) => (Tok::OrOr, 2),
            ('|', Some('>')) => (Tok::PipeGt, 2),
            ('|', _) => (Tok::Pipe, 1),
            ('?', _) => (Tok::Question, 1),
            ('+', Some('=')) => (Tok::PlusEq, 2),
            ('+', _) => (Tok::Plus, 1),
            ('-', Some('=')) => (Tok::MinusEq, 2),
            ('-', _) => (Tok::Minus, 1),
            ('*', Some('=')) => (Tok::StarEq, 2),
            ('*', _) => (Tok::Star, 1),
            ('/', Some('=')) => (Tok::SlashEq, 2),
            ('/', _) => (Tok::Slash, 1),
            ('%', Some('=')) => (Tok::PercentEq, 2),
            ('%', _) => (Tok::Percent, 1),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('{', _) => (Tok::LBrace, 1),
            ('}', _) => (Tok::RBrace, 1),
            ('[', _) => (Tok::LBracket, 1),
            (']', _) => (Tok::RBracket, 1),
            (',', _) => (Tok::Comma, 1),
            (':', _) => (Tok::Colon, 1),
            (';', _) => (Tok::Semi, 1),
            _ => {
                return Err(format!("{}:{}: unexpected character `{}`", sl, sc, c));
            }
        };
        i += len;
        col += len;
        toks.push(Token {
            kind,
            line: sl,
            col: sc,
        });
    }

    toks.push(Token {
        kind: Tok::Eof,
        line,
        col,
    });
    Ok(toks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn english_and_sanskrit_lex_identically() {
        let en = kinds("fn add(a: Int) -> Int { return a + 1; }");
        let sa = kinds("kriya add(a: purnanka) -> purnanka { phala a + 1; }");
        let deva = kinds("क्रिया add(a: पूर्णाङ्क) -> पूर्णाङ्क { फल a + 1; }");
        assert_eq!(en, sa);
        assert_eq!(en, deva);
    }

    #[test]
    fn decl_keywords() {
        assert_eq!(
            kinds("let x = 1; let mut y = 2; dhruva z = 3; cara w = 4;"),
            vec![
                Tok::Let,
                Tok::Ident("x".into()),
                Tok::Eq,
                Tok::Int(1),
                Tok::Semi,
                Tok::Let,
                Tok::Mut,
                Tok::Ident("y".into()),
                Tok::Eq,
                Tok::Int(2),
                Tok::Semi,
                Tok::Dhruva,
                Tok::Ident("z".into()),
                Tok::Eq,
                Tok::Int(3),
                Tok::Semi,
                Tok::Cara,
                Tok::Ident("w".into()),
                Tok::Eq,
                Tok::Int(4),
                Tok::Semi,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn devanagari_digits_and_identifiers() {
        assert_eq!(
            kinds("देव १२३ + ४.५"),
            vec![
                Tok::Ident("देव".into()),
                Tok::Int(123),
                Tok::Plus,
                Tok::Float(4.5),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn range_is_not_a_float() {
        assert_eq!(
            kinds("0..10"),
            vec![Tok::Int(0), Tok::DotDot, Tok::Int(10), Tok::Eof]
        );
    }

    #[test]
    fn chained_tuple_indexes_are_not_floats() {
        assert_eq!(
            kinds("t.0.1"),
            vec![
                Tok::Ident("t".into()),
                Tok::Dot,
                Tok::Int(0),
                Tok::Dot,
                Tok::Int(1),
                Tok::Eof
            ]
        );
        assert_eq!(kinds("1.5"), vec![Tok::Float(1.5), Tok::Eof]);
    }
}
