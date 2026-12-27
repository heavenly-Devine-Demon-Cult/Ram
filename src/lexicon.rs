//! RAM keyword lexicon.
//!
//! Every RAM keyword has an English form and (where meaningful) a Sanskrit form.
//! Sanskrit is recorded in three equivalent renderings:
//!   - ASCII transliteration (Romanized Sanskrit): the primary everyday form
//!   - IAST: scholarly form with diacritics, also accepted by the lexer
//!   - Devanagari: the native script, also accepted by the lexer
//!
//! Lexer support status:
//!   - English keywords: supported
//!   - Sanskrit ASCII keywords: supported
//!   - Sanskrit IAST keywords (with diacritics): supported (exact match)
//!   - Sanskrit Devanagari keywords: supported (exact code point match)
//!
//! Tiers (accuracy matters - we never present a modern coinage as classical):
//!   Classical       - attested in classical Sanskrit with the meaning used here.
//!   ModernExtension - a classical word used with a modern technical sense; the
//!                     classical meaning is stated in `gloss`.
//!   ModernCoinage   - a term formed (often from classical roots) for a modern
//!                     technical concept; not attested in the classical corpus
//!                     in that sense.

use crate::token::Tok;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Classical,
    ModernExtension,
    ModernCoinage,
}

// `sanskrit_iast` is matched by `lookup`; fields such as `gloss` and `tier`
// are documentation metadata consumed by tooling; not all are read yet.
#[allow(dead_code)]
pub struct KeywordEntry {
    pub tok: Tok,
    pub english: &'static str,
    pub sanskrit_ascii: &'static str,
    pub sanskrit_iast: &'static str,
    pub sanskrit_devanagari: &'static str,
    pub gloss: &'static str,
    pub tier: Tier,
}

