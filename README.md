# RAM

**Sanskrit within, speed without.**

RAM is a new, independent, general-purpose programming language with systems-programming
capabilities. Sanskrit is its native linguistic foundation, English keywords are equally
first-class, and both produce exactly the same semantics. The implementation is written
in Rust and ships with a tree-walking interpreter and a native C backend.

> **Status: Milestone 3 in progress — modules (`import`/`agama`), string builtins (`split`, `join`, `trim`, `contains`, `replace`, `index_of`), command-line arguments, standard input, file read/write, scalar↔string conversions and `exit` are now live, on top of arrays, structs, slicing and IAST input.**
> Everything described under "Language at a glance" is implemented and covered by tests.
> See "Roadmap" for what is not there yet.
>
> **Primary style:** RAM is Sanskrit written in English letters (Romanized Sanskrit),
> e.g. `kriya`, `yadi`, `phala`, `purnanka`. English keywords (`fn`, `if`, `return`,
> `Int`) are exactly equal. IAST with diacritics and Devanagari are supported as
> supplementary spellings, not as the face of the language.

---

## Quick start

```sh
cd MyProjects/ram
cargo build --release

# Interpret (development mode)
./target/release/ram run examples/fib.ram
./target/release/ram run examples/arrays.ram
./target/release/ram run examples/structs.ram
./target/release/ram run examples/slices.ram
./target/release/ram run examples/io.ram
./target/release/ram run examples/strings.ram
./target/release/ram run examples/modules.ram

# Arguments after the file reach the program through args()/yukti()
./target/release/ram run examples/io.ram /tmp/ram_out.txt

# Compile to a native binary (C + clang/gcc -O3), then run it
./target/release/ram build examples/fib.ram -o fib
./fib

# Generate and inspect the C code
./target/release/ram emit-c examples/tour.ram

# Parse + static check only
./target/release/ram check examples/tour.ram

# Run the test suite
cargo test
```

The same program, in Romanized Sanskrit (primary style) and in English:

```ram
// Romanized Sanskrit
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

```ram
// English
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

Arrays in Romanized Sanskrit (`examples/arrays.ram`):

```ram
cara nums = [3, 1, 4, 1, 5, 9, 2, 6]
nums[2] += 6
yojay(nums, 7)          // push
dhruva last = apanay(nums)  // pop
prati x madhye nums { likh_pankti(x) }
```

Supplementary spellings also work: IAST with diacritics (`kriyā`, `yāvat`, `phala`,
`likh_paṅkti`) and Devanagari keywords, identifiers and digits (`examples/devanagari.ram`):

```ram
क्रिया योग(अ: पूर्णाङ्क, ब: पूर्णाङ्क) -> पूर्णाङ्क {
    फल अ + ब
}
लिख्_पङ्क्ति(योग(२, ३))
```

---

## Language at a glance (implemented)

- **Values/types:** `Int` (64-bit signed), `Float` (IEEE-754 double), `Bool`, `Str` (immutable
  UTF-8 string), `Unit`, user-defined structs, and typed arrays `[T]` for `T` = `Int`,
  `Float`, `Bool`, `Str` or a struct type.
- **Arrays:** literals `[1, 2, 3]`, type annotation `[purnanka]`, indexing `a[i]` (bounds
  checked), element assignment `a[i] = v` and compound `a[i] += v` (requires a mutable
  binding), `len`/`maap`, `push`/`yojay`, `pop`/`apanay`, iteration with
  `prati x madhye xs` / `for x in xs` (live length), `print`/`likh_pankti` display as
  `[a, b, c]`. Arrays are **reference values**: assigning/passing shares storage (no copy).
  An empty literal `[]` needs a type annotation: `cara xs: [purnanka] = []`.
  Arrays of structs `[Bindu]` hold copies on push/set and return copies on index/pop/for.
  Slicing `a[start..end]` (half-open, `len`/`maap` allowed as bounds) returns a **new**
  array with copied elements, independent of the original storage.
