//! Built-in function table: canonical English name plus Sanskrit aliases.
//!
//! Builtins are resolved after user-defined functions, so a user function may
//! shadow a builtin. Bilingual builtin support lives here so the interpreter
//! and the C backend cannot drift apart.

// `canonical`, English, ASCII, IAST and Devanagari forms are all matched by
// `canonical()`; `meaning` is documentation metadata.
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
    Builtin {
        canonical: "push",
        english: "push",
        sanskrit_ascii: "yojay",
        sanskrit_iast: "yojay",
        sanskrit_devanagari: "योजय",
        meaning: "append an element to an array; causative of root yuj 'to join, attach' (modern technical extension)",
    },
    Builtin {
        canonical: "pop",
        english: "pop",
        sanskrit_ascii: "apanay",
        sanskrit_iast: "apanay",
        sanskrit_devanagari: "अपनय",
        meaning: "remove and return the last element of an array; apa-ni 'to take away' (modern technical extension)",
    },
    Builtin {
        canonical: "args",
        english: "args",
        sanskrit_ascii: "yukti",
        sanskrit_iast: "yukti",
        sanskrit_devanagari: "युक्ति",
        meaning: "reason, argument (yukti); command-line arguments passed after the program name, as [Str] (modern technical extension)",
    },
    Builtin {
        canonical: "read_line",
        english: "read_line",
        sanskrit_ascii: "patha_pankti",
        sanskrit_iast: "paṭha_paṅkti",
        sanskrit_devanagari: "पठ_पङ्क्ति",
        meaning: "read a line from standard input, without the trailing newline (patha 'read' + pankti 'line'); empty string at end of input",
    },
    Builtin {
        canonical: "read_file",
        english: "read_file",
        sanskrit_ascii: "patha_patra",
        sanskrit_iast: "paṭha_patra",
        sanskrit_devanagari: "पठ_पत्र",
        meaning: "read a file as UTF-8 text (patha 'read' + patra 'document'); runtime error if the file cannot be read",
    },
    Builtin {
        canonical: "write_file",
        english: "write_file",
        sanskrit_ascii: "likh_patra",
        sanskrit_iast: "likh_patra",
        sanskrit_devanagari: "लिख्_पत्र",
        meaning: "write text to a file, replacing its contents (likh 'write' + patra 'document'); runtime error on failure",
    },
    Builtin {
        canonical: "to_str",
        english: "to_str",
        sanskrit_ascii: "vakya_kuru",
        sanskrit_iast: "vākya_kuru",
        sanskrit_devanagari: "वाक्य_कुरु",
        meaning: "convert an Int, Float, Bool or Str to Str (vakya 'speech/text' + kuru 'do, make')",
    },
    Builtin {
        canonical: "to_int",
        english: "to_int",
        sanskrit_ascii: "purnanka_kuru",
        sanskrit_iast: "pūrṇāṅka_kuru",
        sanskrit_devanagari: "पूर्णाङ्क_कुरु",
        meaning: "parse a string as an Int, allowing surrounding whitespace (purnanka 'integer' + kuru 'make')",
    },
    Builtin {
        canonical: "to_float",
        english: "to_float",
        sanskrit_ascii: "dashamsha_kuru",
        sanskrit_iast: "daśāṃśa_kuru",
        sanskrit_devanagari: "दशांश_कुरु",
        meaning: "parse a string as a Float, allowing surrounding whitespace (dashamsha 'decimal fraction' + kuru 'make')",
    },
    Builtin {
        canonical: "assert",
        english: "assert",
        sanskrit_ascii: "pratijna",
        sanskrit_iast: "pratijñā",
        sanskrit_devanagari: "प्रतिज्ञा",
        meaning: "assert that a Bool condition is true, optionally with a message (pratijñā 'assertion, proposition'; ModernExtension for testing)",
    },
    Builtin {
        canonical: "assert_eq",
        english: "assert_eq",
        sanskrit_ascii: "samata_pariksha",
        sanskrit_iast: "samatā_parīkṣā",
        sanskrit_devanagari: "समता_परीक्षा",
        meaning: "assert that two values compare equal using ==/Eq, optionally with a message (samatā 'equality' + parīkṣā 'test'; ModernCoinage for testing)",
    },
    Builtin {
        canonical: "exit",
        english: "exit",
        sanskrit_ascii: "nirgama",
        sanskrit_iast: "nirgama",
        sanskrit_devanagari: "निर्गम",
        meaning: "exit the program with the given Int status code (nirgama 'departure, exit')",
    },
    Builtin {
        canonical: "split",
        english: "split",
        sanskrit_ascii: "vibhaj",
        sanskrit_iast: "vibhaj",
        sanskrit_devanagari: "विभज्",
        meaning: "split a string on a separator, returning [Str]; an empty separator splits into single code points (vi-bhaj 'divide, distribute')",
    },
    Builtin {
        canonical: "join",
        english: "join",
        sanskrit_ascii: "sanyojay",
        sanskrit_iast: "saṃyojay",
        sanskrit_devanagari: "संयोजय",
        meaning: "join an array of Str with a separator (saṃ-yuj 'join together', causative)",
    },
    Builtin {
        canonical: "trim",
        english: "trim",
        sanskrit_ascii: "shodhay",
        sanskrit_iast: "śodhay",
        sanskrit_devanagari: "शोधय",
        meaning: "remove leading and trailing ASCII whitespace from a string (śudh 'purify, clean', causative)",
    },
    Builtin {
        canonical: "trim_start",
        english: "trim_start",
        sanskrit_ascii: "adi_shodhay",
        sanskrit_iast: "ādi_śodhay",
        sanskrit_devanagari: "आदि_शोधय",
        meaning: "remove leading ASCII whitespace from a string (adi 'beginning' + shodhay 'clean')",
    },
    Builtin {
        canonical: "trim_end",
        english: "trim_end",
        sanskrit_ascii: "anta_shodhay",
        sanskrit_iast: "anta_śodhay",
        sanskrit_devanagari: "अन्त_शोधय",
        meaning: "remove trailing ASCII whitespace from a string (anta 'end' + shodhay 'clean')",
    },
    Builtin {
        canonical: "repeat",
        english: "repeat",
        sanskrit_ascii: "punaravritti",
        sanskrit_iast: "punarāvṛtti",
        sanskrit_devanagari: "पुनरावृत्ति",
        meaning: "repeat a string n times; n must be 0 or more (punaravritti 'repetition', modern extension)",
    },
    Builtin {
        canonical: "contains",
        english: "contains",
        sanskrit_ascii: "antargata",
        sanskrit_iast: "antargata",
        sanskrit_devanagari: "अन्तर्गत",
        meaning: "whether a string contains another string as a substring (antargata 'gone into, contained')",
    },
    Builtin {
        canonical: "replace",
        english: "replace",
        sanskrit_ascii: "parivartay",
        sanskrit_iast: "parivartay",
        sanskrit_devanagari: "परिवर्तय",
        meaning: "replace every non-overlapping occurrence of old with new, left to right (pari-vṛt 'turn around, exchange', causative)",
    },
    Builtin {
        canonical: "index_of",
        english: "index_of",
        sanskrit_ascii: "suchi",
        sanskrit_iast: "sūcī",
        sanskrit_devanagari: "सूची",
        meaning: "code-point index of the first occurrence of a substring, or -1 if absent (sūcī 'needle; index')",
    },
    Builtin {
        canonical: "fmt",
        english: "fmt",
        sanskrit_ascii: "samskara",
        sanskrit_iast: "saṃskāra",
        sanskrit_devanagari: "संस्कार",
        meaning: "format a template: {} takes arguments in order, {N} picks argument N (0-based), {{ and }} are literal braces; values may be Int, Float, Bool or Str, and every argument must be used (saṃskāra 'preparation, refinement, form')",
    },
    Builtin {
        canonical: "starts_with",
        english: "starts_with",
        sanskrit_ascii: "purvapada",
        sanskrit_iast: "pūrvapada",
        sanskrit_devanagari: "पूर्वपद",
        meaning: "first member or word (pūrvapada, grammar); whether a string starts with a given prefix",
    },
    Builtin {
        canonical: "ends_with",
        english: "ends_with",
        sanskrit_ascii: "uttarapada",
        sanskrit_iast: "uttarapada",
        sanskrit_devanagari: "उत्तरपद",
        meaning: "latter member or word (uttarapada, grammar); whether a string ends with a given suffix",
    },
    Builtin {
        canonical: "file_exists",
        english: "file_exists",
        sanskrit_ascii: "patra_asti",
        sanskrit_iast: "patra_asti",
        sanskrit_devanagari: "पत्र_अस्ति",
        meaning: "whether a path exists and can be opened as a file (patra 'document' + asti 'is')",
    },
    Builtin {
        canonical: "append_file",
        english: "append_file",
        sanskrit_ascii: "sanyojay_patra",
        sanskrit_iast: "saṃyojay_patra",
        sanskrit_devanagari: "संयोजय_पत्र",
        meaning: "append text to the end of a file, creating it if needed (saṃ-yuj 'join' + patra 'document'); runtime error on failure",
    },
    Builtin {
        canonical: "remove_file",
        english: "remove_file",
        sanskrit_ascii: "apanay_patra",
        sanskrit_iast: "apanay_patra",
        sanskrit_devanagari: "अपनय_पत्र",
        meaning: "delete a file (apa-ni 'take away' + patra 'document'); runtime error on failure",
    },
    Builtin {
        canonical: "floor",
        english: "floor",
        sanskrit_ascii: "bhumi",
        sanskrit_iast: "bhūmi",
        sanskrit_devanagari: "भूमि",
        meaning: "ground, floor; greatest Int not greater than the Float (modern technical extension)",
    },
    Builtin {
        canonical: "ceil",
        english: "ceil",
        sanskrit_ascii: "vitana",
        sanskrit_iast: "vitāna",
        sanskrit_devanagari: "वितान",
        meaning: "canopy, ceiling; least Int not less than the Float (modern technical extension)",
    },
    Builtin {
        canonical: "round",
        english: "round",
        sanskrit_ascii: "vritta",
        sanskrit_iast: "vṛtta",
        sanskrit_devanagari: "वृत्त",
        meaning: "round, circular; nearest Int to the Float, halves away from zero (modern technical extension)",
    },
    Builtin {
        canonical: "min",
        english: "min",
        sanskrit_ascii: "nyunatama",
        sanskrit_iast: "nyūnatama",
        sanskrit_devanagari: "न्यूनतम",
        meaning: "least (superlative of nyūna 'less'); smaller of two Int/Float values (mixed Int/Float gives Float)",
    },
    Builtin {
        canonical: "max",
        english: "max",
        sanskrit_ascii: "adhikatama",
        sanskrit_iast: "adhikatama",
        sanskrit_devanagari: "अधिकतम",
        meaning: "greatest (superlative of adhika 'more'); larger of two Int/Float values (mixed Int/Float gives Float)",
    },
    Builtin {
        canonical: "sort",
        english: "sort",
        sanskrit_ascii: "kramay",
        sanskrit_iast: "kramay",
        sanskrit_devanagari: "क्रमय",
        meaning: "arrange in order (causative of kram 'step, go in order'); return a new ascending-sorted copy of an [Int], [Float] or [Str] array (inputs of NaN sort to the end)",
    },
    Builtin {
        canonical: "reverse",
        english: "reverse",
        sanskrit_ascii: "viparyay",
        sanskrit_iast: "viparyay",
        sanskrit_devanagari: "विपर्यय",
        meaning: "reversal, inversion; return a new array with the elements in reverse order",
    },
    Builtin {
        canonical: "is_int",
        english: "is_int",
        sanskrit_ascii: "purnanka_asti",
        sanskrit_iast: "pūrṇāṅka_asti",
        sanskrit_devanagari: "पूर्णाङ्क_अस्ति",
        meaning: "whether a string would parse as an Int in to_int, allowing surrounding whitespace (purnanka 'integer' + asti 'is')",
    },
    Builtin {
        canonical: "is_float",
        english: "is_float",
        sanskrit_ascii: "dashamsha_asti",
        sanskrit_iast: "daśāṃśa_asti",
        sanskrit_devanagari: "दशांश_अस्ति",
        meaning: "whether a string would parse as a Float in to_float, allowing surrounding whitespace (dashamsha 'decimal fraction' + asti 'is')",
    },
    Builtin {
        canonical: "read_all",
        english: "read_all",
        sanskrit_ascii: "patha_sarvam",
        sanskrit_iast: "paṭha_sarvam",
        sanskrit_devanagari: "पठ_सर्वम्",
        meaning: "read all remaining text from standard input until end of input; empty string if nothing remains (patha 'read' + sarvam 'all')",
    },
    Builtin {
        canonical: "read_lines",
        english: "read_lines",
        sanskrit_ascii: "patha_panktayah",
        sanskrit_iast: "paṭha_paṅktayaḥ",
        sanskrit_devanagari: "पठ_पङ्क्तयः",
        meaning: "read a UTF-8 file and split it into lines (patha 'read' + panktayah 'lines'); a trailing newline does not add an empty line, and CRLF endings are stripped",
    },
    Builtin {
        canonical: "env",
        english: "env",
        sanskrit_ascii: "paryavarana",
        sanskrit_iast: "paryāvaraṇa",
        sanskrit_devanagari: "पर्यावरण",
        meaning: "environment, surroundings; value of an environment variable, or empty string if unset (modern coinage)",
    },
    Builtin {
        canonical: "env_exists",
        english: "env_exists",
        sanskrit_ascii: "paryavarana_asti",
        sanskrit_iast: "paryāvaraṇa_asti",
        sanskrit_devanagari: "पर्यावरण_अस्ति",
        meaning: "whether an environment variable is set, even if its value is empty (paryavarana 'environment' + asti 'is')",
    },
    Builtin {
        canonical: "write_lines",
        english: "write_lines",
        sanskrit_ascii: "likh_panktayah",
        sanskrit_iast: "likh_paṅktayaḥ",
        sanskrit_devanagari: "लिख्_पङ्क्तयः",
        meaning: "write a [Str] array of lines to a file, each followed by a newline, replacing the file (likh 'write' + panktayah 'lines'); runtime error on failure",
    },
    Builtin {
        canonical: "to_upper",
        english: "to_upper",
        sanskrit_ascii: "maha_akshara",
        sanskrit_iast: "mahā_akṣara",
        sanskrit_devanagari: "महा_अक्षर",
        meaning: "uppercase text: turn ASCII letters a-z into A-Z and leave every other character unchanged (maha 'great' + akshara 'letter'; modern extension)",
    },
    Builtin {
        canonical: "to_lower",
        english: "to_lower",
        sanskrit_ascii: "laghu_akshara",
        sanskrit_iast: "laghu_akṣara",
        sanskrit_devanagari: "लघु_अक्षर",
        meaning: "lowercase text: turn ASCII letters A-Z into a-z and leave every other character unchanged (laghu 'light, small' + akshara 'letter'; modern extension)",
    },
    Builtin {
        canonical: "map_set",
        english: "map_set",
        sanskrit_ascii: "kosh_nikshepay",
        sanskrit_iast: "kośa_nikṣepay",
        sanskrit_devanagari: "कोश_निक्षेपय",
        meaning: "insert or replace a key in a Map (kosa 'storehouse, treasury' + niksip 'deposit'; ModernCoinage for a map operation)",
    },
    Builtin {
        canonical: "map_get",
        english: "map_get",
        sanskrit_ascii: "kosh_praap",
        sanskrit_iast: "kośa_prāp",
        sanskrit_devanagari: "कोश_प्राप्",
        meaning: "look up a key in a Map, returning Option<V> (kosa 'storehouse' + pra-ap 'reach, obtain'; ModernCoinage)",
    },
    Builtin {
        canonical: "map_has",
        english: "map_has",
        sanskrit_ascii: "kosh_asti",
        sanskrit_iast: "kośa_asti",
        sanskrit_devanagari: "कोश_अस्ति",
        meaning: "test whether a key is present in a Map (kosa 'storehouse' + asti 'is'; ModernCoinage)",
    },
    Builtin {
        canonical: "map_remove",
        english: "map_remove",
        sanskrit_ascii: "kosh_apanay",
        sanskrit_iast: "kośa_apanay",
        sanskrit_devanagari: "कोश_अपनय",
        meaning: "remove a key from a Map, returning Option<V> (kosa 'storehouse' + apa-ni 'take away'; ModernCoinage)",
    },
    Builtin {
        canonical: "map_keys",
        english: "map_keys",
        sanskrit_ascii: "kosh_kunjikah",
        sanskrit_iast: "kośa_kuñjikāḥ",
        sanskrit_devanagari: "कोश_कुञ्जिकाः",
        meaning: "all keys of a Map in insertion order as [Str] (kosa 'storehouse' + kunjika 'key'; ModernCoinage)",
    },
    Builtin {
        canonical: "map_values",
        english: "map_values",
        sanskrit_ascii: "kosh_mulya",
        sanskrit_iast: "kośa_mūlya",
        sanskrit_devanagari: "कोश_मूल्य",
        meaning: "all values of a Map in insertion order as [V] (kosa 'storehouse' + mulya 'value'; ModernCoinage)",
    },
    Builtin {
        canonical: "map_clear",
        english: "map_clear",
        sanskrit_ascii: "kosh_rikt",
        sanskrit_iast: "kośa_rikt",
        sanskrit_devanagari: "कोश_रिक्त",
        meaning: "remove every entry from a Map (kosa 'storehouse' + rikta 'empty'; ModernCoinage)",
    },
    Builtin {
        canonical: "map",
        english: "map",
        sanskrit_ascii: "pratyek_parivartay",
        sanskrit_iast: "pratyeka_parivartay",
        sanskrit_devanagari: "प्रत्येक_परिवर्तय",
        meaning: "return a new array by applying a function to every element (pratyeka 'each' + pari-vrt 'turn around, transform', causative; ModernCoinage)",
    },
    Builtin {
        canonical: "filter",
        english: "filter",
        sanskrit_ascii: "pratyek_chayana",
        sanskrit_iast: "pratyeka_cayana",
        sanskrit_devanagari: "प्रत्येक_चयन",
        meaning: "return a new array containing the elements for which a predicate returns true (pratyeka 'each' + chayana 'selecting, gathering'; ModernCoinage)",
    },
    Builtin {
        canonical: "reduce",
        english: "reduce",
        sanskrit_ascii: "sankalan",
        sanskrit_iast: "saṅkalana",
        sanskrit_devanagari: "संकलन",
        meaning: "fold an array into one value: reduce(array, initial, fn(accumulator, element) -> accumulator) (sankalana 'combining, aggregation'; ModernCoinage)",
    },
    Builtin {
        canonical: "sort_by",
        english: "sort_by",
        sanskrit_ascii: "kramay_anusar",
        sanskrit_iast: "kramay_anusāra",
        sanskrit_devanagari: "क्रमय_अनुसार",
        meaning: "return a stably sorted copy of an array using a comparator fn(a, b) -> Int (negative, zero, positive); kramay 'arrange' + anusara 'according to' (ModernCoinage)",
    },
    Builtin {
        canonical: "any",
        english: "any",
        sanskrit_ascii: "kashchit",
        sanskrit_iast: "kaścit",
        sanskrit_devanagari: "कश्चित्",
        meaning: "return true if any element of an array satisfies a predicate fn(element) -> Bool (kaścit 'anyone, something'; used as a quantifier; ModernExtension)",
    },
    Builtin {
        canonical: "all",
        english: "all",
        sanskrit_ascii: "sakala",
        sanskrit_iast: "sakala",
        sanskrit_devanagari: "सकल",
        meaning: "return true if every element of an array satisfies a predicate fn(element) -> Bool (sakala 'whole, all'; ModernExtension)",
    },
    Builtin {
        canonical: "find",
        english: "find",
        sanskrit_ascii: "anveshay",
        sanskrit_iast: "anveṣay",
        sanskrit_devanagari: "अन्वेषय",
        meaning: "return the first element of an array satisfying a predicate as Option<T>, or None (anveṣay 'cause to seek, search'; causative; ModernExtension)",
    },
    Builtin {
        canonical: "flat_map",
        english: "flat_map",
        sanskrit_ascii: "pratyek_vistara",
        sanskrit_iast: "pratyeka_vistāra",
        sanskrit_devanagari: "प्रत्येक_विस्तार",
        meaning: "apply an array-returning function to every element and concatenate the results into one array (pratyeka 'each' + vistāra 'expansion'; ModernCoinage)",
    },
    Builtin {
        canonical: "try_to_int",
        english: "try_to_int",
        sanskrit_ascii: "purnanka_pariksha",
        sanskrit_iast: "pūrṇāṅka_parīkṣā",
        sanskrit_devanagari: "पूर्णाङ्क_परीक्षा",
        meaning: "try to parse a string as an Int, returning Option<Int> instead of failing (pūrṇāṅka 'integer' + parīkṣā 'test, examination'; ModernExtension)",
    },
    Builtin {
        canonical: "try_to_float",
        english: "try_to_float",
        sanskrit_ascii: "dashamsha_pariksha",
        sanskrit_iast: "daśāṃśa_parīkṣā",
        sanskrit_devanagari: "दशांश_परीक्षा",
        meaning: "try to parse a string as a Float, returning Option<Float> instead of failing (daśāṃśa 'decimal fraction' + parīkṣā 'test, examination'; ModernExtension)",
    },
    Builtin {
        canonical: "codepoint",
        english: "codepoint",
        sanskrit_ascii: "varnanka",
        sanskrit_iast: "varṇāṅka",
        sanskrit_devanagari: "वर्णाङ्क",
        meaning: "return the Unicode code point number of the character at a code-point index in a string (varṇa 'character/letter' + aṅka 'number'; ModernCoinage)",
    },
    Builtin {
        canonical: "from_codepoint",
        english: "from_codepoint",
        sanskrit_ascii: "varnanka_akshara",
        sanskrit_iast: "varṇāṅka_akṣara",
        sanskrit_devanagari: "वर्णाङ्क_अक्षर",
        meaning: "return the one-character string for a Unicode code point (varṇāṅka 'code point' + akṣara 'letter'; ModernCoinage)",
    },
    Builtin {
        canonical: "range",
        english: "range",
        sanskrit_ascii: "shreni",
        sanskrit_iast: "śreṇī",
        sanskrit_devanagari: "श्रेणी",
        meaning: "return a lazy half-open Int iterator over start..end (śreṇī 'row, series'; ModernExtension)",
    },
];

