# RAM

**Sanskrit within, speed without.**

> **Warning: beta software.** RAM is an early beta. It is fine for small programs, experiments and learning, but the language, syntax, builtins and generated C can still change without notice. There are real gaps too (no closures, traits, nested module hierarchies or GUI yet). Please don't use it for anything important.

RAM is an independent, general-purpose programming language written in Rust. Its keywords come from Sanskrit, and the default style is plain Romanized Sanskrit (`kriya`, `yadi`, `phala`). English keywords (`fn`, `if`, `return`) are just as valid. IAST spellings (`kriyā`) and Devanagari (`क्रिया`) work too. All of them are resolved in the lexer, so `kriya`, `fn` and `क्रिया` compile to the same thing.

There is a tree-walking interpreter for quick runs and a C backend that emits C11 and builds a native binary with clang or gcc. The compiler has no external crates.

## Status

Version **0.30.0**. It is usable for real console programs now: arguments, stdin (including reading all of it), input validation, file read/write/append/remove and line-by-line reading/writing, environment variables, string functions, ASCII case conversion, string repetition and iteration, formatting, math helpers, array sorting/reversing/searching, labelled loops, structs, enums with pattern matching and non-scalar payloads, built-in `Option`/`Result` with `?`, generic functions, user-defined generic structs and enums with explicit type arguments, string-keyed `Map` collections, destructuring `let`, tuples, automatic memory management in native builds, and named modules with visibility and selective imports all work in both the interpreter and native builds.