- **Strings:** immutable UTF-8; `len`/`maap` counts Unicode code points; `s[i]` returns the
  one-code-point string at index `i` (bounds-checked); `s[start..end]` returns a new
  substring by code-point positions (half-open, bounds-checked). `+` is concatenation,
  comparisons are lexicographic. Indexing/slicing counts code points (including combining
  marks), not bytes or grapheme clusters. String builtins: `split`/`vibhaj`,
  `join`/`sanyojay`, `trim`/`shodhay`, `contains`/`antargata`, `replace`/`parivartay`,
  `index_of`/`suchi` (details below).
- **Structs (records):** `rachana` / `struct` declarations with typed fields, literals
  `Bindu { x: 3.0, y: 4.0 }`, field access `p.x` (including nested reads `s.sthana.x`),
  field assignment and compound assignment `p.x = v` / `p.x += v` and nested paths
  `a.b.c = v` / `a.b.c += v` on mutable bindings,
  struct parameters and return types, printing as `Bindu { x: 3, y: 4 }`. Structs are
  **value types** (assignment and argument passing copy the fields; arrays stored inside
  still share their storage).
- **Declarations:** immutable by default (`dhruva` / `let`), mutable with `cara` /
  `let mut`. Type annotations optional on bindings (inferred from the initializer);
  required on function parameters (native mode requires annotations on every parameter).
- **Functions:** `kriya` / `fn`, recursion, top-level definitions (callable before their
  definition), expression tail returns, array parameters and return types.
- **Modules (Milestone 3):** `import "path.ram"` / `agama "path.ram"` at the top level.
  Paths are resolved relative to the directory of the importing file. The imported file is
  spliced in at the import statement: its top-level statements run there and its
  functions/structs are available program-wide (duplicate top-level definitions are
  rejected). Each canonical file is included at most once per program, so diamond and
  repeated imports are safe; import cycles are reported with the chain of files.
  `import` is rejected inside functions/blocks (`examples/modules.ram`,
  `examples/modules_en.ram`, `examples/lib/shapes.ram`).
- **Control flow:** `yadi`/`if` … `anyatha`/`else` (usable as statements *or* expressions,
  including `else if`), `yavat`/`while`, `prati … madhye`/`for … in` over `a..b` integer
  ranges **or arrays**, `viram`/`break`, `punah`/`continue`, `phala`/`return`.
- **Operators:** `+ - * / %`, unary `-`, `!`, comparisons `== != < <= > >=` (`<` etc.
  compare strings lexicographically too), short-circuit `&& ||`, assignment `= += -= *=
  /= %=`. `+` on strings is concatenation (*sandhi*). Mixed `Int`/`Float` arithmetic
  promotes to `Float`. Integer `/` truncates toward zero; `/` and `%` by zero raise a
  runtime error.
- **Builtins:** `print`/`likh`, `println`/`likh_pankti`, `len`/`maap` (string characters
  or array length), `abs`/`shuddha`, `sqrt`/`vargamula`, `push`/`yojay` (append),
  `pop`/`apanay` (remove and return last). User functions may shadow builtins.
  `push`/`pop` require a mutable array variable as their first argument.
- **Input, files and conversions (Milestone 3):** `args`/`yukti` returns the command-line
  arguments after the program name as `[Str]`; `read_line`/`patha_pankti` reads one line
  from standard input without the trailing newline (empty string at end of input);
  `read_file`/`patha_patra` returns a file's UTF-8 text; `write_file`/`likh_patra`
  replaces a file's contents; `to_str`/`vakya_kuru` converts `Int`, `Float`, `Bool` or
  `Str` to `Str`; `to_int`/`purnanka_kuru` and `to_float`/`dashamsha_kuru` parse a `Str`
  (surrounding whitespace allowed); `exit`/`nirgama` ends the program with an `Int`
  status code. File and parse failures are clear runtime errors in both modes.
- **Lexical:** `//` and `/* */` comments, string escapes (`\n \t \r \0 \\ \"`), English,
  Romanized Sanskrit, IAST and Devanagari keywords, Devanagari digits `०`–`९`,
  Devanagari identifiers, trailing expression of a block as its value.
- **Errors:** all diagnostics are clear English messages with `file:line:col` where
  available.

### Semantics guarantee

