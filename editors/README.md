# RAM editor support

This directory holds optional editor integration for RAM source files (`.ram`).

## VS Code / VSCodium

`editors/vscode` is a small, dependency-free language extension. It associates
`.ram` files with the `ram` language id, adds a TextMate grammar covering
English, Romanized Sanskrit, IAST and Devanagari keywords, and configures
comments, brackets and auto-closing pairs.

To try it locally, copy or symlink `editors/vscode` into your editor extensions
directory (for example `~/.vscode/extensions/ram-language`) and reload the
window. Packaging for the marketplace is a future step.

The grammar is intentionally a highlighting aid, not a language server:
diagnostics come from `ram check` / `ram run` / `ram build`.
