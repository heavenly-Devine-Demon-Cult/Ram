# RAM

**Sanskrit within, speed without.**

> **Warning: beta software.** RAM is an early beta. It is fine for small programs, experiments and learning, but the language, syntax, builtins, manifests and generated C can still change without notice. There are real gaps too (dynamic trait objects cover object-safe traits only, project dependencies are path/git based with no registry or semver constraints yet, and there are no nested module hierarchies or GUI yet). Please don't use it for anything important.

RAM is an independent, general-purpose programming language written in Rust. Its keywords come from Sanskrit, and the default style is plain Romanized Sanskrit (`kriya`, `yadi`, `phala`). English keywords (`fn`, `if`, `return`) are just as valid. IAST spellings (`kriyā`) and Devanagari (`क्रिया`) work too. All of them are resolved in the lexer, so `kriya`, `fn` and `क्रिया` compile to the same thing.

There is a tree-walking interpreter for quick runs and a C backend that emits C11 and builds a native binary with clang or gcc. The compiler has no external crates.

## Status

Version **0.42.0**. It is usable for real console and networked programs now: arguments, stdin (including reading all of it), input validation, fallible string-to-number parsing, Unicode code point helpers, system and data builtins for bytes, hex/Base64/UTF-8, lexical paths, filesystem operations, processes, environment variables, UTC time, text padding and hashing/HMAC/random bytes, a built-in `std:json` module, TCP/UDP sockets with timeouts, embedded `std:url` and `std:http` modules, file read/write/append/remove and line-by-line reading/writing, string functions, ASCII case conversion, string repetition and iteration, formatting, math helpers, array sorting/reversing/searching, eager higher-order array helpers, lazy iterator pipelines and the `Iterator`/`IntoIterator` protocol over arrays, strings, maps, ranges and user-defined types, project manifests with path and git dependencies, deterministic lockfiles, package imports, build caching, a dual-mode test runner with assertion helpers, Markdown API docs and `.ram` VS Code highlighting, labelled loops, structs, enums with pattern matching and non-scalar payloads, built-in `Option`/`Result` with `?`, generic functions, user-defined generic structs and enums with explicit type arguments, traits with default methods, generic traits, associated types, mutable receivers, generic bounds, static dispatch, user-defined operator traits and object-safe dynamic trait objects (`dyn`/`prakara`), string-keyed `Map` collections, destructuring `let`, rich nested patterns in `match`, function-parameter destructuring, tuples, first-class functions and closures, automatic memory management in native builds, and named modules with visibility and selective imports all work in both the interpreter and native builds.