Keywords are resolved entirely in the lexer through one lexicon table. The parser and
AST never see `yadi`, `if`, `यदि`, `fn`, `kriya`, `क्रिया`, `rachana`, `struct` or
`रचना` — they see `Tok::If`, `Tok::Fn`, `Tok::Struct`. Therefore Sanskrit, English, Devanagari and mixed programs are guaranteed to
have identical semantics *by construction*, not by convention.

---

## Keyword lexicon

Sanskrit is recorded in three equivalent renderings: ASCII transliteration (used in
code, typeable everywhere), IAST (scholarly reference), and Devanagari. Tiers honestly
separate classical words from modern technical usage.

| English | Sanskrit ASCII | IAST | Devanagari | Literal meaning | Tier |
|---|---|---|---|---|---|
| `fn` | `kriya` | kriyā | क्रिया | action, doing, verb (√kṛ) | ModernExtension |
| `struct` | `rachana` | racanā | रचना | arrangement, construction, composition (√rac) | ModernExtension |
| `import` | `agama` | āgama | आगम | arrival, coming in, source (ā-√gam) | ModernExtension |
| `let` | `dhruva` | dhruva | ध्रुव | fixed, firm, constant (Pole Star) | ModernExtension |
| `let mut` | `cara` | cara | चर | moving, movable, variable | ModernExtension |
| `if` | `yadi` | yadi | यदि | if (conditional particle) | Classical |
| `else` | `anyatha` | anyathā | अन्यथा | otherwise, differently | Classical |
| `while` | `yavat` | yāvat | यावत् | as long as, until | Classical |
| `for` | `prati` | prati | प्रति | towards, for, each | ModernExtension |
| `in` | `madhye` | madhye | मध्ये | within (loc. of madhya, "middle") | Classical |
| `return` | `phala` | phala | फल | fruit, result (also math. result) | Classical |
| `break` | `viram` | viram | विरम् | stop, cease (√vi-ram) | Classical |
| `continue` | `punah` | punaḥ | पुनः | again, anew | Classical |
| `true` | `satya` | satya | सत्य | true, real | Classical |
| `false` | `asatya` | asatya | असत्य | untrue, false | Classical |
| `Int` | `purnanka` | pūrṇāṅka | पूर्णाङ्क | whole + digit/numeral (integer) | ModernCoinage |
| `Float` | `dashamsha` | daśāṃśa | दशांश | tenth part; decimal fraction | ModernCoinage |
| `Bool` | `tarka` | tarka | तर्क | reasoning, logic | ModernExtension |
| `Str` | `vakya` | vākya | वाक्य | sentence, utterance | ModernExtension |
| `Unit` | `shunya` | śūnya | शून्य | empty, void, zero | ModernExtension |

Tiers:
- **Classical** — attested in classical Sanskrit with the meaning used here.
- **ModernExtension** — a classical word used in a modern technical sense (classical
  meaning given above).
- **ModernCoinage** — formed from classical roots for a modern technical concept; not
  attested in the classical corpus in this sense.

The authoritative table lives in `src/lexicon.rs` (with glosses) and `src/builtins.rs`.

### Builtins

