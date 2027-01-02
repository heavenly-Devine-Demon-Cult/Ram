//! Source loader and module resolver.
//!
//! Two import styles are supported at the top level:
//!
//! - `import "path.ram"` / `agama "path.ram"` is an *open import*. It has the
//!   historical flat-include behaviour: all declarations in the imported file
//!   become visible by their bare names, and the imported file's top-level
//!   statements run once at the import site. This keeps older multi-file RAM
//!   programs working unchanged.
//! - `import "path.ram" as name` is a *module import*. Only declarations marked
//!   `pub` / `prakasha` are exported, and they are reached through qualified
//!   names such as `name.fn_name(...)`, `name.TypeName` and
//!   `name.TypeName.Variant(...)`.
//!
//! `use` / `upayoga` selectively brings an exported item into the current
//! file's bare namespace (`use name.item`) or renames a module alias
//! (`use name as short`).
//!
//! Internally imported module declarations get a canonical name such as
//! `$m2$Point`. The entry file keeps plain names. Both backends see one flat
//! AST after resolution; module initialization order follows import sites and
//! each file's top-level statements run at most once.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::ast::*;
use crate::{lexer, parser};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SymKind {
    Fn,
    Struct,
    Enum,
    Trait,
}

#[derive(Clone, Debug)]
struct Symbol {
    kind: SymKind,
    canonical: String,
    is_pub: bool,
    line: usize,
}

#[derive(Clone, Debug, Default)]
struct ModuleNs {
    /// Own declarations plus open imports and selectively used items.
    visible: HashMap<String, Symbol>,
    /// Import aliases (`import ... as name`) and `use alias as short`.
    aliases: HashMap<String, usize>,
    /// Public declarations owned by this module (what a named import can see).
    public: HashMap<String, Symbol>,
    /// Own declarations plus transitively open-imported declarations (legacy flat view).
    flat_all: HashMap<String, Symbol>,
}

struct RawModule {
    display: String,
    stmts: Vec<Stmt>,
}

/// Package metadata supplied by the project system to the loader. `packages`
/// is keyed by each package's declared manifest name; `deps` maps the import
/// alias visible inside that package to the target package's declared name.
#[derive(Clone, Debug, Default)]
pub struct PackageEnv {
    pub packages: HashMap<String, PackageInfo>,
}

#[derive(Clone, Debug)]
pub struct PackageInfo {
    pub source_dir: PathBuf,
    pub deps: HashMap<String, String>,
}

struct Loader {
    modules: Vec<RawModule>,
    by_path: HashMap<PathBuf, usize>,
    nss: Vec<ModuleNs>,
    stack: Vec<PathBuf>,
    packages: Option<PackageEnv>,
}

/// Imported modules get line numbers offset by this stride so backend
/// diagnostics can still say which file a line came from after flattening.
const LINE_STRIDE: usize = 1_000_000;
static MODULE_FILES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn module_files() -> &'static Mutex<Vec<String>> {
    MODULE_FILES.get_or_init(|| Mutex::new(vec![String::new()]))
}

