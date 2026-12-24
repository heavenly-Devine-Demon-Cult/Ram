# RAM

**Sanskrit within, speed without.**

RAM is a new, independent, general-purpose programming language with systems-programming
capabilities. Sanskrit is its native linguistic foundation, English keywords are equally
first-class, and both produce exactly the same semantics. The implementation is written
in Rust and ships with a tree-walking interpreter and a native C backend.

> **Status: Milestone 1 — smallest complete working version.**
> Everything described under "Implemented" below is implemented and covered by tests.
> See "Roadmap" for what is not there yet.

---

## Quick start

```sh
cd MyProjects/ram
cargo build --release

# Interpret (development mode)
./target/release/ram run examples/fib.ram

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

The same program, in Sanskrit and in English:

```ram
// Sanskrit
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

Devanagari keywords, identifiers and digits work too (`examples/devanagari.ram`):

```ram
क्रिया योग(अ: पूर्णाङ्क, ब: पूर्णाङ्क) -> पूर्णाङ्क {
    फल अ + ब
}
लिख्_पङ्क्ति(योग(२, ३))
```

---

## Language at a glance (implemented)

- **Values/types:** `Int` (64-bit signed), `Float` (IEEE-754 double), `Bool`, `Str` (immutable
  UTF-8 string), `Unit`.
- **Declarations:** immutable by default (`dhruva` / `let`), mutable with `cara` /
  `let mut`. Type annotations optional on bindings (inferred from the initializer);
  required on function parameters.
- **Functions:** `kriya` / `fn`, recursion, top-level definitions (callable before their
  definition), expression tail returns.
- **Control flow:** `yadi`/`if` … `anyatha`/`else` (usable as statements *or* expressions,
  including `else if`), `yavat`/`while`, `prati … madhye`/`for … in` over `a..b` integer
  ranges, `viram`/`break`, `punah`/`continue`, `phala`/`return`.
- **Operators:** `+ - * / %`, unary `-`, `!`, comparisons `== != < <= > >=` (`<` etc.
  compare strings lexicographically too), short-circuit `&& ||`, assignment `= += -= *=
  /= %=`. `+` on strings is concatenation (*sandhi*). Mixed `Int`/`Float` arithmetic
  promotes to `Float`. Integer `/` truncates toward zero; `/` and `%` by zero raise a
  runtime error.
- **Builtins:** `print`/`likh`, `println`/`likh_pankti`, `len`/`maap`, `abs`/`shuddha`,
  `sqrt`/`vargamula`. User functions may shadow builtins.
- **Lexical:** `//` and `/* */` comments, string escapes (`\n \t \r \0 \\ \"`), Devanagari
  digits `०`–`९`, Devanagari identifiers, trailing expression of a block as its value.
- **Errors:** all diagnostics are clear English messages with `file:line:col` where
  available.

### Semantics guarantee

Keywords are resolved entirely in the lexer through one lexicon table. The parser and
AST never see `yadi`, `if`, `यदि`, `fn`, `kriya`, or `क्रिया` — they see `Tok::If`,
`Tok::Fn`. Therefore Sanskrit, English, Devanagari and mixed programs are guaranteed to
have identical semantics *by construction*, not by convention.

---

## Keyword lexicon

Sanskrit is recorded in three equivalent renderings: ASCII transliteration (used in
code, typeable everywhere), IAST (scholarly reference), and Devanagari. Tiers honestly
separate classical words from modern technical usage.

| English | Sanskrit ASCII | IAST | Devanagari | Literal meaning | Tier |
|---|---|---|---|---|---|
| `fn` | `kriya` | kriyā | क्रिया | action, doing, verb (√kṛ) | ModernExtension |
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
| `len` | `maap` | māp | माप | measure; string length in characters |
| `abs` | `shuddha` | śuddha | शुद्ध | pure, correct; absolute value |
| `sqrt` | `vargamula` | vargamūla | वर्गमूल | square root (varga + mūla) |

Sanskrit ASCII keywords are written without diacritics. IAST keyword matching is planned;
Devanagari keywords are already matched exactly (see Roadmap).

---

## Architecture

```
source (.ram)
   │
   ▼
lexer  ──►  lexicon table (English • Sanskrit ASCII • Devanagari • future IAST)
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
6. **Devanagari is already partially live:** Devanagari keywords in the lexicon, Devanagari
   identifiers, and digits `०`–`९` are lexed and work in both interpreter and native
   builds. Full Unicode normalization (NFC), IAST-with-diacritics keyword input, and
   localized diagnostics are planned.
7. **Safety in native code:** integer division/modulo by zero is checked by a runtime
   helper instead of crashing with `SIGFPE`; recursion depth is bounded in the interpreter.
8. **Interpreter vs native parity:** both modes perform the same type/return/mutability
   checks and are tested against each other for identical output on all examples.

### Known limitations (Milestone 1)

- No arrays, structs, strings-with-mutation, closures, modules/imports, generics, or
  standard library beyond the five builtins.
- No ownership/borrow checker yet; memory is not managed (string concatenation leaks in
  native builds).
- Native function parameters **must** have type annotations; interpreter permits unannotated
  parameters.
- Tail `if`/block expressions in the C backend: either every branch returns, or every
  branch produces a value (mixing `return` in only some branches of a tail `if` is not
  supported yet).
- `%` is integer-only; float printing may differ in the last digits between interpreter
  and native (`%.15g`).
- Devanagari keyword matching is exact code-point matching (no NFC normalization yet);
  IAST keywords are in the table but not yet matched by the lexer.
- Nested functions are rejected by the C backend; definitions are top-level.
- No parser error recovery (first error stops compilation).

---

## Tests

`cargo test` runs unit tests (lexicon, builtin table, lexer) and end-to-end CLI tests:

- Sanskrit fib and English fib produce identical output.
- Mixed-keyword tour exercises strings/sandhi, if-expressions, for-ranges, continue/break,
  floats, builtins, immutability.
- Fully Devanagari program (keywords, identifiers, digits) runs.
- Native `ram build` output matches the interpreter for every example (skipped gracefully
  if no C compiler is installed).
- Static errors: immutable assignment, annotation mismatch, argument type mismatch, float
  modulo, undefined variable, wrong return type, syntax errors.
- Runtime errors: division by zero in interpreter and native binary.
- Unicode string length and concatenation.

---

## Roadmap

- **Milestone 2 — real programs:** `Array` and `Struct`/records, string methods,
  `for` over arrays, `fmt`/`str` conversion, loops with labelled break, standard library
  modules (`ganita` math, `vakya` text, `patha` I/O), file I/O.
- **Milestone 3 — language depth:** modules/imports, enums + pattern matching, generics or
  interfaces, option/result error handling, closures.
- **Milestone 4 — systems:** ownership/move semantics, references/borrowing, memory
  management (arena/RC/GC decision), FFI, `unsafe` boundary.
- **Milestone 5 — performance & portability:** LLVM backend option, cross-compilation
  recipes (Android NDK, iOS, Windows, Linux, macOS), benchmarks, release packaging.
- **Milestone 6 — Sanskrit completeness:** IAST keyword input, NFC normalization,
  Devanagari diagnostic mode, expanded verified lexicon, `ram lexicon` documentation
  command, localization framework.
- **Tooling (ongoing):** REPL, formatter, package manager, editor support (LSP), docs site.

---

## Independence

RAM is an independent project with its own specification, architecture, implementation and
repository. It is not derived from any other language implementation.

## License

MIT