| English | Sanskrit ASCII | IAST | Devanagari | Meaning |
|---|---|---|---|---|
| `print` | `likh` | likh | लिख् | write (√likh), no newline |
| `println` | `likh_pankti` | likh_paṅkti | लिख्_पङ्क्ति | write a line (paṅkti), with newline |
| `len` | `maap` | māp | माप | measure; string length in characters or array length |
| `abs` | `shuddha` | śuddha | शुद्ध | pure, correct; absolute value |
| `sqrt` | `vargamula` | vargamūla | वर्गमूल | square root (varga + mūla) |
| `push` | `yojay` | yojay | योजय | join, attach; append to array |
| `pop` | `apanay` | apanay | अपनय | take away; remove last element |
| `args` | `yukti` | yukti | युक्ति | reason, argument; command-line arguments (modern technical extension) |
| `read_line` | `patha_pankti` | paṭha_paṅkti | पठ_पङ्क्ति | read a line from stdin (paṭha "read" + paṅkti "line") |
| `read_file` | `patha_patra` | paṭha_patra | पठ_पत्र | read a file as text (paṭha "read" + patra "document") |
| `write_file` | `likh_patra` | likh_patra | लिख्_पत्र | write text to a file (likh "write" + patra "document") |
| `to_str` | `vakya_kuru` | vākya_kuru | वाक्य_कुरु | make into text (vākya "speech/text" + kuru "do, make") |
| `to_int` | `purnanka_kuru` | pūrṇāṅka_kuru | पूर्णाङ्क_कुरु | parse an integer (pūrṇāṅka "integer" + kuru "make") |
| `to_float` | `dashamsha_kuru` | daśāṃśa_kuru | दशांश_कुरु | parse a decimal number (daśāṃśa "decimal fraction" + kuru "make") |
| `exit` | `nirgama` | nirgama | निर्गम | departure, exit; end the program with a status code |
| `split` | `vibhaj` | vibhaj | विभज् | divide, distribute; split a string on a separator into `[Str]` (empty separator → one element per code point; `""` with empty separator → `[]`) |
| `join` | `sanyojay` | saṃyojay | संयोजय | join together; combine a `[Str]` with a separator (`[]` → `""`) |
| `trim` | `shodhay` | śodhay | शोधय | purify, clean; remove leading/trailing ASCII whitespace |
| `contains` | `antargata` | antargata | अन्तर्गत | gone into, contained; substring test → `Bool` |
| `replace` | `parivartay` | parivartay | परिवर्तय | turn around, exchange; replace all non-overlapping occurrences left to right (empty `old` inserts `new` between every code point and at both ends, matching Rust) |
| `index_of` | `suchi` | sūcī | सूची | needle, index; code-point index of first occurrence, or `-1` if absent (empty substring → `0`) |

Keyword and builtin lookup accepts English, Sanskrit ASCII (primary style), the exact IAST
form from the table, and the exact Devanagari form. All resolve to one canonical token
before parsing, so mixed programs cannot diverge in meaning. IAST/Devanagari matching is
exact code points (no NFC normalization yet).

---

## Architecture

```
source (.ram) + imported files (resolved by the loader)
   │
   ▼
lexer  ──►  lexicon table (English • Sanskrit ASCII • IAST • Devanagari)
   │        canonical token kinds only
   ▼
parser ──►  AST (language-neutral)
   │
   ├──► semantic checks + tree-walking interpreter     (`ram run`)
   │
   └──► static type checker + C code generator         (`ram check`, `ram emit-c`)
              │
              ▼
        clang/gcc -O3  ──►  native binary               (`ram build`)
```

Source layout:

| Path | Purpose |
|---|---|
| `src/token.rs` | canonical token kinds |
| `src/lexicon.rs` | bilingual keyword lexicon (with glosses and tiers) |
| `src/builtins.rs` | bilingual builtin table |
| `src/lexer.rs` | Unicode-aware lexer, Devanagari digits/identifiers |
| `src/loader.rs` | reads the entry file and expands `import`/`agama` (relative paths, import-once, cycle detection) |
| `src/ast.rs` | language-neutral AST |
| `src/parser.rs` | recursive-descent parser |
| `src/interp.rs` | tree-walking interpreter with static-rule parity checks |
| `src/codegen.rs` | static type checker + C11 code generator |
| `src/main.rs` | CLI: `run`, `build`, `emit-c`, `check`, `version` |
| `examples/` | runnable demo programs |
| `tests/cli.rs` | end-to-end tests (interpreter + native backend) |

### Key engineering decisions

1. **Static typing** (with local inference). The long-term goal is a fast, safe,
   systems-capable daily-use language. Static types give early error detection, predictable
   performance, unboxed `Int`/`Float`/`Bool`, and a path to a real ownership model later.
   The interpreter enforces the same rules at runtime so both modes agree.
2. **Immutability by default** (`dhruva`) with explicit mutability (`cara`). Safer code,
   simpler reasoning, closer to the systems-language goal; also matches the Sanskrit
   fixed/moving distinction.
3. **C backend first, LLVM later.** Emitting portable C compiled by clang/gcc `-O3` gives
   native performance and the widest practical OS reach with minimal backend work. Every OS
   target (Android via NDK, iOS via Xcode, Windows, Linux, macOS) already has a C compiler;
   LLVM can replace the backend later without changing the front end.
