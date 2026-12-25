# RAM

**Sanskrit within, speed without.**

> **Warning: beta software.** RAM is an early beta. It is fine for small programs, experiments and learning, but the language, syntax, builtins and generated C can still change without notice. There are real gaps too (no memory management, no error/result type, no GUI yet). Please don't use it for anything important.

RAM is an independent, general-purpose programming language written in Rust. Its keywords come from Sanskrit, and the default style is plain Romanized Sanskrit (`kriya`, `yadi`, `phala`). English keywords (`fn`, `if`, `return`) are just as valid. IAST spellings (`kriyā`) and Devanagari (`क्रिया`) work too. All of them are resolved in the lexer, so `kriya`, `fn` and `क्रिया` compile to the same thing.

There is a tree-walking interpreter for quick runs and a C backend that emits C11 and builds a native binary with clang or gcc. The compiler has no external crates.

## Status

Version **0.25.0**. It is usable for real console programs now: arguments, stdin (including reading all of it), input validation, file read/write/append/remove and line-by-line reading/writing, environment variables, string functions, ASCII case conversion, string repetition and iteration, formatting, math helpers, array sorting/reversing/searching, labelled loops, structs, enums with pattern matching, and imports all work in both the interpreter and native builds.

It is not finished. Memory is never freed, there is no error/result type, and there is no GUI or terminal UI layer yet. See [Not done yet](#not-done-yet) for the full list.

0.25.0 is a data-structure upgrade. Nested arrays like `[[Int]]` and `[[[Str]]]` now work in native builds as well as the interpreter (literals, indexing, assignment, slicing, `push`/`pop`, `for`, `reverse`, function parameters/returns, struct fields and printing). Equality got deeper too: arrays compare structurally and element by element, structs compare field by field (including nested structs, enums and arrays), and enums keep their existing `==`/`!=`. `contains` and `index_of` now search arrays of any element type, including struct arrays, enum arrays and nested arrays, using the same equality. 0.24.0 added enum arrays to native builds, 0.23.0 added literal payload patterns and enum equality, 0.22.0 added pattern guards and or-patterns, 0.21.0 made `match` check its arms up front, and 0.20.0 was a speed pass for the interpreter.

## Quick start

```sh
cd MyProjects/ram
cargo build --release

./target/release/ram run examples/fib.ram
./target/release/ram run examples/io.ram
./target/release/ram run examples/modules.ram

# compile to a native binary
./target/release/ram build examples/fib.ram -o fib
./fib

# see the generated C, or just type-check
./target/release/ram emit-c examples/tour.ram
./target/release/ram check examples/tour.ram

cargo test
```

A small program in Romanized Sanskrit:

```ram
kriya fib(n: purnanka) -> purnanka {
    yadi n < 2 { phala n }
    phala fib(n - 1) + fib(n - 2)
}

cara i = 0
yavat i < 10 {
    likh_pankti(fib(i))
    i += 1
}
```

And the same thing in English:

```ram
fn fib(n: Int) -> Int {
    if n < 2 { return n; }
    return fib(n - 1) + fib(n - 2);
}

let mut i = 0;
while i < 10 {
    println(fib(i));
    i += 1;
}
```

`examples/` has more: arrays, nested arrays, structs, enums, literal patterns, enum arrays, equality and search, slices, string builtins, text helpers, string iteration, formatting, I/O, input validation, line files, environment variables, labelled loops, modules, and a pure-English version of each. IAST and Devanagari examples are there as well (`examples/devanagari.ram`, plus IAST tests in `tests/cli.rs`).

## What works

**Types and variables.** `Int` (64-bit), `Float`, `Bool`, `Str` (immutable UTF-8), `Unit`, structs, enums, and typed arrays `[T]` where `T` is any type, including another array. Bindings are immutable by default (`dhruva` / `let`); use `cara` / `let mut` for mutable ones. Type annotations on bindings are optional and inferred.

**Operators and control flow.** `+ - * / %`, unary `-`, `!`, comparisons, `&&` and `||` with short-circuiting, and `= += -= *= /= %=`. `if`/`yadi` and `else`/`anyatha` can be statements or expressions. Loops are `while`/`yavat`, `for x in a..b`, `for x in xs`, and `for ch in s` over a string, with `break`/`viram` and `continue`/`punah`. A `while` or `for` loop can be labelled by putting `name:` in front of it, and then `break name` or `continue name` targets that outer loop. Labels are plain identifiers, and a jump to a label that is not an enclosing loop is an error.

**Functions.** `fn`/`kriya`, recursion, tail-expression returns, and top-level definitions that can be called before they appear in the file. Parameters are typed, which is required by the native backend.

**Arrays.** Literals, bounds-checked indexing, element and compound assignment, `len`, `push` (`yojay`), `pop` (`apanay`), and `for` over arrays. Arrays are reference values: passing one around shares the same storage, and nested arrays hold references to their inner arrays. Slicing (`a[start..end]`), `sort` (`kramay`) and `reverse` (`viparyay`) return new outer arrays and leave the original alone. `sort` works on `[Int]`, `[Float]` and `[Str]` (ascending; floats put NaN at the end; strings sort by UTF-8 bytes, which matches code-point order); `reverse` works on any array type. `==` and `!=` compare arrays structurally, element by element, so `[1, 2] == [1, 2]` is true and nested arrays compare all the way down; ordering comparisons are not defined for arrays. `contains` and `index_of` work on any array (scalar, enum, struct or nested), returning the first equal element's index or `-1`; equality follows the same rules (`NaN` never equals anything, `-0.0` equals `0.0`). An empty literal needs a type, e.g. `cara xs: [purnanka] = []` or `cara grid: [[purnanka]] = []`.

**Strings.** Concatenation with `+`, lexicographic comparison, `len` counting Unicode code points, indexing `s[i]` and slicing `s[start..end]` by code point. Builtin functions: `split`, `join`, `trim`, `trim_start`, `trim_end`, `repeat`, `contains`, `replace`, `index_of`, `starts_with`, `ends_with`, and `fmt` for templates. `starts_with`/`ends_with` handle Unicode text by exact code points; empty prefixes/suffixes are always true. `for ch in s` walks a string one code point at a time, binding `ch` to a one-character `Str`; `break` and `continue` work as usual. `to_upper` and `to_lower` change ASCII `a-z`/`A-Z` and leave every other character alone.

**Structs.** `struct`/`rachana` with typed fields, struct literals, nested reads and writes (`a.b.c = v`), struct parameters and returns, and `[Struct]` arrays. Structs are value types. A struct field can be an array (including nested arrays). Two structs of the same type can be compared with `==` and `!=`, which compares every field recursively; ordering comparisons are not defined for structs. Empty structs, `Unit` fields, and recursive by-value structs are rejected.

**Enums and pattern matching.** `enum`/`varga` declares a sum type with unit variants or variants that carry `Int`, `Float`, `Bool` or `Str` payloads. Build values with `Shape.Circle(2.5)` or `Shape.Point`, and inspect them with `match`/`milana`:

```ram
varga akriti {
    bindu
    vritta(dashamsha)
    ayata(dashamsha, dashamsha)
}

kriya kshetraphala(a: akriti) -> dashamsha {
    phala milana a {
        bindu => 0.0
        vritta(0.0) => 0.0
        vritta(r) => 3.14 * r * r
        ayata(w, h) => w * h
    }
}
```

Patterns can be unqualified (`vritta(r)`) or qualified (`akriti.vritta(r)`), and `_` is a wildcard; inside a payload list, `_` ignores that field (`ayata(w, _)`). A payload field can also be a literal: `vritta(0.0)`, `shabda("ok")`, `satya`, or a negative number. Literals and bindings can be mixed (`ayata(0, h)`), and literals must match the variant field's type. A pattern can be an or-pattern: `bindu | vritta(_) => ...` lists alternatives in one arm, and alternatives can use different literals for the same variant (`shabda("ok") | shabda("yes")`). Or-pattern alternatives cannot bind names yet, so use `_` for payload fields there; `_` cannot be mixed with `|`. A guard adds a condition after the pattern: `vritta(r) if r > 0.0 => ...`. Guards can use the pattern bindings and must evaluate to `Bool`. Arms are checked in order, the first arm whose pattern matches and whose guard is true wins, and a failed guard falls through to later arms. Match is an expression, so it works in a `return` or a binding; arms can be blocks, and all arms must have the same type. A `match` must cover every variant of the enum, either by listing them all or by ending with `_`. Guarded arms and patterns with literal payloads do not count toward coverage, since a guard can fail and a literal only matches one value; add a binding or `_` arm for the variant. Duplicate variants, arms after an unguarded `_`, and or-pattern alternatives that are duplicated or already covered are rejected as unreachable. Pattern bindings are immutable and local to their arm. Enum values are value types, can be stored in struct fields, and print as `akriti.vritta(2.5)`. Two values of the same enum type can be compared with `==` and `!=`: the variant and all payload fields have to match. Ordering comparisons (`<`, `>`) are not defined for enums. Arrays of enums work in both modes (`[akriti]`): literals, indexing, assignment, `push`/`pop`, `for`, printing, `reverse`, function parameters/returns and struct fields are all supported, and `contains`/`index_of` use enum equality to find elements. `sort` still only handles `[Int]`, `[Float]` and `[Str]`.

**I/O and conversions.** `args()` returns the command-line arguments as `[Str]`. `read_line()` reads a line from stdin without the newline (empty string at EOF). `read_all()` reads everything left on stdin until end of input (empty string if nothing is left). `read_file`, `write_file`, `append_file`, `remove_file` and `file_exists` cover whole-file text work (append creates the file if needed). `read_lines` reads a UTF-8 file into a `[Str]` of lines; a trailing newline does not add an extra empty line, and CRLF line endings are stripped. `write_lines` writes a `[Str]` of lines back out, adding a newline after each one and replacing the file (an empty array gives an empty file). `env(name)` returns an environment variable's value or `""` if it is unset, and `env_exists(name)` says whether it is set at all (so you can tell unset from empty). `to_str`, `to_int` and `to_float` convert between scalars and strings. `is_int` and `is_float` check whether a string would convert without stopping the program, so input can be checked before calling `to_int`/`to_float`. `exit(code)` ends the program with a status code. File and parse failures are runtime errors.

**Math helpers.** Alongside `abs` and `sqrt`: `floor`, `ceil` and `round` take a `Float` and return an `Int` (`round` sends halves away from zero); `min` and `max` take two `Int`/`Float` values, keep `Int` when both are `Int`, and otherwise return `Float`.

**Modules.** `import "path.ram"` (or `agama`) at the top level. Paths are relative to the importing file. A file is spliced in at the import site, included once per program, and cycles are reported with the file chain.

**Formatting.** `fmt("{} is {}", name, value)` replaces `{}` in order. `{0}` picks an argument by index, and `{{` / `}}` give literal braces. Arguments can be `Int`, `Float`, `Bool` or `Str`; every argument has to be used.

### Builtins

| English | Romanized Sanskrit | Devanagari | Notes |
|---|---|---|---|
| `print` / `println` | `likh` / `likh_pankti` | लिख् / लिख्_पङ्क्ति | print values, with or without a newline |
| `len` | `maap` | माप | code points in a string, or array length |
| `abs` / `sqrt` | `shuddha` / `vargamula` | शुद्ध / वर्गमूल | integer/float absolute value, square root |
| `push` / `pop` | `yojay` / `apanay` | योजय / अपनय | append to / remove last from a mutable array variable |
| `args` | `yukti` | युक्ति | command-line arguments (`[Str]`, program name excluded) |
| `read_line` | `patha_pankti` | पठ_पङ्क्ति | one line from stdin, or `""` at EOF |
| `read_all` | `patha_sarvam` | पठ_सर्वम् | all remaining stdin until end of input |
| `is_int` / `is_float` | `purnanka_asti` / `dashamsha_asti` | पूर्णाङ्क_अस्ति / दशांश_अस्ति | would `to_int` / `to_float` succeed on this string? |
| `read_file` / `write_file` | `patha_patra` / `likh_patra` | पठ_पत्र / लिख्_पत्र | whole-file UTF-8 read / replace |
| `read_lines` | `patha_panktayah` | पठ_पङ्क्तयः | read a UTF-8 file as `[Str]` lines (CRLF stripped, trailing newline ignored) |
| `write_lines` | `likh_panktayah` | लिख्_पङ्क्तयः | write `[Str]` lines to a file, each followed by a newline |
| `to_upper` / `to_lower` | `maha_akshara` / `laghu_akshara` | महा_अक्षर / लघु_अक्षर | ASCII-only uppercase / lowercase (other characters unchanged) |
| `env` / `env_exists` | `paryavarana` / `paryavarana_asti` | पर्यावरण / पर्यावरण_अस्ति | environment variable value (or `""`) / whether it is set |
| `to_str` / `to_int` / `to_float` | `vakya_kuru` / `purnanka_kuru` / `dashamsha_kuru` | वाक्य_कुरु / पूर्णाङ्क_कुरु / दशांश_कुरु | scalar conversions |
| `exit` | `nirgama` | निर्गम | exit with an integer status |
| `split` | `vibhaj` | विभज् | separator, or `""` for one item per code point |
| `join` | `sanyojay` | संयोजय | join `[Str]` with a separator |
| `trim` | `shodhay` | शोधय | strip leading/trailing ASCII whitespace |
| `trim_start` / `trim_end` | `adi_shodhay` / `anta_shodhay` | आदि_शोधय / अन्त_शोधय | strip leading / trailing ASCII whitespace |
| `repeat` | `punaravritti` | पुनरावृत्ति | repeat a string `n` times (`n >= 0`) |
| `contains` | `antargata` | अन्तर्गत | substring test, or element-in-array test |
| `replace` | `parivartay` | परिवर्तय | replace all occurrences |
| `index_of` | `suchi` | सूची | code-point index of a substring, or array index of an element; `-1` if absent |
| `fmt` | `samskara` | संस्कार | template formatting |
| `starts_with` / `ends_with` | `purvapada` / `uttarapada` | पूर्वपद / उत्तरपद | prefix / suffix test on a string |
| `file_exists` | `patra_asti` | पत्र_अस्ति | true if the path opens as a file |
| `append_file` / `remove_file` | `sanyojay_patra` / `apanay_patra` | संयोजय_पत्र / अपनय_पत्र | append text to a file / delete a file |
| `floor` / `ceil` / `round` | `bhumi` / `vitana` / `vritta` | भूमि / वितान / वृत्त | `Float` to `Int` rounding (centre: nearest, halves away from zero) |
| `min` / `max` | `nyunatama` / `adhikatama` | न्यूनतम / अधिकतम | smaller / larger of two numbers; mixed `Int`/`Float` gives `Float` |
| `sort` | `kramay` | क्रमय | new ascending-sorted copy of an `[Int]`, `[Float]` or `[Str]` array |
| `reverse` | `viparyay` | विपर्यय | new array with the elements in reverse order |

IAST forms from `src/builtins.rs` are accepted as well. Matching is by exact code points; there is no Unicode normalization yet. User-defined functions can shadow builtins.

### Keywords

| English | Romanized Sanskrit | Devanagari |
|---|---|---|
| `fn` / `struct` / `import` | `kriya` / `rachana` / `agama` | क्रिया / रचना / आगम |
| `enum` / `match` | `varga` / `milana` | वर्ग / मिलन |
| `let` / `let mut` | `dhruva` / `cara` | ध्रुव / चर |
| `if` / `else` | `yadi` / `anyatha` | यदि / अन्यथा |
| `while` / `for` / `in` | `yavat` / `prati` / `madhye` | यावत् / प्रति / मध्ये |
| `return` / `break` / `continue` | `phala` / `viram` / `punah` | फल / विरम् / पुनः |
| `true` / `false` | `satya` / `asatya` | सत्य / असत्य |
| `Int` / `Float` / `Bool` / `Str` / `Unit` | `purnanka` / `dashamsha` / `tarka` / `vakya` / `shunya` | पूर्णाङ्क / दशांश / तर्क / वाक्य / शून्य |

`src/lexicon.rs` carries the full table with glosses and a tier for each word (Classical, ModernExtension, or ModernCoinage). Some words are old words given a new technical meaning (`kriya` for function, `rachana` for struct, `varga` for enum, `milana` for pattern matching); `purnanka` and `dashamsha` are modern formations. They are labelled that way rather than passed off as classical usage.

Newlines and semicolons both terminate statements. `./target/release/ram emit-c <file>` is the easiest way to see what the native backend does.

## Not done yet

- **Memory.** Strings, arrays, and struct copies in arrays are heap allocated and never freed. Fine for short programs, not for long-running ones.
- **Error handling.** Enums and pattern matching are in, but there is no built-in `Option` or `Result` yet. `is_int` and `is_float` let you pre-check number text, but bad files, bad conversions and other failures still stop the program with a runtime error.
- **Strings.** No methods, padding, or Unicode whitespace trimming. `trim`, `trim_start` and `trim_end` only strip ASCII whitespace, and `to_upper`/`to_lower` only change ASCII letters (there is no Unicode case mapping yet). `fmt` takes scalars only, not arrays or structs. `starts_with`/`ends_with`/`replace` match exact code-point sequences, not grapheme clusters or case-insensitive text. `for ch in s` also yields code points, so combining marks and emoji modifiers come out as separate iterations.
- **Files.** `file_exists` means the path can be opened as a file (directories and special files may differ between interpreter and Windows); no directory listing, rename, metadata, or binary mode. `append_file` appends text without adding a newline itself. `remove_file` removes files, not directories. `read_lines` splits on `\n` only (a lone `\r` is not a separator) and strips one trailing `\r` from each line; `write_lines` always puts a newline after every line (join with `sanyojay`/`join` and use `write_file` if you need exact bytes).
- **Environment.** `env` cannot tell an unset variable from an empty one by itself; use `env_exists`. There is no way to set or unset variables from RAM. The interpreter errors on non-UTF-8 values, while native code returns the raw bytes.
- **Array helpers.** `sort` only takes `[Int]`, `[Float]` or `[Str]` and has no custom comparator; `[Bool]`, struct arrays, enum arrays and nested arrays are rejected by `sort`. `reverse` and slices copy the outer array's slots, so on arrays of structs, enums or nested arrays the native backend shares per-element heap copies or inner array handles between the old and new arrays (neither backend lets you mutate a struct or enum in place inside an array, and inner arrays already have reference semantics). `contains`/`index_of` search arrays of any element type now, but there is no binary search, `filter` or `map`.
- **Structs.** No methods, empty structs, or recursive by-value structs. `arr[0].x = v` is not supported; read the element, change the copy, and assign it back. Struct equality is structural and works for all fields; struct copies containing arrays still share those arrays.
- **Enums and match.** Enum payloads are limited to `Int`, `Float`, `Bool` and `Str` (no struct, array or enum payloads yet). Match only inspects enums, and or-pattern alternatives cannot bind names (use `_` for payload fields). Literal payload patterns are refutable and never count toward exhaustiveness, even `satya`/`asatya` together on a `Bool` field; add a binding or `_` arm for the variant. Exhaustiveness and unreachable arms are checked statically whenever the scrutinee's enum type is known (all native programs, and interpreter matches whose type can be inferred). Guarded arms do not count toward coverage either. If the interpreter cannot infer the enum type, for example a match on an untyped parameter, the same check runs when the match is reached; the generated runtime fallback for an unmatched value is still `no match arm matched`. Enum equality (`==`/`!=`) only compares two values of the same enum type; there is no ordering comparison. The interpreter's pre-run check covers patterns and coverage, not every arm's result type or guard type, so those can still pass `ram run` and fail when reached while `ram check` rejects them.
- **Modules.** One global namespace; no selective imports, aliases, or private items. Imported files are parsed as RAM. Semantic errors from imported code show the line number without the file name (load-time syntax errors do show the path).
- **Missing language features.** Closures, generics/interfaces, and a broader standard library. Loop labels only attach to `while` and `for` (not to `if` or plain blocks), and nested loops may reuse a label, in which case the innermost matching loop wins.
- **Number parsing.** `is_int`/`is_float` follow the same rules as `to_int`/`to_float` in the same backend: surrounding whitespace is allowed, `Float` parsing accepts `inf` and `nan`, and out-of-range integers are rejected. The interpreter trims Unicode whitespace; the native runtime trims ASCII whitespace only. The native `strtod` also accepts a few C spellings the interpreter rejects, such as hex floats (`0x1p3`) and NaN payloads (`nan(x)`).
- **Float printing.** Native uses `%.15g`, the interpreter uses Rust's formatting, so long or irrational values can differ in the last digits.
- **Small things.** No negative indexing. Slices need both bounds (`a[0..n]`, not `a[n..]`). `%` is integer-only. The native backend supports GNU statement expressions, so a strict ISO C compiler may not accept its output. The interpreter lets function parameters omit types; the native backend does not.

## How it's built

```
source + imports ──► loader ──► lexer ──► parser ──► AST
                                                    ├──► interpreter (`ram run`)
                                                    └──► type check + C codegen ──► clang/gcc (`ram build`)
```

| Path | What it does |
|---|---|
| `src/lexicon.rs` | keyword table and lookup |
| `src/builtins.rs` | builtin names and aliases |
| `src/lexer.rs` | Unicode-aware lexer |
| `src/parser.rs`, `src/ast.rs` | parser and language-neutral AST |
| `src/loader.rs` | resolves `import`/`agama` |
| `src/match_check.rs` | shared match pattern/exhaustiveness checks |
| `src/interp.rs` | interpreter |
| `src/codegen.rs` | static checks, C runtime helpers, C generation |
| `src/main.rs` | CLI: `run`, `build`, `check`, `emit-c`, `version` |
| `tests/cli.rs` | end-to-end tests against both modes |

Both backends enforce the same type, mutability, and return rules. Every example is built natively and compared against the interpreter in `cargo test`, along with error cases.

## Roadmap

- Memory management (arena, reference counting, or GC; I haven't picked one yet).
- `Option`/`Result`-style error handling built on enums.
- Closures and generics.
- Higher-order array helpers (`map`/`filter`) once closures exist, and more of a standard library: math, text, path/file helpers.
- Terminal helpers for TUI apps, then platform bindings for GUI/mobile later.
- Performance work and an LLVM backend option.
- Tooling: REPL, formatter, editor support.

## License

MIT
