# RAM

**Sanskrit within, speed without.**

> **Warning: beta software.** RAM is an early beta. It is fine for small programs, experiments and learning, but the language, syntax, builtins, manifests and generated C can still change without notice. There are real gaps too, and it should not be used for anything important yet. See [Current limitations](docs/REFERENCE.md#not-done-yet) for the full list.

RAM is an independent, general-purpose programming language written in Rust. Its keywords come from Sanskrit, and the default style is plain Romanized Sanskrit (`kriya`, `yadi`, `phala`). English keywords (`fn`, `if`, `return`) are just as valid, and IAST spellings (`kriyā`) and Devanagari (`क्रिया`) work too. All spellings resolve to the same tokens in the lexer.

There is a tree-walking interpreter for quick runs and a C backend that emits C11 and builds a native binary with clang or gcc. The compiler has no external crates.

**Version 0.71.0** — Pipe operator (`|>`), struct field shorthand (`Point { x, y }`, `Point { x, ..base }`), and numeric range patterns in `match` (`0..=9 => ...`, `10..20 => ...`, `-50.0..0.0 => ...`). Left-associative `|>` desugars cleanly to function and method calls (`x |> double |> add(4)` → `add(double(x), 4)`), struct literals accept shorthand fields alongside overrides and `..base`, and `match` supports inclusive/exclusive `Int` and `Float` range patterns (including nested and or-patterns) across the parser, shared `match_check`, interpreter, and native C11 backend. Builds on 0.70.0 `f"..."` strings / inclusive `for` ranges / struct update syntax, 0.69.0 destructuring in `for` loops and lambda parameters, 0.68.0 `Rem` trait / `Float %` / tuple ordering, 0.67.0 `Map` index syntax, 0.66.0 open-ended slicing, 0.65.0 inherent `impl Type` blocks and `Self { ... }` literals, 15 embedded pure-RAM standard modules, `ram repl`, `ram bench`, `ram clean`, `ram test --list/--json/--fail-fast`, O(n log n) stable merge `sort_by`, and LSP hover/definition/documentSymbol/references. See [GitHub Releases](https://github.com/heavenly-Devine-Demon-Cult/Ram/releases) for detailed per-version notes and downloadable archives.

## Quick start

```sh
cargo build --release

# run an example in the interpreter
./target/release/ram run examples/fib.ram

# compile a native binary
./target/release/ram build examples/fib.ram -o fib
./fib

# list targets, cross-compile, type-check and inspect generated C
./target/release/ram targets
./target/release/ram build examples/tour.ram --target x86_64-pc-windows-gnu -o tour.exe
./target/release/ram check examples/tour.ram
./target/release/ram emit-c examples/tour.ram --target x86_64-pc-windows-gnu
./target/release/ram doc examples/traits_default.ram

# create and run a project
./target/release/ram new demo_app
cd demo_app
../target/release/ram run
../target/release/ram test
../target/release/ram build
./target/demo_app
cd ..

# create an interactive TUI project
./target/release/ram new tui_demo --template tui

# create a GUI project (RAM_GUI_HEADLESS=1 ./target/release/ram run -- --smoke)
./target/release/ram new gui_demo --template gui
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

The same program in English:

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

## What RAM gives you

- **A compact language:** types and variables, functions and closures, arrays, tuples, structs, enums, pattern matching, generics, traits with default methods and associated types, operator traits and dynamic trait objects, `Option`/`Result` with `?`, insertion-ordered hash maps, destructuring, labelled loops and modules with visibility.
- **A practical standard library:** strings with Unicode code-point helpers, formatting, files and stdin/stdout, math, environment and process helpers, lexical paths, bytes/hex/Base64/UTF-8, UTC time, SHA-256/HMAC/random bytes, JSON, URL and HTTP foundations, TCP/UDP sockets, and eager array helpers plus lazy iterator pipelines.
- **Two backends with one behavior:** the interpreter and the native C backend share the same programs; native builds include conservative garbage collection. Every example and error case is tested in both modes.
- **Projects and tooling:** `ram.toml` manifests with path/git dependencies, optional `[app]` metadata, deterministic lockfiles, target-aware build caching, `ram new`/`init`/`run`/`build`/`package`/`test`/`check`/`fmt`/`lint`/`lsp`/`doc`/`emit-c`/`targets`/`metadata`, assertion helpers, dual-mode tests and a VS Code extension with highlighting plus optional LSP diagnostics, formatting and completion.
- **Native C interop and targets:** call C libraries through a small explicit FFI boundary. FFI programs are built natively; the interpreter rejects extern declarations rather than silently skipping them. Cross-target builds select the matching platform C runtime, compiler/sysroot and linker flags for Linux, Windows, Android and iOS.
- **Concurrency and async foundations:** spawn top-level workers or `async fn` tasks, communicate through bounded `Int` channels, and share counters with mutexes and atomics in both backends. Async calls return task handles for `await`, timeout, try-await and cooperative cancellation. Tasks never share GC objects; native threads use private GC heaps.
- **Terminal/TUI toolkit:** raw terminal input/output helpers and the embedded `std:tui` module provide key and mouse/paste/focus event decoding, styled Unicode cell buffers, diff redraw, clipping, panels, wrapped text, progress bars and scrollable lists in both backends; `ram new --template tui` starts a working interactive project.
- **Native GUI and toolkit:** the embedded `std:gui` module provides a pure-RAM RGBA canvas with clipping, alpha blending, shapes, bitmap text, blitting and checksums, plus portable windows, pointer/key/text/wheel/lifecycle events, clipboard access and a headless backend for deterministic tests. The toolkit adds light/dark themes, rectangles, responsive grids, aligned/clipped labels, panels, normal/accent buttons, focus helpers and touch-target guidance; `ram new --template gui` starts a working GUI project. Native windows use the selected OS layer without third-party UI toolkits.
- **Cross-platform packaging:** `ram package` builds Linux/Windows zip bundles, Android NativeActivity APKs and unsigned iOS `.app` bundles, with `[app]` icon/asset copying, platform manifests and clear SDK/tool diagnostics. `--dry-run` works on any host; Android signing uses `apksigner` when configured.

The [language reference](docs/REFERENCE.md) documents the syntax, builtins, stdlib, tooling and limitations in detail. The [FFI guide](docs/FFI.md) covers ABI types, strings, pointers, callbacks, linking and ownership.

## Concurrency in brief

```ram
kriya utpadak(ch: Int) -> Int {
    vahini_presh(ch, 42);
    phala 0;
}

dhruva ch = vahini_nava(1)
dhruva t = sutra_arambh(utpadak, ch)
likh_pankti(vahini_grah(ch))   // Option.Some(42)
likh_pankti(sutra_milan(t))    // 0
```

The paired examples are [`examples/concurrency.ram`](examples/concurrency.ram) and [`examples/concurrency_en.ram`](examples/concurrency_en.ram). Threads, channels, mutexes and atomics are also available with English names (`thread_spawn`, `channel_new`, `mutex_new`, `atomic_new`, ...) and IAST/Devanagari aliases. Stage 1 is deliberately small: channels carry `Int` values only, worker callbacks must name a top-level non-capturing function, and there is no GC-object sharing across threads.

0.46.0 adds scalar async tasks on the same no-shared-GC rule. A call to an `async fn` starts a task and returns an `Int` handle; `await` consumes the handle and yields the task's `Int` result. `task_await_timeout`, `task_try_await`, `task_cancel` and `task_is_cancelled` cover bounded waiting and cooperative cancellation. The paired examples are [`examples/async_tasks.ram`](examples/async_tasks.ram) and [`examples/async_tasks_en.ram`](examples/async_tasks_en.ram). Async functions are currently non-generic, top-level and use plain `Int` parameters and an `Int` result; there is no event-loop scheduler, task-local storage, async sockets/HTTP or automatic cancellation of blocking work yet.

## TUI in brief

`std:tui` is pure RAM over the terminal builtins, so the same screen code runs in the interpreter and native builds. A quick sketch:

```ram
agama "std:tui" as tui

kriya chitra_banao() -> Result<tui.Screen, Str> {
    dhruva screen = tui.patal_nav(28, 5)?
    tui.patal_chaturasra(screen, 0, 0, 28, 5)
    tui.patal_sthap(screen, 2, 2, "Namaste, TUI!")
    phala Result<tui.Screen, Str>.Ok(screen)
}

milana chitra_banao() {
    Result.Ok(screen) => tui.patal_lekha(screen)
    Result.Err(message) => likh_pankti(message)
}
```

The underlying builtins are `term_is_tty`, `term_enter_raw`, `term_leave_raw`, `term_size`, `term_read_byte` and `term_write` (with `tty_*` Sanskrit aliases). `std:tui` adds `read_key`, `read_event`, `key_name`, event-name and terminal-mode helpers, the `Screen` buffer and drawing helpers, plus aliases such as `patal_nav`, `patal_sthap` and `patal_lekha`. The paired headless examples are [`examples/tui_screen.ram`](examples/tui_screen.ram) / [`examples/tui_screen_en.ram`](examples/tui_screen_en.ram) and [`examples/tui_widgets.ram`](examples/tui_widgets.ram) / [`examples/tui_widgets_en.ram`](examples/tui_widgets_en.ram); `ram new --template tui` creates a working raw-terminal app with tests.

0.47.0 adds styled cells (`style`, `Color`, `attr_*`, `screen_put_styled`, `screen_set_style`), `screen_copy`/`screen_diff`/`screen_draw_diff`, rich events (`read_event` for keys, SGR mouse, bracketed paste and focus, with `enable_events`/`disable_events`) and widgets (`screen_panel`, `screen_wrap`, `screen_progress`, `screen_list`, `screen_center`). Screens still store one Unicode code point per cell; grapheme clusters/wide East Asian columns, terminal resize signal events, high-level forms/tables/dialogs, desktop GUI toolkits, mobile packaging and an async event-loop scheduler are not included yet. See the [language reference](docs/REFERENCE.md) for the full API and limitations.

## GUI in brief

`std:gui` keeps drawing in pure RAM and talks to a small window/event runtime, so the same canvas code runs in the interpreter, headless native builds and real platform windows:

```ram
agama "std:gui" as gui

let phalak = match gui.canvas_new(160, 90) {
    Result.Ok(c) => c,
    Result.Err(message) => { println(message); gui.Canvas { width: 1, height: 1, pixels: [0] } }
}
gui.canvas_fill_rect(phalak, 0, 0, 160, 90, gui.rgb(18, 24, 38))
gui.canvas_fill_rect(phalak, 20, 20, 60, 12, gui.rgb(46, 160, 90))
gui.canvas_text(phalak, 20, 44, "Namaste, GUI!", gui.rgb(255, 255, 255), 1)

let gavaksha = match gui.window_new("Namaste", 160, 90) {
    Result.Ok(w) => w,
    Result.Err(message) => { println(message); gui.Window { id: 0 } }
}
match gui.window_present(gavaksha, phalak) {
    Result.Ok(ok) => println("presented=", ok),
    Result.Err(message) => println(message)
}
gui.window_destroy(gavaksha)
```

`gui.canvas_*` covers pixels, rectangles, frames, lines, circles, blits, clones, scaled 6x9 ASCII bitmap text and checksums. `gui.window_*` covers creation, resize, title, presentation, scaling, redraw requests, `Event` polling/injection and clipboard access, with Romanized Sanskrit aliases such as `gavaksha_nav`, `chitra_pradarsh`, `ghatana_grah` and `phalak_path`. The toolkit layer adds `theme_dark`/`theme_light`, `rect`/`rect_contains`/`rect_inset`, `grid_cell`/`grid_index_at`/`responsive_columns`, `text_fit`/`draw_text`/`label`, `panel`/`panel_titled`, `button`/`button_accent`, `Focus` helpers and `touch_target` (44 px recommendation). Set `RAM_GUI_HEADLESS=1` (or `true`) to force the headless backend; `ram run` always uses it. Native backends are X11 on Linux (UTF-8 text input decoded from X11), Win32/GDI on Windows (UTF-16 surrogate pairs combined), `ANativeWindow` on Android (attached by `ram package`'s synchronized NativeActivity glue, with surface recreation/resize forwarding; standalone window creation returns a clear error unless headless) and UIKit/CoreGraphics on iOS. `ram package` builds app bundles/APK/unsigned `.app`; iOS compile/link still needs macOS/Xcode, and there is no retained layout engine, advanced widget set, text shaping, signed IPA export or app store workflow yet. The paired rendering examples are [`examples/gui_render.ram`](examples/gui_render.ram) / [`examples/gui_render_en.ram`](examples/gui_render_en.ram) and widget snapshots [`examples/gui_widgets.ram`](examples/gui_widgets.ram) / [`examples/gui_widgets_en.ram`](examples/gui_widgets_en.ram); `ram new --template gui` creates a working GUI starter with headless tests. See the [language reference](docs/REFERENCE.md) for the full API and platform caveats.

## Packaging in brief

Inside a project with `ram.toml`:

```sh
ram package --target x86_64-unknown-linux-gnu --release
ram package --target x86_64-pc-windows-gnu --release
ram package --target aarch64-linux-android --release
ram package --target aarch64-apple-ios-sim --release
ram package --target aarch64-apple-ios --dry-run
```

The packager writes a platform bundle under `target/<triple>/`: Linux `bin/` executable + desktop entry + zip, Windows `.exe` + application manifest + zip, Android NativeActivity `.apk`, or iOS `.app` (`Info.plist` + executable). `[app]` metadata supplies `id`, `display_name`, `icon` and `assets`; missing or path-escaping resources are rejected. Android needs an NDK plus Android SDK `aapt2`, `zipalign` and `android.jar` (`ANDROID_HOME`/`ANDROID_SDK_ROOT`, or `AAPT2`/`ZIPALIGN`/`ANDROID_JAR`); optional signing uses `RAM_ANDROID_KEYSTORE`, `RAM_ANDROID_KEY_ALIAS`, `RAM_ANDROID_KEYSTORE_PASS` and `RAM_ANDROID_KEY_PASS` with `apksigner`. Android APKs are produced unsigned unless a keystore is supplied; signed IPA export and store publishing are not implemented. `ram package --dry-run` works without a compiler/SDK. See the [language reference](docs/REFERENCE.md) for formats and platform caveats.

## Native FFI in brief

```ram
extern "C" {
    fn c_add(a: Int, b: Int) -> Int
    fn c_greet(name: Str) -> Str
    fn c_apply(cb: fn(Int, Int) -> Int, a: Int, b: Int) -> Int
}

fn mul(a: Int, b: Int) -> Int { return a * b; }

println(c_add(20, 22))
println(c_greet("RAM"))
println(c_apply(mul, 6, 7))
```

`bahya` is the Sanskrit keyword form of `extern`. `RawPtr` (`suchak`) is an opaque `void*` handle with null creation, integer conversion, equality and null testing; RAM does not dereference it. Link libraries, search paths and object files with `ram build --link-lib`, `--link-search`, `--link-object` or with `[build] link_libs`, `link_search`, `link_objects` in `ram.toml`. The paired examples are [`examples/ffi_bridge.ram`](examples/ffi_bridge.ram) and [`examples/ffi_bridge_en.ram`](examples/ffi_bridge_en.ram) with [`examples/ffi_helper.c`](examples/ffi_helper.c).

```sh
cc -c examples/ffi_helper.c -o ffi_helper.o
./target/release/ram build examples/ffi_bridge.ram --link-object ffi_helper.o -o ffi_bridge
./ffi_bridge
rm ffi_helper.o
```

FFI 0.43.0 supports `Int`, `Float`, `Bool`, `Str` and `RawPtr` by value, `Unit` returns and contextless scalar callbacks. Structs/unions/arrays across the boundary, variadics, custom ABIs, C header parsing, context-carrying callbacks, native-handle finalizers and cross-compilation presets are not supported yet. See [FFI.md](docs/FFI.md) for the full contract.

## Examples and tests

`examples/` contains paired Romanized Sanskrit and English programs covering the language and standard library, along with IAST and Devanagari samples. Every example is type-checked, built natively and compared against the interpreter by the test suite.

```sh
cargo test
```

End-to-end tests live in `tests/cli/` and target both the interpreter and native backend.

## Documentation

- [Language reference](docs/REFERENCE.md) — syntax, types, standard library, project system, testing, tooling, design and current limitations.
- [Native C FFI guide](docs/FFI.md) — declarations, ABI types, callbacks, linking, ownership and restrictions.
- [GitHub Releases](https://github.com/heavenly-Devine-Demon-Cult/Ram/releases) — detailed notes for each tagged version plus downloadable assets: a Linux x86_64 binary bundle (`ram-<version>-linux-x86_64.zip`), a tracked-source archive (`ram-<version>-source.zip`) and `SHA256SUMS.txt`. Pushing a `v*` tag runs the release workflow, which tests and builds the release and attaches the archives.
- `ram doc [file.ram]` — generate Markdown API documentation for a file's own declarations.
- [VS Code extension notes](editors/README.md) — syntax highlighting plus optional language-server integration for `.ram` files.

## Developer tools in brief

`ram fmt <file.ram>` (or `ram fmt --all` inside a project) normalizes indentation and spacing without changing tokens, keyword spelling, comments or string literals. `ram fmt --check` leaves files untouched and exits non-zero when formatting is needed. `ram lint <file.ram>` reports conservative warnings W001–W006; use `--all` for project files and `--deny-warnings` in CI. `ram lsp` starts a stdio language server for editors, providing live checker/lint diagnostics, document formatting and keyword/builtin completion; point the VS Code `ram.serverPath` setting at the `ram` executable if it is not on `PATH`. See the [language reference](docs/REFERENCE.md) for the exact rules and current scope.

## Roadmap

Application layers and developer tools are underway: 0.45.0 provides the terminal/TUI foundation, 0.46.0 adds scalar async task foundations, 0.47.0 adds styled cells, diff redraw, rich input events and higher-level TUI widgets, 0.48.0 adds the formatter/linter foundation, 0.49.0 adds the language-server foundation, 0.50.0 adds the hash-backed map and Unicode text foundation, 0.51.0 adds cross-target builds with a split portable/platform runtime and optional app metadata, 0.52.0 adds the native GUI foundation with the pure-RAM `std:gui` canvas/window API and OS-native window backends, 0.53.0 adds the pure-RAM UI toolkit with themes, layout grids, labels, panels, buttons, focus helpers and the `--template gui` project starter, 0.54.0 adds cross-platform packaging for Linux/Windows bundles, Android NativeActivity APKs and unsigned iOS `.app` bundles, and 0.55.0 hardens GUI event/input/lifecycle behavior with parity and stress coverage. Still ahead are a cooperative event-loop scheduler with async sockets/HTTP, signed IPA/store workflows and advanced GUI layout/widgets, richer FFI (aggregate types, generated bindings, context-carrying callbacks and native-resource finalizers), additional iterator adapters and collections, and authenticated crypto with real TLS integration. Developer tooling beyond stage 1 (REPL, debugger/DAP integration, advanced LSP features such as rename/go-to-definition/hover/autofix, package registry/publishing and configurable lint rules) plus compiler performance work and self-hosting experiments are also planned.

## License

MIT
