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
        canonical: "ptr_null",
        english: "ptr_null",
        sanskrit_ascii: "shunya_suchak",
        sanskrit_iast: "śūnya_sūcaka",
        sanskrit_devanagari: "शून्य_सूचक",
        meaning: "the null RawPtr handle (shunya 'empty, zero' + suchak 'pointer')",
    },
    Builtin {
        canonical: "ptr_from_int",
        english: "ptr_from_int",
        sanskrit_ascii: "ank_suchak",
        sanskrit_iast: "aṅka_sūcaka",
        sanskrit_devanagari: "अङ्क_सूचक",
        meaning: "convert a machine-word Int to a RawPtr without dereferencing it (anka 'number' + suchak 'pointer')",
    },
    Builtin {
        canonical: "ptr_to_int",
        english: "ptr_to_int",
        sanskrit_ascii: "suchak_ank",
        sanskrit_iast: "sūcaka_aṅka",
        sanskrit_devanagari: "सूचक_अङ्क",
        meaning: "convert a RawPtr to a machine-word Int without dereferencing it (suchak 'pointer' + anka 'number')",
    },
    Builtin {
        canonical: "ptr_is_null",
        english: "ptr_is_null",
        sanskrit_ascii: "suchak_shunya",
        sanskrit_iast: "sūcaka_śūnya",
        sanskrit_devanagari: "सूचक_शून्य",
        meaning: "whether a RawPtr is null (suchak 'pointer' + shunya 'empty, zero')",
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
        canonical: "map_entries",
        english: "map_entries",
        sanskrit_ascii: "kosh_yugm",
        sanskrit_iast: "kośa_yugma",
        sanskrit_devanagari: "कोश_युग्म",
        meaning: "return a Map as an array of (Str, V) key/value tuples in insertion order (kośa 'treasury, dictionary' + yugma 'pair'; ModernCoinage)",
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
        canonical: "chars",
        english: "chars",
        sanskrit_ascii: "varna_suchi",
        sanskrit_iast: "varṇa_sūcī",
        sanskrit_devanagari: "वर्ण_सूची",
        meaning: "return the Unicode code points of a string as an array of one-character strings (varṇa 'character' + sūcī 'list'; ModernCoinage)",
    },
    Builtin {
        canonical: "char_len",
        english: "char_len",
        sanskrit_ascii: "varna_sankhya",
        sanskrit_iast: "varṇa_saṃkhyā",
        sanskrit_devanagari: "वर्ण_संख्या",
        meaning: "number of Unicode code points in a string, also available as len (varṇa 'character' + saṃkhyā 'number'; ModernCoinage)",
    },
    Builtin {
        canonical: "byte_len",
        english: "byte_len",
        sanskrit_ascii: "akshara_ank_maap",
        sanskrit_iast: "akṣara_aṅka_māp",
        sanskrit_devanagari: "अक्षर_अङ्क_माप",
        meaning: "number of UTF-8 bytes in a string (akṣara 'character' + aṅka 'number' + māp 'measure'; ModernCoinage)",
    },
    Builtin {
        canonical: "substr",
        english: "substr",
        sanskrit_ascii: "vakya_ansha",
        sanskrit_iast: "vākya_aṃśa",
        sanskrit_devanagari: "वाक्य_अंश",
        meaning: "extract a substring by Unicode code-point start and length, bounds-checked (vākya 'utterance, string' + aṃśa 'part'; ModernCoinage)",
    },
    Builtin {
        canonical: "range",
        english: "range",
        sanskrit_ascii: "shreni",
        sanskrit_iast: "śreṇī",
        sanskrit_devanagari: "श्रेणी",
        meaning: "return a lazy half-open Int iterator over start..end (śreṇī 'row, series'; ModernExtension)",
    },
    Builtin {
        canonical: "str_to_bytes",
        english: "str_to_bytes",
        sanskrit_ascii: "akshara_ank",
        sanskrit_iast: "akṣara_aṅka",
        sanskrit_devanagari: "अक्षराङ्क",
        meaning: "UTF-8 bytes of a string as [Int] values in 0..=255 (akṣara 'character' + aṅka 'number'; ModernCoinage)",
    },
    Builtin {
        canonical: "bytes_to_str",
        english: "bytes_to_str",
        sanskrit_ascii: "ank_akshara",
        sanskrit_iast: "aṅka_akṣara",
        sanskrit_devanagari: "अङ्क_अक्षर",
        meaning: "decode a [Int] byte array as UTF-8, returning Option<Str> (aṅka 'number' + akṣara 'character'; ModernCoinage)",
    },
    Builtin {
        canonical: "bytes_to_hex",
        english: "bytes_to_hex",
        sanskrit_ascii: "shodashank_lekha",
        sanskrit_iast: "ṣoḍaśāṅka_lekha",
        sanskrit_devanagari: "षोडशाङ्क_लेख",
        meaning: "encode a [Int] byte array as lowercase hexadecimal text (ṣoḍaśa 'sixteen' + aṅka 'digit' + lekha 'writing'; ModernCoinage)",
    },
    Builtin {
        canonical: "hex_to_bytes",
        english: "hex_to_bytes",
        sanskrit_ascii: "shodashank_patha",
        sanskrit_iast: "ṣoḍaśāṅka_paṭha",
        sanskrit_devanagari: "षोडशाङ्क_पठ",
        meaning: "decode even-length hexadecimal text into Option<[Int]>, rejecting invalid pairs (ṣoḍaśāṅka 'hexadecimal' + paṭha 'reading'; ModernCoinage)",
    },
    Builtin {
        canonical: "bytes_to_base64",
        english: "bytes_to_base64",
        sanskrit_ascii: "chatusashtyank_lekha",
        sanskrit_iast: "catuḥṣaṣṭyāṅka_lekha",
        sanskrit_devanagari: "चतुःषष्ट्यङ्क_लेख",
        meaning: "encode a [Int] byte array as standard Base64 text with padding (catuḥṣaṣṭi 'sixty-four' + aṅka 'digit' + lekha 'writing'; ModernCoinage)",
    },
    Builtin {
        canonical: "base64_to_bytes",
        english: "base64_to_bytes",
        sanskrit_ascii: "chatusashtyank_patha",
        sanskrit_iast: "catuḥṣaṣṭyāṅka_paṭha",
        sanskrit_devanagari: "चतुःषष्ट्यङ्क_पठ",
        meaning: "decode strict padded standard Base64 into Option<[Int]> (catuḥṣaṣṭyāṅka 'Base64' + paṭha 'reading'; ModernCoinage)",
    },
    Builtin {
        canonical: "utf8_valid",
        english: "utf8_valid",
        sanskrit_ascii: "utf8_pariksha",
        sanskrit_iast: "utf8_parīkṣā",
        sanskrit_devanagari: "यूटीएफ८_परीक्षा",
        meaning: "whether a string is valid UTF-8 (parīkṣā 'test'; technical name, ModernCoinage)",
    },
    Builtin {
        canonical: "path_join",
        english: "path_join",
        sanskrit_ascii: "marg_yojay",
        sanskrit_iast: "mārga_yojay",
        sanskrit_devanagari: "मार्ग_योजय",
        meaning: "join two lexical `/` paths; an absolute child replaces the base (mārga 'path' + yojay 'join'; ModernCoinage)",
    },
    Builtin {
        canonical: "path_basename",
        english: "path_basename",
        sanskrit_ascii: "marg_anta_nama",
        sanskrit_iast: "mārga_anta_nāma",
        sanskrit_devanagari: "मार्ग_अन्त_नाम",
        meaning: "last component of a lexical `/` path (mārga 'path' + anta 'end' + nāma 'name'; ModernCoinage)",
    },
    Builtin {
        canonical: "path_dirname",
        english: "path_dirname",
        sanskrit_ascii: "marg_adi",
        sanskrit_iast: "mārga_ādi",
        sanskrit_devanagari: "मार्ग_आदि",
        meaning: "directory prefix of a lexical `/` path (mārga 'path' + ādi 'beginning'; ModernCoinage)",
    },
    Builtin {
        canonical: "path_extension",
        english: "path_extension",
        sanskrit_ascii: "marg_uttara",
        sanskrit_iast: "mārga_uttara",
        sanskrit_devanagari: "मार्ग_उत्तर",
        meaning: "extension after the last dot of a path basename, without the dot (mārga 'path' + uttara 'latter part'; ModernCoinage)",
    },
    Builtin {
        canonical: "path_normalize",
        english: "path_normalize",
        sanskrit_ascii: "marg_shodhay",
        sanskrit_iast: "mārga_śodhay",
        sanskrit_devanagari: "मार्ग_शोधय",
        meaning: "lexically clean a `/` path by resolving `.` and `..` without touching the filesystem (mārga 'path' + śodhay 'clean'; ModernCoinage)",
    },
    Builtin {
        canonical: "list_dir",
        english: "list_dir",
        sanskrit_ascii: "koshtha_suchi",
        sanskrit_iast: "koṣṭha_sūcī",
        sanskrit_devanagari: "कोष्ठ_सूची",
        meaning: "list directory entry names in bytewise sorted order (koṣṭha 'compartment, directory' + sūcī 'list'; ModernExtension)",
    },
    Builtin {
        canonical: "make_dir",
        english: "make_dir",
        sanskrit_ascii: "koshtha_kuru",
        sanskrit_iast: "koṣṭha_kuru",
        sanskrit_devanagari: "कोष्ठ_कुरु",
        meaning: "create one directory (koṣṭha 'compartment, directory' + kuru 'make'; ModernExtension)",
    },
    Builtin {
        canonical: "make_dir_all",
        english: "make_dir_all",
        sanskrit_ascii: "koshtha_sarvam_kuru",
        sanskrit_iast: "koṣṭha_sarvam_kuru",
        sanskrit_devanagari: "कोष्ठ_सर्वम्_कुरु",
        meaning: "create a directory and any missing parents (koṣṭha 'directory' + sarvam 'all' + kuru 'make'; ModernExtension)",
    },
    Builtin {
        canonical: "remove_dir",
        english: "remove_dir",
        sanskrit_ascii: "koshtha_apanay",
        sanskrit_iast: "koṣṭha_apanay",
        sanskrit_devanagari: "कोष्ठ_अपनय",
        meaning: "remove an empty directory (koṣṭha 'directory' + apanay 'take away'; ModernExtension)",
    },
    Builtin {
        canonical: "remove_dir_all",
        english: "remove_dir_all",
        sanskrit_ascii: "koshtha_sarvam_apanay",
        sanskrit_iast: "koṣṭha_sarvam_apanay",
        sanskrit_devanagari: "कोष्ठ_सर्वम्_अपनय",
        meaning: "recursively remove a directory and its contents (koṣṭha 'directory' + sarvam 'all' + apanay 'take away'; ModernExtension)",
    },
    Builtin {
        canonical: "rename_path",
        english: "rename_path",
        sanskrit_ascii: "marg_nama_parivartay",
        sanskrit_iast: "mārga_nāma_parivartay",
        sanskrit_devanagari: "मार्ग_नाम_परिवर्तय",
        meaning: "rename or move a file or directory (mārga 'path' + nāma 'name' + parivartay 'change'; ModernCoinage)",
    },
    Builtin {
        canonical: "copy_file",
        english: "copy_file",
        sanskrit_ascii: "patra_pratilipi",
        sanskrit_iast: "patra_pratilipi",
        sanskrit_devanagari: "पत्र_प्रतिलिपि",
        meaning: "copy a file, replacing the destination (patra 'document' + pratilipi 'copy'; ModernExtension)",
    },
    Builtin {
        canonical: "file_size",
        english: "file_size",
        sanskrit_ascii: "patra_pariman",
        sanskrit_iast: "patra_parimāṇa",
        sanskrit_devanagari: "पत्र_परिमाण",
        meaning: "size of a file in bytes (patra 'document' + parimāṇa 'measure'; ModernCoinage)",
    },
    Builtin {
        canonical: "is_file",
        english: "is_file",
        sanskrit_ascii: "patra_pariksha",
        sanskrit_iast: "patra_parīkṣā",
        sanskrit_devanagari: "पत्र_परीक्षा",
        meaning: "whether a path exists and is a regular file (patra 'document' + parīkṣā 'test'; ModernCoinage)",
    },
    Builtin {
        canonical: "is_dir",
        english: "is_dir",
        sanskrit_ascii: "koshtha_pariksha",
        sanskrit_iast: "koṣṭha_parīkṣā",
        sanskrit_devanagari: "कोष्ठ_परीक्षा",
        meaning: "whether a path exists and is a directory (koṣṭha 'directory' + parīkṣā 'test'; ModernCoinage)",
    },
    Builtin {
        canonical: "path_exists",
        english: "path_exists",
        sanskrit_ascii: "marg_asti",
        sanskrit_iast: "mārga_asti",
        sanskrit_devanagari: "मार्ग_अस्ति",
        meaning: "whether any filesystem entry exists at a path (mārga 'path' + asti 'is'; ModernCoinage)",
    },
    Builtin {
        canonical: "cwd",
        english: "cwd",
        sanskrit_ascii: "vartaman_marg",
        sanskrit_iast: "vartamāna_mārga",
        sanskrit_devanagari: "वर्तमान_मार्ग",
        meaning: "current working directory (vartamāna 'present' + mārga 'path'; ModernCoinage)",
    },
    Builtin {
        canonical: "set_cwd",
        english: "set_cwd",
        sanskrit_ascii: "vartaman_marg_sthapay",
        sanskrit_iast: "vartamāna_mārga_sthāpay",
        sanskrit_devanagari: "वर्तमान_मार्ग_स्थापय",
        meaning: "change the current working directory (vartamāna 'present' + mārga 'path' + sthāpay 'establish'; ModernCoinage)",
    },
    Builtin {
        canonical: "run_command",
        english: "run_command",
        sanskrit_ascii: "adesh_chalay",
        sanskrit_iast: "ādeśa_cālay",
        sanskrit_devanagari: "आदेश_चालय",
        meaning: "spawn a program with an argument array, inherit stdio and return its exit status (ādeśa 'command' + cālay 'set in motion'; ModernCoinage)",
    },
    Builtin {
        canonical: "command_output",
        english: "command_output",
        sanskrit_ascii: "adesh_phala",
        sanskrit_iast: "ādeśa_phala",
        sanskrit_devanagari: "आदेश_फल",
        meaning: "run a program and return its stdout as UTF-8 text, with stderr inherited (ādeśa 'command' + phala 'result'; ModernCoinage)",
    },
    Builtin {
        canonical: "set_env",
        english: "set_env",
        sanskrit_ascii: "paryavarana_sthapay",
        sanskrit_iast: "paryāvaraṇa_sthāpay",
        sanskrit_devanagari: "पर्यावरण_स्थापय",
        meaning: "set an environment variable for this process and its future children (paryāvaraṇa 'environment' + sthāpay 'establish'; ModernCoinage)",
    },
    Builtin {
        canonical: "unset_env",
        english: "unset_env",
        sanskrit_ascii: "paryavarana_apanay",
        sanskrit_iast: "paryāvaraṇa_apanay",
        sanskrit_devanagari: "पर्यावरण_अपनय",
        meaning: "remove an environment variable from this process (paryāvaraṇa 'environment' + apanay 'take away'; ModernCoinage)",
    },
    Builtin {
        canonical: "now_secs",
        english: "now_secs",
        sanskrit_ascii: "vartaman_kshan",
        sanskrit_iast: "vartamāna_kṣaṇa",
        sanskrit_devanagari: "वर्तमान_क्षण",
        meaning: "current Unix wall-clock time in whole seconds since 1970-01-01T00:00:00Z (vartamāna 'present' + kṣaṇa 'instant'; ModernCoinage)",
    },
    Builtin {
        canonical: "now_ms",
        english: "now_ms",
        sanskrit_ascii: "vartaman_kshan_sukshma",
        sanskrit_iast: "vartamāna_kṣaṇa_sūkṣma",
        sanskrit_devanagari: "वर्तमान_क्षण_सूक्ष्म",
        meaning: "current Unix wall-clock time in milliseconds since the epoch (vartamāna 'present' + kṣaṇa 'instant' + sūkṣma 'fine'; ModernCoinage)",
    },
    Builtin {
        canonical: "sleep_ms",
        english: "sleep_ms",
        sanskrit_ascii: "kshan_vilamb",
        sanskrit_iast: "kṣaṇa_vilamb",
        sanskrit_devanagari: "क्षण_विलम्ब",
        meaning: "pause the current process for a non-negative number of milliseconds (kṣaṇa 'instant' + vilamb 'delay'; ModernCoinage)",
    },
    Builtin {
        canonical: "format_utc",
        english: "format_utc",
        sanskrit_ascii: "utc_lekha",
        sanskrit_iast: "utc_lekha",
        sanskrit_devanagari: "यूटीसी_लेख",
        meaning: "format Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` in proleptic Gregorian UTC (lekha 'writing'; technical name, ModernCoinage)",
    },
    Builtin {
        canonical: "parse_utc",
        english: "parse_utc",
        sanskrit_ascii: "utc_patha",
        sanskrit_iast: "utc_paṭha",
        sanskrit_devanagari: "यूटीसी_पठ",
        meaning: "parse strict `YYYY-MM-DDTHH:MM:SSZ` UTC text into Option<Int> Unix seconds (paṭha 'reading'; technical name, ModernCoinage)",
    },
    Builtin {
        canonical: "lines",
        english: "lines",
        sanskrit_ascii: "pankti_vibhaj",
        sanskrit_iast: "paṅkti_vibhaj",
        sanskrit_devanagari: "पङ्क्ति_विभज",
        meaning: "split text into lines on newline, stripping one trailing CR and not adding an empty line after a final newline (paṅkti 'line' + vibhaj 'split'; ModernExtension)",
    },
    Builtin {
        canonical: "pad_start",
        english: "pad_start",
        sanskrit_ascii: "adi_purnay",
        sanskrit_iast: "ādi_pūrṇay",
        sanskrit_devanagari: "आदि_पूर्णय",
        meaning: "pad text on the left to a Unicode code-point width with a one-character fill string (ādi 'beginning' + pūrṇay 'fill'; ModernCoinage)",
    },
    Builtin {
        canonical: "pad_end",
        english: "pad_end",
        sanskrit_ascii: "anta_purnay",
        sanskrit_iast: "anta_pūrṇay",
        sanskrit_devanagari: "अन्त_पूर्णय",
        meaning: "pad text on the right to a Unicode code-point width with a one-character fill string (anta 'end' + pūrṇay 'fill'; ModernCoinage)",
    },
    Builtin {
        canonical: "is_ascii",
        english: "is_ascii",
        sanskrit_ascii: "ascii_pariksha",
        sanskrit_iast: "ascii_parīkṣā",
        sanskrit_devanagari: "ऐस्की_परीक्षा",
        meaning: "whether every byte of a string is ASCII (parīkṣā 'test'; technical name, ModernCoinage)",
    },
    Builtin {
        canonical: "sha256",
        english: "sha256",
        sanskrit_ascii: "sara_lekha",
        sanskrit_iast: "sāra_lekha",
        sanskrit_devanagari: "सार_लेख",
        meaning: "SHA-256 digest of a string's UTF-8 bytes as lowercase hex (sāra 'essence' + lekha 'writing'; ModernCoinage; hashing only, not a password KDF)",
    },
    Builtin {
        canonical: "hmac_sha256",
        english: "hmac_sha256",
        sanskrit_ascii: "sara_lekha_kunjika",
        sanskrit_iast: "sāra_lekha_kuñjikā",
        sanskrit_devanagari: "सार_लेख_कुञ्जिका",
        meaning: "HMAC-SHA-256 of a message with a key, as lowercase hex (sāra_lekha 'digest' + kuñjikā 'key'; ModernCoinage)",
    },
    Builtin {
        canonical: "random_bytes",
        english: "random_bytes",
        sanskrit_ascii: "yadricchha_ank",
        sanskrit_iast: "yadṛcchāṅka",
        sanskrit_devanagari: "यदृच्छाङ्क",
        meaning: "read n bytes from `/dev/urandom` as [Int] values in 0..=255 (yadṛcchā 'random' + aṅka 'number'; ModernCoinage)",
    },
    Builtin {
        canonical: "constant_time_eq",
        english: "constant_time_eq",
        sanskrit_ascii: "samay_samata_pariksha",
        sanskrit_iast: "samaya_samatā_parīkṣā",
        sanskrit_devanagari: "समय_समता_परीक्षा",
        meaning: "compare two strings without early exit on content; length is still observable (samaya 'time' + samatā 'equality' + parīkṣā 'test'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_connect",
        english: "tcp_connect",
        sanskrit_ascii: "tcp_yojay",
        sanskrit_iast: "tcp_yojay",
        sanskrit_devanagari: "टीसीपी_योजय",
        meaning: "open a TCP client connection with a timeout, returning Result<Int, Str> with an opaque socket handle (TCP + yojay 'join'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_listen",
        english: "tcp_listen",
        sanskrit_ascii: "tcp_pratiksha",
        sanskrit_iast: "tcp_pratīkṣā",
        sanskrit_devanagari: "टीसीपी_प्रतीक्षा",
        meaning: "bind and listen on a TCP address, returning Result<Int, Str> with a listener handle (TCP + pratīkṣā 'waiting'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_accept",
        english: "tcp_accept",
        sanskrit_ascii: "tcp_svikar",
        sanskrit_iast: "tcp_svīkār",
        sanskrit_devanagari: "टीसीपी_स्वीकार",
        meaning: "accept one TCP connection from a listener within a timeout (TCP + svīkāra 'acceptance'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_read",
        english: "tcp_read",
        sanskrit_ascii: "tcp_patha",
        sanskrit_iast: "tcp_paṭha",
        sanskrit_devanagari: "टीसीपी_पठ",
        meaning: "read up to max_bytes of UTF-8 text from a TCP stream, returning an empty Str at EOF (TCP + paṭha 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_read_bytes",
        english: "tcp_read_bytes",
        sanskrit_ascii: "tcp_ank_patha",
        sanskrit_iast: "tcp_aṅka_paṭha",
        sanskrit_devanagari: "टीसीपी_अङ्क_पठ",
        meaning: "read up to max_bytes as raw [Int] bytes from a TCP stream, returning an empty array at EOF (TCP + aṅka 'byte/number' + paṭha 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_read_until",
        english: "tcp_read_until",
        sanskrit_ascii: "tcp_sima_patha",
        sanskrit_iast: "tcp_sīmā_paṭha",
        sanskrit_devanagari: "टीसीपी_सीमा_पठ",
        meaning: "read UTF-8 text through an ASCII/UTF-8 delimiter, failing at EOF or beyond max_bytes (TCP + sīmā 'limit' + paṭha 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_read_exact",
        english: "tcp_read_exact",
        sanskrit_ascii: "tcp_nishchit_patha",
        sanskrit_iast: "tcp_niścita_paṭha",
        sanskrit_devanagari: "टीसीपी_निश्चित_पठ",
        meaning: "read exactly count raw bytes from a TCP stream, failing on premature EOF (TCP + niścita 'fixed' + paṭha 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_write",
        english: "tcp_write",
        sanskrit_ascii: "tcp_lekha",
        sanskrit_iast: "tcp_lekha",
        sanskrit_devanagari: "टीसीपी_लेख",
        meaning: "write all UTF-8 bytes of a Str to a TCP stream, returning the byte count (TCP + lekha 'writing'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_write_bytes",
        english: "tcp_write_bytes",
        sanskrit_ascii: "tcp_ank_lekha",
        sanskrit_iast: "tcp_aṅka_lekha",
        sanskrit_devanagari: "टीसीपी_अङ्क_लेख",
        meaning: "write all bytes of an [Int] array to a TCP stream, returning the byte count (TCP + aṅka 'byte/number' + lekha 'writing'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_shutdown",
        english: "tcp_shutdown",
        sanskrit_ascii: "tcp_ardh_bandh",
        sanskrit_iast: "tcp_ardha_bandha",
        sanskrit_devanagari: "टीसीपी_अर्ध_बन्ध",
        meaning: "shut down the read, write or both directions of a TCP stream (TCP + ardha 'half' + bandha 'closing'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_close",
        english: "tcp_close",
        sanskrit_ascii: "tcp_bandh",
        sanskrit_iast: "tcp_bandha",
        sanskrit_devanagari: "टीसीपी_बन्ध",
        meaning: "close and release a TCP socket handle (TCP + bandha 'closing'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_local_port",
        english: "tcp_local_port",
        sanskrit_ascii: "tcp_sthaniya_dvar",
        sanskrit_iast: "tcp_sthānīya_dvāra",
        sanskrit_devanagari: "टीसीपी_स्थानीय_द्वार",
        meaning: "local bound port of a TCP/UDP socket handle, useful after binding port 0 (TCP + sthānīya 'local' + dvāra 'port/door'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_local_addr",
        english: "tcp_local_addr",
        sanskrit_ascii: "tcp_sva_pata",
        sanskrit_iast: "tcp_sva_patā",
        sanskrit_devanagari: "टीसीपी_स्व_पता",
        meaning: "formatted local address `ip:port` or `[ipv6]:port` of a socket handle (TCP + sva 'own' + patā 'address'; ModernCoinage)",
    },
    Builtin {
        canonical: "tcp_peer_addr",
        english: "tcp_peer_addr",
        sanskrit_ascii: "tcp_para_pata",
        sanskrit_iast: "tcp_para_patā",
        sanskrit_devanagari: "टीसीपी_पर_पता",
        meaning: "formatted remote peer address of a connected TCP stream (TCP + para 'other' + patā 'address'; ModernCoinage)",
    },
    Builtin {
        canonical: "udp_bind",
        english: "udp_bind",
        sanskrit_ascii: "udp_sthapay",
        sanskrit_iast: "udp_sthāpay",
        sanskrit_devanagari: "यूडीपी_स्थापय",
        meaning: "bind a UDP socket to a local address and port, returning Result<Int, Str> (UDP + sthāpay 'establish'; ModernCoinage)",
    },
    Builtin {
        canonical: "udp_send_to",
        english: "udp_send_to",
        sanskrit_ascii: "udp_preshay",
        sanskrit_iast: "udp_preṣay",
        sanskrit_devanagari: "यूडीपी_प्रेषय",
        meaning: "send one UTF-8 datagram to a UDP host and port (UDP + preṣay 'send'; ModernCoinage)",
    },
    Builtin {
        canonical: "udp_recv_from",
        english: "udp_recv_from",
        sanskrit_ascii: "udp_praap",
        sanskrit_iast: "udp_prāp",
        sanskrit_devanagari: "यूडीपी_प्राप्",
        meaning: "receive one UTF-8 datagram as Result<(Str, Str, Int), Str> containing payload, source host and port (UDP + prāp 'obtain'; ModernCoinage)",
    },
    Builtin {
        canonical: "udp_close",
        english: "udp_close",
        sanskrit_ascii: "udp_bandh",
        sanskrit_iast: "udp_bandha",
        sanskrit_devanagari: "यूडीपी_बन्ध",
        meaning: "close and release a UDP socket handle (UDP + bandha 'closing'; ModernCoinage)",
    },
    Builtin {
        canonical: "thread_spawn",
        english: "thread_spawn",
        sanskrit_ascii: "sutra_arambh",
        sanskrit_iast: "sūtra_ārambh",
        sanskrit_devanagari: "सूत्र_आरम्भ",
        meaning: "start a worker thread running a top-level fn(Int) -> Unit|Int with one Int argument; returns a thread handle (sūtra 'thread' + ārambha 'beginning'; ModernCoinage)",
    },
    Builtin {
        canonical: "thread_join",
        english: "thread_join",
        sanskrit_ascii: "sutra_milan",
        sanskrit_iast: "sūtra_milana",
        sanskrit_devanagari: "सूत्र_मिलन",
        meaning: "wait for a thread handle to finish and return its result as Int (Unit workers return 0); each handle can be joined once (sūtra 'thread' + milana 'joining'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_new",
        english: "channel_new",
        sanskrit_ascii: "vahini_nava",
        sanskrit_iast: "vāhinī_nava",
        sanskrit_devanagari: "वाहिनी_नव",
        meaning: "create a bounded queue for Int messages with capacity 1..1000000; returns a channel handle (vāhinī 'channel/conduit' + nava 'new'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_send",
        english: "channel_send",
        sanskrit_ascii: "vahini_presh",
        sanskrit_iast: "vāhinī_preṣ",
        sanskrit_devanagari: "वाहिनी_प्रेष्",
        meaning: "send an Int through a channel, blocking while full; fails on a closed channel (vāhinī + preṣ 'send'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_try_send",
        english: "channel_try_send",
        sanskrit_ascii: "vahini_prayatna_presh",
        sanskrit_iast: "vāhinī_prayatna_preṣ",
        sanskrit_devanagari: "वाहिनी_प्रयत्न_प्रेष्",
        meaning: "try to send an Int without blocking; returns false when full and fails on a closed channel (vāhinī + prayatna 'attempt' + preṣ 'send'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_recv",
        english: "channel_recv",
        sanskrit_ascii: "vahini_grah",
        sanskrit_iast: "vāhinī_grah",
        sanskrit_devanagari: "वाहिनी_ग्रह्",
        meaning: "receive an Int from a channel, blocking until a value arrives or the channel closes; returns Option<Int> (None when closed and empty) (vāhinī + grah 'take'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_try_recv",
        english: "channel_try_recv",
        sanskrit_ascii: "vahini_prayatna_grah",
        sanskrit_iast: "vāhinī_prayatna_grah",
        sanskrit_devanagari: "वाहिनी_प्रयत्न_ग्रह्",
        meaning: "try to receive an Int without blocking; returns Option<Int>, None when empty or closed (vāhinī + prayatna 'attempt' + grah 'take'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_close",
        english: "channel_close",
        sanskrit_ascii: "vahini_bandh",
        sanskrit_iast: "vāhinī_bandh",
        sanskrit_devanagari: "वाहिनी_बन्ध्",
        meaning: "close a channel and wake blocked senders/receivers; idempotent, and buffered values remain readable (vāhinī + bandh 'close'; ModernCoinage)",
    },
    Builtin {
        canonical: "channel_is_closed",
        english: "channel_is_closed",
        sanskrit_ascii: "vahini_baddha",
        sanskrit_iast: "vāhinī_baddha",
        sanskrit_devanagari: "वाहिनी_बद्ध",
        meaning: "return true if a channel has been closed (vāhinī + baddha 'closed'; ModernCoinage)",
    },
    Builtin {
        canonical: "mutex_new",
        english: "mutex_new",
        sanskrit_ascii: "argala_nava",
        sanskrit_iast: "argala_nava",
        sanskrit_devanagari: "अर्गल_नव",
        meaning: "create a non-reentrant mutual-exclusion lock; returns a mutex handle (argala 'bolt/lock' + nava 'new'; ModernCoinage)",
    },
    Builtin {
        canonical: "mutex_lock",
        english: "mutex_lock",
        sanskrit_ascii: "argala_grah",
        sanskrit_iast: "argala_grah",
        sanskrit_devanagari: "अर्गल_ग्रह्",
        meaning: "lock a mutex, blocking until it is available; locking it twice on the same thread is a runtime error (argala 'lock' + grah 'take'; ModernCoinage)",
    },
    Builtin {
        canonical: "mutex_try_lock",
        english: "mutex_try_lock",
        sanskrit_ascii: "argala_prayatna_grah",
        sanskrit_iast: "argala_prayatna_grah",
        sanskrit_devanagari: "अर्गल_प्रयत्न_ग्रह्",
        meaning: "try to lock a mutex without blocking; returns true on success (argala + prayatna 'attempt' + grah 'take'; ModernCoinage)",
    },
    Builtin {
        canonical: "mutex_unlock",
        english: "mutex_unlock",
        sanskrit_ascii: "argala_mukt",
        sanskrit_iast: "argala_mukta",
        sanskrit_devanagari: "अर्गल_मुक्त",
        meaning: "unlock a mutex owned by the current thread; unlocking an unowned mutex is a runtime error (argala 'lock' + mukta 'released'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_new",
        english: "atomic_new",
        sanskrit_ascii: "anu_nirman",
        sanskrit_iast: "aṇu_nirmāṇ",
        sanskrit_devanagari: "अणु_निर्माण",
        meaning: "create a sequentially consistent 64-bit atomic Int with an initial value; returns a handle (aṇu 'atom' + nirmāṇa 'creation'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_load",
        english: "atomic_load",
        sanskrit_ascii: "anu_path",
        sanskrit_iast: "aṇu_paṭh",
        sanskrit_devanagari: "अणु_पठ्",
        meaning: "atomically read an atomic Int (aṇu 'atom' + paṭh 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_store",
        english: "atomic_store",
        sanskrit_ascii: "anu_sthap",
        sanskrit_iast: "aṇu_sthāp",
        sanskrit_devanagari: "अणु_स्थाप्",
        meaning: "atomically replace an atomic Int and return Unit (aṇu + sthāp 'place'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_add",
        english: "atomic_add",
        sanskrit_ascii: "anu_vardh",
        sanskrit_iast: "aṇu_vardh",
        sanskrit_devanagari: "अणु_वर्ध्",
        meaning: "atomically add a delta to an atomic Int and return the previous value (aṇu + vardh 'increase'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_sub",
        english: "atomic_sub",
        sanskrit_ascii: "anu_hras",
        sanskrit_iast: "aṇu_hras",
        sanskrit_devanagari: "अणु_ह्रस्",
        meaning: "atomically subtract a delta from an atomic Int and return the previous value (aṇu + hras 'decrease'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_exchange",
        english: "atomic_exchange",
        sanskrit_ascii: "anu_parivart",
        sanskrit_iast: "aṇu_parivart",
        sanskrit_devanagari: "अणु_परिवर्त्",
        meaning: "atomically replace an atomic Int and return its previous value (aṇu + parivart 'exchange'; ModernCoinage)",
    },
    Builtin {
        canonical: "atomic_compare_exchange",
        english: "atomic_compare_exchange",
        sanskrit_ascii: "anu_tulya_parivart",
        sanskrit_iast: "aṇu_tulya_parivart",
        sanskrit_devanagari: "अणु_तुल्य_परिवर्त्",
        meaning: "atomically compare an atomic Int with expected and, if equal, store desired; returns true on success (aṇu + tulya 'equal' + parivart 'exchange'; ModernCoinage)",
    },
    Builtin {
        canonical: "task_cancel",
        english: "task_cancel",
        sanskrit_ascii: "karya_nirodh",
        sanskrit_iast: "kārya_nirodha",
        sanskrit_devanagari: "कार्य_निरोध",
        meaning: "mark an async task handle for cooperative cancellation and return true; the task must check task_is_cancelled at safe points (kārya 'task' + nirodha 'restraint/stopping'; ModernCoinage)",
    },
    Builtin {
        canonical: "task_is_cancelled",
        english: "task_is_cancelled",
        sanskrit_ascii: "karya_nirodhit",
        sanskrit_iast: "kārya_nirodhita",
        sanskrit_devanagari: "कार्य_निरोधित",
        meaning: "return true when the current async task has been marked by task_cancel; false outside a task (kārya 'task' + nirodhita 'stopped'; ModernCoinage)",
    },
    Builtin {
        canonical: "task_await_timeout",
        english: "task_await_timeout",
        sanskrit_ascii: "karya_pratiksha_avadhi",
        sanskrit_iast: "kārya_pratīkṣā_avadhi",
        sanskrit_devanagari: "कार्य_प्रतीक्षा_अवधि",
        meaning: "wait up to a non-negative number of milliseconds (or -1 forever) for a task handle; returns Option<Int>, consuming the handle on success and leaving it joinable on timeout (kārya 'task' + pratīkṣā 'waiting' + avadhi 'limit'; ModernCoinage)",
    },
    Builtin {
        canonical: "task_try_await",
        english: "task_try_await",
        sanskrit_ascii: "karya_prayatna_pratiksha",
        sanskrit_iast: "kārya_prayatna_pratīkṣā",
        sanskrit_devanagari: "कार्य_प्रयत्न_प्रतीक्षा",
        meaning: "try to consume a finished task handle without blocking; returns Option<Int>, None when the task is still running (kārya 'task' + prayatna 'attempt' + pratīkṣā 'waiting'; ModernCoinage)",
    },
    Builtin {
        canonical: "term_is_tty",
        english: "term_is_tty",
        sanskrit_ascii: "tty_asti",
        sanskrit_iast: "tty_asti",
        sanskrit_devanagari: "टीटीवाई_अस्ति",
        meaning: "return true when standard input and standard output are both interactive terminals (technical tty + asti 'is'; ModernCoinage)",
    },
    Builtin {
        canonical: "term_enter_raw",
        english: "term_enter_raw",
        sanskrit_ascii: "tty_raw_pravesh",
        sanskrit_iast: "tty_raw_praveśa",
        sanskrit_devanagari: "टीटीवाई_रॉ_प्रवेश",
        meaning: "put the terminal into raw, no-echo mode for a TUI; returns false without changing anything when not attached to a tty (technical tty + raw + praveśa 'entering'; ModernCoinage)",
    },
    Builtin {
        canonical: "term_leave_raw",
        english: "term_leave_raw",
        sanskrit_ascii: "tty_raw_nirgam",
        sanskrit_iast: "tty_raw_nirgama",
        sanskrit_devanagari: "टीटीवाई_रॉ_निर्गम",
        meaning: "restore the terminal settings saved by term_enter_raw; idempotent (technical tty + raw + nirgama 'exit'; ModernCoinage)",
    },
    Builtin {
        canonical: "term_size",
        english: "term_size",
        sanskrit_ascii: "tty_maap",
        sanskrit_iast: "tty_māp",
        sanskrit_devanagari: "टीटीवाई_माप",
        meaning: "return terminal size as the tuple (columns, rows), using ioctl when attached to a tty and COLUMNS/LINES or 80x24 as fallback (tty + māp 'measure'; ModernCoinage)",
    },
    Builtin {
        canonical: "term_read_byte",
        english: "term_read_byte",
        sanskrit_ascii: "tty_ank_path",
        sanskrit_iast: "tty_aṅka_paṭh",
        sanskrit_devanagari: "टीटीवाई_अङ्क_पठ्",
        meaning: "read one byte from standard input as Option<Int>, waiting up to timeout_ms milliseconds; timeout -1 waits indefinitely and 0 polls immediately (tty + aṅka 'byte' + paṭh 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "term_write",
        english: "term_write",
        sanskrit_ascii: "tty_lekha",
        sanskrit_iast: "tty_lekha",
        sanskrit_devanagari: "टीटीवाई_लेख",
        meaning: "write a string to standard output without adding newline formatting and flush immediately, for ANSI/TUI frames (tty + lekha 'writing'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_platform",
        english: "gui_platform",
        sanskrit_ascii: "gui_manch",
        sanskrit_iast: "gui_mañca",
        sanskrit_devanagari: "गुई_मञ्च",
        meaning: "return the active GUI backend name: x11, win32, android, ios or headless (gui + mañca 'stage/platform'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_window_create",
        english: "gui_window_create",
        sanskrit_ascii: "gui_gavaksha_rachna",
        sanskrit_iast: "gui_gavākṣa_racanā",
        sanskrit_devanagari: "गुई_गवाक्ष_रचना",
        meaning: "create a GUI window with a title and client size in pixels; returns Result<Int, Str> with a window handle (gui + gavākṣa 'window' + racanā 'creating'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_window_destroy",
        english: "gui_window_destroy",
        sanskrit_ascii: "gui_gavaksha_nash",
        sanskrit_iast: "gui_gavākṣa_nāśa",
        sanskrit_devanagari: "गुई_गवाक्ष_नाश",
        meaning: "close and release a GUI window handle; destroying an unknown handle is a no-op (gui + gavākṣa 'window' + nāśa 'destroying'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_window_set_title",
        english: "gui_window_set_title",
        sanskrit_ascii: "gui_gavaksha_shirshak",
        sanskrit_iast: "gui_gavākṣa_śīrṣaka",
        sanskrit_devanagari: "गुई_गवाक्ष_शीर्षक",
        meaning: "set the window title; returns true when the window handle exists (gui + gavākṣa 'window' + śīrṣaka 'title'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_window_resize",
        english: "gui_window_resize",
        sanskrit_ascii: "gui_gavaksha_maap_parivart",
        sanskrit_iast: "gui_gavākṣa_māpa_parivarta",
        sanskrit_devanagari: "गुई_गवाक्ष_माप_परिवर्त",
        meaning: "request a new client size for a window and reset its presentation framebuffer; returns Result<Bool, Str> with Ok(true) on success (gui + gavākṣa 'window' + māpa 'measure' + parivarta 'change'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_window_size",
        english: "gui_window_size",
        sanskrit_ascii: "gui_gavaksha_maap",
        sanskrit_iast: "gui_gavākṣa_māpa",
        sanskrit_devanagari: "गुई_गवाक्ष_माप",
        meaning: "return the current client size as the tuple (width, height), or (0, 0) for an unknown handle (gui + gavākṣa 'window' + māpa 'measure'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_window_scale",
        english: "gui_window_scale",
        sanskrit_ascii: "gui_gavaksha_gunak",
        sanskrit_iast: "gui_gavākṣa_guṇaka",
        sanskrit_devanagari: "गुई_गवाक्ष_गुणक",
        meaning: "return the window's pixel-density scale (1.0 at 96 DPI, or 0.0 for an unknown handle) as Float (gui + gavākṣa 'window' + guṇaka 'multiplier'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_present",
        english: "gui_present",
        sanskrit_ascii: "gui_chitra_pradarsh",
        sanskrit_iast: "gui_citra_pradarśa",
        sanskrit_devanagari: "गुई_चित्र_प्रदर्श",
        meaning: "present an [Int] array of packed 0xRRGGBBAA pixels whose length matches the window size; returns Result<Bool, Str> with Ok(true) on success (gui + citra 'image' + pradarśa 'showing'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_request_redraw",
        english: "gui_request_redraw",
        sanskrit_ascii: "gui_punar_lekhan",
        sanskrit_iast: "gui_punar_lekhan",
        sanskrit_devanagari: "गुई_पुनर्_लेखन",
        meaning: "enqueue a redraw event for a window and return true when the handle exists (gui + punar 'again' + lekhan 'drawing'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_poll_event",
        english: "gui_poll_event",
        sanskrit_ascii: "gui_ghatana_grah",
        sanskrit_iast: "gui_ghaṭanā_graha",
        sanskrit_devanagari: "गुई_घटना_ग्रह",
        meaning: "wait up to timeout_ms (-1 forever, 0 polls) and return the event tuple (kind, a, b, c, d); kind 0 means timeout (gui + ghaṭanā 'event' + graha 'taking'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_clipboard_get",
        english: "gui_clipboard_get",
        sanskrit_ascii: "gui_phalak_path",
        sanskrit_iast: "gui_phalaka_paṭha",
        sanskrit_devanagari: "गुई_फलक_पठ",
        meaning: "read clipboard text for a window, returning an empty string when unavailable or empty (gui + phalaka 'board' + paṭha 'read'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_clipboard_set",
        english: "gui_clipboard_set",
        sanskrit_ascii: "gui_phalak_lekha",
        sanskrit_iast: "gui_phalaka_lekha",
        sanskrit_devanagari: "गुई_फलक_लेख",
        meaning: "set clipboard text for a window and return true when the handle exists and the backend accepted it (gui + phalaka 'board' + lekha 'write'; ModernCoinage)",
    },
    Builtin {
        canonical: "gui_inject_event",
        english: "gui_inject_event",
        sanskrit_ascii: "gui_ghatana_khip",
        sanskrit_iast: "gui_ghaṭanā_kṣipa",
        sanskrit_devanagari: "गुई_घटना_क्षिप",
        meaning: "enqueue a synthetic event (kind 1..=14 plus four payload ints) on a window for headless tests; returns false for an unknown handle or invalid kind (gui + ghaṭanā 'event' + kṣipa 'throw'; ModernCoinage)",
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

/// Built-in receiver kinds that support method-call sugar. Iterator methods
/// are handled separately by `iterator_method`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MethodKind {
    Str,
    Array,
    Map,
}

