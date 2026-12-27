# Native C FFI

RAM 0.43.0 can call C functions through a small, explicit `extern "C"` boundary. FFI is available only in native builds (`ram build` and the native path of `ram test`); the interpreter rejects any program that declares an extern function.

## Declaring foreign functions

```ram
extern "C" {
    fn c_add(a: Int, b: Int) -> Int
    fn c_greet(name: Str) -> Str
    fn c_buffer_new(n: Int) -> RawPtr
    fn c_buffer_free(p: RawPtr)
    fn c_apply(cb: fn(Int, Int) -> Int, a: Int, b: Int) -> Int
}

fn mul(a: Int, b: Int) -> Int { return a * b; }

let p = c_buffer_new(16)
println(c_add(20, 22))
println(c_greet("RAM"))
println(c_apply(mul, 6, 7))
c_buffer_free(p)
```

`bahya` (IAST `bāhya`, Devanagari `बाह्य`) is the Sanskrit keyword equivalent of `extern`. A `pub`/`prakasha` extern block can be imported from a named module; the original C symbol name is preserved at the linker boundary, including when the block is imported through an alias. Extern declarations currently expose the C symbol under the same name in RAM; there is no separate rename syntax yet.

Extern declarations must be top-level and have no body. Generic externs, receivers, nested blocks, non-`"C"` calling conventions, and unsupported ABI types are rejected by `ram check`, `ram build`, `ram emit-c` and `ram doc` with a diagnostic naming the declaration or parameter.

## ABI types

| RAM type | C type | Notes |
|---|---|---|
| `Int` | `int64_t` | |
| `Float` | `double` | |
| `Bool` | `bool` | |
| `Str` | `const char*` | Borrowed NUL-terminated UTF-8 input; returned strings are copied |
| `Unit` (return only) | `void` | `Unit` parameters are rejected |
| `RawPtr` (`suchak`/`sūcaka`/`सूचक`) | `void*` | Opaque handle; RAM cannot dereference it |
| `fn(scalar, ...) -> scalar\|Unit` | C function pointer | Callback parameter only; no `Str` parameters or returns |

Structs, unions, arrays, maps, tuples, generic types, C enums, function pointers returned from C, variadic functions, custom calling conventions, `long double` and explicit signed/unsigned widths are not supported yet. Non-ASCII symbol names and C keywords are rejected. C headers are not parsed; write declarations by hand.

## Strings, pointers and ownership

- A `Str` argument is passed as a borrowed C string. It must be NUL-terminated UTF-8; embedded NUL bytes are not rejected at the call boundary.
- A returned `Str` is checked for NULL and valid UTF-8, then copied into RAM-managed memory. A C buffer reused on the next call cannot corrupt an earlier RAM string. A NULL or invalid return terminates the process with a diagnostic naming the C function.
- `RawPtr` is an opaque pointer. It can be stored in variables, structs, arrays, maps and tuples, compared with `==`/`!=`, converted with `ptr_from_int`/`ptr_to_int` (`ank_suchak`/`suchak_ank`), tested with `ptr_is_null` (`suchak_shunya`) and created with `ptr_null` (`shunya_suchak`). It cannot be dereferenced from RAM.
- Native memory belongs to the C side. Create and release handles through explicit foreign calls. There are no automatic finalizers, destructor registration or GC integration for opaque handles.

## Callbacks

A callback parameter may be a contextless C function pointer with `Int`, `Float`, `Bool` or `RawPtr` parameters and a scalar or `Unit` return. The argument must name a top-level, non-generic RAM function with an exact matching signature. Codegen emits a native thunk and deduplicates identical callbacks.

Lambdas, capturing closures, nested function-pointer types, callback signatures with `Str`, callbacks that need a user-data/context pointer, and callbacks stored or invoked from other threads are not supported. Trampolines run synchronously on the calling thread.

## Linking

Pass linker metadata on the command line:

```sh
ram build app.ram --link-lib m --link-search ./libs --link-object helper.o -o app
```

Or put it in the root `ram.toml`:

```toml
[build]
link_libs = ["m"]
link_search = ["./libs"]
link_objects = ["helper.o"]
```

`--link-lib <name>` becomes `-l<name>`, `--link-search <dir>` becomes `-L<dir>`, and `--link-object <file>` adds the object file before the libraries. Relative paths in `ram.toml` resolve against the project root; relative paths from CLI flags resolve against the current directory. These flags are repeatable. Both project and native-test build cache keys include linker metadata, so changing a linked object or library list invalidates the cached binary.

The C compiler is chosen from `CC` first, then `clang`, `gcc` or `cc`. The generated link command also adds `-lm`. There is no automatic library discovery or build-script system beyond these explicit options; project linker metadata is read only from the root `[build]` section.

## Interpreter policy

FFI is native-only:

- `ram run` rejects any program containing an extern declaration, even if the foreign function is never called.
- `ram test` runs FFI test files in native mode and prints a note that the interpreter was skipped.
- `ram test --interp` fails explicitly for FFI files.
- An FFI test file with no `[build]` link metadata may still use test helpers that do not require external symbols.

Use `ram build`, `ram test` or `ram test --native` for FFI programs.

## Example and tests

The paired examples [`examples/ffi_bridge.ram`](../examples/ffi_bridge.ram) (Romanized Sanskrit) and [`examples/ffi_bridge_en.ram`](../examples/ffi_bridge_en.ram) (English) call helpers in [`examples/ffi_helper.c`](../examples/ffi_helper.c):

```sh
cc -c examples/ffi_helper.c -o ffi_helper.o
cargo run -- build examples/ffi_bridge.ram --link-object ffi_helper.o -o ffi_bridge
./ffi_bridge
rm ffi_helper.o
```

End-to-end coverage lives in [`tests/cli/ffi.rs`](../tests/cli/ffi.rs): scalar, string, pointer and callback calls; UTF-8/NULL return checks; pointer builtins and aliases; multi-module `pub`/`bahya` blocks; negative ABI and callback diagnostics; manifest/CLI linking and cache invalidation; interpreter rejection; and paired-example output parity.

## Current limitations

FFI is verified on Android/Termux with clang. The ABI assumes the host C compiler and data model; cross-compilation needs a suitable `CC` and sysroot/link flags supplied by the caller, and no cross-compilation presets exist yet. By-value or by-pointer structs/unions/arrays, C enums, function pointers returned from C, variadic functions, custom ABIs, C preprocessor/header parsing and generated binding scripts are deferred. C crashes and ABI mismatches cannot be caught from RAM. Context-carrying or thread-safe callbacks, native-handle finalizers and real TLS backend integration remain future work.

See [REFERENCE.md](REFERENCE.md) for the rest of the language and [GitHub Releases](https://github.com/heavenly-Devine-Demon-Cult/Ram/releases) for the full 0.43.0 release notes and downloadable archives.