/// The complete keyword lexicon. Empty fields mean "no form in this column".
pub const KEYWORDS: &[KeywordEntry] = &[
    // ---- declarations ----
    KeywordEntry {
        tok: Tok::Fn,
        english: "fn",
        sanskrit_ascii: "kriya",
        sanskrit_iast: "kriyā",
        sanskrit_devanagari: "क्रिया",
        gloss: "action, doing, verb (from root kr 'to do'); 'function' is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Async,
        english: "async",
        sanskrit_ascii: "asamakalik",
        sanskrit_iast: "asamakālika",
        sanskrit_devanagari: "असमकालिक",
        gloss: "not simultaneous/contemporaneous (a- 'not' + samakālika 'simultaneous'); a modern coinage for asynchronous task execution",
        tier: Tier::ModernCoinage,
    },
    KeywordEntry {
        tok: Tok::Await,
        english: "await",
        sanskrit_ascii: "pratiksha",
        sanskrit_iast: "pratīkṣā",
        sanskrit_devanagari: "प्रतीक्षा",
        gloss: "waiting, expectation (prati-√īkṣ 'look forward to, wait for'); awaiting an async task is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Struct,
        english: "struct",
        sanskrit_ascii: "rachana",
        sanskrit_iast: "racanā",
        sanskrit_devanagari: "रचना",
        gloss: "arrangement, construction, composition (root rac); a record type is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Enum,
        english: "enum",
        sanskrit_ascii: "varga",
        sanskrit_iast: "varga",
        sanskrit_devanagari: "वर्ग",
        gloss: "class, group, category, division; an enumeration / sum type is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Trait,
        english: "trait",
        sanskrit_ascii: "lakshana",
        sanskrit_iast: "lakṣaṇa",
        sanskrit_devanagari: "लक्षण",
        gloss: "mark, characteristic, definition (root lakṣ); a named behavioural interface is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Impl,
        english: "impl",
        sanskrit_ascii: "anushthana",
        sanskrit_iast: "anuṣṭhāna",
        sanskrit_devanagari: "अनुष्ठान",
        gloss: "performance, execution, carrying out; an implementation block is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Match,
        english: "match",
        sanskrit_ascii: "milana",
        sanskrit_iast: "milana",
        sanskrit_devanagari: "मिलन",
        gloss: "meeting, joining, matching (root mil); pattern matching is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Import,
        english: "import",
        sanskrit_ascii: "agama",
        sanskrit_iast: "āgama",
        sanskrit_devanagari: "आगम",
        gloss: "arrival, coming in, source (ā-√gam); importing another source file is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Use,
        english: "use",
        sanskrit_ascii: "upayoga",
        sanskrit_iast: "upayoga",
        sanskrit_devanagari: "उपयोग",
        gloss: "application, employment, use (upa + yuj); a selective import declaration is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Pub,
        english: "pub",
        sanskrit_ascii: "prakasha",
        sanskrit_iast: "prakāśa",
        sanskrit_devanagari: "प्रकाश",
        gloss: "shining forth, manifest, public (pra + kash); a public-visibility modifier is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Extern,
        english: "extern",
        sanskrit_ascii: "bahya",
        sanskrit_iast: "bāhya",
        sanskrit_devanagari: "बाह्य",
        gloss: "external, outside (bāhya); an FFI declaration block is a modern systems extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Let,
        english: "let",
        sanskrit_ascii: "",
        sanskrit_iast: "",
        sanskrit_devanagari: "",
        gloss: "English declaration keyword; immutability is the default",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::Mut,
        english: "mut",
        sanskrit_ascii: "",
        sanskrit_iast: "",
        sanskrit_devanagari: "",
        gloss: "English modifier making a `let` binding mutable",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::Dhruva,
        english: "",
        sanskrit_ascii: "dhruva",
        sanskrit_iast: "dhruva",
        sanskrit_devanagari: "ध्रुव",
        gloss: "fixed, firm, constant (also the Pole Star); immutable binding",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::Cara,
        english: "",
        sanskrit_ascii: "cara",
        sanskrit_iast: "cara",
        sanskrit_devanagari: "चर",
        gloss: "moving, movable, variable; mutable binding (cara = 'variable' is a modern mathematical usage)",
        tier: Tier::ModernExtension,
    },
    // ---- control flow ----
    KeywordEntry {
        tok: Tok::If,
        english: "if",
        sanskrit_ascii: "yadi",
        sanskrit_iast: "yadi",
        sanskrit_devanagari: "यदि",
        gloss: "if (conditional particle)",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::Else,
        english: "else",
        sanskrit_ascii: "anyatha",
        sanskrit_iast: "anyathā",
        sanskrit_devanagari: "अन्यथा",
        gloss: "otherwise, differently",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::While,
        english: "while",
        sanskrit_ascii: "yavat",
        sanskrit_iast: "yāvat",
        sanskrit_devanagari: "यावत्",
        gloss: "as long as, until (relative adverb)",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::For,
        english: "for",
        sanskrit_ascii: "prati",
        sanskrit_iast: "prati",
        sanskrit_devanagari: "प्रति",
        gloss: "towards, for, each (preposition/prefix); 'for each' in loops is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::In,
        english: "in",
        sanskrit_ascii: "madhye",
        sanskrit_iast: "madhye",
        sanskrit_devanagari: "मध्ये",
        gloss: "in the middle of, within (locative of madhya 'middle')",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::Return,
        english: "return",
        sanskrit_ascii: "phala",
        sanskrit_iast: "phala",
        sanskrit_devanagari: "फल",
        gloss: "fruit, result, produce; also the result/product in Sanskrit mathematics",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::Break,
        english: "break",
        sanskrit_ascii: "viram",
        sanskrit_iast: "viram",
        sanskrit_devanagari: "विरम्",
        gloss: "stop, cease (imperative of root vi-ram 'to stop, rest')",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::Continue,
        english: "continue",
        sanskrit_ascii: "punah",
        sanskrit_iast: "punaḥ",
        sanskrit_devanagari: "पुनः",
        gloss: "again, anew",
        tier: Tier::Classical,
    },
    // ---- boolean literals ----
    KeywordEntry {
        tok: Tok::True,
        english: "true",
        sanskrit_ascii: "satya",
        sanskrit_iast: "satya",
        sanskrit_devanagari: "सत्य",
        gloss: "true, real, genuine",
        tier: Tier::Classical,
    },
    KeywordEntry {
        tok: Tok::False,
        english: "false",
        sanskrit_ascii: "asatya",
        sanskrit_iast: "asatya",
        sanskrit_devanagari: "असत्य",
        gloss: "untrue, false",
        tier: Tier::Classical,
    },
    // ---- types ----
    KeywordEntry {
        tok: Tok::TyInt,
        english: "Int",
        sanskrit_ascii: "purnanka",
        sanskrit_iast: "pūrṇāṅka",
        sanskrit_devanagari: "पूर्णाङ्क",
        gloss: "integer: purna 'full, whole' + anka 'mark, digit, numeral' (modern mathematical coinage)",
        tier: Tier::ModernCoinage,
    },
    KeywordEntry {
        tok: Tok::TyFloat,
        english: "Float",
        sanskrit_ascii: "dashamsha",
        sanskrit_iast: "daśāṃśa",
        sanskrit_devanagari: "दशांश",
        gloss: "decimal fraction: dasa 'ten' + amsa 'part'; used for the floating-point type (modern mathematical coinage)",
        tier: Tier::ModernCoinage,
    },
    KeywordEntry {
        tok: Tok::TyBool,
        english: "Bool",
        sanskrit_ascii: "tarka",
        sanskrit_iast: "tarka",
        sanskrit_devanagari: "तर्क",
        gloss: "reasoning, logic, argument; the boolean type is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::TyStr,
        english: "Str",
        sanskrit_ascii: "vakya",
        sanskrit_iast: "vākya",
        sanskrit_devanagari: "वाक्य",
        gloss: "sentence, utterance, statement; the string type is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::TyUnit,
        english: "Unit",
        sanskrit_ascii: "shunya",
        sanskrit_iast: "śūnya",
        sanskrit_devanagari: "शून्य",
        gloss: "empty, void, zero; the unit/void type is a modern technical extension",
        tier: Tier::ModernExtension,
    },
    KeywordEntry {
        tok: Tok::TyRawPtr,
        english: "RawPtr",
        sanskrit_ascii: "suchak",
        sanskrit_iast: "sūcaka",
        sanskrit_devanagari: "सूचक",
        gloss: "indicator, pointer (sūcaka); an opaque C pointer handle is a modern technical extension",
        tier: Tier::ModernExtension,
    },
];