/// Resolve `receiver.method(...)` to an ordinary builtin. English shorthand
/// methods (`m.get`, `s.bytes`, `m.entries`, ...) map to their canonical
/// builtins, and existing Sanskrit/IAST/Devanagari builtin aliases also work as
/// method names. Returns `None` when the method is not built in for that
/// receiver, so iterator or trait dispatch can handle it.
pub fn method_builtin(kind: MethodKind, name: &str) -> Option<&'static str> {
    let shorthand = match (kind, name) {
        (MethodKind::Map, "get" | "praap" | "prāp" | "प्राप्") => Some("map_get"),
        (MethodKind::Map, "set" | "nikshep" | "nikṣep" | "निक्षेप") => {
            Some("map_set")
        }
        (MethodKind::Map, "has" | "asti" | "अस्ति") => Some("map_has"),
        (MethodKind::Map, "remove" | "apanay" | "अपनय") => Some("map_remove"),
        (MethodKind::Map, "keys" | "kunjikah" | "kuñjikāḥ" | "कुञ्जिकाः") => {
            Some("map_keys")
        }
        (MethodKind::Map, "values" | "mulya" | "mūlya" | "मूल्य") => Some("map_values"),
        (MethodKind::Map, "entries" | "yugm" | "युग्म") => Some("map_entries"),
        (MethodKind::Map, "clear" | "rikt" | "रिक्त") => Some("map_clear"),
        (MethodKind::Str, "bytes") => Some("str_to_bytes"),
        _ => None,
    };
    let canon = shorthand.or_else(|| canonical(name))?;
    let allowed = match kind {
        MethodKind::Str => matches!(
            canon,
            "len"
                | "split"
                | "trim"
                | "trim_start"
                | "trim_end"
                | "repeat"
                | "contains"
                | "replace"
                | "index_of"
                | "starts_with"
                | "ends_with"
                | "to_upper"
                | "to_lower"
                | "lines"
                | "pad_start"
                | "pad_end"
                | "is_ascii"
                | "str_to_bytes"
                | "chars"
                | "char_len"
                | "byte_len"
                | "substr"
        ),
        MethodKind::Array => matches!(canon, "len" | "contains" | "index_of" | "join"),
        MethodKind::Map => matches!(
            canon,
            "len"
                | "map_get"
                | "map_set"
                | "map_has"
                | "map_remove"
                | "map_keys"
                | "map_values"
                | "map_entries"
                | "map_clear"
        ),
    };
    allowed.then_some(canon)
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
        assert_eq!(canonical("sutra_arambh"), Some("thread_spawn"));
        assert_eq!(canonical("sūtra_ārambh"), Some("thread_spawn"));
        assert_eq!(canonical("सूत्र_मिलन"), Some("thread_join"));
        assert_eq!(canonical("aṇu_paṭh"), Some("atomic_load"));
        assert_eq!(canonical("अर्गल_ग्रह्"), Some("mutex_lock"));
        assert_eq!(canonical("task_cancel"), Some("task_cancel"));
        assert_eq!(canonical("karya_nirodh"), Some("task_cancel"));
        assert_eq!(canonical("kārya_nirodha"), Some("task_cancel"));
        assert_eq!(canonical("task_is_cancelled"), Some("task_is_cancelled"));
        assert_eq!(canonical("karya_nirodhit"), Some("task_is_cancelled"));
        assert_eq!(canonical("task_await_timeout"), Some("task_await_timeout"));
        assert_eq!(
            canonical("karya_pratiksha_avadhi"),
            Some("task_await_timeout")
        );
        assert_eq!(canonical("task_try_await"), Some("task_try_await"));
        assert_eq!(
            canonical("karya_prayatna_pratiksha"),
            Some("task_try_await")
        );
        assert_eq!(canonical("tty_asti"), Some("term_is_tty"));
        assert_eq!(canonical("टीटीवाई_अस्ति"), Some("term_is_tty"));
        assert_eq!(canonical("tty_raw_pravesh"), Some("term_enter_raw"));
        assert_eq!(canonical("tty_raw_praveśa"), Some("term_enter_raw"));
        assert_eq!(canonical("tty_raw_nirgam"), Some("term_leave_raw"));
        assert_eq!(canonical("tty_raw_nirgama"), Some("term_leave_raw"));
        assert_eq!(canonical("tty_maap"), Some("term_size"));
        assert_eq!(canonical("tty_māp"), Some("term_size"));
        assert_eq!(canonical("tty_ank_path"), Some("term_read_byte"));
        assert_eq!(canonical("tty_aṅka_paṭh"), Some("term_read_byte"));
        assert_eq!(canonical("tty_lekha"), Some("term_write"));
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
        assert_eq!(canonical("map_entries"), Some("map_entries"));
        assert_eq!(canonical("kosh_yugm"), Some("map_entries"));
        assert_eq!(canonical("kośa_yugma"), Some("map_entries"));
        assert_eq!(canonical("chars"), Some("chars"));
        assert_eq!(canonical("varna_suchi"), Some("chars"));
        assert_eq!(canonical("varṇa_sūcī"), Some("chars"));
        assert_eq!(canonical("char_len"), Some("char_len"));
        assert_eq!(canonical("varna_sankhya"), Some("char_len"));
        assert_eq!(canonical("byte_len"), Some("byte_len"));
        assert_eq!(canonical("akshara_ank_maap"), Some("byte_len"));
        assert_eq!(canonical("substr"), Some("substr"));
        assert_eq!(canonical("vakya_ansha"), Some("substr"));
        assert_eq!(canonical("vākya_aṃśa"), Some("substr"));
        assert_eq!(method_builtin(MethodKind::Str, "shodhay"), Some("trim"));
        assert_eq!(
            method_builtin(MethodKind::Str, "varna_suchi"),
            Some("chars")
        );
        assert_eq!(
            method_builtin(MethodKind::Str, "bytes"),
            Some("str_to_bytes")
        );
        assert_eq!(method_builtin(MethodKind::Array, "sanyojay"), Some("join"));
        assert_eq!(method_builtin(MethodKind::Map, "nikshep"), Some("map_set"));
        assert_eq!(method_builtin(MethodKind::Map, "praap"), Some("map_get"));
        assert_eq!(method_builtin(MethodKind::Map, "asti"), Some("map_has"));
        assert_eq!(
            method_builtin(MethodKind::Map, "apanay"),
            Some("map_remove")
        );
        assert_eq!(
            method_builtin(MethodKind::Map, "kunjikah"),
            Some("map_keys")
        );
        assert_eq!(method_builtin(MethodKind::Map, "mulya"), Some("map_values"));
        assert_eq!(method_builtin(MethodKind::Map, "yugm"), Some("map_entries"));
        assert_eq!(method_builtin(MethodKind::Map, "rikt"), Some("map_clear"));
        assert_eq!(method_builtin(MethodKind::Map, "maap"), Some("len"));
        assert_eq!(method_builtin(MethodKind::Str, "iter"), None);
        assert_eq!(method_builtin(MethodKind::Array, "substr"), None);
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