/// Iterator-protocol method aliases. Methods are dispatched on iterator and
/// collection receivers; English names are canonical, Sanskrit names are
/// modern technical extensions.
pub fn iterator_method(name: &str) -> Option<&'static str> {
    Some(match name {
        "iter" | "avritti" | "āvṛtti" | "आवृत्ति" => "iter",
        "into_iter" => "into_iter",
        "next" | "uttara" | "उत्तर" => "next",
        "map" | "pratyek_parivartay" | "pratyeka_parivartay" | "प्रत्येक_परिवर्तय" => {
            "map"
        }
        "filter" | "pratyek_chayana" | "pratyeka_cayana" | "प्रत्येक_चयन" => {
            "filter"
        }
        "flat_map" | "pratyek_vistara" | "pratyeka_vistāra" | "प्रत्येक_विस्तार" => {
            "flat_map"
        }
        "take" | "grah" | "ग्रह्" => "take",
        "skip" | "tyaj" | "त्यज्" => "skip",
        "zip" | "yugm" | "युग्म" => "zip",
        "enumerate" | "ganay" | "gaṇay" | "गणय" => "enumerate",
        "chain" | "shrinkhala" | "śṛṅkhalā" | "शृङ्खला" => "chain",
        "collect" | "sangrah" | "saṃgrah" | "संग्रह्" => "collect",
        "collect_map" | "sangrah_kosh" | "saṃgrah_kośa" | "संग्रह_कोश" => {
            "collect_map"
        }
        _ => return None,
    })
}