4. **C-first backend to 64-bit `int64_t`**, double-precision `Float`, UTF-8 strings
   (`const char*`, with a small runtime helper for concatenation and code-point length).
   Strings are immutable; concatenation allocates and is currently never freed (see
   Roadmap).
5. **Bilingual support lives in the lexer.** Adding a keyword form or script is a table
   edit plus lexer normalization; it never touches parser, AST, semantics or backends.
6. **All four spellings are live:** English, Romanized Sanskrit (primary), IAST with
   diacritics, and Devanagari keywords all match in the lexer; Devanagari identifiers and
   digits `०`–`९` work in both interpreter and native builds. Full Unicode normalization
   (NFC) and localized diagnostics are planned.
7. **Safety in native code:** integer division/modulo by zero is checked by a runtime
   helper instead of crashing with `SIGFPE`; recursion depth is bounded in the interpreter.
8. **Interpreter vs native parity:** both modes perform the same type/return/mutability
   checks and are tested against each other for identical output on all examples.
9. **Arrays are typed and bounds-checked.** The interpreter uses `Rc<RefCell<...>>`;
   the C backend uses a `RamArr` (`uint64_t` slots + element type known statically),
   with `ram_arr_get/set` bounds checks and `ram_arr_pop` empty checks. Iteration re-reads
   the length each step (live semantics) in both modes.
10. **Structs are value types in both modes.** The interpreter stores a cloned field list;
    the C backend emits `typedef struct { ... } RamS_<name>;` with `f_<mangled>` fields,
    passes/returns structs by value, and prints them with a generated `ram_print_s_*`
    helper. Struct definitions are emitted in dependency order; recursive by-value structs
    are rejected. Arrays of structs store a heap-allocated copy per slot (`store_u64` /
    `decode_u64`) and get a generated `ram_print_arr_s_*` helper, so they behave like the
    interpreter's value-copy arrays.

### Known limitations (Milestone 3, in progress)

- String limitations: strings are immutable and have no methods (the string operations are
  builtin functions taking the string as their first argument); there is no `fmt`/
  interpolation, character/case conversion, padding, or Unicode whitespace trimming
  (`trim`/`shodhay` strips ASCII whitespace only); `join` accepts only `[Str]`; `split`
  always returns `[Str]`; `replace`/`index_of` search by exact byte substring (valid UTF-8
  matches at code-point boundaries).
- Module limitations: imports are compile-time file inclusions into one global namespace
  (no package names, selective imports, aliases, or per-module privacy); only top-level
  `import` is allowed; paths are relative to the importing file (no search paths or
  environment); every imported file is parsed as RAM; each file loads once even if
  imported from several places; semantic errors raised by the interpreter or C backend
  for code from an imported file report the line number without the imported file's name
  (load-time syntax errors do include the full path).
- Not implemented yet: `fmt`/interpolation, closures, enums + pattern matching,
  option/result error handling, generics/interfaces, labelled loops, nested arrays in
  native mode, and the wider standard library (`ganita` math, `vakya` text, `patha` I/O
  modules).
- I/O limitations: `read_line` returns `""` both for an empty line and at end of input
  (there is no EOF test or `Option`/`Result` yet); `read_file`/`write_file` work on whole
  UTF-8 text files only (no append, binary, line iteration, or streams); reading a file
  with invalid UTF-8 fails; file and conversion failures abort the program with a runtime
  error instead of returning an error value; `exit` ends the process immediately (there is no
  cleanup/defer mechanism or unwinding yet); `args()` excludes the program name; `to_int` accepts
  only decimal integers within 64-bit signed range; `to_int`/`to_float` trim ASCII
  whitespace in native mode and Unicode whitespace in the interpreter; `to_float` accepts
  the usual `inf`/`nan` spellings with slight spelling differences between modes; `to_str`
  accepts only `Int`, `Float`, `Bool`, `Str` (not arrays/structs/`Unit`), and float
  formatting follows the same `%.15g` vs shortest-Display difference as printing.
- Array limitations: element arrays may not be nested in native mode (`[[Int]]` works only
  in the interpreter); arrays are reference values (no copy-on-assignment); `push`/`pop`
  only accept a plain mutable array variable, not an arbitrary array expression (so not
  `p.field` or `arr[0]`).