/// Recognise a word as a RAM keyword (English, Sanskrit ASCII or Devanagari).
/// Word comparison is exact (case-sensitive).
pub fn lookup(word: &str) -> Option<Tok> {
    for e in KEYWORDS {
        if !e.english.is_empty() && word == e.english {
            return Some(e.tok.clone());
        }
        if !e.sanskrit_ascii.is_empty() && word == e.sanskrit_ascii {
            return Some(e.tok.clone());
        }
        if !e.sanskrit_iast.is_empty() && word == e.sanskrit_iast {
            return Some(e.tok.clone());
        }
        if !e.sanskrit_devanagari.is_empty() && word == e.sanskrit_devanagari {
            return Some(e.tok.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_sanskrit_map_to_same_tokens() {
        assert_eq!(lookup("fn"), lookup("kriya"));
        assert_eq!(lookup("kriya"), lookup("क्रिया"));
        assert_eq!(lookup("async"), lookup("asamakalik"));
        assert_eq!(lookup("asamakalik"), lookup("asamakālika"));
        assert_eq!(lookup("asamakālika"), lookup("असमकालिक"));
        assert_eq!(lookup("await"), lookup("pratiksha"));
        assert_eq!(lookup("pratiksha"), lookup("pratīkṣā"));
        assert_eq!(lookup("pratīkṣā"), lookup("प्रतीक्षा"));
        assert_eq!(lookup("return"), lookup("phala"));
        assert_eq!(lookup("phala"), lookup("फल"));
        assert_eq!(lookup("Int"), lookup("purnanka"));
        assert_eq!(lookup("purnanka"), lookup("पूर्णाङ्क"));
        assert_eq!(lookup("if"), lookup("yadi"));
        // IAST forms with diacritics map to the same token as ASCII/English.
        assert_eq!(lookup("kriya"), lookup("kriyā"));
        assert_eq!(lookup("kriyā"), lookup("क्रिया"));
        assert_eq!(lookup("purnanka"), lookup("pūrṇāṅka"));
        assert_eq!(lookup("punah"), lookup("punaḥ"));
        assert_eq!(lookup("shunya"), lookup("śūnya"));
        assert_eq!(lookup("let"), Some(Tok::Let));
        assert_eq!(lookup("dhruva"), Some(Tok::Dhruva));
        assert_eq!(lookup("cara"), Some(Tok::Cara));
        assert_eq!(lookup("enum"), lookup("varga"));
        assert_eq!(lookup("varga"), lookup("वर्ग"));
        assert_eq!(lookup("match"), lookup("milana"));
        assert_eq!(lookup("milana"), lookup("मिलन"));
        assert_eq!(lookup("import"), Some(Tok::Import));
        assert_eq!(lookup("agama"), lookup("import"));
        assert_eq!(lookup("āgama"), lookup("import"));
        assert_eq!(lookup("आगम"), lookup("import"));
        assert_eq!(lookup("use"), Some(Tok::Use));
        assert_eq!(lookup("upayoga"), lookup("use"));
        assert_eq!(lookup("pub"), Some(Tok::Pub));
        assert_eq!(lookup("prakasha"), lookup("pub"));
        assert_eq!(lookup("prakāśa"), lookup("pub"));
        assert_eq!(lookup("प्रकाश"), lookup("pub"));
        assert_eq!(lookup("not_a_keyword"), None);
    }
}
