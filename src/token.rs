//! Token definitions for RAM.

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    // literals & names
    Int(i64),
    Float(f64),
    Str(String),
    FStr(String),
    Ident(String),

    // keywords (canonical token kinds; lexed from English or Sanskrit)
    Fn,       // fn / kriya
    Async,    // async / asamakalik
    Await,    // await / pratiksha
    Struct,   // struct / rachana
    Enum,     // enum / varga
    Trait,    // trait / lakshana (trait declaration)
    Impl,     // impl / anushthana (implementation block)
    Match,    // match / milana
    Import,   // import / agama
    Use,      // use / upayoga
    Pub,      // pub / prakasha (public visibility)
    Extern,   // extern / bahya (foreign C ABI declarations)
    Let,      // let (English immutable declaration)
    Mut,      // mut (English mutable modifier)
    Dhruva,   // dhruva (Sanskrit immutable declaration)
    Cara,     // cara (Sanskrit mutable declaration)
    Return,   // return / phala
    If,       // if / yadi
    Else,     // else / anyatha
    While,    // while / yavat
    For,      // for / prati
    In,       // in / madhye
    Break,    // break / viram
    Continue, // continue / punah
    True,     // true / satya
    False,    // false / asatya

    // type keywords
    TyInt,    // Int / purnanka
    TyFloat,  // Float / dashamsha
    TyBool,   // Bool / tarka
    TyStr,    // Str / vakya
    TyUnit,   // Unit / shunya
    TyRawPtr, // RawPtr / suchak (opaque C pointer handle)

    // punctuation / operators
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Semi,
    Arrow,
    FatArrow,
    DotDot,
    DotDotEq,
    Dot,

    Plus,
    Minus,
    Star,
    Slash,
    Percent,

    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    Pipe,
    PipeGt,
    Question,

    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,

    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: Tok,
    pub line: usize,
    pub col: usize,
}

/// Human readable token description, used in parser error messages.
pub fn describe(k: &Tok) -> String {
    match k {
        Tok::Int(v) => format!("integer `{}`", v),
        Tok::Float(v) => format!("float `{}`", v),
        Tok::Str(_) => "string literal".to_string(),
        Tok::FStr(_) => "a formatted string literal".to_string(),
        Tok::Ident(s) => format!("identifier `{}`", s),
        Tok::Fn => "`fn`/`kriya`".into(),
        Tok::Async => "`async`/`asamakalik`".into(),
        Tok::Await => "`await`/`pratiksha`".into(),
        Tok::Struct => "`struct`/`rachana`".into(),
        Tok::Enum => "`enum`/`varga`".into(),
        Tok::Trait => "`trait`/`lakshana`".into(),
        Tok::Impl => "`impl`/`anushthana`".into(),
        Tok::Match => "`match`/`milana`".into(),
        Tok::Import => "`import`/`agama`".into(),
        Tok::Use => "`use`/`upayoga`".into(),
        Tok::Pub => "`pub`/`prakasha`".into(),
        Tok::Extern => "`extern`/`bahya`".into(),
        Tok::Let => "`let`".into(),
        Tok::Mut => "`mut`".into(),
        Tok::Dhruva => "`dhruva`".into(),
        Tok::Cara => "`cara`".into(),
        Tok::Return => "`return`/`phala`".into(),
        Tok::If => "`if`/`yadi`".into(),
        Tok::Else => "`else`/`anyatha`".into(),
        Tok::While => "`while`/`yavat`".into(),
        Tok::For => "`for`/`prati`".into(),
        Tok::In => "`in`/`madhye`".into(),
        Tok::Break => "`break`/`viram`".into(),
        Tok::Continue => "`continue`/`punah`".into(),
        Tok::True => "`true`/`satya`".into(),
        Tok::False => "`false`/`asatya`".into(),
        Tok::TyInt => "`Int`/`purnanka`".into(),
        Tok::TyFloat => "`Float`/`dashamsha`".into(),
        Tok::TyBool => "`Bool`/`tarka`".into(),
        Tok::TyStr => "`Str`/`vakya`".into(),
        Tok::TyUnit => "`Unit`/`shunya`".into(),
        Tok::TyRawPtr => "`RawPtr`/`suchak`".into(),
        Tok::LParen => "`(`".into(),
        Tok::RParen => "`)`".into(),
        Tok::LBrace => "`{`".into(),
        Tok::RBrace => "`}`".into(),
        Tok::LBracket => "`[`".into(),
        Tok::RBracket => "`]`".into(),
        Tok::Comma => "`,`".into(),
        Tok::Colon => "`:`".into(),
        Tok::Semi => "`;`".into(),
        Tok::Arrow => "`->`".into(),
        Tok::FatArrow => "`=>`".into(),
        Tok::DotDot => "`..`".into(),
        Tok::DotDotEq => "`..=`".into(),
        Tok::Dot => "`.`".into(),
        Tok::Plus => "`+`".into(),
        Tok::Minus => "`-`".into(),
        Tok::Star => "`*`".into(),
        Tok::Slash => "`/`".into(),
        Tok::Percent => "`%`".into(),
        Tok::Eq => "`=`".into(),
        Tok::EqEq => "`==`".into(),
        Tok::Bang => "`!`".into(),
        Tok::BangEq => "`!=`".into(),
        Tok::Lt => "`<`".into(),
        Tok::LtEq => "`<=`".into(),
        Tok::Gt => "`>`".into(),
        Tok::GtEq => "`>=`".into(),
        Tok::AndAnd => "`&&`".into(),
        Tok::OrOr => "`||`".into(),
        Tok::Pipe => "`|`".into(),
        Tok::PipeGt => "`|>`".into(),
        Tok::Question => "`?`".into(),
        Tok::PlusEq => "`+=`".into(),
        Tok::MinusEq => "`-=`".into(),
        Tok::StarEq => "`*=`".into(),
        Tok::SlashEq => "`/=`".into(),
        Tok::PercentEq => "`%=`".into(),
        Tok::Eof => "end of file".into(),
    }
}