It is not finished. There are no closures or traits, and no GUI or terminal UI layer yet. Generic data types are monomorphized; there are no traits, constraints or higher-kinded types. See [Not done yet](#not-done-yet) for the full list.

0.30.0 is the generic data types release. User-defined structs and enums can now declare type parameters (`struct Box<T> { value: T }`, `enum List<T> { Cons(T, List<T>), Nil }`), and concrete instances work in annotations, struct literals, enum constructors, destructuring, matching, generics, maps, arrays, tuples and named modules. Explicit type arguments work on generic calls and constructors (`id<Int>(x)`, `Box<Int> { ... }`, `Maybe<Int>.Some(1)`, `List<Str>.Nil`), and expected types can infer them where an annotation or signature supplies the type. Generic functions can also be given explicit type arguments. Recursive data is supported through generic enums (payloads are heap-boxed); recursive generic structs are rejected. `ram run`, `ram check`, `ram build` and `ram emit-c` now share the interpreter's declaration and match-exhaustiveness checks, including for uncalled generic functions. 0.29.0 was the modules and visibility release. `import "path.ram" as name` now loads a real module: only top-level `pub`/`prakasha` functions, structs and enums are exported, and they are reached as `name.fn(...)`, `name.Type` and `name.Enum.Variant(...)`. `use name.item [as local]` selectively brings one exported item into the current file, and `use name as short` renames a module alias. Modules load once, initialize in import order, detect cycles, and semantic errors from imported code show the imported file and line. The older open `import "path.ram"` still works as before. 0.28.0 added `Map<V>` collections and destructuring `let`. 0.27.0 added `Option`/`Result` with `?` and generic functions. 0.26.0 added automatic memory management in native builds and tuples. 0.25.0 added nested arrays and deep structural equality. Earlier releases added enum arrays, literal payload patterns, guards and or-patterns, match checking, enums, imports, formatting, files, and the rest of the console basics.

## Quick start

```sh
cd MyProjects/ram
cargo build --release

./target/release/ram run examples/fib.ram
./target/release/ram run examples/io.ram
./target/release/ram run examples/modules.ram
./target/release/ram run examples/modules_named.ram
./target/release/ram run examples/generics.ram
./target/release/ram run examples/option_result.ram
./target/release/ram run examples/maps.ram
./target/release/ram run examples/destructuring.ram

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

`examples/` has more: arrays, nested arrays, tuples, structs, enums, literal patterns, enum arrays, `Option`/`Result`, generic functions, generic structs and enums, `Map` collections, destructuring, equality and search, slices, string builtins, text helpers, string iteration, formatting, I/O, input validation, line files, environment variables, labelled loops, open imports, named modules with visibility, and a pure-English version of each. IAST and Devanagari examples are there as well (`examples/devanagari.ram`, plus IAST tests in `tests/cli.rs`).

## What works

**Types and variables.** `Int` (64-bit), `Float`, `Bool`, `Str` (immutable UTF-8), `Unit`, structs, enums, user-defined generic structs and enums, the built-in generic enums `Option<T>` and `Result<T, E>`, the built-in `Map<V>` collection, tuples `(A, B, ...)`, and typed arrays `[T]` where `T` is any type, including another array, tuple, `Option`, `Result`, `Map` or user struct/enum. Bindings are immutable by default (`dhruva` / `let`); use `cara` / `let mut` for mutable ones. Type annotations on bindings are optional and inferred.

**Tuples.** Fixed-size groups written `(1, "a", true)` with a one-element form `(42,)`; the trailing comma is what makes it a tuple instead of a parenthesised expression. Read elements with a literal index: `t.0`, `t.1`. A tuple can be stored in a variable, struct field, array or another tuple, passed to a function and returned from one; its type is written `(Int, Str)`. Tuples are immutable, and elements can be any non-`Unit` type. `==` and `!=` compare tuples deeply and structurally, printing prints `(1, a, true)`, and arrays of tuples work with indexing, `push`/`pop`, `for`, `reverse`, `contains` and `index_of`. Tuples are values, so putting one in an array shares an immutable tuple rather than letting one element change another. `let (a, b) = t` destructures tuples (including nested ones), but there are no tuple or struct patterns in `match`, no `()` unit expression, and no ordering comparison on tuples.

**Destructuring.** `let` can bind several names at once from a tuple or struct value:

```ram
struct Point { x: Int, y: Int }

let p = Point { x: 3, y: 4 }
let Point { x, y } = p
let (a, b) = (7, "ram")
let ((n1, n2), Point { x: bx, y: by }) = ((1, 2), Point { x: 5, y: 6 })
let (first, _, last) = (10, "skip", 30)
let mut (p, q) = (1, 2)
```

Struct patterns use field shorthand (`Point { x, y }`), can rename a field with `field: binding` (`Point { x, y: py }`), and can nest tuple or struct patterns. `_` ignores a position or field. Duplicate binding names are rejected. Add one annotation for the whole value if needed: `let (m, s): (Int, Str) = (5, "paanch")`. All names in one pattern share the `let`/`let mut` mutability. Function-parameter destructuring and destructuring in `match` are not implemented yet.

**Operators and control flow.** `+ - * / %`, unary `-`, `!`, comparisons, `&&` and `||` with short-circuiting, and `= += -= *= /= %=`. `if`/`yadi` and `else`/`anyatha` can be statements or expressions. Loops are `while`/`yavat`, `for x in a..b`, `for x in xs`, and `for ch in s` over a string, with `break`/`viram` and `continue`/`punah`. A `while` or `for` loop can be labelled by putting `name:` in front of it, and then `break name` or `continue name` targets that outer loop. Labels are plain identifiers, and a jump to a label that is not an enclosing loop is an error.

**Functions.** `fn`/`kriya`, recursion, tail-expression returns, and top-level definitions that can be called before they appear in the file. Parameters are typed, which is required by the native backend.

**Generic functions and data types.** A function can declare type parameters: `fn first<T>(xs: [T]) -> Option<T>` or `fn pick<A, B>(a: A, b: B) -> A`. Calls infer type arguments from the typed arguments, and explicit type arguments are accepted too: `pick<Int, Str>(1, "a")`. Every parameter of a generic function needs a type annotation, and every declared type parameter must be inferred from a parameter type or supplied explicitly.

Structs and enums can also declare type parameters:

```ram
struct Box<T> { value: T }
struct Pair<A, B> { first: A, second: B }
enum Maybe<T> { Just(T), Nothing }
enum List<T> { Cons(T, List<T>), Nil }

let b: Box<Int> = Box { value: 42 }
let c = Box<Str> { value: "ram" }
let maybe = Maybe<Int>.Just(7)
let xs: List<Int> = List.Cons(1, List.Cons(2, List.Nil))
```

Type arguments can be nested freely (`Box<Box<Int>>`, `Map<Pair<Str, Int>>`, `Option<List<Int>>`, `(Box<Int>, Result<Str, Int>)`) and used in generic function signatures and bodies. Generic struct literals and enum constructors take explicit type arguments (`Box<Int> { ... }`, `Maybe<Int>.Just(1)`, `List<Str>.Nil`), or infer them from the expected type supplied by an annotation, return type, parameter type or enclosing constructor. A bare constructor with no expected type, such as `let x = Box { value: 1 }`, is rejected; write the type arguments or add a type annotation. Generic struct destructuring can use explicit arguments (`let Box<Int> { value: v } = b`) or infer them from the value. Both backends specialize each concrete generic function, struct and enum independently; generic types can be exported and used across named modules, including through aliases and `use`. Recursive generic enums such as `List<T>` work because enum payloads are heap-boxed; recursive by-value structs (generic or not) are rejected. Generic equality, printing, arrays, maps, tuples, `Option`/`Result`, matching and exhaustiveness checking all use the concrete specialized type.

**Arrays.** Literals, bounds-checked indexing, element and compound assignment, `len`, `push` (`yojay`), `pop` (`apanay`), and `for` over arrays. Arrays are reference values: passing one around shares the same storage, and nested arrays hold references to their inner arrays. Slicing (`a[start..end]`), `sort` (`kramay`) and `reverse` (`viparyay`) return new outer arrays and leave the original alone. `sort` works on `[Int]`, `[Float]` and `[Str]` (ascending; floats put NaN at the end; strings sort by UTF-8 bytes, which matches code-point order); `reverse` works on any array type. `==` and `!=` compare arrays structurally, element by element, so `[1, 2] == [1, 2]` is true and nested arrays compare all the way down; ordering comparisons are not defined for arrays. `contains` and `index_of` work on any array (scalar, enum, struct or nested), returning the first equal element's index or `-1`; equality follows the same rules (`NaN` never equals anything, `-0.0` equals `0.0`). An empty literal needs a type, e.g. `cara xs: [purnanka] = []` or `cara grid: [[purnanka]] = []`.

**Strings.** Concatenation with `+`, lexicographic comparison, `len` counting Unicode code points, indexing `s[i]` and slicing `s[start..end]` by code point. Builtin functions: `split`, `join`, `trim`, `trim_start`, `trim_end`, `repeat`, `contains`, `replace`, `index_of`, `starts_with`, `ends_with`, and `fmt` for templates. `starts_with`/`ends_with` handle Unicode text by exact code points; empty prefixes/suffixes are always true. `for ch in s` walks a string one code point at a time, binding `ch` to a one-character `Str`; `break` and `continue` work as usual. `to_upper` and `to_lower` change ASCII `a-z`/`A-Z` and leave every other character alone.

**Structs.** `struct`/`rachana` with typed fields and optional type parameters, struct literals, nested reads and writes (`a.b.c = v`), struct parameters and returns, and `[Struct]` arrays. Structs are value types. A struct field can be an array (including nested arrays), a tuple, another generic instance or a recursive enum. Two structs of the same concrete type can be compared with `==` and `!=`, which compares every field recursively; ordering comparisons are not defined for structs. Empty structs, `Unit` fields, wrong type-argument counts, and recursive by-value structs (including generic ones) are rejected.

**Enums and pattern matching.** `enum`/`varga` declares a sum type with optional type parameters, unit variants, or variants that carry any non-`Unit` payload, including scalar types, structs, arrays, tuples, other enums, generic instances, `Option` and `Result`. Recursive enums such as `enum Tree<T> { Node(T, Tree<T>, Tree<T>), Leaf }` are allowed. Build values with `Shape.Circle(2.5)`, `Shape.Point` or `Shape.Box(Point { x: 1, y: 2 })`, and inspect them with `match`/`milana`:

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

Patterns can be unqualified (`vritta(r)`) or qualified (`akriti.vritta(r)`), and `_` is a wildcard; inside a payload list, `_` ignores that field (`ayata(w, _)`). A payload field can also be a literal: `vritta(0.0)`, `shabda("ok")`, `satya`, or a negative number. Literals and bindings can be mixed (`ayata(0, h)`), and literals must match the variant field's type. A pattern can be an or-pattern: `bindu | vritta(_) => ...` lists alternatives in one arm, and alternatives can use different literals for the same variant (`shabda("ok") | shabda("yes")`). Or-pattern alternatives cannot bind names yet, so use `_` for payload fields there; `_` cannot be mixed with `|`. A guard adds a condition after the pattern: `vritta(r) if r > 0.0 => ...`. Guards can use the pattern bindings and must evaluate to `Bool`. Arms are checked in order, the first arm whose pattern matches and whose guard is true wins, and a failed guard falls through to later arms. Match is an expression, so it works in a `return` or a binding; arms can be blocks, and all arms must have the same type. A `match` must cover every variant of the enum, either by listing them all or by ending with `_`. Guarded arms and patterns with literal payloads do not count toward coverage, since a guard can fail and a literal only matches one value; add a binding or `_` arm for the variant. Duplicate variants, arms after an unguarded `_`, and or-pattern alternatives that are duplicated or already covered are rejected as unreachable. Pattern bindings are immutable and local to their arm. Enum values are value types, can be stored in struct fields, and print as `akriti.vritta(2.5)` (for generic enums the base name is printed, e.g. `Maybe.Just(5)`); non-scalar payloads print and compare structurally, including nested arrays, structs and other enums. Two values of the same enum type can be compared with `==` and `!=`: the variant and all payload fields have to match. Ordering comparisons (`<`, `>`) are not defined for enums. Arrays of enums work in both modes (`[akriti]`): literals, indexing, assignment, `push`/`pop`, `for`, printing, `reverse`, function parameters/returns and struct fields are all supported, and `contains`/`index_of` use enum equality to find elements. `sort` still only handles `[Int]`, `[Float]` and `[Str]`.

**Option and Result.** `Option<T>` and `Result<T, E>` are reserved built-in enum types. Construct them as `Option.Some(1)`, `Option.None`, `Result.Ok(42)` or `Result.Err("bad")`. Matching works like any other enum: `Option.Some(v)`, `Option.None`, `Result.Ok(v)`, `Result.Err(e)`. When the type cannot be inferred from the surrounding annotation, assignment, return type or function parameter, give the constructor explicit type arguments, for example `Option<Int>.None`, `Option<Str>.Some("hi")`, `Result<Int, Str>.Ok(1)` or `Result<Int, Str>.Err("bad")`. The names `Option`, `Result`, `Some`, `None`, `Ok` and `Err` are fixed English names, not Sanskrit keywords. The `?` operator is allowed inside a function returning `Option` or `Result`; its operand must have exactly the same concrete type as the function's return type. `Some(x)` and `Ok(x)` unwrap to `x`, while `None` and `Err(e)` return that value from the function immediately. There is no automatic error conversion between different error types, and `?` is rejected in functions returning anything else. `Option` and `Result` values support printing, `==`/`!=`, arrays, struct fields, tuple elements, enum payloads and `Map` values.

**Memory management.** Native binaries collect garbage automatically. Runtime strings, array handles and their slot buffers, map handles and their entry buffers, heap copies of structs/enums stored in arrays, maps or tuples, tuple objects and temporary buffers all go through a conservative mark-sweep collector built into the generated C; the interpreter uses Rust's reference counting. Collection runs when allocated bytes pass a threshold, scans the C stack and saved registers for roots, then frees unreachable blocks. There is no manual `free`, no ownership or borrow checker, and no `Drop`-style destructor. For debugging, `RAM_GC_LOG=1` prints collection statistics to stderr, and `RAM_GC_THRESHOLD=<bytes>` lowers the minimum collection threshold (the default is 8 MiB). Because roots are found conservatively, an old pointer left in an unused stack slot can keep an object alive a little longer than a precise collector would.

**I/O and conversions.** `args()` returns the command-line arguments as `[Str]`. `read_line()` reads a line from stdin without the newline (empty string at EOF). `read_all()` reads everything left on stdin until end of input (empty string if nothing is left). `read_file`, `write_file`, `append_file`, `remove_file` and `file_exists` cover whole-file text work (append creates the file if needed). `read_lines` reads a UTF-8 file into a `[Str]` of lines; a trailing newline does not add an extra empty line, and CRLF line endings are stripped. `write_lines` writes a `[Str]` of lines back out, adding a newline after each one and replacing the file (an empty array gives an empty file). `env(name)` returns an environment variable's value or `""` if it is unset, and `env_exists(name)` says whether it is set at all (so you can tell unset from empty). `to_str`, `to_int` and `to_float` convert between scalars and strings. `is_int` and `is_float` check whether a string would convert without stopping the program, so input can be checked before calling `to_int`/`to_float`. `exit(code)` ends the program with a status code. File and parse failures are runtime errors.

**Math helpers.** Alongside `abs` and `sqrt`: `floor`, `ceil` and `round` take a `Float` and return an `Int` (`round` sends halves away from zero); `min` and `max` take two `Int`/`Float` values, keep `Int` when both are `Int`, and otherwise return `Float`.

**Maps.** `Map<V>` is a built-in string-keyed dictionary with values of type `V` (keys are always `Str`). Create one with an explicit value type, or let the type come from an annotation:

```ram
let mut scores: Map<Int> = Map<Int>()
map_set(scores, "ram", 10)
map_set(scores, "sita", 20)
println(map_get(scores, "ram"))   // Option.Some(10)
println(map_has(scores, "ram"))   // true
println(map_keys(scores))         // [ram, sita]
println(map_values(scores))       // [10, 20]
println(len(scores))              // 2
for k in scores { println(k) }    // keys in insertion order
```

`Map()` (with no type argument) works when an annotation or surrounding expected type supplies `V`, as in `let mut m: Map<Int> = Map()`. `Map<Unit>` is rejected. Re-setting an existing key keeps its position and replaces its value. `map_get` and `map_remove` return `Option<V>`; `map_remove` shifts the remaining entries so insertion order stays stable. `map_keys` returns `[Str]`, `map_values` returns a new `[V]`, and `map_clear` removes every entry. `map_set`, `map_remove` and `map_clear` mutate the map and require their first argument to be a mutable Map variable (`let mut`/`cara`); `map_get`, `map_has`, `map_keys` and `map_values` only read. Maps are reference values: assigning a map or passing it to a function shares the same entries, so a mutation through one handle is visible through the other. Equality (`==`/`!=`) compares maps structurally and ignores insertion order, including when values are structs, enums, arrays or nested maps. Maps can be struct fields, enum payloads, tuple elements, array elements and generic type arguments (`fn count<V>(m: Map<V>) -> Int`). `for k in map` yields keys; do not rely on modifying a map while iterating over it. Maps use linear key lookup for now and have no ordering comparison or custom key type.

**Modules and visibility.** A named import loads another RAM file as a real module:

```ram
agama "lib/geometry.ram" as jyamiti
upayoga jyamiti.duri as antaram
upayoga jyamiti.Bindu

dhruva sthana = jyamiti.bindu(3, 4)
dhruva kendra = Bindu { x: 0, y: 0 }
likh_pankti(antaram(kendra, sthana))
```

`import "path.ram" as name` (or `agama ... as name`) resolves the path relative to the importing file. Only top-level declarations marked `pub` / `prakasha` are exported; functions, structs and enums are private by default. Reach exported functions as `name.fn(...)`, structs as `name.Type`, enum variants as `name.Enum.Variant(...)` or `name.Enum.Variant` (for unit variants), and use `name.Type` in type annotations. Qualified struct literals (`name.Type { ... }`), qualified destructuring patterns (`let name.Type { ... } = value`) and qualified enum patterns (`name.Enum.Variant(x)`) work too. `use` / `upayoga name.item` brings one exported item into the current file's bare namespace, optionally renamed with `as` (`use name.item as local`); `use name as short` gives a module alias another short name. `as` is a contextual word, so it can still be used as an ordinary identifier.

Imports, `use` and `pub` are top-level only. A public struct or enum exports its fields or variants as a whole; there is no per-field or per-variant visibility. There are no public module-level variables, no re-exports, and `use` paths are limited to one dot (`use module.item`) for now. An alias or used name must not collide with another module alias or a visible local declaration. Named imports are private to the importing file.

Each canonical file is loaded once even if several files import it or one file uses several aliases. Its top-level statements run once, in import order, inside the module's own scope, so private top-level bindings in different modules may share a name without colliding. Import cycles are rejected with the file chain. Compile-time semantic errors from imported code report the imported file and line, and runtime errors do the same when they carry a line number.

`import "path.ram"` without `as` is the older open import, kept unchanged for compatibility. It has flat-include behaviour: all declarations from the target (and its own open imports) become visible by bare name, `pub` markers are ignored, and the target's top-level statements run once at the import site. Name collisions in an open import are reported. Use named modules for new code.

**Formatting.** `fmt("{} is {}", name, value)` replaces `{}` in order. `{0}` picks an argument by index, and `{{` / `}}` give literal braces. Arguments can be `Int`, `Float`, `Bool` or `Str`; every argument has to be used.

### Builtins

| English | Romanized Sanskrit | Devanagari | Notes |
|---|---|---|---|
| `print` / `println` | `likh` / `likh_pankti` | लिख् / लिख्_पङ्क्ति | print values, with or without a newline |
| `len` | `maap` | माप | code points in a string, array length, or Map entry count |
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
| `map_set` | `kosh_nikshepay` | कोश_निक्षेपय | insert or replace a key in a mutable `Map` (ModernCoinage; `kosa` storehouse + `niksip` deposit) |
| `map_get` / `map_remove` | `kosh_praap` / `kosh_apanay` | कोश_प्राप् / कोश_अपनय | look up / remove a key, returning `Option<V>` (ModernCoinage) |
| `map_has` | `kosh_asti` | कोश_अस्ति | whether a key is present in a `Map` (ModernCoinage) |
| `map_keys` / `map_values` | `kosh_kunjikah` / `kosh_mulya` | कोश_कुञ्जिकाः / कोश_मूल्य | all keys as `[Str]` / all values as `[V]`, in insertion order (ModernCoinage) |
| `map_clear` | `kosh_rikt` | कोश_रिक्त | remove every entry from a mutable `Map` (ModernCoinage) |
| `sort` | `kramay` | क्रमय | new ascending-sorted copy of an `[Int]`, `[Float]` or `[Str]` array |
| `reverse` | `viparyay` | विपर्यय | new array with the elements in reverse order |

IAST forms from `src/builtins.rs` are accepted as well. Matching is by exact code points; there is no Unicode normalization yet. User-defined functions can shadow builtins.

### Keywords

| English | Romanized Sanskrit | Devanagari |
|---|---|---|
| `fn` / `struct` / `import` | `kriya` / `rachana` / `agama` | क्रिया / रचना / आगम |
| `use` / `pub` | `upayoga` / `prakasha` | उपयोग / प्रकाश |
| `enum` / `match` | `varga` / `milana` | वर्ग / मिलन |
| `let` / `let mut` | `dhruva` / `cara` | ध्रुव / चर |
| `if` / `else` | `yadi` / `anyatha` | यदि / अन्यथा |
| `while` / `for` / `in` | `yavat` / `prati` / `madhye` | यावत् / प्रति / मध्ये |
| `return` / `break` / `continue` | `phala` / `viram` / `punah` | फल / विरम् / पुनः |
| `true` / `false` | `satya` / `asatya` | सत्य / असत्य |
| `Int` / `Float` / `Bool` / `Str` / `Unit` | `purnanka` / `dashamsha` / `tarka` / `vakya` / `shunya` | पूर्णाङ्क / दशांश / तर्क / वाक्य / शून्य |

`src/lexicon.rs` carries the full table with glosses and a tier for each word (Classical, ModernExtension, or ModernCoinage). Some words are old words given a new technical meaning (`kriya` for function, `rachana` for struct, `varga` for enum, `milana` for pattern matching); `purnanka` and `dashamsha` are modern formations. `upayoga` for selective imports and `prakasha` for public visibility are marked ModernExtension. IAST spellings such as `āgama` and `prakāśa` are accepted as well. They are labelled that way rather than passed off as classical usage.

Newlines and semicolons both terminate statements. `./target/release/ram emit-c <file>` is the easiest way to see what the native backend does.

## Not done yet

- **Memory model.** Memory is collected automatically, but there is no ownership/borrowing, deterministic destruction, weak references, finalizers or manual GC control. The native collector is a conservative mark-sweep scanner, not a precise moving or generational GC, so some stale roots can delay reclamation and pause times are not tuned. The interpreter relies on `Rc`; RAM values cannot currently form cycles, so it does not need a cycle collector.
- **Tuples.** Tuples are immutable and are read only with literal `.0`/`.1` indexes. Tuple and struct destructuring works in `let`, but there are no tuple or struct patterns in `match`, no destructuring in function parameters, no `()` unit literal, and no ordering comparison on tuples. `sort` rejects arrays of tuples because `sort` still only handles `[Int]`, `[Float]` and `[Str]`.
- **Error handling.** `Option<T>`, `Result<T, E>` and `?` are in, but there are no exceptions, no automatic error conversion or `From`-style trait, and `?` only works when the operand's concrete type exactly matches the enclosing function's return type. `is_int` and `is_float` let you pre-check number text, but bad files, bad conversions and other builtin failures still stop the program with a runtime error. `Option`/`Result` constructor names and variants are English-only; there are no Sanskrit aliases for them yet.
- **Strings.** No methods, padding, or Unicode whitespace trimming. `trim`, `trim_start` and `trim_end` only strip ASCII whitespace, and `to_upper`/`to_lower` only change ASCII letters (there is no Unicode case mapping yet). `fmt` takes scalars only, not arrays or structs. `starts_with`/`ends_with`/`replace` match exact code-point sequences, not grapheme clusters or case-insensitive text. `for ch in s` also yields code points, so combining marks and emoji modifiers come out as separate iterations.
- **Files.** `file_exists` means the path can be opened as a file (directories and special files may differ between interpreter and Windows); no directory listing, rename, metadata, or binary mode. `append_file` appends text without adding a newline itself. `remove_file` removes files, not directories. `read_lines` splits on `\n` only (a lone `\r` is not a separator) and strips one trailing `\r` from each line; `write_lines` always puts a newline after every line (join with `sanyojay`/`join` and use `write_file` if you need exact bytes).
- **Environment.** `env` cannot tell an unset variable from an empty one by itself; use `env_exists`. There is no way to set or unset variables from RAM. The interpreter errors on non-UTF-8 values, while native code returns the raw bytes.
- **Maps.** `Map<V>` keys must be `Str`; there are no integer/struct keys, custom hash/equality, ordering comparison, bulk `insert`/`get` with default, or iteration over key/value pairs (iterate keys and use `map_get`). Lookup is linear in the number of entries, so very large maps are slower than a hash table would be. Mutating operations (`map_set`, `map_remove`, `map_clear`) require a mutable variable holding the map; an indexed map expression or struct field cannot be passed directly, and there is no index syntax like `m[k] = v`. Map values cannot be `Unit`.
- **Array helpers.** `sort` only takes `[Int]`, `[Float]` or `[Str]` and has no custom comparator; `[Bool]`, struct arrays, enum arrays and nested arrays are rejected by `sort`. `reverse` and slices copy the outer array's slots, so on arrays of structs, enums or nested arrays the native backend shares per-element heap copies or inner array handles between the old and new arrays (neither backend lets you mutate a struct or enum in place inside an array, and inner arrays already have reference semantics). `contains`/`index_of` search arrays of any element type now, but there is no binary search, `filter` or `map`.
- **Structs.** No methods, empty structs, or recursive by-value structs (use an enum for recursive data). `arr[0].x = v` is not supported; read the element, change the copy, and assign it back. Struct equality is structural and works for all fields of the same concrete type; struct copies containing arrays still share those arrays.
- **Enums and match.** Payload patterns only bind or match literals/wildcards directly; nested payload patterns such as `Shape.Boxed(Option.Some(p))` are not supported (bind the field and match it in a second `match`). Match only inspects enums, not structs or tuples, and or-pattern alternatives cannot bind names (use `_` for payload fields). Literal payload patterns are refutable and never count toward exhaustiveness, even `satya`/`asatya` together on a `Bool` field; add a binding or `_` arm for the variant. Exhaustiveness and unreachable arms are checked statically whenever the scrutinee's enum type is known (all native programs, and interpreter matches whose type can be inferred). Guarded arms do not count toward coverage either. If the interpreter cannot infer the enum type, for example a match on an untyped parameter, the same check runs when the match is reached; the generated runtime fallback for an unmatched value is still `no match arm matched`. Enum equality (`==`/`!=`) only compares two values of the same enum type; there is no ordering comparison. The interpreter's pre-run check covers patterns and coverage, not every arm's result type or guard type, so those can still pass `ram run` and fail when reached while `ram check` rejects them.
- **Modules.** Named modules, `pub` visibility, `use`, aliases and qualified types/enums are in, but one file is still one namespace. There are no nested modules or multi-dot import paths, no re-exports or public module-level variables, and no per-field or per-variant visibility. There is no package manager, dependency versioning, conditional compilation or separate interface file. A public struct or enum (including a generic one) exposes all of its fields or variants. Legacy open imports ignore `pub` and flatten declarations into the importer, so mixing open and named imports of the same file can still surface naming collisions; prefer named modules for new code. Runtime errors from imported code show the file name only when the underlying error carries a line number.
- **Generics.** Generic structs, enums and functions are supported and monomorphized per concrete type. There are no type constraints/bounds, associated types, higher-kinded types, variance annotations, existential/dynamic dispatch or return-type-only inference. A generic function type parameter that appears only in the return type must be supplied explicitly at the call site (`make<T>()`). Generic struct literals and enum constructors need explicit type arguments or an expected type; field values alone are not used to infer a struct's type parameters. Generic recursion is only possible through enums (not by-value structs).
- **Missing language features.** Closures, traits/interfaces, macros, iterators, nested module hierarchies, concurrency, FFI, owned/borrowed types, and a broader standard library (including path helpers and directory listing). Loop labels only attach to `while` and `for` (not to `if` or plain blocks), and nested loops may reuse a label, in which case the innermost matching loop wins.
- **Number parsing.** `is_int`/`is_float` follow the same rules as `to_int`/`to_float` in the same backend: surrounding whitespace is allowed, `Float` parsing accepts `inf` and `nan`, and out-of-range integers are rejected. The interpreter trims Unicode whitespace; the native runtime trims ASCII whitespace only. The native `strtod` also accepts a few C spellings the interpreter rejects, such as hex floats (`0x1p3`) and NaN payloads (`nan(x)`).
- **Float printing.** Native uses `%.15g`, the interpreter uses Rust's formatting, so long or irrational values can differ in the last digits.
- **Small things.** No negative indexing. Slices need both bounds (`a[0..n]`, not `a[n..]`). `%` is integer-only. The native backend supports GNU statement expressions, so a strict ISO C compiler may not accept its output. The interpreter lets function parameters omit types; the native backend does not.

## How it's built

```
source files ──► loader (lex + parse each file, resolve imports/visibility) ──► flat AST
                                                                                 ├──► interpreter (`ram run`)
                                                                                 └──► type check + C codegen ──► clang/gcc (`ram build`)
```

| Path | What it does |
|---|---|
| `src/lexicon.rs` | keyword table and lookup |
| `src/builtins.rs` | builtin names and aliases |
| `src/lexer.rs` | Unicode-aware lexer |
| `src/parser.rs`, `src/ast.rs` | parser and language-neutral AST |
| `src/loader.rs` | loads files, resolves open/named imports, visibility, aliases and module initialization order |
| `src/match_check.rs` | shared match pattern/exhaustiveness checks |
| `src/interp.rs` | interpreter |
| `src/codegen.rs` | static checks, generic function/struct/enum monomorphization, built-in enum and map helpers, C runtime helpers (including the conservative GC and tuple helpers), C generation |
| `src/main.rs` | CLI: `run`, `build`, `check`, `emit-c`, `version` |
| `tests/cli.rs` | end-to-end tests against both modes |

Both backends enforce the same type, mutability, and return rules. Every example is built natively and compared against the interpreter in `cargo test`, along with error cases.

## Roadmap

- A RAM-written lexer/parser and self-hosted compiler pieces, now that modules and visibility are in place; then nested modules, re-exports and a small package/stlib story.
- Generic constraints/bounds and higher-order abstractions once closures and traits exist.
- Closures, `match` patterns for tuples/structs and nested enum payloads, and function-parameter destructuring.
- Higher-order array helpers (`map`/`filter`) once closures exist, and more of a standard library: math, text, path/file helpers.
- Tighter control over memory when needed (weak references, explicit collection hints or an ownership layer), without giving up the simple default.
- Terminal helpers for TUI apps, then platform bindings for GUI/mobile later.
- Performance work and an LLVM backend option.
- Tooling: `.ram` editor highlighting/association, REPL, formatter.

## License

MIT
