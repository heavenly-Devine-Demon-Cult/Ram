# RAM editor support

This directory holds optional editor integration for RAM source files (`.ram`).

## VS Code / VSCodium

`editors/vscode` is a small, dependency-free language extension. It associates
`.ram` files with the `ram` language id, adds a TextMate grammar covering
English, Romanized Sanskrit, IAST and Devanagari keywords, configures comments,
brackets and auto-closing pairs, and launches `ram lsp` for editor features:

- live diagnostics from `ram check` plus `W001`–`W006` lint warnings for unsaved
  buffers (project imports resolve from the document path; imported files are
  read from disk);
- document formatting through `ram fmt`;
- keyword, Romanized/IAST/Devanagari alias and builtin completion.

The extension requires a `ram` executable on `PATH` for language-server
features. If you keep it elsewhere, set the `ram.serverPath` VS Code setting to
the executable path. The server is started as `ram lsp` over stdio.

To try it locally, copy or symlink `editors/vscode` into your editor extensions
directory (for example `~/.vscode/extensions/ram-language`) and reload the
window. Packaging for the marketplace is a future step.

Stage 1 of the language server does not provide hover, go-to-definition,
references, rename/refactoring, code actions/autofix, semantic tokens or a
debugger. Without the server, syntax highlighting still works and diagnostics
can be checked with `ram check` / `ram run` / `ram build`.
