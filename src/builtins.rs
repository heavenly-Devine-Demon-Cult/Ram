//! Built-in function table: canonical English name plus Sanskrit aliases.
//!
//! Builtins are resolved after user-defined functions, so a user function may
//! shadow a builtin. Bilingual builtin support lives here so the interpreter
//! and the C backend cannot drift apart.

// `sanskrit_iast` and `meaning` are reference metadata (docs / future IAST support).
#[allow(dead_code)]
pub struct Builtin {
    pub canonical: &'static str,
    pub english: &'static str,
    pub sanskrit_ascii: &'static str,
    pub sanskrit_iast: &'static str,
    pub sanskrit_devanagari: &'static str,
    pub meaning: &'static str,
}

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        canonical: "print",
        english: "print",
        sanskrit_ascii: "likh",
        sanskrit_iast: "likh",
        sanskrit_devanagari: "लिख्",
        meaning: "write (imperative of root likh 'to write'); prints the argument without a newline",
    },
    Builtin {
        canonical: "println",
        english: "println",
        sanskrit_ascii: "likh_pankti",
        sanskrit_iast: "likh_paṅkti",
        sanskrit_devanagari: "लिख्_पङ्क्ति",
        meaning: "write a line (pankti 'row, line'); prints the argument followed by a newline",
    },
    Builtin {
        canonical: "len",
        english: "len",
        sanskrit_ascii: "maap",
        sanskrit_iast: "māp",
        sanskrit_devanagari: "माप",
        meaning: "measure; number of characters in a string",
    },
    Builtin {
        canonical: "abs",
        english: "abs",
        sanskrit_ascii: "shuddha",
        sanskrit_iast: "śuddha",
        sanskrit_devanagari: "शुद्ध",
        meaning: "pure, correct; absolute value of a number",
    },
    Builtin {
        canonical: "sqrt",
        english: "sqrt",
        sanskrit_ascii: "vargamula",
        sanskrit_iast: "vargamūla",
        sanskrit_devanagari: "वर्गमूल",
        meaning: "square root (varga 'square' + mula 'root')",
    },
];

/// Map any accepted builtin spelling to its canonical English name.
pub fn canonical(name: &str) -> Option<&'static str> {
    for b in BUILTINS {
        if name == b.english || name == b.sanskrit_ascii || name == b.sanskrit_devanagari {
            return Some(b.canonical);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_resolve_to_canonical() {
        assert_eq!(canonical("println"), Some("println"));
        assert_eq!(canonical("likh_pankti"), Some("println"));
        assert_eq!(canonical("लिख्_पङ्क्ति"), Some("println"));
        assert_eq!(canonical("maap"), Some("len"));
        assert_eq!(canonical("vargamula"), Some("sqrt"));
        assert_eq!(canonical("nope"), None);
    }
}