- Struct limitations: empty structs, `Unit` fields and recursive by-value structs are
  rejected; structs cannot be compared with `==`/`!=` yet; an empty struct literal `Name {}`
  is not parseable (struct literals must list at least one `field: value`); field
  assignment paths must start from a variable (`p.x = v`, `a.b.c = v`), not from an array
  element (`arr[0].x = v` is not supported yet — read the element, modify a copy, and
  assign it back); methods on structs are not implemented yet.
- Arrays of structs in native mode allocate a small heap copy per stored element and
  never free it (no memory management yet). The same applies to native string indexing
  (`ram_str_at`) and string slicing (`ram_str_slice`), which heap-allocate each result.
- Indexing has no negative-from-end form (`s[-1]` is an out-of-bounds error, not "last");
  slices require explicit `start..end` with `0 <= start <= end <= len`.
- Slicing arrays of arrays works only in the interpreter (nested array element types are
  still unsupported in native mode).
- Arrays, strings and concatenations are never freed (no memory management yet).
- Evaluation order note: builtin `print`/`likh_pankti` streams its arguments left-to-right
  in native code, while the interpreter evaluates all arguments before printing; with
  shared array references, avoid mutating an array inside the same print call whose value
  you also print (same for both modes' readability).
- Native function parameters **must** have type annotations; interpreter permits unannotated
  parameters.
- Tail `if`/block expressions in the C backend: either every branch returns, or every
  branch produces a value (mixing `return` in only some branches of a tail `if` is not
  supported yet).
- `%` is integer-only; float printing may differ in the last digits between interpreter
  and native (`%.15g`).
- IAST and Devanagari keyword matching is exact code-point matching (no NFC
  normalization yet); the IAST form must match the table spelling exactly.
- Nested functions are rejected by the C backend; definitions are top-level.
- No parser error recovery (first error stops compilation).

---

## Tests

`cargo test` runs unit tests (lexicon, builtin table, lexer) and end-to-end CLI tests:

- Sanskrit fib and English fib produce identical output.
- Mixed-keyword tour exercises strings/sandhi, if-expressions, for-ranges, continue/break,
  floats, builtins, immutability.
- Fully Devanagari program (keywords, identifiers, digits) runs.
- Romanized Sanskrit and pure English array programs (`arrays.ram`, `arrays_en.ram`)
  produce identical output in interpreter and native builds.
- Arrays: literals, indexing, element assignment and compound assignment, `push`/`pop`,
  `for` over arrays, `len`, array parameters, empty annotated literals, aliasing/reference
  semantics, and live iteration when the body appends to the iterated array.
- IAST-with-diacritics program (`kriyā`, `pūrṇāṅka`, `yāvat`, `likh_paṅkti`, `yojay`,
  `apanay`, `daśāṃśa`) runs identically in both modes.
- Structs: Romanized Sanskrit and pure English programs (`structs.ram`, `structs_en.ram`)
  produce identical output in interpreter and native builds — nested structs, struct
  parameters/returns, value-copy semantics, field mutations, arrays as fields, printing.
- Struct validation: immutable field assignment, wrong field types, unknown/missing/
  duplicate fields, unknown struct names, recursive structs, empty structs, Unit fields,
  field access on non-structs, nested field assignment, arrays of structs in compiled mode.
- `rachana`/`racanā`/`रचना` spellings of `struct` all work.
- Nested field assignment (`a.b.c = v`, `+=`, `*=`, …) works in both modes, rejects
  immutable roots and non-struct intermediate fields.
- Arrays of structs (`[Bindu]`) work in both modes: literals, push/pop, index assignment
  (copies), value semantics, iteration, printing, structs containing arrays of structs,
  empty annotated literals.
- Native `ram build` output matches the interpreter for every example (skipped gracefully
  if no C compiler is installed).
- Static errors: immutable assignment, annotation mismatch, argument type mismatch, float
  modulo, undefined variable, wrong return type, syntax errors, immutable/wrong-typed
  array element assignment, `push` on immutable array, mixed element types, empty
  unannotated literal, indexing non-array, non-Int index, nested arrays in compiled mode.
- Runtime errors: division by zero, out-of-bounds index (positive and negative), pop from
  empty array — in interpreter and native binary.
- Unicode string length and concatenation.
- String indexing and slicing by code point (`नमस्ते जगत्`), array slicing returning an
  independent copy, slicing arrays of structs, slicing concatenated-string expressions.
- Slices examples in Romanized Sanskrit and pure English (`slices.ram`, `slices_en.ram`)
  produce identical output in interpreter and native builds.
- Slice errors in both modes: index/slice on non-indexable values, non-Int index or
  bounds, string out-of-bounds index (including negative and Unicode), slice range
  out of bounds (negative, reversed, past end) for strings and arrays.
- I/O examples in Romanized Sanskrit and pure English (`io.ram`, `io_en.ram`) produce
  identical output in interpreter and native builds.
- Command-line args (`args()`/`yukti()`), piped stdin with `read_line()`, integer exit
  status via `exit`/`nirgama`, and file write/read round-trips (including Devanagari
  text and multi-line contents) in both modes.
- Conversions: `to_int` (whitespace, sign), `to_float`, `to_str` for all scalar types,
  and the IAST builtin spellings (`yukti`, `vākya_kuru`, `pūrṇāṅka_kuru`,
  `daśāṃśa_kuru`).
- I/O errors: missing file read/write, invalid/empty/trailing-garbage number parses in
  both modes; wrong argument types/counts for every new builtin rejected by interpreter
  and static checker.
- String builtins: Romanized Sanskrit and pure English examples (`strings.ram`,
  `strings_en.ram`) match in both modes — split on comma and on empty separator (code
  points, including Devanagari), joining arrays of strings, ASCII whitespace trimming,
  substring tests, replacement (including empty `old`), code-point `index_of` (including
  missing and empty cases) and joining an empty array.
- String builtin edge cases and type/arity errors in interpreter and static checker.
- Modules: Romanized Sanskrit and pure English examples (`modules.ram`, `modules_en.ram`)
  importing `lib/shapes.ram` match in both modes — imported structs, functions, arrays of
  strings, and `join`/`vibhaj` over imported data.
- Imports: nested relative imports (`lib/b.ram` importing `c.ram`), import-once when two
  files import the same module (top-level side effect runs once), all four keyword
  spellings (`import`, `agama`, `āgama`, `आगम`), and interpreter/native parity.
- Import errors in interpreter and checker: missing file, non-string import path, import
  cycle (with chain), import inside a function body, duplicate definition across files.

---

## Roadmap

- **Milestone 2 — real programs:** ~~typed arrays, `for` over arrays, `push`/`pop`, IAST
  keyword input, struct/records, nested field assignment, arrays of structs in native
  mode, Unicode string indexing/slicing, array slicing, string builtins (`split`, `join`,
  `trim`, `contains`, `replace`, `index_of`)~~ (done); next: `fmt`/interpolation,
  labelled loops, nested arrays in native mode, standard library modules (`ganita` math,
  `vakya` text, `patha` I/O).
- **Milestone 3 — I/O and language depth:** ~~command-line args, stdin line input, file
  read/write, scalar↔string conversions, `exit`, modules/imports (`import`/`agama` with
  relative paths, import-once, cycle detection)~~ (done); next: enums + pattern matching,
  option/result error handling, closures, generics or interfaces, line iteration and
  append mode, `fmt` and string methods.
- **Milestone 4 — systems:** ownership/move semantics, references/borrowing, memory
  management (arena/RC/GC decision), FFI, `unsafe` boundary.
- **Milestone 5 — performance & portability:** LLVM backend option, cross-compilation
  recipes (Android NDK, iOS, Windows, Linux, macOS), benchmarks, release packaging.
- **Milestone 6 — Sanskrit completeness:** NFC normalization,
  Devanagari diagnostic mode, expanded verified lexicon, `ram lexicon` documentation
  command, localization framework.
- **Tooling (ongoing):** REPL, formatter, package manager, editor support (LSP), docs site.

---

## Independence

RAM is an independent project with its own specification, architecture, implementation and
repository. It is not derived from any other language implementation.

## License

MIT