It is not finished. There is no GUI or terminal UI layer yet, closures currently capture by immutable snapshot, generic functions cannot be used as bare values, and dynamic trait objects are limited to object-safe traits without associated types or mutable receivers; there are still no higher-kinded types or associated type defaults yet. See [Not done yet](#not-done-yet) for the full list.

0.42.0 is the networking and web foundations release. It adds 18 socket builtins with English canonical names, Romanized Sanskrit aliases and IAST/Devanagari spellings, implemented in both the interpreter and the native POSIX runtime: TCP `tcp_connect(host, port, timeout_ms)`, `tcp_listen(host, port)`, `tcp_accept(listener, timeout_ms)`, `tcp_read(socket, max_bytes, timeout_ms)`, `tcp_read_bytes`, `tcp_read_until(socket, delimiter, max_bytes, timeout_ms)`, `tcp_read_exact(socket, count, timeout_ms)`, `tcp_write(socket, text, timeout_ms)`, `tcp_write_bytes(socket, bytes, timeout_ms)`, `tcp_shutdown(socket, "read"|"write"|"both")`, `tcp_close(socket)`, `tcp_local_port(socket)`, `tcp_local_addr(socket)` and `tcp_peer_addr(socket)`; UDP `udp_bind(host, port)`, `udp_send_to(socket, host, port, text, timeout_ms)`, `udp_recv_from(socket, max_bytes, timeout_ms)` and `udp_close(socket)`. Handles, ports and counts use `Result<Int, Str>`; text reads return `Result<Str, Str>`, byte reads return `Result<[Int], Str>`, close/shutdown return `Result<Bool, Str>`, and `udp_recv_from` returns `Result<(Str, Str, Int), Str>` with payload, source host and source port. A timeout of `-1` waits indefinitely, non-negative values are milliseconds and values below `-1` fail; text I/O rejects NUL and invalid UTF-8, partial reads/writes are handled explicitly, and EOF behaviour differs deliberately between `tcp_read`/`tcp_read_bytes` (empty), `tcp_read_until` (error) and `tcp_read_exact` (error on premature EOF). The release also adds embedded `std:url` and `std:http` modules in pure RAM alongside `std:json`. `std:url` parses/formats absolute URLs with userinfo, IPv4/hostname or bracketed IPv6 hosts, optional ports, path/query/fragment, percent encoding/decoding, query parsing/building and path segments, with Romanized Sanskrit aliases such as `vishleshan`, `rachna`, `prashna_grah`, `prashna_kosh`, `pratishat_lekha`, `pratishat_patha`, `marg_vibhaj` and `prashna_lekha`. `std:http` provides `Request`/`Response`, ordered tuple headers, case-insensitive header lookup/set, request/response head parsing and serialization, `Content-Length` and chunked bodies, close-delimited response bodies, `:param` and trailing `*` route matching, target splitting, text/HTML/JSON/redirect helpers, `send_request` and Romanized Sanskrit aliases (`anurodh`, `phalak`, `anurodh_vishleshan`, `phalak_vishleshan`, `anurodh_preray`, `path_melan`, and others). New paired examples are `web_url_http.ram`/`web_url_http_en.ram`, `net_tcp_echo.ram`/`net_tcp_echo_en.ram`, `net_http_json_server.ram`/`net_http_json_server_en.ram` and `net_http_json_client.ram`/`net_http_json_client_en.ram`. Limitations are explicit: TLS is not implemented or faked in 0.42.0 and is deferred to the later FFI/native-backend phase; URL handling has no relative-reference resolution, IDN/punycode, advanced normalization or form/multipart encoding; HTTP is one request/response per connection with no keep-alive loop, pipelining, compression, multipart, binary bodies, HEAD-specific body suppression or HTTP/2; sockets are POSIX-only in native builds (Android/Termux verified), not Windows; and interpreter/native socket handles are separate opaque integer spaces, not comparable across backends. 0.41.0 was the system and data standard library release. It adds 42 builtins with English canonical names, Romanized Sanskrit aliases and IAST/Devanagari spellings, implemented in both the interpreter and native runtime: bytes/encoding (`str_to_bytes`, `bytes_to_str`, `bytes_to_hex`, `hex_to_bytes`, `bytes_to_base64`, `base64_to_bytes`, `utf8_valid`), lexical `/` path helpers (`path_join`, `path_basename`, `path_dirname`, `path_extension`, `path_normalize`), filesystem operations (`list_dir`, `make_dir`, `make_dir_all`, `remove_dir`, `remove_dir_all`, `rename_path`, `copy_file`, `file_size`, `is_file`, `is_dir`, `path_exists`, `cwd`, `set_cwd`), process and environment helpers (`run_command`, `command_output`, `set_env`, `unset_env`), UTC time (`now_secs`, `now_ms`, `sleep_ms`, `format_utc`, `parse_utc`), text helpers (`lines`, `pad_start`, `pad_end`, `is_ascii`), and cryptographic primitives (`sha256`, `hmac_sha256`, `random_bytes`, `constant_time_eq`). It also introduces embedded standard modules imported with `agama "std:json" as json` (or `import`): `std:json` is a pure-RAM strict RFC 8259 parser/serializer with explicit `Json` values, deterministic 1-based character error positions, compact deterministic output, insertion-ordered objects, `parse`/`stringify`/`kind`/`get`/`at`, and `vishleshan`/`rachna` aliases. New paired examples are `stdlib_system.ram`/`stdlib_system_en.ram` and `stdlib_json.ram`/`stdlib_json_en.ram`. Limitations are documented below: the native system APIs are POSIX-oriented and currently verified on Android/Termux; there is no regex engine, local-time/zone support, encrypted or authenticated crypto, TLS, or structured error type yet, and `std:json` has no pretty printer, schema binding, comment/trailing-comma extension or duplicate-key rejection. 0.40.0 was the project, package, build and test system release. `ram new <dir>` and `ram init [dir]` create a standard `src/`, `tests/`, `examples/` layout with a `ram.toml` manifest and `.gitignore`; `ram.toml` supports `[package]` (`name`, `version`, optional `entry`/`src`), deterministic `[dependencies]` with `path` or `git` plus optional `rev`, and `[build]` options (`opt = "O0".."O3"|"Os"`, `keep_c`). Dependencies are validated for missing paths, cycles, duplicate names from different sources and bad manifests; `ram.lock` records the sorted root/path/git graph with exact git commits, and `.ram/deps/git/` caches checkouts. Inside a project, `ram run`, `ram build`, `ram check`, `ram emit-c` and `ram doc` default to the package entry, and `ram build` emits `target/<package>` using a cache under `.ram/cache/` keyed by generated C, compiler/runtime version, target and build options. `ram check --all` checks `src/`, `tests/` and `examples/`. Package-local and dependency imports use `import "pkg:package/file.ram" as alias` (including transitive path dependencies and package names from `ram.toml`); existing relative and open imports are unchanged. `ram test` discovers `tests/**/*.ram` top-level functions named `test_*` with no parameters returning `Unit` or `Result<_, Str>`, runs each in a fresh interpreter and, by default, in an isolated native process through a generated dispatch harness, with `--interp`, `--native` and `--filter` options and per-mode failure reports. Assertion builtins `assert`/`pratijna` and `assert_eq`/`samata_pariksha` (Romanized Sanskrit; IAST and Devanagari spellings accepted) work in both modes, with optional failure messages and left/right values printed when `assert_eq` fails. New paired examples are `testing_assertions.ram`/`testing_assertions_en.ram`. Limitations are honest: there is no package registry, semver constraint solver, workspaces, dev-dependencies, optional features or automatic lock refresh command yet; git dependencies require the `git` command; dependencies are exact-name imports with no version selection, and the build cache stores compiled binaries rather than incremental compiler artifacts. 0.39.0 was the dynamic trait objects and operator traits release. User-defined struct and enum types can implement the reserved operator traits `Add`, `Sub`, `Mul`, `Div`, `Neg`, `Eq`, `Ord` and `Display`; `+`, `-`, `*`, `/`, unary `-`, `==`/`!=` and `<`/`<=`/`>`/`>=` desugar to trait method calls, including compound assignment. Primitive, string, array, map and tuple operators keep their built-in behavior, and operator traits cannot override built-in types. `==`/`!=` use an explicit `Eq` impl when present and otherwise preserve structural equality. Object-safe traits can also be used behind `dyn Trait` (`prakara Trait` in Romanized Sanskrit), with automatic coercion from concrete implementations in annotations, parameters, returns, struct fields, tuples, arrays and maps. Native builds use a heap handle plus vtable thunks with a conservative-GC-traced payload; the interpreter mirrors dispatch, and explicit `Trait.method(object, ...)` calls and `Display.show` work in both. Trait objects are limited to non-generic, object-safe traits with no associated types, no generic methods, no `Self` in argument/return positions and no mutable receivers; `Iterator` and operator traits are therefore not `dyn`-compatible yet. New paired examples are `operator_traits.ram`/`operator_traits_en.ram` and `traits_dyn.ram`/`traits_dyn_en.ram`, and `ram doc` describes both features. 0.38.0 was the lazy iterators and collection protocol release. Arrays, strings, maps and numeric ranges produce lazy single-pass `Iterator<T>` values (`array.iter()`, `string.iter()`, `map.iter()` yielding `(Str, V)` tuples, and `range(start, end)` / `shreni(start, end)`). Composable lazy adapters `map`, `filter`, `flat_map`, `take`, `skip`, `zip`, `chain` and `enumerate` build pipelines without intermediate arrays, and `next`, `collect` (to an array) and `collect_map` (from `(Str, V)` tuples to a `Map`) consume them. `for` loops work directly over built-in iterators and desugar through the built-in `IntoIterator.into_iter()` and `Iterator.next()` traits for user-defined types, while preserving labelled `break`/`continue`; `for k in map` still iterates keys for compatibility. The existing eager helpers (`map`, `filter`, `flat_map`, `any`, `all`, `find`, `reduce`, `sort_by`) remain unchanged. Romanized Sanskrit method aliases include `avritti`, `pratyek_parivartay`, `pratyek_chayana`, `pratyek_vistara`, `grah`, `tyaj`, `yugm`, `shrinkhala`, `ganay`, `uttara`, `sangrah` and `sangrah_kosh` (with IAST and Devanagari spellings). `ram doc` now also prints a Standard Iterator Protocol section. 0.37.0 was the traits v3 release. Traits may take type parameters and bounds (`trait Convert<T>`, `impl Convert<Str> for Point`), declare associated types (`type Item`) used through projections (`Self::Item`, `T::Item`) and associated-type bindings in bounds (`I: Sequence<Item = Int>`), and declare mutable receivers (`mut self` / `cara self`) that update mutable variables, struct fields, primitives, enums and array/map handles in place with lvalue/place checks. Explicit generic trait calls such as `Convert<Str>.convert(p)` disambiguate multiple impls, and generic impls, trait default methods, module exports and `ram doc` understand the new forms. 0.36.0 was the standard library and tooling release. It added fallible conversions `try_to_int` / `try_to_float` (returning `Option<Int>` / `Option<Float>`), plus UTF-8-aware `codepoint(string, index)` and `from_codepoint(code)` for working with Unicode code points, with Romanized Sanskrit aliases `purnanka_pariksha`/`pūrṇāṅka_parīkṣā`, `dashamsha_pariksha`/`daśāṃśa_parīkṣā`, `varnanka`/`varṇāṅka` and `varnanka_akshara`/`varṇāṅka_akṣara`. The `ram doc <file.ram>` command loads and checks a program and prints Markdown API documentation for its root functions, structs, enums, traits (marking default bodies) and impls, leaving imported module declarations out. `editors/vscode` added a dependency-free VS Code/VSCodium extension that associates `.ram` files with the `ram` language and highlights English, Romanized Sanskrit, IAST and Devanagari syntax. 0.35.0 was the iterators and collections release: eager `any`/`all`/`find`/`flat_map` helpers alongside `map`/`filter`/`reduce`/`sort_by`. 0.34.0 was the traits v2 release: default trait method bodies, overrides, generic impl defaults and `Self` in default bodies and local annotations. 0.33.0 was the pattern matching and destructuring completion release: nested enum/tuple/struct/literal/or patterns, shared exhaustiveness checking, function-parameter destructuring and `Bool` coverage. 0.32.0 was the traits and generic bounds release (static dispatch, `T: Trait + Other` bounds, generic impls and `Self` in method signatures). 0.31.0 added first-class functions, closures and higher-order `map`/`filter`/`reduce`/`sort_by`; 0.30.0 added generic data types (`Box<T>`, `List<T>`, explicit type arguments and generic modules); 0.29.0 added named modules and visibility; 0.28.0 added `Map<V>` and destructuring `let`; 0.27.0 added `Option`/`Result` with `?` and generic functions; 0.26.0 added automatic memory management and tuples; 0.25.0 added nested arrays and deep structural equality. Earlier releases added enum arrays, literal payload patterns, guards and or-patterns, match checking, enums, imports, formatting, files, and the rest of the console basics.

## Quick start

```sh
cd MyProjects/ram
cargo build --release

./target/release/ram run examples/fib.ram
./target/release/ram run examples/functions.ram
./target/release/ram run examples/higher_order.ram
./target/release/ram run examples/traits.ram
./target/release/ram run examples/traits_default.ram
./target/release/ram run examples/traits_v3.ram
./target/release/ram run examples/operator_traits.ram
./target/release/ram run examples/traits_dyn.ram
./target/release/ram run examples/testing_assertions.ram
./target/release/ram run examples/stdlib_system.ram
./target/release/ram run examples/stdlib_json.ram
./target/release/ram run examples/iterators.ram
./target/release/ram run examples/iterators_lazy.ram
./target/release/ram run examples/rich_patterns.ram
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

# see the generated C, generate API docs, or just type-check
./target/release/ram emit-c examples/tour.ram
./target/release/ram doc examples/traits_default.ram
./target/release/ram doc examples/traits_v3_en.ram
./target/release/ram doc examples/iterators_lazy_en.ram
./target/release/ram doc examples/traits_dyn_en.ram
./target/release/ram check examples/tour.ram

# create and run a project (run from the repository root)
./target/release/ram new demo_app
cd demo_app
../target/release/ram run
../target/release/ram test
../target/release/ram build
./target/demo_app
cd ..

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

`examples/` has more: arrays, nested arrays, tuples, structs, enums, literal patterns, rich nested patterns and parameter destructuring, enum arrays, `Option`/`Result`, generic functions, generic structs and enums, `Map` collections, destructuring, first-class functions and closures, eager higher-order array helpers, lazy iterator pipelines and custom `Iterator`/`IntoIterator` implementations, traits with default methods, generic traits with associated types and mutable receivers, generic bounds and static dispatch, equality and search, slices, string builtins, text helpers, string iteration, formatting, I/O, input validation, line files, environment variables, system/data stdlib helpers and JSON parsing/serialization, TCP/UDP sockets, URL/HTTP parsing, routing and small HTTP JSON/TCP echo servers and clients, labelled loops, open imports, named modules with visibility, and a pure-English version of each. IAST and Devanagari examples are there as well (`examples/devanagari.ram`, plus IAST tests in `tests/cli/`).

## What works

**Types and variables.** `Int` (64-bit), `Float`, `Bool`, `Str` (immutable UTF-8), `Unit`, structs, enums, user-defined generic structs and enums, the built-in generic enums `Option<T>` and `Result<T, E>`, the built-in `Map<V>` collection, tuples `(A, B, ...)`, function types `fn(A, B) -> R`, and typed arrays `[T]` where `T` is any type, including another array, tuple, `Option`, `Result`, `Map`, function type or user struct/enum. Bindings are immutable by default (`dhruva` / `let`); use `cara` / `let mut` for mutable ones. Type annotations on bindings are optional and inferred.

**Tuples.** Fixed-size groups written `(1, "a", true)` with a one-element form `(42,)`; the trailing comma is what makes it a tuple instead of a parenthesised expression. Read elements with a literal index: `t.0`, `t.1`. A tuple can be stored in a variable, struct field, array or another tuple, passed to a function and returned from one; its type is written `(Int, Str)`. Tuples are immutable, and elements can be any non-`Unit` type. `==` and `!=` compare tuples deeply and structurally, printing prints `(1, a, true)`, and arrays of tuples work with indexing, `push`/`pop`, `for`, `reverse`, `contains` and `index_of`. Tuples are values, so putting one in an array shares an immutable tuple rather than letting one element change another. `let (a, b) = t` destructures tuples (including nested ones), and tuple patterns work in `match` and function parameters; there is no `()` unit expression and no ordering comparison on tuples.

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

Struct patterns use field shorthand (`Point { x, y }`), can rename a field with `field: binding` (`Point { x, y: py }`), and can nest tuple or struct patterns. `_` ignores a position or field. Duplicate binding names are rejected. Add one annotation for the whole value if needed: `let (m, s): (Int, Str) = (5, "paanch")`. All names in one pattern share the `let`/`let mut` mutability. The same tuple/struct patterns (including nested ones and generic struct patterns such as `Box { value }`) can destructure parameters of named functions, for example `fn pair_sum((a, b): (Int, Int)) -> Int` or `fn origin(Point { x, y }: Point) -> Bool`. Lambda parameters and `for` loop variables are still plain names.

**Operators and control flow.** `+ - * / %`, unary `-`, `!`, comparisons, `&&` and `||` with short-circuiting, and `= += -= *= /= %=`. `if`/`yadi` and `else`/`anyatha` can be statements or expressions. Loops are `while`/`yavat`, `for x in a..b`, `for x in xs`, and `for ch in s` over a string, with `break`/`viram` and `continue`/`punah`. A `while` or `for` loop can be labelled by putting `name:` in front of it, and then `break name` or `continue name` targets that outer loop. Labels are plain identifiers, and a jump to a label that is not an enclosing loop is an error.

**Functions.** `fn`/`kriya`, recursion, tail-expression returns, and top-level definitions that can be called before they appear in the file. Parameters are typed, which is required by the native backend. `kriya` is also accepted inside function types and anonymous functions, so Sanskrit and English forms compose the same way.

**First-class functions and closures.** A function type is written `fn(Int, Str) -> Bool` (or `kriya(...) -> ...`); an omitted `-> T` means `-> Unit`. Named functions can be used as values (`let f = add;`, `let g = module.add;`, `use module.add as plus;`), called through variables, fields, tuple indexes or array elements (`f(1, 2)`, `job.f(4)`, `functions[1](6)`, `(fn(x: Int) -> Int { x })(3)`), passed to other functions and returned from them. Anonymous functions use `fn(x: Int) -> Int { x + 1 }` (or the Sanskrit keyword `kriya(x: purnanka) -> purnanka { x + 1 }`). Parameter type annotations are required; omitting the return annotation means `Unit`, so spell out the return type for non-Unit lambdas. Inline lambdas in callback position should annotate both parameter and return types.

Closures capture every visible local binding by value at the moment the closure is created, with the innermost binding winning. Captured bindings are immutable inside the closure, so assigning to a captured variable is rejected. Arrays and maps are still reference values: if the original variable is mutated outside the closure after creation, the closure sees the updated contents, but it cannot call `push`/`map_set` on a captured binding itself. Struct and scalar captures are snapshots. Nested closures and functions returning closures work (`make_adder(5)(8)`, `make_chain(1)(2)(3)`). Generic code can take and return function types, for example `fn twice<T>(x: T, f: fn(T) -> T) -> T`. Bare generic functions are not values because they need concrete type arguments; wrap one in a lambda or call it explicitly instead. Function values may be printed (`<fn>`), and `==`/`!=` compare identity; ordering and arithmetic on functions are rejected. Anonymous functions have no self-name, so use a named top-level function for recursion.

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

**Traits and generic bounds.** A trait declares method signatures, optionally with default bodies, and an impl block supplies or overrides them for a type:

```ram
trait Show {
    fn show(self) -> Str
}

struct Point { x: Int, y: Int }

impl Show for Point {
    fn show(self) -> Str {
        return "Point(" + to_str(self.x) + ", " + to_str(self.y) + ")"
    }
}

fn describe<T: Show>(item: T) -> Str {
    return item.show()
}

let p = Point { x: 3, y: 4 }
println(p.show())          // Point(3, 4)
println(describe(p))       // Point(3, 4)
println(Show.show(p))      // explicit trait-qualified call
```

A trait method may have a default body instead of a semicolon: `fn shout(self) -> Str { return self.show() + "!" }`. A default may call other methods on `self` (required or default), use parameters and local bindings, and mention `Self`. An impl that omits a defaulted method inherits that body; providing the method overrides it, and a method with no default is still required. Default bodies are concretized for the receiver type and, for generic impls, for the impl's type arguments before running or building.

Impl blocks may target structs, enums, primitives, `Option`/`Result` instances or generic types. Generic impls can carry their own bounds, for example `impl<T: Show> Show for Box<T> { fn show(self) -> Str { return "Box(" + self.value.show() + ")" } }`. Generic functions and impl blocks accept one or more bounds on a type parameter (`T: Show + Area`); calling them with a type that does not implement every required trait is rejected. Provided impl methods must match the trait's parameter and return types, and duplicate impls of the same trait for the same type are rejected. Method syntax `value.show()` works when the receiver's type has exactly one matching impl; if two traits declare the same method name, write `Trait.method(value, ...)` to choose. Inside a generic function, a method call on a parameter bounded by a trait that declares that method resolves through the bound first. `Self` is accepted in method signatures, default bodies and return types (the receiver's concrete type), and in local annotations such as `let same: Self = self`; construct concrete values with the concrete type name. Traits use static dispatch through monomorphization by default; explicit `dyn Trait` objects opt into runtime dispatch as described below. Generic traits take type parameters and optional bounds, for example `trait Convert<T> { fn convert(self) -> T }` and `trait Emit<T: Show> { fn emit(self) -> Str }`; an impl supplies concrete arguments (`impl Convert<Str> for Point`) and a bound such as `T: Convert<Str>` checks that the argument type implements the matching impl. A trait can declare associated types with `type Item` and use projections such as `Self::Item` in signatures, default bodies and generic function returns (`fn current<I: Counter>(it: I) -> I::Item`). Each impl must provide every declared associated type once (`type Item = Int`), and bounds can constrain them with `I: Sequence<Item = Int>`. `Self::Item` is accepted in impl method signatures too. Projections are resolved through the concrete impl during monomorphization, so the base type must be known from an annotation, another parameter or an explicit type argument.

When a type implements the same generic trait more than once (for example `Convert<Str>` and `Convert<Int>` for `Point`), unqualified `p.convert()` is ambiguous; write `Convert<Str>.convert(p)` (or `Convert<Int>.convert(p)`) to choose. Module-qualified explicit calls such as `geo.Convert<Str>.convert(p)` work as well, and generic functions can call bounded methods through the bound (`fn render<X, T: Convert<X>>(value: T) -> X { return value.convert() }`).

Trait methods receive `self` by value by default. A method may instead declare a mutable receiver with `mut self` (English) or `cara self` (Romanized Sanskrit; Devanagari `चर self` also works), and trait and impl receiver mutability must agree. Mutable receivers have a pointer ABI in native builds; plain `self` methods keep the existing by-value ABI. Calls require a mutable place: a mutable variable (`let mut a` / `cara a`) or a mutable struct-field chain (`outer.inner.bump()`). Immutable bindings, captured closure bindings, literals/rvalues, function-call results, array elements and other read-only places are rejected where provable in both modes. Rebinding the receiver itself (`self = ...` or `self += 1`) requires a mutable place, while array and map handles keep their existing reference semantics (`impl Append for [Int] { fn add(cara self, v: Int) { push(self, v) } }`). Trait default methods can also have mutable receivers and mutate `self`. Generic trait methods inside impl blocks, associated type defaults and a general borrow checker are not supported yet. Dynamic trait objects support a conservative object-safe subset described next. Trait declarations can be marked `pub`/`prakasha`, imported through module aliases and `use`, and qualified explicitly as `module.Trait.method(value, ...)` or `module.Trait<Type>.method(value, ...)`. Function-valued struct fields still take priority over trait methods for `field.method(...)` calls.

**Operator traits.** Eight reserved traits let user-defined types participate in ordinary operator syntax: `Add.add(self, rhs) -> Self`, `Sub.sub`, `Mul.mul`, `Div.div`, `Neg.neg(self) -> Self`, `Eq.eq(self, other) -> Bool`, `Ord.cmp(self, other) -> Int` and `Display.show(self) -> Str`. Implement them with normal `impl` blocks for your own structs and enums:

```ram
struct Vec2 { x: Int, y: Int }
impl Add for Vec2 {
    fn add(self, rhs: Vec2) -> Vec2 {
        return Vec2 { x: self.x + rhs.x, y: self.y + rhs.y }
    }
}
impl Eq for Vec2 {
    fn eq(self, other: Vec2) -> Bool {
        return self.x == other.x && self.y == other.y
    }
}
```

`+`, `-`, `*`, `/` and unary `-` call the corresponding impl; `+=`, `-=`, `*=` and `/=` lower through the same operation. `==` and `!=` call `Eq.eq` (with `!=` negating it) when an `Eq` impl exists for the type, and otherwise keep the existing structural equality. `<`, `<=`, `>` and `>=` call `Ord.cmp` and treat a negative, zero or positive result as less, equal or greater. Primitive arithmetic, string concatenation, ordering and structural collection equality are unchanged: operator traits may only target user-defined structs and enums, so built-in operators cannot be overridden. `%` has no operator trait yet, and `Display.show` is explicit; `print` does not call it automatically.

**Dynamic trait objects.** Writing `dyn Trait` (Romanized Sanskrit alias `prakara Trait`) in a type position creates an explicit runtime-polymorphic handle. Any concrete value whose type implements the trait coerces automatically where `dyn Trait` is expected, including variable annotations, assignments, function parameters and returns, struct fields, tuples, arrays and `Map<V>` values. Method calls on the handle dispatch through a vtable, and explicit calls such as `Display.show(item)` or `Trait.method(item, ...)` work too:

```ram
struct Point { x: Int }
struct Label { text: Str }
impl Display for Point { fn show(self) -> Str { return "Point(" + to_str(self.x) + ")" } }
impl Display for Label { fn show(self) -> Str { return "Label:" + self.text } }

fn describe(item: dyn Display) -> Str { return item.show() }

let items: [dyn Display] = [Point { x: 3 }, Label { text: "hi" }]
for item in items { println(describe(item)) }
// Point(3)
// Label:hi
```

Object safety is deliberately conservative in this release. A trait is `dyn`-compatible only when it has no generic type parameters, no associated types, no generic methods, no `Self` in parameter or return positions, and no mutable-receiver methods. `Display` is the simplest object-safe trait; `Iterator`, `IntoIterator`, `Add` and the other operator traits are not `dyn`-compatible because they have associated types or mention `Self` in signatures. Trait objects are shared heap handles: assigning or passing one shares the underlying object, native payloads are traced by the conservative GC, and `==`/`!=` compare handle identity. `println`/`print` render a trait object as `<dyn Trait>` rather than invoking `Display.show` implicitly. There is no downcasting, trait upcasting, associated-type binding in `dyn` syntax, or mutable receiver dispatch through a trait object yet.

**Arrays.** Literals, bounds-checked indexing, element and compound assignment, `len`, `push` (`yojay`), `pop` (`apanay`), and `for` over arrays. Arrays are reference values: passing one around shares the same storage, and nested arrays hold references to their inner arrays. Slicing (`a[start..end]`), `sort` (`kramay`) and `reverse` (`viparyay`) return new outer arrays and leave the original alone. `sort` works on `[Int]`, `[Float]` and `[Str]` (ascending; floats put NaN at the end; strings sort by UTF-8 bytes, which matches code-point order); `reverse` works on any array type. `==` and `!=` compare arrays structurally, element by element, so `[1, 2] == [1, 2]` is true and nested arrays compare all the way down; ordering comparisons are not defined for arrays. `contains` and `index_of` work on any array (scalar, enum, struct or nested), returning the first equal element's index or `-1`; equality follows the same rules (`NaN` never equals anything, `-0.0` equals `0.0`). An empty literal needs a type, e.g. `cara xs: [purnanka] = []` or `cara grid: [[purnanka]] = []`.

Higher-order and iterator-style helpers take a function value; they are eager operations over arrays:

```ram
let doubled = map(xs, fn(x: Int) -> Int { x * 2 })
let evens = filter(xs, is_even)
let total = reduce(xs, 0, add)
let sorted = sort_by(xs, fn(a: Int, b: Int) -> Int { b - a })
let has_even = any(xs, is_even)
let all_positive = all(xs, is_positive)
let first_even = find(xs, is_even)
let expanded = flat_map(xs, fn(x: Int) -> [Int] { [x, x * 10] })
```

`map(array, fn(elem) -> R)` returns `[R]`, `filter(array, fn(elem) -> Bool)` keeps elements where the predicate is true, `reduce(array, init, fn(acc, elem) -> acc)` folds left to right starting from `init`, and `sort_by(array, fn(a, b) -> Int)` returns a stably sorted copy using the comparator's sign (negative means `a` comes before `b`). `any` and `all` test a `Bool` predicate and stop at the first decisive element; `find` returns `Option<T>` (`Some(first)` or `None`, so it matches `Some(v)` / `None`); `flat_map(array, fn(elem) -> [R])` calls the function for each element and concatenates the returned arrays into one `[R]`. The original array is never changed by `sort_by` or `flat_map`. Callbacks can be named function values or lambdas and work with every element type, including strings, structs, enums and nested arrays. The callback return type for `flat_map` must be written explicitly in an inline lambda, e.g. `fn(x: Int) -> [Int] { ... }`. `map`/`filter`/`reduce`/`any`/`all`/`find`/`flat_map` read the live array length while iterating, so a callback that appends to the source array affects the iteration; `sort_by` sorts a copy made at call time. The Romanized Sanskrit names are `pratyek_parivartay`, `pratyek_chayana`, `sankalan` and `kramay_anusar`, plus `kashchit`, `sakala`, `anveshay` and `pratyek_vistara` (with IAST forms such as `pratyeka_parivartay`, `pratyeka_cayana`, `saṅkalana`, `kramay_anusāra`, `kaścit`, `anveṣay` and `pratyeka_vistāra`).

**Lazy iterators and collection protocol.** Collections and ranges produce lazy single-pass iterators: `array.iter()`, `string.iter()` (Unicode code points as one-character strings), `map.iter()` (insertion-ordered `(Str, V)` tuples), and `range(start, end)` / `shreni(start, end)` (`Int` values from `start` up to but excluding `end`). The reserved built-in traits are `Iterator` (`type Item`, `fn next(mut self) -> Option<Self::Item>`) and `IntoIterator` (`type Item`, `type IntoIter`, `fn into_iter(self) -> Self::IntoIter`). Built-in collections and `Iterator<T>` satisfy these bounds automatically, and user structs can implement them with ordinary `impl` blocks:

```ram
let evens = numbers.iter().filter(is_even).map(double)
let first_two = evens.take(2).collect()       // consumes the pipeline
for x in numbers.iter().filter(is_even) { println(x) }
println(map.iter().collect_map())             // Map<V> snapshot
```

Lazy adapters are `map(f)` (`fn(elem) -> R`), `filter(pred)` (`fn(elem) -> Bool`), `flat_map(f)` (`fn(elem) -> [R]`), `take(n)`, `skip(n)`, `zip(other)` (yields `(A, B)` tuples), `chain(other)`, and `enumerate()` (yields `(Int, elem)` tuples). `next()` advances one item and returns `Option<T>`; when called on a plain binding the iterator variable must be mutable (`let mut`/`cara`), while a temporary chain such as `make_iter().next()` is allowed. `collect()` gathers remaining items into an array, and `collect_map()` gathers `(Str, V)` tuples into a `Map<V>`. `for` loops consume built-in iterators directly and use `IntoIterator.into_iter()` followed by `Iterator.next()` for user-defined iterables, with labelled `break`/`continue` intact. Iterator values are single-pass reference handles: copies share the same position, and adapters consume their upstream iterator, so an iterator already advanced by `next` or `collect` continues from that point (use a fresh `.iter()`/source for a new pass). Custom `Iterator` impls support `next`, `for` loops and `collect`/`collect_map`; built-in lazy adapters currently dispatch on the built-in `Iterator<T>` representation, not arbitrary user iterator types. Callbacks follow the same closure and type rules as eager helpers (inline lambdas need parameter and non-Unit return annotations), and adapters allocate no intermediate arrays. `map.iter()` yields pairs while legacy `for k in map` still yields keys. Sanskrit method aliases are `avritti` (`iter`), `pratyek_parivartay` (`map`), `pratyek_chayana` (`filter`), `pratyek_vistara` (`flat_map`), `grah` (`take`), `tyaj` (`skip`), `yugm` (`zip`), `shrinkhala` (`chain`), `ganay` (`enumerate`), `uttara` (`next`), `sangrah` (`collect`) and `sangrah_kosh` (`collect_map`), with IAST/Devanagari forms in `src/builtins.rs`; these technical method names are modern extensions rather than classical terminology. Existing eager helpers remain eager and unchanged.

**Strings.** Concatenation with `+`, lexicographic comparison, `len` counting Unicode code points, indexing `s[i]` and slicing `s[start..end]` by code point. Builtin functions: `split`, `join`, `trim`, `trim_start`, `trim_end`, `repeat`, `contains`, `replace`, `index_of`, `starts_with`, `ends_with`, and `fmt` for templates. `starts_with`/`ends_with` handle Unicode text by exact code points; empty prefixes/suffixes are always true. `for ch in s` walks a string one code point at a time, binding `ch` to a one-character `Str`; `break` and `continue` work as usual. `to_upper` and `to_lower` change ASCII `a-z`/`A-Z` and leave every other character alone.

**Networking and web foundations.** 0.42.0 adds sockets and two embedded web modules with matching interpreter and native behaviour. TCP and UDP builtins use opaque integer handles (Rust handles in the interpreter, registered POSIX file descriptors in native builds; native builds cap open sockets at 1024). All operations use non-blocking sockets with explicit timeout/wait loops, so partial reads and writes, connection refusals, resets and timeouts are reported rather than silently truncating data. `tcp_connect`/`udp_send_to` require ports `1..=65535`, listen/bind accept port `0` for an ephemeral port (read it with `tcp_local_port` on the handle), TCP read/write buffers are bounded to 16 MiB, and UDP receive sizes are `1..=65536`. `tcp_read`/`tcp_read_bytes` return empty at EOF; `tcp_read_until` includes the delimiter and fails at EOF before it; `tcp_read_exact` fails on premature EOF. Closing or shutting down a handle, or using an unknown/closed handle, returns `Result.Err`. `std:url` performs absolute `scheme://authority` parsing only; it validates ASCII hosts and numeric ports, lowercases scheme/host, supports userinfo, bracketed IPv6 and omitted/empty query/fragment, and provides percent encode/decode, query parse/get/map/stringify and path segment helpers. Query parsing treats `+` as a space. It does not resolve relative references, perform IDN/punycode conversion, normalize dot segments beyond what the caller supplies, support non-ASCII hosts, or implement form/multipart encoding. `std:http` is an HTTP/1.1 foundation, not a full server framework: it parses and serializes one request or response head at a time (`parse_request_head`/`parse_response_head` expect the terminating `CRLF CRLF`), exposes ordered header tuples with case-insensitive helpers, frames bodies by `Content-Length`, `Transfer-Encoding: chunked` or close-delimited responses (rejecting conflicting/unsupported framing), and offers simple exact, `:param` and trailing-`*` route matching. `send_request` opens one TCP connection, adds `Host`/`Connection: close` when absent, sends one request and reads one response, then closes the connection. Bodies are UTF-8 `Str` values: binary bodies, keep-alive loops, pipelining, compression, multipart, HEAD body suppression and HTTP/2 are not included. JSON response helpers accept already-stringified JSON (normally from `std:json`). TLS is intentionally absent in 0.42.0: no home-grown TLS is provided, and the clean TLS/native backend boundary is deferred to the FFI phase. The socket/native implementation targets POSIX sockets (`sys/socket.h`, `poll`, `getaddrinfo`) and is currently verified on Android/Termux, not Windows.

**System and data standard library.** 0.41.0 adds ordinary builtins plus one embedded standard module, with identical behavior in interpreter and native builds:

- **Bytes and encoding.** `str_to_bytes(s)` returns UTF-8 bytes as `[Int]` in `0..=255`. `bytes_to_str(bytes)` returns `Option<Str>` and rejects invalid UTF-8, out-of-range byte values and embedded NUL (native RAM strings are C strings). `bytes_to_hex(bytes)` / `hex_to_bytes(text)` and `bytes_to_base64(bytes)` / `base64_to_bytes(text)` convert between byte arrays and lowercase hex or strict padded standard Base64; decoders return `Option<[Int]>` (`None` on malformed input), and `utf8_valid(s)` checks UTF-8 validity. All byte-taking helpers report an out-of-range element as a runtime error.
- **Lexical paths.** `path_join`, `path_basename`, `path_dirname`, `path_extension` and `path_normalize` operate on `/`-separated paths purely as text in both modes. They do not inspect the filesystem, resolve symlinks or know Windows drive letters; `path_normalize` collapses `.` and `..` lexically and keeps leading `..` on relative paths (for example `a/../../b` becomes `../b`, `/a/../../b` becomes `/b`).
- **Filesystem.** `list_dir` returns one directory's entry names sorted bytewise (not recursive), `make_dir` creates one directory, `make_dir_all` creates parents, `remove_dir` removes an empty directory, `remove_dir_all` removes a tree, `rename_path` moves/renames, `copy_file` replaces the destination, `file_size` reports bytes, and `is_file`/`is_dir`/`path_exists` test entries. `cwd` and `set_cwd` read/change the process working directory. Failures such as missing paths or non-empty `remove_dir` stop the program with a runtime error naming the operation and path. There is no symlink, permission, timestamp or binary-file API yet.
- **Processes and environment.** `run_command(program, [Str])` spawns a program directly (no shell), inherits stdin/stdout/stderr and returns its exit status (POSIX signal termination is reported as `128 + signal`). `command_output(program, [Str])` captures stdout as UTF-8 and inherits stderr; invalid UTF-8 output is a runtime error. `set_env(name, value)` and `unset_env(name)` change the current process environment for future children. These use POSIX process APIs in native builds and are currently verified on Android/Termux; non-POSIX targets are not implemented/verified yet.
- **UTC time.** `now_secs()` and `now_ms()` read the Unix wall clock; `sleep_ms(ms)` pauses for a non-negative duration. `format_utc(seconds)` formats proleptic Gregorian UTC as strict `YYYY-MM-DDTHH:MM:SSZ` (years `0000` through `9999`; outside that range is an error), and `parse_utc(text)` parses only that exact canonical form, returning `Option<Int>` and rejecting invalid calendar dates such as non-leap February 29. There are no local-time, time-zone, duration-type or sub-millisecond formatting APIs.
- **Text helpers.** `lines(s)` splits on `\n`, strips one trailing `\r` per line and does not add an empty final line after a trailing newline. `pad_start` and `pad_end` pad to a Unicode code-point width using a one-character fill string; `is_ascii(s)` is true when every byte is ASCII. Regex matching is not included in this release.
- **Cryptographic primitives.** `sha256(s)` and `hmac_sha256(key, message)` hash the UTF-8 bytes and return lowercase hexadecimal strings. `random_bytes(n)` reads `n` bytes from `/dev/urandom` (non-negative, at most 16 MiB). `constant_time_eq(a, b)` compares byte contents without an early exit on mismatched content, though string lengths remain observable. These are low-level primitives only: there is no authenticated encryption, block/stream cipher, password KDF, signature scheme, key management or TLS, and this release makes no side-channel or production-security claim beyond the documented operations.

**Standard modules.** `agama "std:NAME" as alias` (or `import "std:NAME" as alias`) imports an embedded RAM module with no files on disk. Three modules are available now: `std:json`, `std:url` and `std:http`; an unknown `std:name` reports all three. `std:json` exports `enum Json { Nothing, Boolean(Bool), Integer(Int), Real(Float), Text(Str), Array([Json]), Object(Map<Json>) }` (refer to `json.Json` and its variants through the module alias), plus `parse(text) -> Result<Json, Str>`, `stringify(value) -> Str`, `kind(value) -> Str`, `get(value, key) -> Option<Json>`, `at(value, index) -> Option<Json>`, and Romanized Sanskrit aliases `vishleshan` (`parse`) and `rachna` (`stringify`). The parser is strict RFC 8259 JSON: it rejects comments, trailing commas, leading zeros, malformed escapes, lone surrogates and trailing content, and reports a deterministic 1-based character position in the error string. `stringify` emits compact deterministic JSON, preserves object insertion order, escapes quotes/backslashes/control characters, and emits `null` for non-finite floats. Duplicate object keys are accepted with the last value replacing the earlier one. There is no pretty printer, schema/serde-style derivation, arbitrary-precision number or streaming API. `std:url` exports `struct Url { scheme, userinfo, host, port, path, query, fragment }`, `parse`, `format`, `default_port`, `percent_encode`, `percent_decode`, `parse_query`, `query_get`, `query_params`, `query_string` and `path_segments`, plus Romanized Sanskrit aliases `vishleshan`, `rachna`, `prashna_grah`, `prashna_kosh`, `pratishat_lekha`, `pratishat_patha`, `marg_vibhaj` and `prashna_lekha`. `std:http` exports `struct Request { method, target, version, headers, body }` and `struct Response { version, status, reason, headers, body }`; head parsers/serializers; case-insensitive header helpers; `status_text`, request/response/redirect helpers, `write_request`, `write_response`, `read_request`, `read_response`, `send_request`, `route_match`, `split_target` and Romanized Sanskrit aliases including `anurodh`, `phalak`, `anurodh_vishleshan`, `phalak_vishleshan`, `anurodh_lekha`, `phalak_lekha`, `anurodh_preray`, `path_melan`, `shirsh_grah`, `shirsh_sab`, `shirsh_asti`, `shirsh_sthapit`, `lakshya_vibhaj` and the response helpers. See the networking section above for the exact scope and limitations of both modules.

**Structs.** `struct`/`rachana` with typed fields and optional type parameters, struct literals, nested reads and writes (`a.b.c = v`), struct parameters and returns, and `[Struct]` arrays. Structs are value types. A struct field can be an array (including nested arrays), a tuple, another generic instance or a recursive enum. Two structs of the same concrete type can be compared with `==` and `!=`, which compares every field recursively; ordering comparisons are not defined for structs. Fields can also have function types (`f: fn(Int) -> Int`), called as `box.f(3)` and stored in arrays or passed as values. Empty structs, `Unit` fields, wrong type-argument counts, and recursive by-value structs (including generic ones) are rejected.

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

Patterns can be unqualified (`vritta(r)`) or qualified (`akriti.vritta(r)`), and `_` is a wildcard. Patterns nest arbitrarily: an enum field can hold another enum pattern, a tuple, a struct pattern, a literal, a binding or another wildcard, for example `ayata(0, h)`, `Peti { mulya: Some(Point { x: 0, y }) }` or `(n, "hi", (satya, m))`. Literals include integers (`vritta(0.0)` style floats too), negative numbers, strings and `satya`/`asatya`; literals must match the field type. A pattern can be an or-pattern (`bindu | vritta(_)`, `shabda("ok") | shabda("yes")`, `yugma(0, n) | yugma(n, 0)`). Or-pattern alternatives may bind names, but every alternative must bind the same names with the same types; `_` cannot be mixed with `|`. A guard adds a condition after the pattern: `vritta(r) if r > 0.0 => ...`. Guards can use the pattern bindings and must evaluate to `Bool`. Arms are checked in order, the first arm whose pattern matches and whose guard is true wins, and a failed guard falls through to later arms. Match is an expression, so it works in a `return` or a binding; arms can be blocks, and all arms must have the same type.

`match` is not limited to enums: it can inspect tuples (`(a, b)`), structs (`Point { x: 0, y }`), `Option`/`Result`, enums and scalar values (`0`, `"ok"`, `true`). The shared exhaustiveness checker handles nested patterns: a tuple or struct match must cover all combinations (fall back with `_` where a component's domain is open-ended), `Bool` is finite so `true` and `false` together are exhaustive, and enum variants still have to be covered. Guarded arms do not count toward coverage because a guard can fail. Duplicate variants, arms after an unguarded `_`, and or-pattern alternatives that are duplicated or already covered are rejected as unreachable. Pattern bindings are immutable and local to their arm. Enum values are value types, can be stored in struct fields, and print as `akriti.vritta(2.5)` (for generic enums the base name is printed, e.g. `Maybe.Just(5)`); non-scalar payloads print and compare structurally, including nested arrays, structs and other enums. Two values of the same enum type can be compared with `==` and `!=`: the variant and all payload fields have to match. Ordering comparisons (`<`, `>`) are not defined for enums. Arrays of enums work in both modes (`[akriti]`): literals, indexing, assignment, `push`/`pop`, `for`, printing, `reverse`, function parameters/returns and struct fields are all supported, and `contains`/`index_of` use enum equality to find elements. `sort` still only handles `[Int]`, `[Float]` and `[Str]`.

**Option and Result.** `Option<T>` and `Result<T, E>` are reserved built-in enum types. Construct them as `Option.Some(1)`, `Option.None`, `Result.Ok(42)` or `Result.Err("bad")`. Matching works like any other enum: `Option.Some(v)`, `Option.None`, `Result.Ok(v)`, `Result.Err(e)`. When the type cannot be inferred from the surrounding annotation, assignment, return type or function parameter, give the constructor explicit type arguments, for example `Option<Int>.None`, `Option<Str>.Some("hi")`, `Result<Int, Str>.Ok(1)` or `Result<Int, Str>.Err("bad")`. The names `Option`, `Result`, `Some`, `None`, `Ok` and `Err` are fixed English names, not Sanskrit keywords. The `?` operator is allowed inside a function returning `Option` or `Result`; its operand must have exactly the same concrete type as the function's return type. `Some(x)` and `Ok(x)` unwrap to `x`, while `None` and `Err(e)` return that value from the function immediately. There is no automatic error conversion between different error types, and `?` is rejected in functions returning anything else. `Option` and `Result` values support printing, `==`/`!=`, arrays, struct fields, tuple elements, enum payloads and `Map` values.

**Memory management.** Native binaries collect garbage automatically. Runtime strings, array handles and their slot buffers, map handles and their entry buffers, closure records and their capture environments, heap copies of structs/enums stored in arrays, maps or tuples, tuple objects and temporary buffers all go through a conservative mark-sweep collector built into the generated C; the interpreter uses Rust's reference counting. Generated lambda bodies and named-function wrappers are ordinary C functions behind a small uniform closure record. Collection runs when allocated bytes pass a threshold, scans the C stack and saved registers for roots, then frees unreachable blocks. There is no manual `free`, no ownership or borrow checker, and no `Drop`-style destructor. For debugging, `RAM_GC_LOG=1` prints collection statistics to stderr, and `RAM_GC_THRESHOLD=<bytes>` lowers the minimum collection threshold (the default is 8 MiB). Because roots are found conservatively, an old pointer left in an unused stack slot can keep an object alive a little longer than a precise collector would.

**I/O and conversions.** `args()` returns the command-line arguments as `[Str]`. `read_line()` reads a line from stdin without the newline (empty string at EOF). `read_all()` reads everything left on stdin until end of input (empty string if nothing is left). `read_file`, `write_file`, `append_file`, `remove_file` and `file_exists` cover whole-file text work (append creates the file if needed). `read_lines` reads a UTF-8 file into a `[Str]` of lines; a trailing newline does not add an extra empty line, and CRLF line endings are stripped. `write_lines` writes a `[Str]` of lines back out, adding a newline after each one and replacing the file (an empty array gives an empty file). `env(name)` returns an environment variable's value or `""` if it is unset, and `env_exists(name)` says whether it is set at all (so you can tell unset from empty). `to_str`, `to_int` and `to_float` convert between scalars and strings. `is_int` and `is_float` check whether a string would convert without stopping the program, while `try_to_int` and `try_to_float` parse directly into `Option<Int>` / `Option<Float>` (`None` on failure), so input can be handled with `match` or `?` without a runtime error. `codepoint(string, index)` returns the Unicode code point number at a code-point index (negative or out-of-range indices are runtime errors), and `from_codepoint(code)` returns the corresponding one-character string for any valid Unicode scalar value (surrogates and values outside `0..=0x10FFFF` are rejected). `exit(code)` ends the program with a status code. File and non-fallible parse failures are runtime errors.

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

`Map()` (with no type argument) works when an annotation or surrounding expected type supplies `V`, as in `let mut m: Map<Int> = Map()`. `Map<Unit>` is rejected. Re-setting an existing key keeps its position and replaces its value. `map_get` and `map_remove` return `Option<V>`; `map_remove` shifts the remaining entries so insertion order stays stable. `map_keys` returns `[Str]`, `map_values` returns a new `[V]`, and `map_clear` removes every entry. `map_set`, `map_remove` and `map_clear` mutate the map and require their first argument to be a mutable Map variable (`let mut`/`cara`); `map_get`, `map_has`, `map_keys` and `map_values` only read. Maps are reference values: assigning a map or passing it to a function shares the same entries, so a mutation through one handle is visible through the other. Equality (`==`/`!=`) compares maps structurally and ignores insertion order, including when values are structs, enums, arrays or nested maps. Maps can be struct fields, enum payloads, tuple elements, array elements and generic type arguments (`fn count<V>(m: Map<V>) -> Int`). `for k in map` yields keys for compatibility; use `map.iter()` for lazy `(Str, V)` tuple iteration, and do not rely on modifying a map while iterating over it. Maps use linear key lookup for now and have no ordering comparison or custom key type.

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

**Projects, packages and tests.** A project is a directory with a `ram.toml` manifest. `ram new <dir>` creates one from scratch, and `ram init [dir]` initializes an existing directory without overwriting it:

```toml
[package]
name = "demo_app"
version = "0.1.0"
entry = "src/main.ram"        # optional; this is the default
src = "src"                   # optional; package import root

[dependencies]
math = { path = "../mathlib" }
remote = { git = "https://example.com/lib.git", rev = "COMMIT_OR_TAG" }

[build]
opt = "O3"                    # O0, O1, O2, O3 or Os (default O3)
keep_c = false                # keep target/<package>.c next to the binary
```

`ram.toml` is a small, strict TOML subset with `[package]`, `[dependencies]` and `[build]` sections; unknown keys and sections are rejected with line numbers. Dependencies are deterministic: a path dependency is resolved relative to the manifest, a git dependency is checked out at `rev` (or the default branch once, then pinned), and `ram.lock` records every package sorted by name with its version, source and exact git commit. Re-running a command with the same manifest and lockfile produces the same graph and lockfile; missing paths, dependency cycles, the same package name from two different sources, and invalid manifests are reported clearly. Git checkouts and build/test artifacts live under `.ram/` (ignored by the generated `.gitignore`).

Package-local and dependency files are imported with `pkg:` paths, resolved from the package's `src` directory:

```ram
agama "pkg:math/vector.ram" as vec
likh_pankti(vec.add(vec.zero(), vec.one()))
```

A package can import its own package name and its direct dependency aliases from `[dependencies]`; transitive packages are reached through the dependency that declares them. Relative imports and open imports keep their existing file-relative behavior, and explicit `ram run src/main.ram` / `ram check src/util.ram` arguments inside a project still get package context. Package/module identity is tracked separately from display paths in the resolver and lockfile, while the loader deduplicates each canonical file as before.

Inside a project, `ram run` runs the entry (pass program arguments after `--`), `ram build` builds `target/<package>` (or `-o <out>`) and reuses `.ram/cache/bin/` when the generated C, RAM version, target and options are unchanged, `ram check` checks the entry, `ram check --all` checks every `.ram` file under `src/`, `tests/` and `examples/`, and `ram emit-c` / `ram doc` default to the entry. Without a `ram.toml`, all single-file commands keep their original behavior.

`ram test` discovers files under `tests/` recursively and every top-level function whose name starts with `test_`. A test takes no parameters and returns either `Unit` (for example by using assertions) or `Result<T, Str>` where `Ok` passes and `Err(message)` fails; generic tests and other return types are rejected with a clear diagnostic. Each test runs in a fresh interpreter and, by default, in a separate native process compiled once per test file with a generated `argv` dispatch harness. Select a single mode with `--interp` or `--native`, and filter by file/function substring with `--filter <text>` (or `-f`). Failures are printed after the progress lines with separate `(interpreter)` and `(native)` diagnostics, and the command exits nonzero if any test fails or if no tests match.

Assertions are ordinary builtins available everywhere, not only in `tests/`: `assert(cond)` / `pratijna(cond)` requires a `Bool`, while `assert_eq(left, right)` / `samata_pariksha(left, right)` compares with `==` (including user `Eq` impls) and normally also prints both values on failure. Each accepts an optional final `Str` failure message:

```ram
kriya test_math() {
    samata_pariksha(2 + 2, 4)
    pratijna(3 * 3 == 9, "multiplication works")
    assert_eq("ra" + "ma", "rama", "strings concatenate")
}
```

`pratijna` and `samata_pariksha` are modern testing extensions/coinages built from older Sanskrit words (see `src/builtins.rs`); English names, Romanized Sanskrit, IAST and Devanagari spellings resolve to the same builtins. A failed assertion stops the running test with a runtime error in both modes; it is not catchable yet. There are no test attributes, setup/teardown hooks, expected-failure annotations, per-test timeouts or machine-readable report format; interpreter tests run in-process (their output goes straight to stdout), while native test output is captured and only shown on failure.

Limitations of the 0.40 project layer: only path and git dependencies with exact package names are supported, with no registry, semver constraints, workspaces, dev-dependencies, optional features, build scripts or `ram update` command; dependencies must be unique by name (no two versions side by side), and only direct dependencies are importable by alias. The lockfile is refreshed automatically by project commands when the resolved graph changes. Package import paths always start with `pkg:`, dependencies are not checked by `ram check --all`, and only the root package's `tests/` directory is discovered. The build/test cache is a content-addressed binary cache, not incremental codegen. `ram new`/`ram init` create files but do not run `git init` or write a README.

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
| `try_to_int` / `try_to_float` | `purnanka_pariksha` / `dashamsha_pariksha` | पूर्णाङ्क_परीक्षा / दशांश_परीक्षा | parse into `Option<Int>` / `Option<Float>` (ModernExtension) |
| `codepoint` / `from_codepoint` | `varnanka` / `varnanka_akshara` | वर्णाङ्क / वर्णाङ्क_अक्षर | Unicode code point of a character / one-character string from a code point (ModernCoinage) |
| `read_file` / `write_file` | `patha_patra` / `likh_patra` | पठ_पत्र / लिख्_पत्र | whole-file UTF-8 read / replace |
| `read_lines` | `patha_panktayah` | पठ_पङ्क्तयः | read a UTF-8 file as `[Str]` lines (CRLF stripped, trailing newline ignored) |
| `write_lines` | `likh_panktayah` | लिख्_पङ्क्तयः | write `[Str]` lines to a file, each followed by a newline |
| `to_upper` / `to_lower` | `maha_akshara` / `laghu_akshara` | महा_अक्षर / लघु_अक्षर | ASCII-only uppercase / lowercase (other characters unchanged) |
| `env` / `env_exists` | `paryavarana` / `paryavarana_asti` | पर्यावरण / पर्यावरण_अस्ति | environment variable value (or `""`) / whether it is set |
| `to_str` / `to_int` / `to_float` | `vakya_kuru` / `purnanka_kuru` / `dashamsha_kuru` | वाक्य_कुरु / पूर्णाङ्क_कुरु / दशांश_कुरु | scalar conversions |
| `exit` | `nirgama` | निर्गम | exit with an integer status |
| `assert` | `pratijna` | प्रतिज्ञा | assert a `Bool`, with optional failure message (ModernExtension for testing; IAST `pratijñā`) |
| `assert_eq` | `samata_pariksha` | समता_परीक्षा | assert two values compare equal with `==`/`Eq`, with optional message (ModernCoinage for testing; IAST `samatā_parīkṣā`) |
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
| `range` | `shreni` | श्रेणी | lazy half-open `Int` iterator for `start..end` (ModernExtension; IAST `śreṇī`) |
| `map` | `pratyek_parivartay` | प्रत्येक_परिवर्तय | new array with `fn(elem) -> R` applied to each element (ModernCoinage; IAST `pratyeka_parivartay`) |
| `filter` | `pratyek_chayana` | प्रत्येक_चयन | new array of elements whose `fn(elem) -> Bool` predicate is true (ModernCoinage; IAST `pratyeka_cayana`) |
| `reduce` | `sankalan` | संकलन | fold an array into an accumulator with `fn(acc, elem) -> acc` (ModernCoinage; IAST `saṅkalana`) |
| `sort_by` | `kramay_anusar` | क्रमय_अनुसार | stably sorted copy using comparator `fn(a, b) -> Int` (ModernCoinage; IAST `kramay_anusāra`) |

| `str_to_bytes` / `bytes_to_str` | `akshara_ank` / `ank_akshara` | अक्षराङ्क / अङ्क_अक्षर | UTF-8 string to `[Int]` bytes / `Option<Str>` from bytes (ModernCoinage) |
| `bytes_to_hex` / `hex_to_bytes` | `shodashank_lekha` / `shodashank_patha` | षोडशाङ्क_लेख / षोडशाङ्क_पठ | lowercase hex encode / strict decode to `Option<[Int]>` (ModernCoinage) |
| `bytes_to_base64` / `base64_to_bytes` | `chatusashtyank_lekha` / `chatusashtyank_patha` | चतुःषष्ट्यङ्क_लेख / चतुःषष्ट्यङ्क_पठ | standard padded Base64 encode / strict decode to `Option<[Int]>` (ModernCoinage) |
| `utf8_valid` | `utf8_pariksha` | यूटीएफ८_परीक्षा | whether a string is valid UTF-8 (ModernCoinage) |
| `path_join` / `path_normalize` | `marg_yojay` / `marg_shodhay` | मार्ग_योजय / मार्ग_शोधय | lexical `/` path join / clean `.` and `..` (ModernCoinage) |
| `path_basename` / `path_dirname` / `path_extension` | `marg_anta_nama` / `marg_adi` / `marg_uttara` | मार्ग_अन्त_नाम / मार्ग_आदि / मार्ग_उत्तर | lexical last component / directory prefix / extension (ModernCoinage) |
| `list_dir` | `koshtha_suchi` | कोष्ठ_सूची | one directory's entry names in bytewise sorted order (ModernExtension) |
| `make_dir` / `make_dir_all` | `koshtha_kuru` / `koshtha_sarvam_kuru` | कोष्ठ_कुरु / कोष्ठ_सर्वम्_कुरु | create one directory / directory with parents (ModernExtension) |
| `remove_dir` / `remove_dir_all` | `koshtha_apanay` / `koshtha_sarvam_apanay` | कोष्ठ_अपनय / कोष्ठ_सर्वम्_अपनय | remove empty directory / recursively remove tree (ModernExtension) |
| `rename_path` / `copy_file` | `marg_nama_parivartay` / `patra_pratilipi` | मार्ग_नाम_परिवर्तय / पत्र_प्रतिलिपि | move/rename / copy replacing destination (ModernCoinage / ModernExtension) |
| `file_size` | `patra_pariman` | पत्र_परिमाण | file size in bytes (ModernCoinage) |
| `is_file` / `is_dir` / `path_exists` | `patra_pariksha` / `koshtha_pariksha` / `marg_asti` | पत्र_परीक्षा / कोष्ठ_परीक्षा / मार्ग_अस्ति | regular file / directory / any entry exists (ModernCoinage) |
| `cwd` / `set_cwd` | `vartaman_marg` / `vartaman_marg_sthapay` | वर्तमान_मार्ग / वर्तमान_मार्ग_स्थापय | get / change process working directory (ModernCoinage) |
| `run_command` / `command_output` | `adesh_chalay` / `adesh_phala` | आदेश_चालय / आदेश_फल | run with inherited stdio returning status / capture UTF-8 stdout (ModernCoinage) |
| `set_env` / `unset_env` | `paryavarana_sthapay` / `paryavarana_apanay` | पर्यावरण_स्थापय / पर्यावरण_अपनय | set / remove an environment variable for this process (ModernCoinage) |
| `now_secs` / `now_ms` / `sleep_ms` | `vartaman_kshan` / `vartaman_kshan_sukshma` / `kshan_vilamb` | वर्तमान_क्षण / वर्तमान_क्षण_सूक्ष्म / क्षण_विलम्ब | Unix seconds / milliseconds / non-negative sleep duration (ModernCoinage) |
| `format_utc` / `parse_utc` | `utc_lekha` / `utc_patha` | यूटीसी_लेख / यूटीसी_पठ | format seconds as canonical UTC / parse canonical UTC into `Option<Int>` (ModernCoinage) |
| `lines` / `pad_start` / `pad_end` / `is_ascii` | `pankti_vibhaj` / `adi_purnay` / `anta_purnay` / `ascii_pariksha` | पङ्क्ति_विभज / आदि_पूर्णय / अन्त_पूर्णय / ऐस्की_परीक्षा | split lines / pad by code-point width / ASCII check (ModernExtension / ModernCoinage) |
| `sha256` / `hmac_sha256` | `sara_lekha` / `sara_lekha_kunjika` | सार_लेख / सार_लेख_कुञ्जिका | SHA-256 / HMAC-SHA-256 lowercase hex (ModernCoinage; hashing only) |
| `random_bytes` / `constant_time_eq` | `yadricchha_ank` / `samay_samata_pariksha` | यदृच्छाङ्क / समय_समता_परीक्षा | `/dev/urandom` bytes / content comparison without early exit (ModernCoinage) |

IAST forms from `src/builtins.rs` are accepted as well. Matching is by exact code points; there is no Unicode normalization yet. User-defined functions can shadow builtins.

### Keywords

| English | Romanized Sanskrit | Devanagari |
|---|---|---|
| `fn` / `struct` / `import` | `kriya` / `rachana` / `agama` | क्रिया / रचना / आगम |
| `use` / `pub` | `upayoga` / `prakasha` | उपयोग / प्रकाश |
| `enum` / `match` | `varga` / `milana` | वर्ग / मिलन |
| `trait` / `impl` | `lakshana` / `anushthana` | लक्षण / अनुष्ठान |
| `dyn` (contextual type keyword) | `prakara` / `prakāra` | प्रकार |
| `let` / `let mut` | `dhruva` / `cara` | ध्रुव / चर |
| `mut self` (receiver) | `cara self` | चर self |
| `if` / `else` | `yadi` / `anyatha` | यदि / अन्यथा |
| `while` / `for` / `in` | `yavat` / `prati` / `madhye` | यावत् / प्रति / मध्ये |
| `return` / `break` / `continue` | `phala` / `viram` / `punah` | फल / विरम् / पुनः |
| `true` / `false` | `satya` / `asatya` | सत्य / असत्य |
| `Int` / `Float` / `Bool` / `Str` / `Unit` | `purnanka` / `dashamsha` / `tarka` / `vakya` / `shunya` | पूर्णाङ्क / दशांश / तर्क / वाक्य / शून्य |

`src/lexicon.rs` carries the full table with glosses and a tier for each word (Classical, ModernExtension, or ModernCoinage). Some words are old words given a new technical meaning (`kriya` for function, `rachana` for struct, `varga` for enum, `milana` for pattern matching); `purnanka` and `dashamsha` are modern formations. `upayoga` for selective imports, `prakasha` for public visibility, `lakshana` for a behavioural trait and `anushthana` for an implementation block are marked ModernExtension. IAST spellings such as `āgama`, `prakāśa`, `lakṣaṇa` and `anuṣṭhāna` are accepted as well. The higher-order helper names (`pratyek_parivartay`, `pratyek_chayana`, `sankalan`, `kramay_anusar`, `pratyek_vistara`) are ModernCoinage compounds built from older words, and `kashchit`, `sakala` and `anveshay` are ModernExtension uses of older words, not ancient technical terminology. They are labelled that way rather than passed off as classical usage. Function types and anonymous functions reuse `fn`/`kriya`, so no new keyword was added for them. `dyn` is a contextual type keyword with the Romanized alias `prakara`/`prakāra` (from a classical word for kind or manner, used here as a modern language keyword, not as an ancient type-theory term).

Newlines and semicolons both terminate statements. `./target/release/ram emit-c <file>` is the easiest way to see what the native backend does.

**Tooling.** `ram new`/`ram init`, `ram run`, `ram build`, `ram test`, `ram check` (including `--all`), `ram emit-c` and `ram doc` are project-aware as described above, while one-file invocations remain compatible. `ram doc [file.ram]` prints Markdown API documentation for the file's own root declarations: functions with resolved signatures and bounds, structs, enums, traits (generic parameters, associated types and default bodies are shown), impl blocks (generic arguments, associated-type bindings and methods are shown), a Standard Iterator Protocol section listing the built-in iterator traits, adapters and terminals, an Operator Traits and Dynamic Trait Objects section describing the built-in operator contracts, object-safety rules and `dyn`/`prakara` behavior, a Project and Testing section covering manifest commands and assertion helpers, and a Standard Library section covering the 0.41/0.42 builtins and `std:json`, `std:url` and `std:http`. Imported module declarations are omitted, and `pub`/`prakasha` functions are marked public. The file is parsed, loaded and statically checked first, so `ram doc` fails on invalid programs. In `editors/vscode`, a small dependency-free VS Code/VSCodium extension registers `.ram` files as the `ram` language with an icon, language configuration and a TextMate syntax grammar tolerant of English, Romanized Sanskrit, IAST and Devanagari spellings; see `editors/README.md` for local installation. It is a highlighting aid only, not a language server.

## Not done yet

- **Memory model.** Memory is collected automatically, but there is no ownership/borrowing, deterministic destruction, weak references, finalizers or manual GC control. The native collector is a conservative mark-sweep scanner, not a precise moving or generational GC, so some stale roots can delay reclamation and pause times are not tuned. The interpreter relies on `Rc`; RAM values cannot currently form cycles, so it does not need a cycle collector.
- **Tuples.** Tuples are immutable and are read only with literal `.0`/`.1` indexes. Tuple and struct destructuring works in `let`, `match` patterns and named-function parameters, including nested cases, but lambda parameters and `for` loop variables still take plain names. There is no `()` unit literal and no ordering comparison on tuples. `sort` rejects arrays of tuples because `sort` still only handles `[Int]`, `[Float]` and `[Str]`.
- **Error handling.** `Option<T>`, `Result<T, E>` and `?` are in, but there are no exceptions, no automatic error conversion or `From`-style trait, and `?` only works when the operand's concrete type exactly matches the enclosing function's return type. `try_to_int`, `try_to_float`, `is_int` and `is_float` cover common parse checks, but bad files, failed `to_int`/`to_float` and other builtin failures still stop the program with a runtime error. `Option`/`Result` constructor names and variants are English-only; there are no Sanskrit aliases for them yet.
- **Strings.** No regex engine, string methods, or Unicode whitespace trimming. `pad_start`/`pad_end` use Unicode code-point width with a single-character fill; `trim`, `trim_start` and `trim_end` only strip ASCII whitespace, and `to_upper`/`to_lower` only change ASCII letters (there is no Unicode case mapping yet). `fmt` takes scalars only, not arrays or structs. `starts_with`/`ends_with`/`replace` match exact code-point sequences, not grapheme clusters or case-insensitive text. `for ch in s` also yields code points, so combining marks and emoji modifiers come out as separate iterations.
- **Networking and web.** Sockets are POSIX-only in native builds and currently verified on Android/Termux; Windows is not verified/supported by these helpers. Interpreter socket handles live in a process-local Rust table while native handles are registered file descriptors, so handles are intentionally not comparable across backends and are not transferable between processes. The native registry caps open sockets at 1024. There is no TLS/SSL, certificate validation, proxy support, DNS custom resolver API, IPv6 dual-stack policy knob, socket option API, half-close discovery beyond `tcp_shutdown`, non-blocking/event-loop API or concurrency integration yet; TLS is deferred to the FFI/native-backend phase and no home-grown TLS is claimed. `std:url` rejects non-ASCII hosts (no IDN/punycode), does not resolve relative references, does not fully normalize URLs and lacks form/multipart encoding; query parsing follows form-style `+` to space. `std:http` handles one request/response per connection, with no keep-alive server loop, pipelining, compression, multipart, binary bodies, HEAD-specific body suppression, cookie jar, HTTP cache or HTTP/2; request body framing does not accept close-delimited bodies (responses do), and both `Transfer-Encoding` and `Content-Length` together are rejected. `read_request`/`read_response` deliberately do not parse a response's informational/redirect chain or follow redirects. Route matching is simple exact/`:param`/trailing-`*` matching, not a full router.
- **Files and paths.** Legacy `file_exists` means the path can be opened as a file (directories and special files may differ between interpreter and Windows). The 0.41 filesystem builtins add directory listing/creation/removal, rename, copy, size and entry-kind checks, but `list_dir` is one level only, `is_file`/`is_dir` follow symlinks, and there are no permission, timestamp, symlink, recursive-listing, temporary-file or binary-file helpers. The `path_*` functions are lexical `/` rules only: they do not query the filesystem, resolve symlinks or handle Windows drive letters. The native system/process/time/crypto helpers are POSIX-oriented and currently verified on Android/Termux, not on Windows or other targets. `append_file` appends text without adding a newline itself. `remove_file` removes files, not directories; use `remove_dir`/`remove_dir_all` for directories. `read_lines` and `lines` split on `\n` only (a lone `\r` is not a separator) and strip one trailing `\r` from each line; `write_lines` always puts a newline after every line (join with `sanyojay`/`join` and use `write_file` if you need exact bytes).
- **Environment and processes.** `env` cannot tell an unset variable from an empty one by itself; use `env_exists`. `set_env` and `unset_env` mutate the current process and its future children. The interpreter errors on non-UTF-8 environment values, while native code can return raw bytes. `run_command` and `command_output` take a program and `[Str]` arguments directly with no shell syntax, stdin piping, timeout or streaming API; `command_output` captures stdout only, inherits stderr and rejects invalid UTF-8 output.
- **Maps.** `Map<V>` keys must be `Str`; there are no integer/struct keys, custom hash/equality, ordering comparison, bulk `insert`/`get` with default, or iteration over key/value pairs (iterate keys and use `map_get`). Lookup is linear in the number of entries, so very large maps are slower than a hash table would be. Mutating operations (`map_set`, `map_remove`, `map_clear`) require a mutable variable holding the map; an indexed map expression or struct field cannot be passed directly, and there is no index syntax like `m[k] = v`. Map values cannot be `Unit`.
- **Array helpers.** `sort` only takes `[Int]`, `[Float]` or `[Str]` in ascending order and has no comparator; use `sort_by` for other element types or custom order. `sort_by` uses a stable insertion sort on a copy, so it is intentionally simple and quadratic rather than a fast general-purpose sort. `map`, `filter`, `sort_by`, `any`, `all`, `find` and `flat_map` each take one array and one exact-arity callback, and `reduce` takes an initial value; those helpers are eager (lazy `map`/`filter`/`flat_map`/`take`/`skip`/`zip`/`chain`/`enumerate` pipelines live on iterators instead); chunks, grouping, binary search, parallel iteration and optional callbacks are still absent. `flat_map` requires the callback to return an array of one concrete element type and copies the returned elements into a fresh outer array. `reverse` and slices copy the outer array's slots, so on arrays of structs, enums or nested arrays the native backend shares per-element heap copies or inner array handles between the old and new arrays (neither backend lets you mutate a struct or enum in place inside an array, and inner arrays already have reference semantics). `contains`/`index_of` search arrays of any element type.
- **Functions and closures.** Closures capture by immutable snapshot; there is no mutable capture, capture-by-reference binding, partial application syntax, variadic function type, default argument, function overloading, operator section or trait-based callable abstraction. Lambdas need parameter annotations and, for non-Unit results, a return annotation. A bare generic function cannot be used as a value. Function equality is identity only, so two evaluations of the same named function produce distinct closure records and compare unequal. Anonymous functions have no self-name. Eager higher-order helpers and lazy iterator adapters both use the same closure values; built-in lazy adapters require the built-in iterator representation rather than arbitrary user iterators.
- **Structs.** No inherent methods (methods come from traits or function-valued fields), empty structs, or recursive by-value structs (use an enum for recursive data). Plain `self` methods receive by value; `mut self`/`cara self` methods can mutate a mutable variable or struct-field place through the receiver. A mutable receiver cannot be an array element or map entry, so copy the element into a mutable variable, mutate it, and assign it back. `arr[0].x = v` is not supported either; read the element, change the copy, and assign it back. Struct equality is structural and works for all fields of the same concrete type; struct copies containing arrays still share those arrays.
- **Enums and match.** Patterns support nested enum payloads, tuples, structs, scalar literals, bindings, wildcards, guards and or-patterns with consistent bindings. Arrays, maps, strings as a whole and ranges do not have destructuring patterns (bind them and use normal expressions/literals), there is no `name @ pattern` syntax, and struct pattern type arguments are accepted syntactically without checking mismatched generic arguments in the pattern itself. Exhaustiveness is complete for enums, tuples, structs and `Bool`; `Int`, `Float` and `Str` matches need a binding or `_` fallback, so `0 | 1` alone is rejected as non-exhaustive. Guarded arms do not count toward coverage either. Exhaustiveness and unreachable arms are checked statically whenever the scrutinee type is known (all native programs, and interpreter matches whose type can be inferred); if the interpreter cannot infer an untyped parameter's type, the same check runs when the match is reached. Pattern bindings in or-patterns must have identical names and types in every alternative. Enum equality (`==`/`!=`) only compares two values of the same enum type; there is no ordering comparison. The interpreter's pre-run check covers patterns, coverage, guard types and arm result types when those types can be inferred; anything it cannot infer is still checked when reached, while `ram check` uses the native backend's full type information.
- **Modules.** Named modules, `pub` visibility, `use`, aliases and qualified types/enums are in, but one file is still one namespace. There are no nested modules or multi-dot import paths, no re-exports or public module-level variables, and no per-field or per-variant visibility. Conditional compilation and separate interface files are not supported. A public struct or enum (including a generic one) exposes all of its fields or variants. Legacy open imports ignore `pub` and flatten declarations into the importer, so mixing open and named imports of the same file can still surface naming collisions; prefer named modules for new code. Runtime errors from imported code show the file name only when the underlying error carries a line number.
- **Projects and packages.** Manifests are a strict subset of TOML with `[package]`, `[dependencies]` and `[build]` only; there are no arrays, version constraints, registry dependencies, workspaces, dev-dependencies, optional features, build scripts, publish/pack commands or `ram update` command. Path and git dependencies are supported, git resolution requires the `git` executable, and package names must be globally unique (two versions of the same package cannot coexist). Only direct dependency aliases can be imported; dependencies are resolved eagerly for every project command and lockfile changes are written automatically. `pkg:` imports name files inside a package's `src` directory, and package modules still follow the loader's one-file-one-namespace rules. Test discovery is convention-only (`tests/**/*.ram`, top-level `test_*`, zero parameters, `Unit` or `Result<_, Str>`), covers only the root package, runs interpreter tests in-process, and has no attributes, setup/teardown, per-test timeouts, retries, expected-failure markers or machine-readable report format; native child output is captured and shown only on failure. A failed assertion exits the test process immediately. The build cache stores native binaries keyed by generated C and options rather than incremental compiler state, and `ram check --all` does not descend into `.ram` dependency checkouts or `target/`.
- **Generics.** Generic structs, enums, functions and traits are supported and monomorphized per concrete type. Generic functions and impl blocks support trait bounds (`T: Show + Area`), and trait bounds can bind associated types (`I: Sequence<Item = Int>`). Associated projections (`Self::Item`, `T::Item`) resolve through concrete impls. There are no associated type defaults, higher-kinded types, variance annotations, generic associated types or return-type-only inference. Dynamic dispatch is available only through explicit `dyn Trait` handles for object-safe traits; there is no `impl Trait` sugar or implicit existential boxing. Associated projections in a parameter can only be resolved after the base type parameter is known from an explicit type argument or an earlier parameter; arbitrary trait solving is not implemented. A generic function type parameter that appears only in the return type must be supplied explicitly at the call site (`make<T>()`). Generic struct literals and enum constructors need explicit type arguments or an expected type; field values alone are not used to infer a struct's type parameters. Generic recursion is only possible through enums (not by-value structs).
- **Traits.** Traits use static dispatch through monomorphization by default, with explicit `dyn Trait`/`prakara Trait` handles for runtime dispatch. Generic traits, associated types, default method bodies, mutable receivers (`mut self`/`cara self`) and operator traits are supported. Dynamic trait objects are conservative: traits with generic parameters, associated types, generic methods, `Self` in argument/return positions or mutable receivers are rejected with an object-safety error, so `dyn Iterator<Item = Int>`, trait upcasting, downcasting and dynamic mutation are not available yet. Trait objects store a heap-boxed concrete payload; plain `self` methods dispatch through vtable thunks, `Trait.method(...)` works explicitly, and `==`/`!=` compare handle identity. Display is explicit (`Display.show`); `print` renders `<dyn Trait>` for trait objects. Operator traits cover `Add`, `Sub`, `Mul`, `Div`, `Neg`, `Eq`, `Ord` and `Display`, but only for user-defined structs/enums; there is no `Rem`, indexing, call or conversion operator trait, no automatic primitive overriding, and `Eq` falls back to structural equality when not implemented. There are no generic methods inside impl blocks, associated type defaults or a general ownership/borrow checker. Mutable receiver mutation is limited to mutable variables and struct-field chains; array/map contents mutate through existing reference-handle builtins, and array elements or map entries cannot be mutable receivers directly. Trait declarations must be top-level, and methods inside an impl block cannot be generic themselves. `Self` works in method signatures, default bodies, return types and local annotations, but constructing a value with `Self { ... }` is not supported yet; write the concrete type name. Default bodies are checked when expanded for a concrete receiver (the interpreter checks them when a defaulted method runs, while native compilation checks them when it emits the used implementation), so an unused broken default body may go unnoticed until then. A generic bound is checked at generic function call sites and impl selection; method calls inside generic impl bodies on fields whose type is a bounded impl parameter do not automatically prefer the bound and may need an explicit `Trait.method(...)` call when another trait also declares that method.
- **Missing language features.** General associated-type trait objects and trait upcasting/downcasting, macros, nested module hierarchies, concurrency, FFI, owned/borrowed types, a regex engine, structured error types, local-time/zone APIs and additional standard modules. Lazy iterators exist for built-in collections and ranges and can be implemented by user types through `Iterator`/`IntoIterator`, but there are no chunks/grouping/windows, double-ended or exact-size iterator protocols, or lazy adapters over custom iterator types yet; custom `Iterator` values are consumed by `next`, `for` and `collect`/`collect_map`. Loop labels only attach to `while` and `for` (not to `if` or plain blocks), and nested loops may reuse a label, in which case the innermost matching loop wins.
- **Number parsing.** `is_int`/`is_float` and `try_to_int`/`try_to_float` follow the same rules as `to_int`/`to_float` in the same backend: surrounding whitespace is allowed, `Float` parsing accepts `inf` and `nan`, and out-of-range integers are rejected. The interpreter trims Unicode whitespace; the native runtime trims ASCII whitespace only. The native `strtod` also accepts a few C spellings the interpreter rejects, such as hex floats (`0x1p3`) and NaN payloads (`nan(x)`). `try_to_int`/`try_to_float` return `None` for invalid text instead of stopping. `from_codepoint(0)` can create a string containing a NUL byte that C output helpers truncate; printable code points round-trip normally.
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
| `src/interp/` | interpreter split into declaration analysis, match validation, trait dispatch, state, execution, calls and values |
| `src/codegen/` | static checks, generic and trait method monomorphization, C type/expression/statement emission, built-in enum and map helpers, closure wrappers and capture environments, C runtime helpers (including the conservative GC and tuple helpers) |
| `src/doc.rs` | Markdown API documentation generator for `ram doc` |
| `src/stdlib.rs` | pure Rust helpers and unit tests for the 0.41 encoding, path, filesystem, process, time, text and crypto builtins |
| `src/netlib.rs` | interpreter TCP/UDP socket handles, timeout loops, validation and networking unit helpers |
| `src/interp/stdlib_call.rs`, `src/codegen/stdlib_calls.rs` | interpreter and native codegen bridges for the 0.41 system/data and 0.42 socket builtins |
| `src/std_json.ram` | embedded `std:json` standard module (strict parser, serializer and helpers) |
| `src/std_url.ram`, `src/std_http.ram` | embedded `std:url` and `std:http` standard modules (URL parsing/query helpers and HTTP/1.1 foundations) |
| `src/project.rs` | `ram.toml` parsing, package/dependency resolution, git checkouts, `ram.lock`, project templates and native C compilation helper |
| `src/test_runner.rs` | `tests/**/*.ram` discovery, `test_*` validation, dual-mode test execution and failure reporting |
| `src/main.rs` | CLI: `new`, `init`, `run`, `build`, `test`, `check`, `doc`, `emit-c`, `version` |
| `editors/vscode/` | `.ram` language association, icon, language configuration and TextMate syntax highlighting |
| `tests/cli/` | end-to-end tests against both modes, split by language feature (including `traits.rs`, `traits_v3.rs`, `traits_v4.rs`, `iterators.rs`, `iterators_v2.rs`, `projects.rs`, `networking.rs` and `tooling.rs`) |

Both backends enforce the same type, mutability, and return rules. Every example is built natively and compared against the interpreter in `cargo test`, along with error cases.

## Roadmap

- Project/package/build/test tooling landed in 0.40.0 (strict `ram.toml`, path/git dependencies, deterministic lockfiles, binary build cache, `ram new`/`init`/`run`/`build`/`test`/`check`, dual-mode test runner and assertion helpers); registry/version solving, optional features, workspaces and package discovery remain future work.
- System and data standard library landed in 0.41.0 (bytes/hex/Base64/UTF-8, lexical paths, filesystem/process/env helpers, UTC time, text padding/lines, SHA-256/HMAC/random bytes/constant-time comparison and the embedded `std:json` module); regex, local time zones, structured errors, authenticated crypto, chunks/grouping/windows iterators and further data formats remain future work.
- Additional iterator adapters (chunks, grouping, windows, exact-size/double-ended traits), richer collections and math helpers remain incremental standard-library work.
- Networking and web foundations landed in 0.42.0 (TCP/UDP socket builtins with timeouts and bounds, embedded `std:url` and `std:http`, loopback/example tests and explicit deferred-TLS boundary); keep-alive/async HTTP, binary bodies, richer routing, TLS/backend integration and cross-platform sockets remain future work.
- FFI/native interop (including the real TLS backend integration and database/GUI bindings), then concurrency/async, and application layers (TUI, desktop GUI and mobile packaging).
- Developer ecosystem maturity: REPL, formatter, language-server diagnostics, richer editor packaging and package discovery.
- Tighter control over memory when needed (weak references, explicit collection hints or an ownership layer), without giving up the simple default.
- Compiler performance, optimization and self-hosting experiments, including a RAM-written lexer/parser and LLVM backend option.

## License

MIT