/// Replace encoded imported-module line numbers in backend errors with
/// `file:line`, leaving ordinary entry-file diagnostics untouched.
pub fn humanize_error(msg: &str) -> String {
    let files = match module_files().lock() {
        Ok(g) => g.clone(),
        Err(_) => return msg.to_string(),
    };
    let bytes = msg.as_bytes();
    let mut out = String::with_capacity(msg.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        // Canonical module names are an implementation detail; never leak
        // `$m3$Point` into user-facing diagnostics.
        if bytes[i] == b'$' && i + 2 < bytes.len() && bytes[i + 1] == b'm' {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 2 && j < bytes.len() && bytes[j] == b'$' {
                i = j + 1;
                continue;
            }
        }
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let raw = &msg[start..i];
            let value = raw.parse::<usize>().unwrap_or(0);
            if i < bytes.len() && bytes[i] == b':' && value >= LINE_STRIDE {
                let id = value / LINE_STRIDE;
                let line = value % LINE_STRIDE;
                if id > 0 && id < files.len() && !files[id].is_empty() && line > 0 {
                    out.push_str(&files[id]);
                    out.push(':');
                    out.push_str(&line.to_string());
                    continue;
                }
            }
            out.push_str(raw);
        } else {
            let ch = msg[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Load, resolve and flatten a RAM entry file.
pub fn load_program(path: &str) -> Result<Vec<Stmt>, String> {
    load_program_with_packages(path, None, None)
}

/// Load a program with project package metadata. `current_package` names the
/// package that owns the entry file; `pkg:NAME/path.ram` imports resolve
/// against that package's own source directory or one of its declared
/// dependencies.
pub fn load_program_with_packages(
    path: &str,
    packages: Option<&PackageEnv>,
    current_package: Option<&str>,
) -> Result<Vec<Stmt>, String> {
    load_program_inner(path, None, packages, current_package)
}

/// Load a program from an in-memory entry source while resolving its imports
/// from disk. Used by the language server for unsaved editor buffers.
pub fn load_program_with_source(
    path: &str,
    source: &str,
    packages: Option<&PackageEnv>,
    current_package: Option<&str>,
) -> Result<Vec<Stmt>, String> {
    load_program_inner(path, Some(source), packages, current_package)
}

fn canonical_or_virtual(
    entry: &Path,
    display: &str,
    virtual_source: bool,
) -> Result<PathBuf, String> {
    if let Ok(canon) = fs::canonicalize(entry) {
        return Ok(canon);
    }
    if virtual_source {
        let parent = entry.parent().unwrap_or_else(|| Path::new("."));
        if let Ok(parent_canon) = fs::canonicalize(parent) {
            if let Some(name) = entry.file_name() {
                return Ok(parent_canon.join(name));
            }
        }
    }
    Err(format!(
        "cannot read `{}`: no such file or directory",
        display
    ))
}

fn load_program_inner(
    path: &str,
    source_override: Option<&str>,
    packages: Option<&PackageEnv>,
    current_package: Option<&str>,
) -> Result<Vec<Stmt>, String> {
    if let Ok(mut files) = module_files().lock() {
        *files = vec![String::new()];
    }
    let entry = PathBuf::from(path);
    let canon = canonical_or_virtual(&entry, path, source_override.is_some())?;
    let mut loader = Loader {
        modules: Vec::new(),
        by_path: HashMap::new(),
        nss: Vec::new(),
        stack: Vec::new(),
        packages: packages.cloned(),
    };
    let root = loader.load_file(&canon, path, current_package, None, source_override)?;
    loader.build_namespaces()?;
    let mut resolved = Vec::with_capacity(loader.modules.len());
    for id in 0..loader.modules.len() {
        let mut module = loader.resolve_module(id)?;
        if id > 0 {
            let base = id * LINE_STRIDE;
            for s in &mut module {
                shift_stmt_lines(s, base);
            }
        }
        resolved.push(module);
    }
    Ok(loader.assemble(&resolved, root))
}

fn std_module_source(name: &str) -> Option<&'static str> {
    match name {
        "json" => Some(include_str!("std_json.ram")),
        "url" => Some(include_str!("std_url.ram")),
        "http" => Some(include_str!("std_http.ram")),
        "tui" => Some(include_str!("std_tui.ram")),
        "gui" => Some(include_str!("std_gui.ram")),
        "csv" => Some(include_str!("std_csv.ram")),
        "regex" => Some(include_str!("std_regex.ram")),
        "datetime" => Some(include_str!("std_datetime.ram")),
        "math" => Some(include_str!("std_math.ram")),
        "args" => Some(include_str!("std_args.ram")),
        "ini" => Some(include_str!("std_ini.ram")),
        "uuid" => Some(include_str!("std_uuid.ram")),
        "semver" => Some(include_str!("std_semver.ram")),
        "log" => Some(include_str!("std_log.ram")),
        "test" => Some(include_str!("std_test.ram")),
        _ => None,
    }
}

impl Loader {
    fn load_file(
        &mut self,
        canon: &Path,
        display: &str,
        current_package: Option<&str>,
        embedded: Option<&str>,
        source_override: Option<&str>,
    ) -> Result<usize, String> {
        let src = match (source_override, embedded) {
            (Some(text), _) => text.to_string(),
            (None, Some(text)) => text.to_string(),
            (None, None) => fs::read_to_string(canon)
                .map_err(|e| format!("cannot read `{}`: {}", display, e))?,
        };
        let toks = lexer::lex(&src).map_err(|e| format!("{}:{}", display, e))?;
        let stmts = parser::parse(toks).map_err(|e| format!("{}:{}", display, e))?;
        check_top_level_only(&stmts, display)?;

        let id = self.modules.len();
        self.modules.push(RawModule {
            display: display.to_string(),
            stmts: Vec::new(),
        });
        if id > 0 {
            if let Ok(mut files) = module_files().lock() {
                if files.len() <= id {
                    files.resize(id + 1, String::new());
                }
                files[id] = display.to_string();
            }
        }
        self.by_path.insert(canon.to_path_buf(), id);
        // Push before loading imports so cycles through this file are detected.
        self.stack.push(canon.to_path_buf());

        // Resolve imports in source order, recursively loading targets.
        let mut new_stmts = Vec::with_capacity(stmts.len());
        let dir = canon.parent().unwrap_or_else(|| Path::new("."));
        for s in stmts {
            match s {
                Stmt::Import { path, alias, line } => {
                    let mut target_package = current_package.map(str::to_string);
                    let (target_canon, target_embedded): (PathBuf, Option<&'static str>) =
                        if let Some(std_name) = path.strip_prefix("std:") {
                            let Some(source) = std_module_source(std_name) else {
                                return Err(format!(
                                    "{}:{}: unknown standard module `{}` (available: std:json, std:url, std:http, std:tui, std:gui, std:csv, std:regex, std:datetime, std:math, std:args, std:ini, std:uuid, std:semver, std:log, std:test)",
                                    display, line, path
                                ));
                            };
                            (PathBuf::from(format!("std:{}", std_name)), Some(source))
                        } else {
                            let target_path = if let Some(rest) = path.strip_prefix("pkg:") {
                                let Some((pkg_name, rel)) = rest.split_once('/') else {
                                    return Err(format!(
                                        "{}:{}: package import `{}` must name a file, e.g. `pkg:name/module.ram`",
                                        display, line, path
                                    ));
                                };
                                if rel.is_empty() {
                                    return Err(format!(
                                        "{}:{}: package import `{}` is missing a file path",
                                        display, line, path
                                    ));
                                }
                                if rel.starts_with('/') || rel.split(['/', '\\']).any(|p| p == "..")
                                {
                                    return Err(format!(
                                        "{}:{}: package import `{}` must stay inside the package source directory",
                                        display, line, path
                                    ));
                                }
                                let Some(env) = &self.packages else {
                                    return Err(format!(
                                        "{}:{}: package import `{}` requires a ram.toml project",
                                        display, line, path
                                    ));
                                };
                                let Some(owner) = current_package else {
                                    return Err(format!(
                                        "{}:{}: package import `{}` has no owning package context",
                                        display, line, path
                                    ));
                                };
                                let Some(owner_info) = env.packages.get(owner) else {
                                    return Err(format!(
                                        "{}:{}: internal error: unknown current package `{}` for import `{}`",
                                        display, line, owner, path
                                    ));
                                };
                                let resolved = if pkg_name == owner {
                                    Some(owner.to_string())
                                } else {
                                    owner_info.deps.get(pkg_name).cloned()
                                };
                                let Some(resolved) = resolved else {
                                    return Err(format!(
                                        "{}:{}: unknown package `{}` in import `{}`; add it to [dependencies] in ram.toml (or use the current package name `{}`)",
                                        display, line, pkg_name, path, owner
                                    ));
                                };
                                let Some(info) = env.packages.get(&resolved) else {
                                    return Err(format!(
                                        "{}:{}: internal error: missing resolved package `{}` for import `{}`",
                                        display, line, resolved, path
                                    ));
                                };
                                target_package = Some(resolved);
                                info.source_dir.join(rel)
                            } else {
                                dir.join(&path)
                            };
                            let target_canon = fs::canonicalize(&target_path).map_err(|e| {
                                format!("{}:{}: cannot import `{}`: {}", display, line, path, e)
                            })?;
                            if let Some(pos) = self.stack.iter().position(|p| p == &target_canon) {
                                let mut chain: Vec<String> = self.stack[pos..]
                                    .iter()
                                    .map(|p| p.display().to_string())
                                    .collect();
                                chain.push(target_canon.display().to_string());
                                return Err(format!(
                                    "{}:{}: import cycle: {}",
                                    display,
                                    line,
                                    chain.join(" -> ")
                                ));
                            }
                            (target_canon, None)
                        };
                    let target_id = if let Some(&tid) = self.by_path.get(&target_canon) {
                        tid
                    } else {
                        let target_display = target_canon.display().to_string();
                        self.load_file(
                            &target_canon,
                            &target_display,
                            target_package.as_deref(),
                            target_embedded,
                            None,
                        )?
                    };
                    let canon_str = target_canon.display().to_string();
                    // Store the canonical target path; the resolver looks it up
                    // again to connect the edge.
                    let _ = target_id;
                    new_stmts.push(Stmt::Import {
                        path: canon_str,
                        alias,
                        line,
                    });
                }
                other => new_stmts.push(other),
            }
        }
        self.stack.pop();
        self.modules[id].stmts = new_stmts;
        Ok(id)
    }

    fn build_namespaces(&mut self) -> Result<(), String> {
        let n = self.modules.len();
        self.nss = vec![ModuleNs::default(); n];
        // Import edges do not always follow id order (a module imported earlier
        // can be imported again by a later one), so compute a real dependency
        // post-order: every target namespace is built before its importers.
        fn visit(
            id: usize,
            modules: &[RawModule],
            by_path: &HashMap<PathBuf, usize>,
            seen: &mut HashSet<usize>,
            order: &mut Vec<usize>,
        ) {
            if !seen.insert(id) {
                return;
            }
            for s in &modules[id].stmts {
                if let Stmt::Import { path, .. } = s {
                    if let Some(&target) = by_path.get(Path::new(path)) {
                        visit(target, modules, by_path, seen, order);
                    }
                }
            }
            order.push(id);
        }
        let mut order = Vec::with_capacity(n);
        let mut seen = HashSet::new();
        for id in 0..n {
            visit(id, &self.modules, &self.by_path, &mut seen, &mut order);
        }
        for id in order {
            let stmts = self.modules[id].stmts.clone();
            let display = self.modules[id].display.clone();
            let mut own: Vec<(String, Symbol)> = Vec::new();
            let mut imports_open: Vec<(usize, usize)> = Vec::new();
            let mut imports_named: Vec<(String, usize, usize)> = Vec::new();
            let mut uses: Vec<(Vec<String>, Option<String>, usize)> = Vec::new();

            for s in &stmts {
                match s {
                    Stmt::Fn(f) => own.push((
                        f.name.clone(),
                        Symbol {
                            kind: SymKind::Fn,
                            canonical: canonical_name(id, &f.name),
                            is_pub: f.is_pub,
                            line: f.line,
                        },
                    )),
                    Stmt::StructDef(sd) => own.push((
                        sd.name.clone(),
                        Symbol {
                            kind: SymKind::Struct,
                            canonical: canonical_name(id, &sd.name),
                            is_pub: sd.is_pub,
                            line: sd.line,
                        },
                    )),
                    Stmt::EnumDef(ed) => own.push((
                        ed.name.clone(),
                        Symbol {
                            kind: SymKind::Enum,
                            canonical: canonical_name(id, &ed.name),
                            is_pub: ed.is_pub,
                            line: ed.line,
                        },
                    )),
                    Stmt::TraitDef(td) => own.push((
                        td.name.clone(),
                        Symbol {
                            kind: SymKind::Trait,
                            canonical: canonical_name(id, &td.name),
                            is_pub: td.is_pub,
                            line: td.line,
                        },
                    )),
                    Stmt::Import { path, alias, line } => {
                        let target =
                            self.by_path.get(Path::new(path)).copied().ok_or_else(|| {
                                format!(
                                    "{}:{}: internal error: unresolved import `{}`",
                                    display, line, path
                                )
                            })?;
                        match alias {
                            Some(a) => imports_named.push((a.clone(), target, *line)),
                            None => imports_open.push((target, *line)),
                        }
                    }
                    Stmt::Use { path, alias, line } => {
                        uses.push((path.clone(), alias.clone(), *line));
                    }
                    _ => {}
                }
            }

            let mut ns = ModuleNs::default();
            for (name, sym) in &own {
                // Same-file duplicates are left for both backends to report with
                // their usual "duplicate ..." wording.
                if !ns.visible.contains_key(name) {
                    ns.visible.insert(name.clone(), sym.clone());
                }
                if !ns.flat_all.contains_key(name) {
                    ns.flat_all.insert(name.clone(), sym.clone());
                }
                if sym.is_pub {
                    ns.public.insert(name.clone(), sym.clone());
                }
            }

            // Named import aliases first (uses may refer to them).
            for (alias, target, line) in &imports_named {
                if alias.is_empty() {
                    return Err(format!("{}:{}: empty module alias", display, line));
                }
                if let Some(prev) = ns.aliases.get(alias) {
                    if prev != target {
                        return Err(format!(
                            "{}:{}: module alias `{}` is already used for another module",
                            display, line, alias
                        ));
                    }
                } else {
                    ns.aliases.insert(alias.clone(), *target);
                }
            }

            // Open imports: take the target's flat view. This is transitive so
            // legacy nested imports keep working like textual inclusion.
            for (target, line) in &imports_open {
                let flat = self.nss[*target].flat_all.clone();
                let target_display = &self.modules[*target].display;
                for (name, sym) in flat {
                    if let Some(prev) = ns.visible.get(&name) {
                        if prev.canonical != sym.canonical {
                            return Err(duplicate_symbol_error(
                                &display,
                                *line,
                                &name,
                                prev,
                                Some((target_display, sym.line)),
                            ));
                        }
                        continue;
                    }
                    ns.visible.insert(name.clone(), sym.clone());
                    if !ns.flat_all.contains_key(&name) {
                        ns.flat_all.insert(name, sym);
                    }
                }
            }

            // An alias must not hide an ordinary declaration visible in this module.
            for (alias, _, line) in &imports_named {
                if let Some(prev) = ns.visible.get(alias) {
                    return Err(duplicate_symbol_error(&display, *line, alias, prev, None));
                }
            }

            // Resolve uses against the target module's public surface.
            for (path, alias, line) in &uses {
                match path.as_slice() {
                    [base] => {
                        let new_alias = match alias {
                            Some(a) => a.clone(),
                            None => {
                                return Err(format!(
                                    "{}:{}: `use {}` needs `as <alias>` when naming a module",
                                    display, line, base
                                ))
                            }
                        };
                        let target = match ns.aliases.get(base) {
                            Some(t) => *t,
                            None => {
                                return Err(format!(
                                    "{}:{}: unknown module alias `{}` in `use`",
                                    display, line, base
                                ))
                            }
                        };
                        if let Some(prev) = ns.aliases.get(&new_alias) {
                            if *prev != target {
                                return Err(format!(
                                    "{}:{}: alias `{}` is already used for another module",
                                    display, line, new_alias
                                ));
                            }
                        } else {
                            if let Some(prev) = ns.visible.get(&new_alias) {
                                return Err(duplicate_symbol_error(
                                    &display, *line, &new_alias, prev, None,
                                ));
                            }
                            ns.aliases.insert(new_alias, target);
                        }
                    }
                    [base, item] => {
                        let target = match ns.aliases.get(base) {
                            Some(t) => *t,
                            None => {
                                return Err(format!(
                                    "{}:{}: unknown module alias `{}` in `use`",
                                    display, line, base
                                ))
                            }
                        };
                        let sym = lookup_public(
                            &display,
                            &self.nss[target].public,
                            &self.nss[target].flat_all,
                            item,
                            base,
                            *line,
                        )?;
                        let local = alias.clone().unwrap_or_else(|| item.clone());
                        if let Some(prev) = ns.visible.get(&local) {
                            if prev.canonical != sym.canonical {
                                return Err(duplicate_symbol_error(
                                    &display, *line, &local, prev, None,
                                ));
                            }
                        } else {
                            ns.visible.insert(local, sym);
                        }
                    }
                    _ => {
                        return Err(format!(
                            "{}:{}: nested `use` paths are not supported yet; use `use module.item` (at most one dot)",
                            display, line
                        ))
                    }
                }
            }

            self.nss[id] = ns;
        }
        Ok(())
    }

    fn resolve_module(&self, id: usize) -> Result<Vec<Stmt>, String> {
        let module = &self.modules[id];
        let mut r = Resolver {
            loader: self,
            id,
            display: module.display.clone(),
            aliases: self.nss[id].aliases.clone(),
            visible: self.nss[id].visible.clone(),
            scopes: vec![HashSet::new()],
        };
        let mut out = Vec::new();
        for s in &module.stmts {
            match s {
                Stmt::Import { .. } => out.push(s.clone()),
                Stmt::Use { .. } => {}
                Stmt::Fn(f) => out.push(Stmt::Fn(r.resolve_fn(f, true)?)),
                Stmt::StructDef(sd) => {
                    let fields = sd
                        .fields
                        .iter()
                        .map(|(n, t)| Ok((n.clone(), r.resolve_type(t, sd.line)?)))
                        .collect::<Result<Vec<_>, String>>()?;
                    out.push(Stmt::StructDef(StructDef {
                        name: canonical_name(id, &sd.name),
                        is_pub: sd.is_pub,
                        type_params: sd.type_params.clone(),
                        fields,
                        line: sd.line,
                    }));
                }
                Stmt::EnumDef(ed) => {
                    let mut variants = Vec::new();
                    for v in &ed.variants {
                        let fields = v
                            .fields
                            .iter()
                            .map(|t| r.resolve_type(t, v.line))
                            .collect::<Result<Vec<_>, String>>()?;
                        variants.push(EnumVariant {
                            name: v.name.clone(),
                            fields,
                            line: v.line,
                        });
                    }
                    out.push(Stmt::EnumDef(EnumDef {
                        name: canonical_name(id, &ed.name),
                        is_pub: ed.is_pub,
                        type_params: ed.type_params.clone(),
                        variants,
                        line: ed.line,
                    }));
                }
                Stmt::TraitDef(td) => {
                    let mut methods = Vec::new();
                    for m in &td.methods {
                        let raw = FnDef {
                            name: m.name.clone(),
                            is_pub: false,
                            is_async: false,
                            type_params: Vec::new(),
                            bounds: Vec::new(),
                            params: m.params.clone(),
                            ret: m.ret.clone(),
                            body: m.body.clone().unwrap_or_default(),
                            extern_abi: None,
                            c_symbol: None,
                            line: m.line,
                        };
                        let resolved = r.resolve_fn(&raw, false)?;
                        methods.push(TraitMethodSig {
                            name: m.name.clone(),
                            params: resolved.params,
                            ret: resolved.ret,
                            body: m.body.as_ref().map(|_| resolved.body),
                            line: m.line,
                        });
                    }
                    let mut tbounds = Vec::new();
                    for (p, refs) in &td.bounds {
                        let mut rs = Vec::new();
                        for tr in refs {
                            rs.push(TraitRef {
                                name: r.resolve_trait_name(&tr.name, td.line)?,
                                args: tr
                                    .args
                                    .iter()
                                    .map(|t| r.resolve_type(t, td.line))
                                    .collect::<Result<Vec<_>, _>>()?,
                                assoc: tr
                                    .assoc
                                    .iter()
                                    .map(|(n, t)| Ok((n.clone(), r.resolve_type(t, td.line)?)))
                                    .collect::<Result<Vec<_>, String>>()?,
                            });
                        }
                        tbounds.push((p.clone(), rs));
                    }
                    out.push(Stmt::TraitDef(TraitDef {
                        name: canonical_name(id, &td.name),
                        is_pub: td.is_pub,
                        type_params: td.type_params.clone(),
                        bounds: tbounds,
                        assoc_types: td.assoc_types.clone(),
                        methods,
                        line: td.line,
                    }));
                }
                Stmt::ImplDef(im) => out.push(Stmt::ImplDef(r.resolve_impl(im)?)),
                other => out.push(r.resolve_stmt(other)?),
            }
        }
        Ok(out)
    }

    fn assemble(&self, resolved: &[Vec<Stmt>], root: usize) -> Vec<Stmt> {
        let mut out = Vec::new();
        // Declarations are hoisted by both backends, so place them all first.
        for module in resolved {
            for s in module {
                if matches!(
                    s,
                    Stmt::Fn(_)
                        | Stmt::StructDef(_)
                        | Stmt::EnumDef(_)
                        | Stmt::TraitDef(_)
                        | Stmt::ImplDef(_)
                ) {
                    out.push(s.clone());
                }
            }
        }
        // Runtime statements and module initializers follow import sites.
        let mut visited: HashSet<usize> = HashSet::new();
        self.emit_runtime(resolved, root, root, &mut visited, &mut out);
        out
    }

    fn emit_runtime(
        &self,
        resolved: &[Vec<Stmt>],
        id: usize,
        root: usize,
        visited: &mut HashSet<usize>,
        out: &mut Vec<Stmt>,
    ) {
        if !visited.insert(id) {
            return;
        }
        // Each imported module's runtime runs in its own block, so private
        // top-level bindings in two modules may share a name without colliding
        // after flattening. The entry file stays in the outer scope.
        let mut chunk: Vec<Stmt> = Vec::new();
        for s in &resolved[id] {
            match s {
                Stmt::Fn(_)
                | Stmt::StructDef(_)
                | Stmt::EnumDef(_)
                | Stmt::TraitDef(_)
                | Stmt::ImplDef(_)
                | Stmt::Use { .. } => {}
                Stmt::Import { path, .. } => {
                    if let Some(&target) = self.by_path.get(&PathBuf::from(path)) {
                        self.emit_runtime(resolved, target, root, visited, &mut chunk);
                    }
                }
                other => chunk.push(other.clone()),
            }
        }
        if id == root {
            out.extend(chunk);
        } else if !chunk.is_empty() {
            out.push(Stmt::Block(chunk));
        }
    }
}

fn canonical_name(module_id: usize, source_name: &str) -> String {
    if module_id == 0 {
        source_name.to_string()
    } else {
        format!("$m{}${}", module_id, source_name)
    }
}

fn duplicate_symbol_error(
    display: &str,
    line: usize,
    name: &str,
    prev: &Symbol,
    other: Option<(&str, usize)>,
) -> String {
    let what = match prev.kind {
        SymKind::Fn => "function",
        SymKind::Struct => "struct",
        SymKind::Enum => "enum",
        SymKind::Trait => "trait",
    };
    match other {
        Some((other_display, other_line)) => format!(
            "{}:{}: duplicate {} `{}` (already declared in {}:{})",
            display, line, what, name, other_display, other_line
        ),
        None => format!("{}:{}: duplicate {} `{}`", display, line, what, name),
    }
}

fn lookup_public(
    target_display: &str,
    public: &HashMap<String, Symbol>,
    flat_all: &HashMap<String, Symbol>,
    item: &str,
    alias: &str,
    line: usize,
) -> Result<Symbol, String> {
    if let Some(sym) = public.get(item) {
        return Ok(sym.clone());
    }
    if flat_all.contains_key(item) {
        return Err(format!(
            "{}:{}: `{}` is private in module `{}`; mark it `pub`/`prakasha` to export it",
            target_display, line, item, alias
        ));
    }
    Err(format!(
        "{}:{}: module `{}` has no item named `{}`",
        target_display, line, alias, item
    ))
}

fn collect_binding_names(p: &BindingPattern, out: &mut HashSet<String>) {
    match p {
        BindingPattern::Name(n) => {
            out.insert(n.clone());
        }
        BindingPattern::Wildcard => {}
        BindingPattern::Tuple(ps) => {
            for q in ps {
                collect_binding_names(q, out);
            }
        }
        BindingPattern::Struct { fields, .. } => {
            for (_, q) in fields {
                collect_binding_names(q, out);
            }
        }
    }
}

fn collect_binding_names_checked(
    p: &BindingPattern,
    out: &mut HashSet<String>,
    line: usize,
) -> Result<(), String> {
    match p {
        BindingPattern::Name(n) => {
            if !out.insert(n.clone()) {
                return Err(format!(
                    "{}: duplicate binding `{}` in parameter pattern",
                    line, n
                ));
            }
            Ok(())
        }
        BindingPattern::Wildcard => Ok(()),
        BindingPattern::Tuple(ps) => {
            for q in ps {
                collect_binding_names_checked(q, out, line)?;
            }
            Ok(())
        }
        BindingPattern::Struct { fields, .. } => {
            for (_, q) in fields {
                collect_binding_names_checked(q, out, line)?;
            }
            Ok(())
        }
    }
}

fn pattern_binding_names(p: &Pattern, out: &mut HashSet<String>) {
    match p {
        Pattern::Wildcard { .. } | Pattern::Literal { .. } | Pattern::Range { .. } => {}
        Pattern::Binding { name, .. } => {
            out.insert(name.clone());
        }
        Pattern::Tuple { elems, .. } => {
            for e in elems {
                pattern_binding_names(e, out);
            }
        }
        Pattern::Struct { fields, .. } => {
            for (_, f) in fields {
                pattern_binding_names(f, out);
            }
        }
        Pattern::Variant { fields, .. } => {
            for f in fields {
                pattern_binding_names(f, out);
            }
        }
        Pattern::Or { alternatives, .. } => {
            for a in alternatives {
                pattern_binding_names(a, out);
            }
        }
    }
}

struct Resolver<'a> {
    loader: &'a Loader,
    id: usize,
    display: String,
    aliases: HashMap<String, usize>,
    visible: HashMap<String, Symbol>,
    /// Lexical local-variable scopes. The first scope is the top-level scope.
    scopes: Vec<HashSet<String>>,
}

impl<'a> Resolver<'a> {
    fn err<T>(&self, line: usize, msg: &str) -> Result<T, String> {
        Err(format!("{}:{}: {}", self.display, line, msg))
    }

    fn is_local(&self, name: &str) -> bool {
        self.scopes.iter().rev().any(|s| s.contains(name))
    }

    fn declare_local(&mut self, name: &str) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string());
        }
    }

    fn target_public(
        &self,
        target: usize,
        item: &str,
        alias: &str,
        line: usize,
    ) -> Result<Symbol, String> {
        let _ = &self.loader.modules[target];
        lookup_public(
            &self.display,
            &self.loader.nss[target].public,
            &self.loader.nss[target].flat_all,
            item,
            alias,
            line,
        )
    }

    fn resolve_type(&self, t: &Type, line: usize) -> Result<Type, String> {
        Ok(match t {
            Type::Array(inner) => Type::Array(Box::new(self.resolve_type(inner, line)?)),
            Type::Tuple(elems) => Type::Tuple(
                elems
                    .iter()
                    .map(|x| self.resolve_type(x, line))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Type::Option(inner) => Type::Option(Box::new(self.resolve_type(inner, line)?)),
            Type::Result(ok, err) => Type::Result(
                Box::new(self.resolve_type(ok, line)?),
                Box::new(self.resolve_type(err, line)?),
            ),
            Type::Map(inner) => Type::Map(Box::new(self.resolve_type(inner, line)?)),
            Type::Iter(inner) => Type::Iter(Box::new(self.resolve_type(inner, line)?)),
            Type::Dyn(trait_name) => Type::Dyn(self.resolve_trait_name(trait_name, line)?),
            Type::Associated { base, name } => Type::Associated {
                base: Box::new(self.resolve_type(base, line)?),
                name: name.clone(),
            },
            Type::Func(params, ret) => Type::Func(
                params
                    .iter()
                    .map(|t| self.resolve_type(t, line))
                    .collect::<Result<Vec<_>, _>>()?,
                Box::new(self.resolve_type(ret, line)?),
            ),
            Type::Struct(name) => Type::Struct(self.resolve_type_name(name, line)?),
            Type::Generic(name, args) => {
                let base = self.resolve_type_name(name, line)?;
                let args = args
                    .iter()
                    .map(|a| self.resolve_type(a, line))
                    .collect::<Result<Vec<_>, _>>()?;
                Type::Generic(base, args)
            }
            other => other.clone(),
        })
    }

    fn resolve_type_name(&self, name: &str, line: usize) -> Result<String, String> {
        if let Some((first, rest)) = name.split_once('.') {
            let target = match self.aliases.get(first) {
                Some(t) => *t,
                None => {
                    return self.err(
                        line,
                        &format!("unknown module alias `{}` in type `{}`", first, name),
                    )
                }
            };
            if rest.contains('.') {
                return self.err(
                    line,
                    &format!(
                        "nested module path `{}` is not supported yet; use `module.Type`",
                        name
                    ),
                );
            }
            let sym = self.target_public(target, rest, first, line)?;
            if sym.kind != SymKind::Struct && sym.kind != SymKind::Enum {
                return self.err(
                    line,
                    &format!("`{}` in module `{}` is not a type", rest, first),
                );
            }
            return Ok(sym.canonical);
        }
        if let Some(sym) = self.visible.get(name) {
            if matches!(sym.kind, SymKind::Struct | SymKind::Enum) {
                return Ok(sym.canonical.clone());
            }
        }
        // Unknown names flow to the normal backend diagnostics.
        Ok(name.to_string())
    }

    fn resolve_struct_name(&self, name: &str, line: usize) -> Result<String, String> {
        let canonical = self.resolve_type_name(name, line)?;
        if let Some(sym) = self.visible.get(name) {
            if sym.kind == SymKind::Enum {
                return self.err(line, &format!("`{}` is an enum, not a struct", name));
            }
        }
        if let Some((first, rest)) = name.split_once('.') {
            if let Some(target) = self.aliases.get(first).copied() {
                let sym = self.target_public(target, rest, first, line)?;
                if sym.kind != SymKind::Struct {
                    return self.err(
                        line,
                        &format!("`{}` in module `{}` is not a struct", rest, first),
                    );
                }
            }
        } else if let Some(sym) = self.visible.get(&canonical) {
            if sym.kind != SymKind::Struct {
                return self.err(line, &format!("`{}` is not a struct", name));
            }
        }
        Ok(canonical)
    }

    fn resolve_enum_qualifier(&self, q: &str, line: usize) -> Result<String, String> {
        if q == "Option" || q == "Result" {
            return Ok(q.to_string());
        }
        if let Some((first, rest)) = q.split_once('.') {
            let target = match self.aliases.get(first) {
                Some(t) => *t,
                None => {
                    return self.err(
                        line,
                        &format!("unknown module alias `{}` in enum `{}`", first, q),
                    )
                }
            };
            if rest.contains('.') {
                return self.err(
                    line,
                    &format!(
                        "nested module path `{}` is not supported yet; use `module.Enum.Variant`",
                        q
                    ),
                );
            }
            let sym = self.target_public(target, rest, first, line)?;
            if sym.kind != SymKind::Enum {
                return self.err(
                    line,
                    &format!("`{}` in module `{}` is not an enum", rest, first),
                );
            }
            return Ok(sym.canonical);
        }
        if let Some(sym) = self.visible.get(q) {
            if sym.kind == SymKind::Enum {
                return Ok(sym.canonical.clone());
            }
        }
        Ok(q.to_string())
    }

    fn resolve_trait_name(&self, name: &str, line: usize) -> Result<String, String> {
        if let Some((first, rest)) = name.split_once('.') {
            let target = match self.aliases.get(first) {
                Some(t) => *t,
                None => {
                    return self.err(
                        line,
                        &format!("unknown module alias `{}` in trait `{}`", first, name),
                    )
                }
            };
            if rest.contains('.') {
                return self.err(
                    line,
                    &format!("nested module path `{}` is not supported yet", name),
                );
            }
            let sym = self.target_public(target, rest, first, line)?;
            if sym.kind != SymKind::Trait {
                return self.err(
                    line,
                    &format!("`{}` in module `{}` is not a trait", rest, first),
                );
            }
            return Ok(sym.canonical);
        }
        if let Some(sym) = self.visible.get(name) {
            if sym.kind == SymKind::Trait {
                return Ok(sym.canonical.clone());
            }
        }
        // Unknown trait names are reported by trait validation / the backends.
        Ok(name.to_string())
    }

    fn resolve_bounds(
        &self,
        bounds: &[(String, Vec<TraitRef>)],
        line: usize,
    ) -> Result<Vec<(String, Vec<TraitRef>)>, String> {
        let mut out = Vec::new();
        for (param, refs) in bounds {
            let mut resolved = Vec::new();
            for tr in refs {
                resolved.push(TraitRef {
                    name: self.resolve_trait_name(&tr.name, line)?,
                    args: tr
                        .args
                        .iter()
                        .map(|t| self.resolve_type(t, line))
                        .collect::<Result<Vec<_>, _>>()?,
                    assoc: tr
                        .assoc
                        .iter()
                        .map(|(n, t)| Ok((n.clone(), self.resolve_type(t, line)?)))
                        .collect::<Result<Vec<_>, String>>()?,
                });
            }
            out.push((param.clone(), resolved));
        }
        Ok(out)
    }

    fn resolve_impl(&mut self, im: &ImplDef) -> Result<ImplDef, String> {
        let trait_name = if im.trait_name.is_empty() {
            String::new()
        } else {
            self.resolve_trait_name(&im.trait_name, im.line)?
        };
        let target = self.resolve_type(&im.target, im.line)?;
        let trait_args = im
            .trait_args
            .iter()
            .map(|t| self.resolve_type(t, im.line))
            .collect::<Result<Vec<_>, _>>()?;
        let trait_assoc = im
            .trait_assoc
            .iter()
            .map(|(n, t)| Ok((n.clone(), self.resolve_type(t, im.line)?)))
            .collect::<Result<Vec<_>, String>>()?;
        let bounds = self.resolve_bounds(&im.bounds, im.line)?;
        let mut self_map = HashMap::new();
        self_map.insert("Self".to_string(), target.clone());
        let mut methods = Vec::new();
        for m in &im.methods {
            let mut rf = self.resolve_fn(m, false)?;
            rf = subst_fn_def(&rf, &self_map);
            if let Some(first) = rf.params.first_mut() {
                if first.name == "self" && first.ty.is_none() {
                    first.ty = Some(target.clone());
                }
            }
            methods.push(rf);
        }
        Ok(ImplDef {
            trait_name,
            trait_args,
            trait_assoc,
            type_params: im.type_params.clone(),
            bounds,
            target,
            methods,
            line: im.line,
        })
    }

    fn resolve_fn(&mut self, f: &FnDef, top_level: bool) -> Result<FnDef, String> {
        let params = f
            .params
            .iter()
            .map(|p| {
                Ok(Param {
                    name: p.name.clone(),
                    pattern: match &p.pattern {
                        Some(pat) => Some(self.resolve_binding_pattern(pat, f.line)?),
                        None => None,
                    },
                    ty: match &p.ty {
                        Some(t) => Some(self.resolve_type(t, f.line)?),
                        None => None,
                    },
                    receiver_mut: p.receiver_mut,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if top_level && params.iter().any(|p| p.receiver_mut) {
            return Err(format!(
                "{}: `mut`/`cara` self receiver is only valid in trait and impl methods",
                f.line
            ));
        }
        let ret = match &f.ret {
            Some(t) => Some(self.resolve_type(t, f.line)?),
            None => None,
        };
        let mut scope = HashSet::new();
        for p in &params {
            match &p.pattern {
                Some(pat) => {
                    collect_binding_names_checked(pat, &mut scope, f.line)?;
                }
                None => {
                    scope.insert(p.name.clone());
                }
            }
        }
        self.scopes.push(scope);
        let body = self.resolve_stmts(&f.body)?;
        self.scopes.pop();
        Ok(FnDef {
            name: if top_level {
                canonical_name(self.id, &f.name)
            } else {
                f.name.clone()
            },
            is_pub: f.is_pub,
            is_async: f.is_async,
            type_params: f.type_params.clone(),
            bounds: self.resolve_bounds(&f.bounds, f.line)?,
            params,
            ret,
            body,
            extern_abi: f.extern_abi.clone(),
            c_symbol: f.c_symbol.clone(),
            line: f.line,
        })
    }

    fn resolve_stmts(&mut self, stmts: &[Stmt]) -> Result<Vec<Stmt>, String> {
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            out.push(self.resolve_stmt(s)?);
        }
        Ok(out)
    }

    fn resolve_stmt(&mut self, s: &Stmt) -> Result<Stmt, String> {
        Ok(match s {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                line,
            } => {
                let ty = match ty {
                    Some(t) => Some(self.resolve_type(t, *line)?),
                    None => None,
                };
                let value = self.resolve_expr(value)?;
                self.declare_local(name);
                Stmt::Let {
                    name: name.clone(),
                    mutable: *mutable,
                    ty,
                    value,
                    line: *line,
                }
            }
            Stmt::LetPat {
                pattern,
                mutable,
                ty,
                value,
                line,
            } => {
                let pattern = self.resolve_binding_pattern(pattern, *line)?;
                let ty = match ty {
                    Some(t) => Some(self.resolve_type(t, *line)?),
                    None => None,
                };
                let value = self.resolve_expr(value)?;
                let mut names = HashSet::new();
                collect_binding_names(&pattern, &mut names);
                for n in names {
                    self.declare_local(&n);
                }
                Stmt::LetPat {
                    pattern,
                    mutable: *mutable,
                    ty,
                    value,
                    line: *line,
                }
            }
            Stmt::Fn(f) => Stmt::Fn(self.resolve_fn(f, false)?),
            Stmt::StructDef(sd) => {
                let fields = sd
                    .fields
                    .iter()
                    .map(|(n, t)| Ok((n.clone(), self.resolve_type(t, sd.line)?)))
                    .collect::<Result<Vec<_>, String>>()?;
                Stmt::StructDef(StructDef {
                    name: sd.name.clone(),
                    is_pub: sd.is_pub,
                    type_params: sd.type_params.clone(),
                    fields,
                    line: sd.line,
                })
            }
            Stmt::EnumDef(ed) => {
                let mut variants = Vec::new();
                for v in &ed.variants {
                    variants.push(EnumVariant {
                        name: v.name.clone(),
                        fields: v
                            .fields
                            .iter()
                            .map(|t| self.resolve_type(t, v.line))
                            .collect::<Result<Vec<_>, _>>()?,
                        line: v.line,
                    });
                }
                Stmt::EnumDef(EnumDef {
                    name: ed.name.clone(),
                    is_pub: ed.is_pub,
                    type_params: ed.type_params.clone(),
                    variants,
                    line: ed.line,
                })
            }
            Stmt::TraitDef(td) => Stmt::TraitDef(td.clone()),
            Stmt::ImplDef(im) => Stmt::ImplDef(im.clone()),
            Stmt::Import { path, alias, line } => Stmt::Import {
                path: path.clone(),
                alias: alias.clone(),
                line: *line,
            },
            Stmt::Use { line, .. } => {
                return self.err(*line, "`use`/`upayoga` is only allowed at the top level")
            }
            Stmt::Expr { expr, semi } => Stmt::Expr {
                expr: self.resolve_expr(expr)?,
                semi: *semi,
            },
            Stmt::While {
                label,
                cond,
                body,
                line,
            } => {
                let cond = self.resolve_expr(cond)?;
                self.scopes.push(HashSet::new());
                let body = self.resolve_stmts(body)?;
                self.scopes.pop();
                Stmt::While {
                    label: label.clone(),
                    cond,
                    body,
                    line: *line,
                }
            }
            Stmt::For {
                label,
                var,
                iter,
                body,
                line,
            } => {
                let iter = match iter {
                    ForIter::Range { start, end } => ForIter::Range {
                        start: self.resolve_expr(start)?,
                        end: self.resolve_expr(end)?,
                    },
                    ForIter::Array(e) => ForIter::Array(self.resolve_expr(e)?),
                };
                let mut scope = HashSet::new();
                scope.insert(var.clone());
                self.scopes.push(scope);
                let body = self.resolve_stmts(body)?;
                self.scopes.pop();
                Stmt::For {
                    label: label.clone(),
                    var: var.clone(),
                    iter,
                    body,
                    line: *line,
                }
            }
            Stmt::Return(v) => Stmt::Return(match v {
                Some(e) => Some(self.resolve_expr(e)?),
                None => None,
            }),
            Stmt::Break(l) => Stmt::Break(l.clone()),
            Stmt::Continue(l) => Stmt::Continue(l.clone()),
            Stmt::Block(body) => {
                self.scopes.push(HashSet::new());
                let body = self.resolve_stmts(body)?;
                self.scopes.pop();
                Stmt::Block(body)
            }
        })
    }

    fn resolve_binding_pattern(
        &self,
        p: &BindingPattern,
        line: usize,
    ) -> Result<BindingPattern, String> {
        Ok(match p {
            BindingPattern::Name(n) => BindingPattern::Name(n.clone()),
            BindingPattern::Wildcard => BindingPattern::Wildcard,
            BindingPattern::Tuple(ps) => BindingPattern::Tuple(
                ps.iter()
                    .map(|q| self.resolve_binding_pattern(q, line))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            BindingPattern::Struct {
                name,
                type_args,
                fields,
            } => BindingPattern::Struct {
                name: self.resolve_struct_name(name, line)?,
                type_args: type_args
                    .iter()
                    .map(|t| self.resolve_type(t, line))
                    .collect::<Result<Vec<_>, _>>()?,
                fields: fields
                    .iter()
                    .map(|(f, q)| Ok((f.clone(), self.resolve_binding_pattern(q, line)?)))
                    .collect::<Result<Vec<_>, String>>()?,
            },
        })
    }

    fn resolve_pattern(&self, p: &Pattern, _line: usize) -> Result<Pattern, String> {
        Ok(match p {
            Pattern::Wildcard { line } => Pattern::Wildcard { line: *line },
            Pattern::Binding { name, line } => Pattern::Binding {
                name: name.clone(),
                line: *line,
            },
            Pattern::Literal { value, line } => Pattern::Literal {
                value: value.clone(),
                line: *line,
            },
            Pattern::Range {
                start,
                end,
                inclusive,
                line,
            } => Pattern::Range {
                start: start.clone(),
                end: end.clone(),
                inclusive: *inclusive,
                line: *line,
            },
            Pattern::Tuple { elems, line } => Pattern::Tuple {
                elems: elems
                    .iter()
                    .map(|q| self.resolve_pattern(q, *line))
                    .collect::<Result<Vec<_>, _>>()?,
                line: *line,
            },
            Pattern::Struct {
                name,
                type_args,
                fields,
                line,
            } => Pattern::Struct {
                name: self.resolve_struct_name(name, *line)?,
                type_args: type_args
                    .iter()
                    .map(|t| self.resolve_type(t, *line))
                    .collect::<Result<Vec<_>, _>>()?,
                fields: fields
                    .iter()
                    .map(|(f, q)| Ok((f.clone(), self.resolve_pattern(q, *line)?)))
                    .collect::<Result<Vec<_>, String>>()?,
                line: *line,
            },
            Pattern::Variant {
                enum_name,
                variant,
                fields,
                line,
            } => Pattern::Variant {
                enum_name: match enum_name {
                    Some(q) => Some(self.resolve_enum_qualifier(q, *line)?),
                    None => None,
                },
                variant: variant.clone(),
                fields: fields
                    .iter()
                    .map(|q| self.resolve_pattern(q, *line))
                    .collect::<Result<Vec<_>, _>>()?,
                line: *line,
            },
            Pattern::Or { alternatives, line } => Pattern::Or {
                alternatives: alternatives
                    .iter()
                    .map(|q| self.resolve_pattern(q, *line))
                    .collect::<Result<Vec<_>, _>>()?,
                line: *line,
            },
        })
    }

    fn resolve_expr(&mut self, e: &Expr) -> Result<Expr, String> {
        Ok(match e {
            Expr::Int(v) => Expr::Int(*v),
            Expr::Float(v) => Expr::Float(*v),
            Expr::Bool(v) => Expr::Bool(*v),
            Expr::Str(v) => Expr::Str(v.clone()),
            Expr::Array(es) => Expr::Array(
                es.iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Expr::Tuple(es) => Expr::Tuple(
                es.iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Expr::StructLit {
                name,
                type_args,
                fields,
                base,
                line,
            } => {
                let name = if name == "Self" {
                    "Self".to_string()
                } else {
                    self.resolve_struct_name(name, *line)?
                };
                let type_args = type_args
                    .iter()
                    .map(|t| self.resolve_type(t, *line))
                    .collect::<Result<Vec<_>, _>>()?;
                let fields = fields
                    .iter()
                    .map(|(n, v)| Ok((n.clone(), self.resolve_expr(v)?)))
                    .collect::<Result<Vec<_>, String>>()?;
                let base = base
                    .as_ref()
                    .map(|b| self.resolve_expr(b).map(Box::new))
                    .transpose()?;
                Expr::StructLit {
                    name,
                    type_args,
                    fields,
                    base,
                    line: *line,
                }
            }
            Expr::EnumInit {
                enum_name,
                type_args,
                variant,
                args,
                line,
            } => {
                let args = args
                    .iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?;
                let type_args = type_args
                    .iter()
                    .map(|t| self.resolve_type(t, *line))
                    .collect::<Result<Vec<_>, _>>()?;
                if enum_name == "Option" || enum_name == "Result" {
                    return Ok(Expr::EnumInit {
                        enum_name: enum_name.clone(),
                        type_args,
                        variant: variant.clone(),
                        args,
                        line: *line,
                    });
                }
                // Calling a function stored in a struct field, e.g. `box.f(3)`,
                // is parsed as a dotted call path. A local variable in the
                // first position means field access, not a module or enum.
                if !enum_name.contains('.') && self.is_local(enum_name) {
                    let receiver = Expr::Ident {
                        name: enum_name.clone(),
                        line: *line,
                    };
                    return Ok(Expr::MethodCall {
                        receiver: Box::new(receiver),
                        method: variant.clone(),
                        args,
                        line: *line,
                    });
                }
                if let Some((first, rest)) = enum_name.split_once('.') {
                    if self.is_local(first) {
                        let mut receiver = Expr::Ident {
                            name: first.to_string(),
                            line: *line,
                        };
                        for field in rest.split('.') {
                            receiver = Expr::Field {
                                target: Box::new(receiver),
                                field: field.to_string(),
                                line: *line,
                            };
                        }
                        return Ok(Expr::MethodCall {
                            receiver: Box::new(receiver),
                            method: variant.clone(),
                            args,
                            line: *line,
                        });
                    }
                }
                // `module.function(...)` was parsed as EnumInit with a one-part
                // enum_name and the function in `variant`.
                if !enum_name.contains('.') && self.aliases.contains_key(enum_name) {
                    let target = self.aliases[enum_name];
                    let sym = self.target_public(target, variant, enum_name, *line)?;
                    if sym.kind != SymKind::Fn {
                        return self.err(
                            *line,
                            &format!(
                                "`{}.{}` is not a function and cannot be called",
                                enum_name, variant
                            ),
                        );
                    }
                    return Ok(Expr::Call {
                        name: sym.canonical,
                        type_args,
                        args,
                        line: *line,
                    });
                }
                if !enum_name.contains('.') {
                    if crate::interp::is_builtin_prelude_trait(enum_name) {
                        return Ok(Expr::TraitCall {
                            trait_name: enum_name.clone(),
                            trait_args: type_args,
                            trait_assoc: Vec::new(),
                            method: variant.clone(),
                            args,
                            line: *line,
                        });
                    }
                    if let Some(sym) = self.visible.get(enum_name) {
                        if sym.kind == SymKind::Trait {
                            return Ok(Expr::TraitCall {
                                trait_name: sym.canonical.clone(),
                                trait_args: type_args,
                                trait_assoc: Vec::new(),
                                method: variant.clone(),
                                args,
                                line: *line,
                            });
                        }
                    }
                }
                let canon_enum = if enum_name.contains('.') {
                    let (first, rest) = enum_name.split_once('.').unwrap();
                    let target = match self.aliases.get(first) {
                        Some(t) => *t,
                        None => {
                            return self.err(
                                *line,
                                &format!("unknown module alias `{}` in `{}`", first, enum_name),
                            )
                        }
                    };
                    if rest.contains('.') {
                        return self.err(
                            *line,
                            &format!("nested module path `{}` is not supported yet", enum_name),
                        );
                    }
                    let sym = self.target_public(target, rest, first, *line)?;
                    if sym.kind == SymKind::Trait {
                        return Ok(Expr::TraitCall {
                            trait_name: sym.canonical,
                            trait_args: type_args,
                            trait_assoc: Vec::new(),
                            method: variant.clone(),
                            args,
                            line: *line,
                        });
                    }
                    if sym.kind != SymKind::Enum {
                        return self.err(
                            *line,
                            &format!("`{}` in module `{}` is not an enum or trait", rest, first),
                        );
                    }
                    sym.canonical
                } else if let Some(sym) = self.visible.get(enum_name) {
                    if sym.kind == SymKind::Enum {
                        sym.canonical.clone()
                    } else {
                        enum_name.clone()
                    }
                } else {
                    enum_name.clone()
                };
                Expr::EnumInit {
                    enum_name: canon_enum,
                    type_args,
                    variant: variant.clone(),
                    args,
                    line: *line,
                }
            }
            Expr::MapNew { value_ty, line } => Expr::MapNew {
                value_ty: match value_ty {
                    Some(t) => Some(self.resolve_type(t, *line)?),
                    None => None,
                },
                line: *line,
            },
            Expr::Try { expr, line } => Expr::Try {
                expr: Box::new(self.resolve_expr(expr)?),
                line: *line,
            },
            Expr::Await { expr, line } => Expr::Await {
                expr: Box::new(self.resolve_expr(expr)?),
                line: *line,
            },
            Expr::Match {
                scrutinee,
                arms,
                line,
            } => {
                let scrutinee = Box::new(self.resolve_expr(scrutinee)?);
                let mut resolved_arms = Vec::new();
                for arm in arms {
                    let pattern = self.resolve_pattern(&arm.pattern, *line)?;
                    let mut scope = HashSet::new();
                    pattern_binding_names(&pattern, &mut scope);
                    self.scopes.push(scope);
                    let guard = match &arm.guard {
                        Some((g, gl)) => Some((self.resolve_expr(g)?, *gl)),
                        None => None,
                    };
                    let body = self.resolve_expr(&arm.body)?;
                    self.scopes.pop();
                    resolved_arms.push(MatchArm {
                        pattern,
                        guard,
                        body,
                    });
                }
                Expr::Match {
                    scrutinee,
                    arms: resolved_arms,
                    line: *line,
                }
            }
            Expr::Field {
                target,
                field,
                line,
            } => {
                // A unit enum variant such as `Color.Red` parses as field
                // access. Canonicalize the enum name for module-owned enums.
                if let Expr::Ident { name, line: iline } = target.as_ref() {
                    if !self.is_local(name) {
                        if let Some(sym) = self.visible.get(name) {
                            if sym.kind == SymKind::Enum {
                                return Ok(Expr::Field {
                                    target: Box::new(Expr::Ident {
                                        name: sym.canonical.clone(),
                                        line: *iline,
                                    }),
                                    field: field.clone(),
                                    line: *line,
                                });
                            }
                        }
                    }
                }
                if let Some(path) = flatten_field_path(e) {
                    if path.len() >= 2 && !self.is_local(&path[0]) {
                        if let Some(&target_mod) = self.aliases.get(&path[0]) {
                            return self.resolve_qualified_value(&path, target_mod, *line);
                        }
                    }
                }
                Expr::Field {
                    target: Box::new(self.resolve_expr(target)?),
                    field: field.clone(),
                    line: *line,
                }
            }
            Expr::TupleIndex {
                target,
                index,
                line,
            } => Expr::TupleIndex {
                target: Box::new(self.resolve_expr(target)?),
                index: *index,
                line: *line,
            },
            Expr::FieldAssign {
                name,
                path,
                op,
                value,
                line,
            } => {
                let value = Box::new(self.resolve_expr(value)?);
                if self.aliases.contains_key(name) && !self.is_local(name) {
                    return self.err(
                        *line,
                        &format!(
                            "cannot assign to a module-qualified field through `{}`",
                            name
                        ),
                    );
                }
                Expr::FieldAssign {
                    name: name.clone(),
                    path: path.clone(),
                    op: *op,
                    value,
                    line: *line,
                }
            }
            Expr::Ident { name, line } => {
                let resolved = if !self.is_local(name) {
                    match self.visible.get(name) {
                        Some(sym) if sym.kind == SymKind::Fn => sym.canonical.clone(),
                        _ => name.clone(),
                    }
                } else {
                    name.clone()
                };
                Expr::Ident {
                    name: resolved,
                    line: *line,
                }
            }
            Expr::Unary { op, expr, line } => Expr::Unary {
                op: *op,
                expr: Box::new(self.resolve_expr(expr)?),
                line: *line,
            },
            Expr::Binary { op, lhs, rhs, line } => Expr::Binary {
                op: *op,
                lhs: Box::new(self.resolve_expr(lhs)?),
                rhs: Box::new(self.resolve_expr(rhs)?),
                line: *line,
            },
            Expr::Call {
                name,
                type_args,
                args,
                line,
            } => {
                let args = args
                    .iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?;
                let type_args = type_args
                    .iter()
                    .map(|t| self.resolve_type(t, *line))
                    .collect::<Result<Vec<_>, _>>()?;
                let canon = if let Some((first, rest)) = name.split_once('.') {
                    match self.aliases.get(first).copied() {
                        Some(target) => {
                            if rest.contains('.') {
                                return self.err(
                                    *line,
                                    &format!("nested module path `{}` is not supported yet", name),
                                );
                            }
                            let sym = self.target_public(target, rest, first, *line)?;
                            if sym.kind != SymKind::Fn {
                                return self.err(
                                    *line,
                                    &format!("`{}` in module `{}` is not a function", rest, first),
                                );
                            }
                            sym.canonical
                        }
                        None => name.clone(),
                    }
                } else {
                    match self.visible.get(name) {
                        Some(sym) if sym.kind == SymKind::Fn => sym.canonical.clone(),
                        _ => name.clone(),
                    }
                };
                Expr::Call {
                    name: canon,
                    type_args,
                    args,
                    line: *line,
                }
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                line,
            } => {
                let receiver = Box::new(self.resolve_expr(receiver)?);
                let args = args
                    .iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?;
                Expr::MethodCall {
                    receiver,
                    method: method.clone(),
                    args,
                    line: *line,
                }
            }
            Expr::TraitCall {
                trait_name,
                trait_args,
                trait_assoc,
                method,
                args,
                line,
            } => {
                let args = args
                    .iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?;
                Expr::TraitCall {
                    trait_name: self.resolve_trait_name(trait_name, *line)?,
                    trait_args: trait_args
                        .iter()
                        .map(|t| self.resolve_type(t, *line))
                        .collect::<Result<Vec<_>, _>>()?,
                    trait_assoc: trait_assoc
                        .iter()
                        .map(|(n, t)| Ok((n.clone(), self.resolve_type(t, *line)?)))
                        .collect::<Result<Vec<_>, String>>()?,
                    method: method.clone(),
                    args,
                    line: *line,
                }
            }
            Expr::CallValue { callee, args, line } => {
                let args = args
                    .iter()
                    .map(|x| self.resolve_expr(x))
                    .collect::<Result<Vec<_>, _>>()?;
                if let Expr::Field {
                    target,
                    field,
                    line: fline,
                } = callee.as_ref()
                {
                    return Ok(Expr::MethodCall {
                        receiver: Box::new(self.resolve_expr(target)?),
                        method: field.clone(),
                        args,
                        line: *fline,
                    });
                }
                let callee = Box::new(self.resolve_expr(callee)?);
                Expr::CallValue {
                    callee,
                    args,
                    line: *line,
                }
            }
            Expr::Lambda {
                params,
                ret,
                body,
                line,
            } => {
                let params = params
                    .iter()
                    .map(|p| {
                        Ok(Param {
                            name: p.name.clone(),
                            pattern: None,
                            ty: match &p.ty {
                                Some(t) => Some(self.resolve_type(t, *line)?),
                                None => None,
                            },
                            receiver_mut: p.receiver_mut,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let ret = match ret {
                    Some(t) => Some(self.resolve_type(t, *line)?),
                    None => None,
                };
                let mut scope = HashSet::new();
                for p in &params {
                    scope.insert(p.name.clone());
                }
                self.scopes.push(scope);
                let body = self.resolve_stmts(body)?;
                self.scopes.pop();
                Expr::Lambda {
                    params,
                    ret,
                    body,
                    line: *line,
                }
            }
            Expr::Index {
                target,
                index,
                line,
            } => Expr::Index {
                target: Box::new(self.resolve_expr(target)?),
                index: Box::new(self.resolve_expr(index)?),
                line: *line,
            },
            Expr::Slice {
                target,
                start,
                end,
                line,
            } => Expr::Slice {
                target: Box::new(self.resolve_expr(target)?),
                start: match start {
                    Some(e) => Some(Box::new(self.resolve_expr(e)?)),
                    None => None,
                },
                end: match end {
                    Some(e) => Some(Box::new(self.resolve_expr(e)?)),
                    None => None,
                },
                line: *line,
            },
            Expr::Assign {
                name,
                op,
                value,
                line,
            } => Expr::Assign {
                name: name.clone(),
                op: *op,
                value: Box::new(self.resolve_expr(value)?),
                line: *line,
            },
            Expr::IndexAssign {
                name,
                index,
                op,
                value,
                line,
            } => Expr::IndexAssign {
                name: name.clone(),
                index: Box::new(self.resolve_expr(index)?),
                op: *op,
                value: Box::new(self.resolve_expr(value)?),
                line: *line,
            },
            Expr::If {
                cond,
                then_body,
                else_branch,
            } => {
                let cond = Box::new(self.resolve_expr(cond)?);
                self.scopes.push(HashSet::new());
                let then_body = self.resolve_stmts(then_body)?;
                self.scopes.pop();
                let else_branch = match else_branch {
                    Some(b) => Some(Box::new(self.resolve_expr(b)?)),
                    None => None,
                };
                Expr::If {
                    cond,
                    then_body,
                    else_branch,
                }
            }
            Expr::Block(body) => {
                self.scopes.push(HashSet::new());
                let body = self.resolve_stmts(body)?;
                self.scopes.pop();
                Expr::Block(body)
            }
        })
    }

    fn resolve_qualified_value(
        &self,
        path: &[String],
        target: usize,
        line: usize,
    ) -> Result<Expr, String> {
        let alias = &path[0];
        match path.len() {
            2 => {
                let item = &path[1];
                let sym = self.target_public(target, item, alias, line)?;
                match sym.kind {
                    SymKind::Fn => Ok(Expr::Ident {
                        name: sym.canonical,
                        line,
                    }),
                    SymKind::Enum => self.err(
                        line,
                        &format!(
                            "`{}.{}` is an enum; write a variant such as `{}.{}.Variant`",
                            alias, item, alias, item
                        ),
                    ),
                    SymKind::Struct => self.err(
                        line,
                        &format!(
                            "`{}.{}` is a struct type, not a value; construct it with `{{ ... }}`",
                            alias, item
                        ),
                    ),
                    SymKind::Trait => self.err(
                        line,
                        &format!(
                            "`{}.{}` is a trait; call a method as `{}.{}.method(...)`",
                            alias, item, alias, item
                        ),
                    ),
                }
            }
            3 => {
                let enum_item = &path[1];
                let variant = &path[2];
                let sym = self.target_public(target, enum_item, alias, line)?;
                if sym.kind != SymKind::Enum {
                    return self.err(
                        line,
                        &format!(
                            "`{}.{}` in `{}.{}.{}` is not an enum",
                            alias, enum_item, alias, enum_item, variant
                        ),
                    );
                }
                Ok(Expr::Field {
                    target: Box::new(Expr::Ident {
                        name: sym.canonical,
                        line,
                    }),
                    field: variant.clone(),
                    line,
                })
            }
            _ => self.err(
                line,
                &format!(
                    "nested module path `{}` is not supported yet; use `module.item` or `module.Enum.Variant`",
                    path.join(".")
                ),
            ),
        }
    }
}

fn flatten_field_path(e: &Expr) -> Option<Vec<String>> {
    match e {
        Expr::Ident { name, .. } => Some(vec![name.clone()]),
        Expr::Field { target, field, .. } => {
            let mut path = flatten_field_path(target)?;
            path.push(field.clone());
            Some(path)
        }
        _ => None,
    }
}

fn check_top_level_only(stmts: &[Stmt], display: &str) -> Result<(), String> {
    for s in stmts {
        match s {
            Stmt::Fn(f) => check_body(&f.body, display)?,
            Stmt::StructDef(_) | Stmt::EnumDef(_) | Stmt::TraitDef(_) => {}
            Stmt::ImplDef(im) => {
                for m in &im.methods {
                    check_body(&m.body, display)?;
                }
            }
            Stmt::Import { .. } | Stmt::Use { .. } => {}
            other => check_stmt(other, display)?,
        }
    }
    Ok(())
}

fn check_body(body: &[Stmt], display: &str) -> Result<(), String> {
    for s in body {
        check_stmt(s, display)?;
    }
    Ok(())
}

fn check_stmt(s: &Stmt, display: &str) -> Result<(), String> {
    match s {
        Stmt::Import { line, .. } => Err(format!(
            "{}:{}: import is only allowed at the top level",
            display, line
        )),
        Stmt::Use { line, .. } => Err(format!(
            "{}:{}: `use`/`upayoga` is only allowed at the top level",
            display, line
        )),
        Stmt::Fn(f) => {
            if f.is_pub {
                return Err(format!(
                    "{}:{}: `pub`/`prakasha` is only allowed at the top level",
                    display, f.line
                ));
            }
            check_body(&f.body, display)
        }
        Stmt::StructDef(sd) => {
            if sd.is_pub {
                return Err(format!(
                    "{}:{}: `pub`/`prakasha` is only allowed at the top level",
                    display, sd.line
                ));
            }
            Ok(())
        }
        Stmt::Let { .. }
        | Stmt::LetPat { .. }
        | Stmt::Expr { .. }
        | Stmt::Return(_)
        | Stmt::Break(_)
        | Stmt::Continue(_) => Ok(()),
        Stmt::EnumDef(ed) => Err(format!(
            "{}:{}: nested enum definition `{}` is not supported (define enums at the top level)",
            display, ed.line, ed.name
        )),
        Stmt::TraitDef(td) => Err(format!(
            "{}:{}: trait `{}` must be declared at the top level",
            display, td.line, td.name
        )),
        Stmt::ImplDef(im) => Err(format!(
            "{}:{}: impl blocks must be declared at the top level",
            display, im.line
        )),
        Stmt::While { body, .. } | Stmt::For { body, .. } | Stmt::Block(body) => {
            check_body(body, display)
        }
    }
}

fn shift_line(line: &mut usize, base: usize) {
    *line += base;
}

fn shift_binding_pattern_lines(_p: &mut BindingPattern, _base: usize) {}

fn shift_pattern_lines(p: &mut Pattern, base: usize) {
    match p {
        Pattern::Wildcard { line }
        | Pattern::Binding { line, .. }
        | Pattern::Literal { line, .. }
        | Pattern::Range { line, .. } => shift_line(line, base),
        Pattern::Tuple { elems, line } => {
            shift_line(line, base);
            for e in elems {
                shift_pattern_lines(e, base);
            }
        }
        Pattern::Struct { fields, line, .. } => {
            shift_line(line, base);
            for (_, f) in fields {
                shift_pattern_lines(f, base);
            }
        }
        Pattern::Variant { fields, line, .. } => {
            shift_line(line, base);
            for f in fields {
                shift_pattern_lines(f, base);
            }
        }
        Pattern::Or { alternatives, line } => {
            shift_line(line, base);
            for a in alternatives {
                shift_pattern_lines(a, base);
            }
        }
    }
}

fn shift_expr_lines(e: &mut Expr, base: usize) {
    match e {
        Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Str(_) => {}
        Expr::Array(es) | Expr::Tuple(es) => {
            for x in es {
                shift_expr_lines(x, base);
            }
        }
        Expr::StructLit {
            fields,
            base: base_expr,
            line,
            ..
        } => {
            shift_line(line, base);
            for (_, v) in fields {
                shift_expr_lines(v, base);
            }
            if let Some(b) = base_expr {
                shift_expr_lines(b, base);
            }
        }
        Expr::EnumInit { args, line, .. } => {
            shift_line(line, base);
            for a in args {
                shift_expr_lines(a, base);
            }
        }
        Expr::MapNew { line, .. } => shift_line(line, base),
        Expr::Try { expr, line } => {
            shift_line(line, base);
            shift_expr_lines(expr, base);
        }
        Expr::Await { expr, line } => {
            shift_line(line, base);
            shift_expr_lines(expr, base);
        }
        Expr::Match {
            scrutinee,
            arms,
            line,
        } => {
            shift_line(line, base);
            shift_expr_lines(scrutinee, base);
            for arm in arms {
                shift_pattern_lines(&mut arm.pattern, base);
                if let Some((g, gl)) = &mut arm.guard {
                    shift_expr_lines(g, base);
                    shift_line(gl, base);
                }
                shift_expr_lines(&mut arm.body, base);
            }
        }
        Expr::Field { target, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(target, base);
        }
        Expr::TupleIndex { target, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(target, base);
        }
        Expr::FieldAssign { value, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(value, base);
        }
        Expr::Ident { line, .. } => shift_line(line, base),
        Expr::Unary { expr, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(expr, base);
        }
        Expr::Binary { lhs, rhs, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(lhs, base);
            shift_expr_lines(rhs, base);
        }
        Expr::Call { args, line, .. } => {
            shift_line(line, base);
            for a in args {
                shift_expr_lines(a, base);
            }
        }
        Expr::MethodCall {
            receiver,
            args,
            line,
            ..
        } => {
            shift_line(line, base);
            shift_expr_lines(receiver, base);
            for a in args {
                shift_expr_lines(a, base);
            }
        }
        Expr::TraitCall { args, line, .. } => {
            shift_line(line, base);
            for a in args {
                shift_expr_lines(a, base);
            }
        }
        Expr::CallValue { callee, args, line } => {
            shift_line(line, base);
            shift_expr_lines(callee, base);
            for a in args {
                shift_expr_lines(a, base);
            }
        }
        Expr::Lambda { body, line, .. } => {
            shift_line(line, base);
            for s in body {
                shift_stmt_lines(s, base);
            }
        }
        Expr::Index {
            target,
            index,
            line,
        } => {
            shift_line(line, base);
            shift_expr_lines(target, base);
            shift_expr_lines(index, base);
        }
        Expr::Slice {
            target,
            start,
            end,
            line,
        } => {
            shift_line(line, base);
            shift_expr_lines(target, base);
            if let Some(s) = start {
                shift_expr_lines(s, base);
            }
            if let Some(e) = end {
                shift_expr_lines(e, base);
            }
        }
        Expr::Assign { value, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(value, base);
        }
        Expr::IndexAssign {
            index, value, line, ..
        } => {
            shift_line(line, base);
            shift_expr_lines(index, base);
            shift_expr_lines(value, base);
        }
        Expr::If {
            cond,
            then_body,
            else_branch,
        } => {
            shift_expr_lines(cond, base);
            for s in then_body {
                shift_stmt_lines(s, base);
            }
            if let Some(b) = else_branch {
                shift_expr_lines(b, base);
            }
        }
        Expr::Block(body) => {
            for s in body {
                shift_stmt_lines(s, base);
            }
        }
    }
}

fn shift_stmt_lines(s: &mut Stmt, base: usize) {
    match s {
        Stmt::Let { value, line, .. } => {
            shift_line(line, base);
            shift_expr_lines(value, base);
        }
        Stmt::LetPat {
            pattern,
            value,
            line,
            ..
        } => {
            shift_line(line, base);
            shift_binding_pattern_lines(pattern, base);
            shift_expr_lines(value, base);
        }
        Stmt::Fn(f) => {
            shift_line(&mut f.line, base);
            for p in &mut f.params {
                let _ = p;
            }
            for st in &mut f.body {
                shift_stmt_lines(st, base);
            }
        }
        Stmt::StructDef(sd) => shift_line(&mut sd.line, base),
        Stmt::EnumDef(ed) => {
            shift_line(&mut ed.line, base);
            for v in &mut ed.variants {
                shift_line(&mut v.line, base);
            }
        }
        Stmt::TraitDef(td) => {
            shift_line(&mut td.line, base);
            for m in &mut td.methods {
                shift_line(&mut m.line, base);
            }
        }
        Stmt::ImplDef(im) => {
            shift_line(&mut im.line, base);
            for m in &mut im.methods {
                shift_line(&mut m.line, base);
                for st in &mut m.body {
                    shift_stmt_lines(st, base);
                }
            }
        }
        Stmt::Import { line, .. } | Stmt::Use { line, .. } => shift_line(line, base),
        Stmt::Expr { expr, .. } => shift_expr_lines(expr, base),
        Stmt::While {
            cond, body, line, ..
        } => {
            shift_line(line, base);
            shift_expr_lines(cond, base);
            for st in body {
                shift_stmt_lines(st, base);
            }
        }
        Stmt::For {
            iter, body, line, ..
        } => {
            shift_line(line, base);
            match iter {
                ForIter::Range { start, end } => {
                    shift_expr_lines(start, base);
                    shift_expr_lines(end, base);
                }
                ForIter::Array(e) => shift_expr_lines(e, base),
            }
            for st in body {
                shift_stmt_lines(st, base);
            }
        }
        Stmt::Return(Some(e)) => shift_expr_lines(e, base),
        Stmt::Return(None) | Stmt::Break(_) | Stmt::Continue(_) => {}
        Stmt::Block(body) => {
            for st in body {
                shift_stmt_lines(st, base);
            }
        }
    }
}