/// Map any accepted builtin spelling to its canonical English name.
pub fn canonical(name: &str) -> Option<&'static str> {
    for b in BUILTINS {
        if name == b.english
            || name == b.sanskrit_ascii
            || name == b.sanskrit_iast
            || name == b.sanskrit_devanagari
        {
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
        assert_eq!(canonical("māp"), Some("len"));
        assert_eq!(canonical("likh_paṅkti"), Some("println"));
        assert_eq!(canonical("vargamula"), Some("sqrt"));
        assert_eq!(canonical("vargamūla"), Some("sqrt"));
        assert_eq!(canonical("yojay"), Some("push"));
        assert_eq!(canonical("apanay"), Some("pop"));
        assert_eq!(canonical("yukti"), Some("args"));
        assert_eq!(canonical("patha_pankti"), Some("read_line"));
        assert_eq!(canonical("paṭha_paṅkti"), Some("read_line"));
        assert_eq!(canonical("patha_patra"), Some("read_file"));
        assert_eq!(canonical("likh_patra"), Some("write_file"));
        assert_eq!(canonical("vākya_kuru"), Some("to_str"));
        assert_eq!(canonical("pūrṇāṅka_kuru"), Some("to_int"));
        assert_eq!(canonical("daśāṃśa_kuru"), Some("to_float"));
        assert_eq!(canonical("pratijna"), Some("assert"));
        assert_eq!(canonical("pratijñā"), Some("assert"));
        assert_eq!(canonical("samata_pariksha"), Some("assert_eq"));
        assert_eq!(canonical("samatā_parīkṣā"), Some("assert_eq"));
        assert_eq!(canonical("nirgama"), Some("exit"));
        assert_eq!(canonical("vibhaj"), Some("split"));
        assert_eq!(canonical("saṃyojay"), Some("join"));
        assert_eq!(canonical("śodhay"), Some("trim"));
        assert_eq!(canonical("antargata"), Some("contains"));
        assert_eq!(canonical("parivartay"), Some("replace"));
        assert_eq!(canonical("sūcī"), Some("index_of"));
        assert_eq!(canonical("fmt"), Some("fmt"));
        assert_eq!(canonical("saṃskāra"), Some("fmt"));
        assert_eq!(canonical("pūrvapada"), Some("starts_with"));
        assert_eq!(canonical("uttarapada"), Some("ends_with"));
        assert_eq!(canonical("patra_asti"), Some("file_exists"));
        assert_eq!(canonical("saṃyojay_patra"), Some("append_file"));
        assert_eq!(canonical("apanay_patra"), Some("remove_file"));
        assert_eq!(canonical("bhūmi"), Some("floor"));
        assert_eq!(canonical("vitāna"), Some("ceil"));
        assert_eq!(canonical("vṛtta"), Some("round"));
        assert_eq!(canonical("nyūnatama"), Some("min"));
        assert_eq!(canonical("adhikatama"), Some("max"));
        assert_eq!(canonical("kramay"), Some("sort"));
        assert_eq!(canonical("viparyay"), Some("reverse"));
        assert_eq!(canonical("pūrṇāṅka_asti"), Some("is_int"));
        assert_eq!(canonical("daśāṃśa_asti"), Some("is_float"));
        assert_eq!(canonical("paṭha_sarvam"), Some("read_all"));
        assert_eq!(canonical("paṭha_paṅktayaḥ"), Some("read_lines"));
        assert_eq!(canonical("paryāvaraṇa"), Some("env"));
        assert_eq!(canonical("paryāvaraṇa_asti"), Some("env_exists"));
        assert_eq!(canonical("likh_paṅktayaḥ"), Some("write_lines"));
        assert_eq!(canonical("ādi_śodhay"), Some("trim_start"));
        assert_eq!(canonical("anta_śodhay"), Some("trim_end"));
        assert_eq!(canonical("punarāvṛtti"), Some("repeat"));
        assert_eq!(canonical("mahā_akṣara"), Some("to_upper"));
        assert_eq!(canonical("laghu_akṣara"), Some("to_lower"));
        assert_eq!(canonical("kosh_nikshepay"), Some("map_set"));
        assert_eq!(canonical("kośa_nikṣepay"), Some("map_set"));
        assert_eq!(canonical("कोश_निक्षेपय"), Some("map_set"));
        assert_eq!(canonical("kosh_praap"), Some("map_get"));
        assert_eq!(canonical("kośa_prāp"), Some("map_get"));
        assert_eq!(canonical("kosh_asti"), Some("map_has"));
        assert_eq!(canonical("kosh_apanay"), Some("map_remove"));
        assert_eq!(canonical("kosh_kunjikah"), Some("map_keys"));
        assert_eq!(canonical("kośa_kuñjikāḥ"), Some("map_keys"));
        assert_eq!(canonical("kosh_mulya"), Some("map_values"));
        assert_eq!(canonical("kośa_mūlya"), Some("map_values"));
        assert_eq!(canonical("kosh_rikt"), Some("map_clear"));
        assert_eq!(canonical("map"), Some("map"));
        assert_eq!(canonical("pratyek_parivartay"), Some("map"));
        assert_eq!(canonical("pratyeka_parivartay"), Some("map"));
        assert_eq!(canonical("filter"), Some("filter"));
        assert_eq!(canonical("pratyek_chayana"), Some("filter"));
        assert_eq!(canonical("pratyeka_cayana"), Some("filter"));
        assert_eq!(canonical("reduce"), Some("reduce"));
        assert_eq!(canonical("sankalan"), Some("reduce"));
        assert_eq!(canonical("saṅkalana"), Some("reduce"));
        assert_eq!(canonical("sort_by"), Some("sort_by"));
        assert_eq!(canonical("kramay_anusar"), Some("sort_by"));
        assert_eq!(canonical("kramay_anusāra"), Some("sort_by"));
        assert_eq!(canonical("range"), Some("range"));
        assert_eq!(canonical("shreni"), Some("range"));
        assert_eq!(canonical("śreṇī"), Some("range"));
        assert_eq!(iterator_method("avritti"), Some("iter"));
        assert_eq!(iterator_method("āvṛtti"), Some("iter"));
        assert_eq!(iterator_method("pratyek_chayana"), Some("filter"));
        assert_eq!(iterator_method("sangrah_kosh"), Some("collect_map"));
        assert_eq!(canonical("nope"), None);
        assert_eq!(iterator_method("nope"), None);
    }
}
