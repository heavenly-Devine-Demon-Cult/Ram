//! Project manifests, deterministic dependency resolution, lockfiles and the
//! native C compilation helper used by project builds and tests.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::loader::{PackageEnv, PackageInfo};
use crate::target::{self, TargetSpec};

#[derive(Clone, Debug)]
pub enum DepSource {
    Path(PathBuf),
    Git { url: String, rev: Option<String> },
}

#[derive(Clone, Debug)]
pub struct Dependency {
    pub alias: String,
    pub source: DepSource,
    pub line: usize,
}

/// Native linker metadata for FFI and C interop. Paths in `search` and
/// `objects` are resolved relative to the project root before compilation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkOptions {
    pub libs: Vec<String>,
    pub search: Vec<String>,
    pub objects: Vec<String>,
}

impl LinkOptions {
    pub fn resolved(&self, root: &Path) -> LinkOptions {
        let resolve = |p: &String| {
            let path = Path::new(p);
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                root.join(path)
            }
            .to_string_lossy()
            .to_string()
        };
        LinkOptions {
            libs: self.libs.clone(),
            search: self.search.iter().map(resolve).collect(),
            objects: self.objects.iter().map(resolve).collect(),
        }
    }

    pub fn cache_key(&self) -> String {
        format!(
            "L={}|S={}|O={}",
            self.libs.join(","),
            self.search.join(","),
            self.objects.join(",")
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppMetadata {
    /// Reverse-DNS application identifier (for example `org.example.hello`).
    pub id: Option<String>,
    /// User-facing application name; defaults to the package name.
    pub display_name: Option<String>,
    /// Optional icon path relative to the project root.
    pub icon: Option<String>,
    /// Optional asset paths relative to the project root.
    pub assets: Vec<String>,
}

impl AppMetadata {
    pub fn display_name_or<'a>(&'a self, package: &'a str) -> &'a str {
        self.display_name.as_deref().unwrap_or(package)
    }

    pub fn id_or<'a>(&'a self, package: &'a str) -> std::borrow::Cow<'a, str> {
        if let Some(id) = &self.id {
            std::borrow::Cow::Borrowed(id)
        } else {
            std::borrow::Cow::Owned(format!("org.ram.{package}"))
        }
    }
}

pub struct Manifest {
    pub dir: PathBuf,
    pub name: String,
    pub version: String,
    pub entry: String,
    pub src_dir: String,
    pub deps: Vec<Dependency>,
    pub opt: String,
    pub keep_c: bool,
    pub link: LinkOptions,
    pub app: AppMetadata,
}

#[derive(Clone, Debug)]
pub struct Package {
    pub version: String,
    pub root: PathBuf,
    pub source_dir: PathBuf,
    pub deps: HashMap<String, String>,
    pub source_key: String,
    pub git_commit: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockEntry {
    pub name: String,
    pub version: String,
    pub source: String,
    pub commit: Option<String>,
}

#[derive(Clone)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub version: String,
    pub entry: PathBuf,
    pub packages: HashMap<String, Package>,
    pub env: PackageEnv,
    pub opt: String,
    pub keep_c: bool,
    pub link: LinkOptions,
    pub app: AppMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Str(String),
    Bool(bool),
    List(Vec<Value>),
    Table(BTreeMap<String, Value>),
}

impl Value {
    fn as_str(&self, what: &str, line: usize) -> Result<&str, String> {
        match self {
            Value::Str(s) => Ok(s),
            _ => Err(format!("{}: expected a string for {}", line, what)),
        }
    }

    fn as_bool(&self, what: &str, line: usize) -> Result<bool, String> {
        match self {
            Value::Bool(b) => Ok(*b),
            _ => Err(format!("{}: expected true or false for {}", line, what)),
        }
    }

    fn as_string_list(&self, what: &str, line: usize) -> Result<Vec<String>, String> {
        match self {
            Value::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        Value::Str(s) => out.push(s.clone()),
                        _ => return Err(format!("{}: expected only strings in {}", line, what)),
                    }
                }
                Ok(out)
            }
            _ => Err(format!(
                "{}: expected an array of strings for {} (for example [\"m\"])",
                line, what
            )),
        }
    }
}

pub fn is_valid_package_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphanumeric() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_valid_app_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|part| {
            let mut chars = part.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut escape = false;
    for (i, ch) in line.char_indices() {
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == '#' {
            return &line[..i];
        }
    }
    line
}

fn parse_quoted(s: &str, line: usize) -> Result<String, String> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 2 || chars[0] != '"' || chars[chars.len() - 1] != '"' {
        return Err(format!("{}: expected a quoted string", line));
    }
    let mut out = String::new();
    let mut i = 1;
    while i + 1 < chars.len() {
        let ch = chars[i];
        if ch == '\\' {
            i += 1;
            if i + 1 >= chars.len() {
                return Err(format!("{}: unterminated escape in string", line));
            }
            match chars[i] {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => return Err(format!("{}: unsupported string escape `\\{}`", line, other)),
            }
        } else if ch == '"' {
            return Err(format!("{}: unexpected quote inside string", line));
        } else {
            out.push(ch);
        }
        i += 1;
    }
    Ok(out)
}

fn split_top_level(s: &str, sep: char, line: usize) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut escape = false;
    let mut braces = 0usize;
    for ch in s.chars() {
        if in_str {
            cur.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                cur.push(ch);
            }
            '{' => {
                braces += 1;
                cur.push(ch);
            }
            '}' => {
                if braces == 0 {
                    return Err(format!("{}: unexpected `}}`", line));
                }
                braces -= 1;
                cur.push(ch);
            }
            c if c == sep && braces == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if in_str || braces != 0 {
        return Err(format!("{}: unterminated string or inline table", line));
    }
    out.push(cur.trim().to_string());
    Ok(out)
}

fn parse_value(raw: &str, line: usize) -> Result<Value, String> {
    let raw = raw.trim();
    if raw.starts_with('"') {
        return Ok(Value::Str(parse_quoted(raw, line)?));
    }
    if raw == "true" {
        return Ok(Value::Bool(true));
    }
    if raw == "false" {
        return Ok(Value::Bool(false));
    }
    if raw.starts_with('[') {
        if !raw.ends_with(']') {
            return Err(format!("{}: array is missing closing `]`", line));
        }
        let inner = raw[1..raw.len() - 1].trim();
        let mut items = Vec::new();
        if inner.is_empty() {
            return Ok(Value::List(items));
        }
        for part in split_top_level(inner, ',', line)? {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            items.push(parse_value(part, line)?);
        }
        return Ok(Value::List(items));
    }
    if raw.starts_with('{') {
        if !raw.ends_with('}') {
            return Err(format!("{}: inline table is missing closing `}}`", line));
        }
        let inner = raw[1..raw.len() - 1].trim();
        let mut table = BTreeMap::new();
        if inner.is_empty() {
            return Ok(Value::Table(table));
        }
        for part in split_top_level(inner, ',', line)? {
            if part.is_empty() {
                return Err(format!("{}: empty entry in inline table", line));
            }
            let Some((k, v)) = part.split_once('=') else {
                return Err(format!("{}: expected `key = value` in inline table", line));
            };
            let k = k.trim();
            if k.is_empty() {
                return Err(format!("{}: missing key in inline table", line));
            }
            if table.contains_key(k) {
                return Err(format!("{}: duplicate key `{}`", line, k));
            }
            table.insert(k.to_string(), parse_value(v, line)?);
        }
        return Ok(Value::Table(table));
    }
    Err(format!(
        "{}: expected a string, boolean, array or inline table, found `{}`",
        line, raw
    ))
}

fn manifest_dep(alias: &str, value: Value, dir: &Path, line: usize) -> Result<Dependency, String> {
    if !is_valid_package_name(alias) {
        return Err(format!(
            "{}: invalid dependency name `{}` (use letters, digits, `_` or `-`)",
            line, alias
        ));
    }
    let source = match value {
        Value::Str(path) => DepSource::Path(dir.join(path)),
        Value::Table(table) => {
            if table.contains_key("version") {
                return Err(format!(
                    "{}: dependency `{}` uses `version`; version constraints are not supported yet, use a path or git dependency",
                    line, alias
                ));
            }
            for key in table.keys() {
                if !matches!(key.as_str(), "path" | "git" | "rev") {
                    return Err(format!(
                        "{}: unknown key `{}` in dependency `{}` (supported: path, git, rev)",
                        line, key, alias
                    ));
                }
            }
            match (table.get("path"), table.get("git")) {
                (Some(_), Some(_)) => {
                    return Err(format!(
                        "{}: dependency `{}` cannot specify both `path` and `git`",
                        line, alias
                    ))
                }
                (None, None) => {
                    return Err(format!(
                        "{}: dependency `{}` needs either `path` or `git`",
                        line, alias
                    ))
                }
                (Some(p), None) => {
                    if table.contains_key("rev") {
                        return Err(format!(
                            "{}: dependency `{}` has `rev` but no `git` source",
                            line, alias
                        ));
                    }
                    DepSource::Path(dir.join(p.as_str("path", line)?))
                }
                (None, Some(g)) => {
                    let url = g.as_str("git", line)?.to_string();
                    if url.trim().is_empty() {
                        return Err(format!(
                            "{}: dependency `{}` has an empty git URL",
                            line, alias
                        ));
                    }
                    let rev = match table.get("rev") {
                        Some(v) => {
                            let rev = v.as_str("rev", line)?.to_string();
                            if rev.trim().is_empty() {
                                return Err(format!(
                                    "{}: dependency `{}` has an empty git rev",
                                    line, alias
                                ));
                            }
                            Some(rev)
                        }
                        None => None,
                    };
                    DepSource::Git { url, rev }
                }
            }
        }
        Value::Bool(_) | Value::List(_) => {
            return Err(format!(
                "{}: dependency `{}` must be a path string or an inline table",
                line, alias
            ))
        }
    };
    Ok(Dependency {
        alias: alias.to_string(),
        source,
        line,
    })
}

pub fn parse_manifest(manifest_path: &Path) -> Result<Manifest, String> {
    let text = fs::read_to_string(manifest_path).map_err(|e| {
        format!(
            "cannot read project manifest `{}`: {}",
            manifest_path.display(),
            e
        )
    })?;
    let dir = manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .canonicalize()
        .map_err(|e| {
            format!(
                "cannot resolve project directory `{}`: {}",
                manifest_path.display(),
                e
            )
        })?;
    let mut section = String::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut entry: Option<String> = None;
    let mut src_dir: Option<String> = None;
    let mut opt: Option<String> = None;
    let mut keep_c: Option<bool> = None;
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_search: Vec<String> = Vec::new();
    let mut link_objects: Vec<String> = Vec::new();
    let mut deps: BTreeMap<String, (usize, Value)> = BTreeMap::new();
    let mut app_id: Option<String> = None;
    let mut app_display_name: Option<String> = None;
    let mut app_icon: Option<String> = None;
    let mut app_assets: Vec<String> = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if line.starts_with("[[") {
                return Err(format!(
                    "{}:{}: arrays of tables are not supported in ram.toml",
                    manifest_path.display(),
                    line_no
                ));
            }
            if !line.ends_with(']') {
                return Err(format!(
                    "{}:{}: section header is missing `]`",
                    manifest_path.display(),
                    line_no
                ));
            }
            let sec = line[1..line.len() - 1].trim();
            if !matches!(sec, "package" | "dependencies" | "build" | "app") {
                return Err(format!(
                    "{}:{}: unknown manifest section `[{}]` (supported: [package], [dependencies], [build], [app])",
                    manifest_path.display(),
                    line_no,
                    sec
                ));
            }
            section = sec.to_string();
            continue;
        }
        if section.is_empty() {
            return Err(format!(
                "{}:{}: expected a section such as [package] before keys",
                manifest_path.display(),
                line_no
            ));
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!(
                "{}:{}: expected `key = value`",
                manifest_path.display(),
                line_no
            ));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!(
                "{}:{}: missing key before `=`",
                manifest_path.display(),
                line_no
            ));
        }
        let canonical = format!("{}.{}", section, key);
        if !seen.insert(canonical) {
            return Err(format!(
                "{}:{}: duplicate manifest key `{}`",
                manifest_path.display(),
                line_no,
                key
            ));
        }
        let val = parse_value(value, line_no)
            .map_err(|e| format!("{}:{}", manifest_path.display(), e))?;
        match section.as_str() {
            "package" => match key {
                "name" => name = Some(val.as_str("package name", line_no)?.to_string()),
                "version" => version = Some(val.as_str("package version", line_no)?.to_string()),
                "entry" => entry = Some(val.as_str("package entry", line_no)?.to_string()),
                "src" => src_dir = Some(val.as_str("package src", line_no)?.to_string()),
                other => {
                    return Err(format!(
                        "{}:{}: unknown [package] key `{}` (supported: name, version, entry, src)",
                        manifest_path.display(),
                        line_no,
                        other
                    ))
                }
            },
            "build" => match key {
                "opt" => opt = Some(val.as_str("build opt", line_no)?.to_string()),
                "keep_c" => keep_c = Some(val.as_bool("build keep_c", line_no)?),
                "link_libs" => {
                    link_libs = val.as_string_list("build link_libs", line_no)?;
                }
                "link_search" => {
                    link_search = val.as_string_list("build link_search", line_no)?;
                }
                "link_objects" => {
                    link_objects = val.as_string_list("build link_objects", line_no)?;
                }
                other => {
                    return Err(format!(
                        "{}:{}: unknown [build] key `{}` (supported: opt, keep_c, link_libs, link_search, link_objects)",
                        manifest_path.display(),
                        line_no,
                        other
                    ))
                }
            },
            "app" => match key {
                "id" => app_id = Some(val.as_str("app id", line_no)?.to_string()),
                "display_name" => {
                    app_display_name = Some(val.as_str("app display_name", line_no)?.to_string())
                }
                "icon" => app_icon = Some(val.as_str("app icon", line_no)?.to_string()),
                "assets" => app_assets = val.as_string_list("app assets", line_no)?,
                other => {
                    return Err(format!(
                        "{}:{}: unknown [app] key `{}` (supported: id, display_name, icon, assets)",
                        manifest_path.display(),
                        line_no,
                        other
                    ))
                }
            },
            "dependencies" => {
                if deps.insert(key.to_string(), (line_no, val)).is_some() {
                    return Err(format!(
                        "{}:{}: duplicate dependency `{}`",
                        manifest_path.display(),
                        line_no,
                        key
                    ));
                }
            }
            _ => unreachable!(),
        }
    }

    let name = name.ok_or_else(|| {
        format!(
            "{}: missing [package] name in project manifest",
            manifest_path.display()
        )
    })?;
    if !is_valid_package_name(&name) {
        return Err(format!(
            "{}: invalid package name `{}` (use letters, digits, `_` or `-`, starting with a letter, digit or `_`)",
            manifest_path.display(),
            name
        ));
    }
    let version = version.ok_or_else(|| {
        format!(
            "{}: missing [package] version in project manifest",
            manifest_path.display()
        )
    })?;
    if version.trim().is_empty() {
        return Err(format!(
            "{}: package version cannot be empty",
            manifest_path.display()
        ));
    }
    let entry = entry.unwrap_or_else(|| "src/main.ram".to_string());
    let src_dir = src_dir.unwrap_or_else(|| "src".to_string());
    let opt = opt.unwrap_or_else(|| "O3".to_string());
    if !matches!(opt.as_str(), "O0" | "O1" | "O2" | "O3" | "Os") {
        return Err(format!(
            "{}: unsupported build opt `{}` (use O0, O1, O2, O3 or Os)",
            manifest_path.display(),
            opt
        ));
    }
    let mut dependencies = Vec::new();
    for (alias, (line_no, val)) in deps {
        let dep = manifest_dep(&alias, val, &dir, line_no)
            .map_err(|e| format!("{}:{}", manifest_path.display(), e))?;
        if dep.alias == name {
            return Err(format!(
                "{}:{}: dependency alias `{}` cannot equal the package name",
                manifest_path.display(),
                line_no,
                dep.alias
            ));
        }
        dependencies.push(dep);
    }

    if let Some(id) = &app_id {
        if !is_valid_app_id(id) {
            return Err(format!(
                "{}: invalid [app] id `{}` (use a reverse-DNS identifier such as `org.example.app` with dot-separated ASCII letter-start segments)",
                manifest_path.display(),
                id
            ));
        }
    }
    if let Some(name) = &app_display_name {
        if name.trim().is_empty() {
            return Err(format!(
                "{}: [app] display_name cannot be empty",
                manifest_path.display()
            ));
        }
    }
    if let Some(icon) = &app_icon {
        if icon.trim().is_empty() {
            return Err(format!(
                "{}: [app] icon cannot be empty",
                manifest_path.display()
            ));
        }
    }
    if app_assets.iter().any(|a| a.trim().is_empty()) {
        return Err(format!(
            "{}: [app] assets entries cannot be empty",
            manifest_path.display()
        ));
    }
    Ok(Manifest {
        dir,
        name,
        version,
        entry,
        src_dir,
        deps: dependencies,
        opt,
        keep_c: keep_c.unwrap_or(false),
        link: LinkOptions {
            libs: link_libs,
            search: link_search,
            objects: link_objects,
        },
        app: AppMetadata {
            id: app_id,
            display_name: app_display_name,
            icon: app_icon,
            assets: app_assets,
        },
    })
}

pub fn find_project_root(start: &Path) -> Option<PathBuf> {
    let mut cur = if start.is_file() {
        start.parent()?.to_path_buf()
    } else {
        start.to_path_buf()
    };
    if let Ok(c) = cur.canonicalize() {
        cur = c;
    }
    loop {
        if cur.join("ram.toml").is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn path_text(path: &Path) -> String {
    let s = path.to_string_lossy();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.to_string()
    }
}

fn relative_text(from: &Path, to: &Path) -> String {
    let from_comps: Vec<Component> = from.components().collect();
    let to_comps: Vec<Component> = to.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return path_text(to);
    }
    let mut out = PathBuf::new();
    for _ in common..from_comps.len() {
        out.push("..");
    }
    for c in &to_comps[common..] {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        ".".to_string()
    } else {
        path_text(&out)
    }
}

fn cache_slug(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.len() > 48 {
        out.truncate(48);
    }
    format!("{}-{:08x}", out, fnv1a(value.as_bytes()) as u32)
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        h ^= *byte as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn read_lock(path: &Path) -> Result<HashMap<String, LockEntry>, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(e) => return Err(format!("cannot read `{}`: {}", path.display(), e)),
    };
    let mut entries: HashMap<String, LockEntry> = HashMap::new();
    let mut current: Option<LockEntry> = None;
    let mut lock_version: Option<u32> = None;
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            if let Some(e) = current.take() {
                if e.name.is_empty() {
                    return Err(format!(
                        "{}:{}: lock entry is missing name",
                        path.display(),
                        line_no
                    ));
                }
                if entries.insert(e.name.clone(), e).is_some() {
                    return Err(format!(
                        "{}:{}: duplicate package in ram.lock",
                        path.display(),
                        line_no
                    ));
                }
            }
            current = Some(LockEntry {
                name: String::new(),
                version: String::new(),
                source: String::new(),
                commit: None,
            });
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            return Err(format!(
                "{}:{}: invalid line in ram.lock",
                path.display(),
                line_no
            ));
        };
        let key = key.trim();
        let val = parse_value(val, line_no).map_err(|e| format!("{}:{}", path.display(), e))?;
        if let Some(entry) = current.as_mut() {
            match key {
                "name" => entry.name = val.as_str("lock name", line_no)?.to_string(),
                "version" => entry.version = val.as_str("lock version", line_no)?.to_string(),
                "source" => entry.source = val.as_str("lock source", line_no)?.to_string(),
                "commit" => entry.commit = Some(val.as_str("lock commit", line_no)?.to_string()),
                other => {
                    return Err(format!(
                        "{}:{}: unknown ram.lock key `{}`",
                        path.display(),
                        line_no,
                        other
                    ))
                }
            }
        } else if key == "lock_version" {
            let s = val.as_str("lock_version", line_no)?;
            let v: u32 = s.parse().map_err(|_| {
                format!(
                    "{}:{}: lock_version must be an integer string or 1",
                    path.display(),
                    line_no
                )
            })?;
            if v != 1 {
                return Err(format!(
                    "{}:{}: unsupported ram.lock version {} (expected 1)",
                    path.display(),
                    line_no,
                    v
                ));
            }
            lock_version = Some(v);
        } else {
            return Err(format!(
                "{}:{}: unexpected key `{}` before [[package]] in ram.lock",
                path.display(),
                line_no,
                key
            ));
        }
    }
    if let Some(e) = current.take() {
        if e.name.is_empty() {
            return Err(format!("{}: lock entry is missing name", path.display()));
        }
        if entries.insert(e.name.clone(), e).is_some() {
            return Err(format!("{}: duplicate package in ram.lock", path.display()));
        }
    }
    if lock_version != Some(1) {
        return Err(format!(
            "{}: missing or unsupported `lock_version = \"1\"` in ram.lock",
            path.display()
        ));
    }
    Ok(entries)
}

fn render_lock(entries: &[LockEntry]) -> String {
    let mut out =
        String::from("# ram.lock - generated by RAM. Do not edit by hand.\nlock_version = \"1\"\n");
    for e in entries {
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = \"{}\"\n", e.name));
        out.push_str(&format!("version = \"{}\"\n", e.version));
        out.push_str(&format!("source = \"{}\"\n", e.source));
        if let Some(c) = &e.commit {
            out.push_str(&format!("commit = \"{}\"\n", c));
        }
    }
    out
}

fn run_git(args: &[&str], cwd: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new("git");
    if let Some(dir) = cwd {
        cmd.arg("-C").arg(dir);
    }
    cmd.args(args);
    let out = cmd
        .output()
        .map_err(|e| format!("failed to run git: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn resolve_git(
    project_root: &Path,
    alias: &str,
    url: &str,
    rev: Option<&str>,
    locked_commit: Option<&str>,
    line: usize,
) -> Result<(PathBuf, String), String> {
    let slug = cache_slug(alias);
    let base = project_root
        .join(".ram")
        .join("deps")
        .join("git")
        .join(&slug);
    if let Some(commit) = locked_commit {
        let dir = base.join(commit);
        if dir.join("ram.toml").is_file() {
            return Ok((dir, commit.to_string()));
        }
    }
    fs::create_dir_all(&base).map_err(|e| {
        format!(
            "cannot create git dependency cache `{}`: {}",
            base.display(),
            e
        )
    })?;
    let tmp = base.join(format!(
        ".tmp-{}-{}",
        std::process::id(),
        fnv1a(url.as_bytes()) as u32
    ));
    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }
    run_git(&["clone", "--quiet", url, &path_text(&tmp)], None).map_err(|e| {
        format!(
            "{}: cannot clone git dependency `{}` from `{}`: {}",
            line, alias, url, e
        )
    })?;
    let checkout_result = match (locked_commit, rev) {
        (Some(commit), _) => run_git(&["checkout", "--quiet", commit], Some(&tmp))
            .or_else(|_| run_git(&["fetch", "--quiet", "origin", commit], Some(&tmp)))
            .and_then(|_| run_git(&["checkout", "--quiet", commit], Some(&tmp))),
        (None, Some(rev)) => run_git(&["checkout", "--quiet", rev], Some(&tmp)),
        (None, None) => Ok(String::new()),
    };
    if let Err(e) = checkout_result {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!(
            "{}: cannot check out git dependency `{}` at `{}`: {}",
            line,
            alias,
            rev.or(locked_commit).unwrap_or("HEAD"),
            e
        ));
    }
    let commit = run_git(&["rev-parse", "HEAD"], Some(&tmp)).map_err(|e| {
        let _ = fs::remove_dir_all(&tmp);
        format!("{}: cannot resolve git commit for `{}`: {}", line, alias, e)
    })?;
    let dir = base.join(&commit);
    if dir.join("ram.toml").is_file() {
        let _ = fs::remove_dir_all(&tmp);
        return Ok((dir, commit));
    }
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
    fs::rename(&tmp, &dir).map_err(|e| {
        let _ = fs::remove_dir_all(&tmp);
        format!(
            "{}: cannot store git dependency `{}` in cache: {}",
            line, alias, e
        )
    })?;
    Ok((dir, commit))
}

fn resolve_inner(
    manifest_dir: &Path,
    source_key: String,
    git_commit: Option<String>,
    project_root: &Path,
    lock_entries: &HashMap<String, LockEntry>,
    packages: &mut BTreeMap<String, Package>,
    visiting: &mut Vec<String>,
    is_root: bool,
) -> Result<String, String> {
    let manifest_path = manifest_dir.join("ram.toml");
    let manifest = parse_manifest(&manifest_path)?;
    let name = manifest.name.clone();
    if let Some(existing) = packages.get(&name) {
        if existing.source_key != source_key {
            return Err(format!(
                "package conflict: `{}` is required from both `{}` and `{}`",
                name, existing.source_key, source_key
            ));
        }
        return Ok(name);
    }
    if let Some(pos) = visiting.iter().position(|n| n == &name) {
        let mut chain = visiting[pos..].to_vec();
        chain.push(name.clone());
        return Err(format!("dependency cycle: {}", chain.join(" -> ")));
    }
    visiting.push(name.clone());
    let mut deps_map = HashMap::new();
    for dep in &manifest.deps {
        let (dep_dir, dep_source, dep_commit) = match &dep.source {
            DepSource::Path(path) => {
                let canon = path.canonicalize().map_err(|e| {
                    format!(
                        "{}:{}: path dependency `{}` does not exist at `{}`: {}",
                        manifest_path.display(),
                        dep.line,
                        dep.alias,
                        path.display(),
                        e
                    )
                })?;
                if !canon.join("ram.toml").is_file() {
                    return Err(format!(
                        "{}:{}: path dependency `{}` at `{}` has no ram.toml",
                        manifest_path.display(),
                        dep.line,
                        dep.alias,
                        canon.display()
                    ));
                }
                let src = format!("path:{}", relative_text(project_root, &canon));
                (canon, src, None)
            }
            DepSource::Git { url, rev } => {
                let source = match rev {
                    Some(r) => format!("git:{}?rev={}", url, r),
                    None => format!("git:{}", url),
                };
                // We need the manifest name to look up a package-specific lock
                // entry. Use the alias as a provisional key when possible by
                // matching any lock entry with the same source; the first clone
                // resolves the real name and the lock is corrected on write.
                let locked = lock_entries
                    .values()
                    .find(|e| e.source == source)
                    .and_then(|e| e.commit.as_deref());
                let (dir, commit) = resolve_git(
                    project_root,
                    &dep.alias,
                    url,
                    rev.as_deref(),
                    locked,
                    dep.line,
                )
                .map_err(|e| format!("{}:{}: {}", manifest_path.display(), dep.line, e))?;
                (dir, source, Some(commit))
            }
        };
        let child_name = resolve_inner(
            &dep_dir,
            dep_source,
            dep_commit,
            project_root,
            lock_entries,
            packages,
            visiting,
            false,
        )
        .map_err(|e| {
            format!(
                "{}:{}: in dependency `{}`: {}",
                manifest_path.display(),
                dep.line,
                dep.alias,
                e
            )
        })?;
        deps_map.insert(dep.alias.clone(), child_name);
    }
    visiting.pop();
    if !is_root && !manifest.dir.join(&manifest.src_dir).is_dir() {
        return Err(format!(
            "{}: package `{}` has no source directory `{}`",
            manifest_path.display(),
            name,
            manifest.src_dir
        ));
    }
    let source_dir = manifest.dir.join(&manifest.src_dir);
    packages.insert(
        name.clone(),
        Package {
            version: manifest.version,
            root: manifest.dir.clone(),
            source_dir,
            deps: deps_map,
            source_key,
            git_commit,
        },
    );
    Ok(name)
}

pub fn resolve_project(root: &Path, write_lock: bool) -> Result<Project, String> {
    let root = root.canonicalize().map_err(|e| {
        format!(
            "cannot resolve project directory `{}`: {}",
            root.display(),
            e
        )
    })?;
    let manifest_path = root.join("ram.toml");
    if !manifest_path.is_file() {
        return Err(format!(
            "no ram.toml found in `{}` (run `ram new` or `ram init` first)",
            root.display()
        ));
    }
    let root_manifest = parse_manifest(&manifest_path)?;
    let lock_path = root.join("ram.lock");
    let lock_entries = read_lock(&lock_path)?;
    let mut packages = BTreeMap::new();
    let mut visiting = Vec::new();
    resolve_inner(
        &root,
        "root".to_string(),
        None,
        &root,
        &lock_entries,
        &mut packages,
        &mut visiting,
        true,
    )?;
    let entry = root.join(&root_manifest.entry);
    if !entry.is_file() {
        return Err(format!(
            "project `{}` entry file `{}` does not exist (set [package] entry in ram.toml)",
            root_manifest.name,
            entry.display()
        ));
    }
    let mut env = PackageEnv::default();
    let mut entries: Vec<LockEntry> = Vec::new();
    for (name, pkg) in &packages {
        env.packages.insert(
            name.clone(),
            PackageInfo {
                source_dir: pkg.source_dir.clone(),
                deps: pkg.deps.clone(),
            },
        );
        entries.push(LockEntry {
            name: name.clone(),
            version: pkg.version.clone(),
            source: pkg.source_key.clone(),
            commit: pkg.git_commit.clone(),
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    if write_lock {
        let rendered = render_lock(&entries);
        let current = fs::read_to_string(&lock_path).ok();
        if current.as_deref() != Some(rendered.as_str()) {
            fs::write(&lock_path, rendered)
                .map_err(|e| format!("cannot write `{}`: {}", lock_path.display(), e))?;
        }
    }
    Ok(Project {
        root: root.clone(),
        name: root_manifest.name,
        version: root_manifest.version,
        entry,
        packages: packages.into_iter().collect(),
        env,
        opt: root_manifest.opt,
        keep_c: root_manifest.keep_c,
        link: root_manifest.link.resolved(&root),
        app: root_manifest.app,
    })
}

/// Pick the package that owns `file` inside a resolved project. The nearest
/// package root wins (so an explicitly opened dependency file uses its own
/// manifest context); files outside all package roots fall back to the root
/// project package.
pub fn package_for_file(project: &Project, file: &Path) -> String {
    let canon = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let mut best: Option<(usize, String)> = None;
    for (name, pkg) in &project.packages {
        if canon.starts_with(&pkg.root) {
            let len = pkg.root.components().count();
            if best.as_ref().map(|(n, _)| len > *n).unwrap_or(true) {
                best = Some((len, name.clone()));
            }
        }
    }
    best.map(|(_, n)| n).unwrap_or_else(|| project.name.clone())
}

pub fn compile_c_code(
    c_code: &str,
    c_path: &Path,
    out_path: &Path,
    opt: &str,
    links: &LinkOptions,
) -> Result<(), String> {
    let selected = target::select_target(None)?;
    compile_c_code_for_target(c_code, c_path, out_path, opt, links, selected.spec)
}

/// Compile generated C for an explicit target, using that target's platform
/// runtime, compiler/sysroot discovery and linker configuration.
pub fn compile_c_code_for_target(
    c_code: &str,
    c_path: &Path,
    out_path: &Path,
    opt: &str,
    links: &LinkOptions,
    target: TargetSpec,
) -> Result<(), String> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
        }
    }
    if let Some(parent) = c_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
        }
    }
    fs::write(c_path, c_code).map_err(|e| format!("cannot write `{}`: {}", c_path.display(), e))?;
    let toolchain = target::discover_toolchain(target)
        .map_err(|e| format!("{}; generated C kept at `{}`", e, c_path.display()))?;
    let mut cmd = toolchain.command(opt, c_path, out_path, links);
    let rendered = format!("{:?}", cmd);
    let status = cmd
        .status()
        .map_err(|e| format!("failed to run `{}`: {}", toolchain.compiler, e))?;
    if !status.success() {
        return Err(format!(
            "C compiler/linker for target `{}` failed ({}); command: {}; generated C kept at `{}` (check toolchain/SDK discovery, `[build] link_libs`, `link_search` and `link_objects` for FFI libraries)",
            target.triple,
            toolchain.description,
            rendered,
            c_path.display()
        ));
    }
    Ok(())
}

fn write_new(path: &Path, content: &str) -> Result<(), String> {
    if path.exists() {
        return Err(format!("`{}` already exists", path.display()));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
    }
    fs::write(path, content).map_err(|e| format!("cannot write `{}`: {}", path.display(), e))
}

fn template_files(name: &str, template: &str) -> Result<Vec<(String, String)>, String> {
    let manifest = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
        name
    );
    let gitignore = "/.ram/\n/target/\n".to_string();
    if template == "cli" {
        let main = "// RAM project entry point. Run with `ram run`, build with `ram build`.\n\nkriya namaskar() -> vakya {\n    phala \"Namaste from RAM!\"\n}\n\nlikh_pankti(namaskar())\n";
        let test = "// Tests are top-level functions named `test_*` with no parameters.\n// `ram test` discovers them in tests/ and runs both interpreter and native modes.\n\nkriya test_sankhya() {\n    samata_pariksha(2 + 2, 4)\n    pratijna(2 + 2 == 4)\n}\n\nkriya test_vakya() {\n    samata_pariksha(\"ra\" + \"ma\", \"rama\")\n}\n";
        let example = "kriya udaharan() -> vakya {\n    phala \"Example: \" + namaskar()\n}\n\nkriya namaskar() -> vakya {\n    phala \"Namaste from RAM!\"\n}\n\nlikh_pankti(udaharan())\n";
        return Ok(vec![
            ("ram.toml".to_string(), manifest),
            ("src/main.ram".to_string(), main.to_string()),
            ("tests/basic_test.ram".to_string(), test.to_string()),
            ("examples/hello.ram".to_string(), example.to_string()),
            (".gitignore".to_string(), gitignore),
        ]);
    }
    if template == "tui" {
        let main = r#"// RAM TUI application template. Run with `ram run` in an interactive terminal.
// Press q or Ctrl-C to quit; any other key updates the screen.

agama "std:tui" as tui

kriya chitra_banao(screen: tui.Screen, count: purnanka, last: tui.Key) -> Unit {
    tui.patal_shodh(screen)
    dhruva w = tui.screen_width(screen)
    dhruva h = tui.screen_height(screen)
    tui.patal_chaturasra(screen, 0, 0, w, h)
    tui.patal_sthap(screen, 2, 2, "Namaste — RAM TUI")
    tui.patal_sthap(screen, 2, 4, "Last key: " + tui.kunjika_nam(last))
    tui.patal_sthap(screen, 2, 6, "Key count: " + to_str(count))
    yadi h >= 9 {
        tui.patal_sthap(screen, 2, h - 2, "q / Ctrl-C: quit   any other key: update")
    }
}

kriya mukhya() -> Unit {
    yadi !tui.tty_asti() {
        likh_pankti("This TUI template needs an interactive terminal.")
        phala
    }
    yadi !tui.raw_pravesh() {
        likh_pankti("Could not enter raw terminal mode.")
        phala
    }
    dhruva dims = tui.maap()
    dhruva cols = dims.0
    dhruva rows = dims.1
    yadi cols < 20 || rows < 8 {
        tui.raw_nirgam()
        likh_pankti("Terminal is too small (need at least 20x8).")
        phala
    }
    dhruva made = tui.patal_nav(min(cols, 1000), min(rows, 1000))
    milana made {
        Result.Ok(screen) => {
            cara running = true
            cara count = 0
            cara last: tui.Key = tui.Key.Timeout
            yavat running {
                chitra_banao(screen, count, last)
                tui.patal_lekha(screen)
                last = tui.kunjika_grah(250)
                dhruva is_quit = milana last {
                    tui.Key.Char(ch) => ch == "q" || ch == "Q",
                    tui.Key.Interrupt => true,
                    tui.Key.Timeout => false,
                    _ => false
                }
                yadi is_quit {
                    running = false
                }
                yadi !is_quit && tui.kunjika_nam(last) != "timeout" {
                    count += 1
                }
            }
            dhruva esc = from_codepoint(27)
            tui.write(esc + "[2J" + esc + "[H")
            tui.raw_nirgam()
        }
        Result.Err(message) => {
            tui.raw_nirgam()
            likh_pankti("Could not create screen: " + message)
        }
    }
}

mukhya()
"#;
        let test = r#"agama "std:tui" as tui

kriya test_patal() {
    milana tui.patal_nav(16, 5) {
        Result.Ok(screen) => {
            tui.patal_chaturasra(screen, 0, 0, 16, 5)
            tui.patal_sthap(screen, 2, 1, "नमस्ते")
            samata_pariksha(tui.patal_pankti(screen, 0), "┌" + repeat("─", 14) + "┐")
            samata_pariksha(tui.patal_pankti(screen, 1), "│ नमस्ते       │")
            tui.patal_shodh(screen)
            samata_pariksha(tui.screen_row_trim(screen, 1), "")
        }
        Result.Err(message) => {
            pratijna(false)
        }
    }
}

kriya test_kunjika() {
    samata_pariksha(tui.kunjika_nam(tui.Key.Up), "up")
    samata_pariksha(tui.kunjika_nam(tui.Key.Char("q")), "char:q")
    samata_pariksha(tui.kunjika_nam(tui.Key.Timeout), "timeout")
}
"#;
        let example = r#"agama "std:tui" as tui

kriya pradarshay() -> Unit {
    milana tui.patal_nav(24, 5) {
        Result.Ok(screen) => {
            tui.patal_chaturasra(screen, 0, 0, 24, 5)
            tui.patal_sthap(screen, 2, 2, "Namaste from TUI")
            likh_pankti(tui.screen_row_trim(screen, 0))
            likh_pankti(tui.screen_row_trim(screen, 2))
            likh_pankti(tui.screen_row_trim(screen, 4))
        }
        Result.Err(message) => { likh_pankti(message) }
    }
}

pradarshay()
"#;
        return Ok(vec![
            ("ram.toml".to_string(), manifest),
            ("src/main.ram".to_string(), main.to_string()),
            ("tests/tui_test.ram".to_string(), test.to_string()),
            ("examples/hello.ram".to_string(), example.to_string()),
            (".gitignore".to_string(), gitignore),
        ]);
    }
    if template == "gui" {
        let main = r#"// RAM GUI application template. Run with `ram run` (set RAM_GUI_HEADLESS=1
// for the deterministic headless backend). Space/Enter or a primary click
// increments the counter; R resets it; Escape or the window close button quits.
// `ram run -- --smoke` renders one frame and prints its checksum without looping.

agama "std:gui" as gui

kriya button_koshtha(w: purnanka, h: purnanka) -> gui.Rect {
    dhruva card = gui.rect(16, 16, w - 32, h - 32)
    dhruva inner = gui.rect_inset_sides(card, 16, 48, 16, 16)
    phala gui.rect(inner.x, inner.y + 38, inner.width, 52)
}

kriya chitra_banao(canvas: gui.Canvas, varna: gui.Theme, count: purnanka, kendra: gui.Focus) -> Unit {
    dhruva w = gui.canvas_width(canvas)
    dhruva h = gui.canvas_height(canvas)
    gui.canvas_clear(canvas, varna.background)
    dhruva card = gui.rect(16, 16, w - 32, h - 32)
    gui.panel_titled(canvas, varna, card, "RAM GUI", 2)
    dhruva inner = gui.rect_inset_sides(card, 16, 48, 16, 16)
    gui.label(canvas, varna, gui.rect(inner.x, inner.y, inner.width, 26), "Namaste! Count: " + to_str(count), 2, gui.align_left())
    gui.button_accent(canvas, varna, button_koshtha(w, h), "Tap +1", 2, gui.focus_index(kendra) == 0, false, false)
    gui.label_color(canvas, varna, gui.rect(inner.x, inner.y + 104, inner.width, 18), "Space/Enter: +1   R: reset   Esc: quit", varna.muted, 1, gui.align_left())
}

kriya smoke() -> Unit {
    dhruva varna = gui.theme_dark()
    milana gui.canvas_new(360, 220) {
        Result.Ok(canvas) => {
            chitra_banao(canvas, varna, 3, gui.focus_new(1))
            likh_pankti("smoke=360x220:", gui.canvas_checksum(canvas))
        }
        Result.Err(message) => likh_pankti("canvas error: ", message)
    }
}

kriya chalana() -> Unit {
    milana gui.window_new("RAM GUI", 360, 220) {
        Result.Ok(window) => {
            dhruva varna = gui.theme_dark()
            cara count = 0
            cara kendra = gui.focus_new(1)
            cara running = true
            cara dirty = true
            dhruva made = gui.canvas_new(360, 220)
            cara canvas = milana made {
                Result.Ok(c) => c,
                Result.Err(_) => gui.Canvas { width: 1, height: 1, pixels: [0] }
            }
            yavat running {
                yadi dirty {
                    chitra_banao(canvas, varna, count, kendra)
                    milana gui.window_present(window, canvas) {
                        Result.Ok(_) => {}
                        Result.Err(message) => {
                            likh_pankti("present error: ", message)
                            running = false;
                        }
                    }
                    dirty = false
                }
                dhruva ghatana = gui.window_poll(window, 50)
                milana ghatana {
                    gui.Event.Timeout => {}
                    gui.Event.Close => { running = false; }
                    gui.Event.Resize(w, h) => {
                        milana gui.canvas_new(w, h) {
                            Result.Ok(c) => { canvas = c; dirty = true; }
                            Result.Err(_) => {}
                        }
                    }
                    gui.Event.Redraw => { dirty = true; }
                    gui.Event.PointerDown(x, y, button, device) => {
                        yadi button <= 1 {
                            dhruva w = gui.canvas_width(canvas)
                            dhruva h = gui.canvas_height(canvas)
                            yadi gui.rect_contains(button_koshtha(w, h), x, y) {
                                count += 1
                                kendra = gui.focus_set(kendra, 0)
                                dirty = true;
                            }
                        }
                    }
                    gui.Event.KeyDown(code, mods, repeat) => {
                        yadi code == gui.key_escape() {
                            running = false;
                        } anyatha yadi code == gui.key_enter() {
                            count += 1
                            dirty = true;
                        }
                    }
                    gui.Event.Text(ch) => {
                        yadi ch == " " {
                            count += 1
                            dirty = true;
                        } anyatha yadi ch == "r" || ch == "R" {
                            count = 0
                            dirty = true;
                        }
                    }
                    gui.Event.Resume => { dirty = true; }
                    _ => {}
                }
            }
            gui.window_destroy(window)
        }
        Result.Err(message) => likh_pankti("window error: ", message)
    }
}

kriya mukhya() -> Unit {
    dhruva cli = args()
    cara smoke_mode = false
    cara i = 0
    yavat i < len(cli) {
        yadi cli[i] == "--smoke" {
            smoke_mode = true
        }
        i += 1
    }
    yadi smoke_mode {
        smoke()
        phala
    }
    chalana()
}

mukhya()
"#;
        let test = r#"agama "std:gui" as gui

kriya test_koshtha() {
    dhruva bounds = gui.rect(0, 0, 200, 100)
    dhruva cell = gui.grid_cell(bounds, 2, 2, 1, 10, 0)
    samata_pariksha(cell.x, 105)
    samata_pariksha(cell.width, 95)
    samata_pariksha(cell.height, 45)
    samata_pariksha(gui.grid_index_at(bounds, 2, 2, cell.x + 1, cell.y + 1, 10, 0), 1)
    pratijna(gui.rect_contains(bounds, 199, 99))
    samata_pariksha(gui.text_fit("abcdef", 300, 1), "abcdef")
}

kriya test_kendra() {
    cara f = gui.focus_new(3)
    f = gui.focus_next(f)
    samata_pariksha(gui.focus_index(f), 1)
    f = gui.focus_prev(gui.focus_prev(f))
    samata_pariksha(gui.focus_index(f), 2)
    pratijna(gui.touch_target() >= 44)
}
"#;
        let example = r#"agama "std:gui" as gui

kriya pradarshay() -> Unit {
    dhruva varna = gui.theme_dark()
    milana gui.canvas_new(240, 120) {
        Result.Ok(canvas) => {
            gui.canvas_clear(canvas, varna.background)
            dhruva card = gui.rect(12, 12, 216, 96)
            gui.panel_titled(canvas, varna, card, "Namaste GUI", 2)
            dhruva row = gui.rect(24, 64, 120, 32)
            gui.button(canvas, varna, row, "Namaste", 1, true, false, false)
            likh_pankti("checksum=", gui.canvas_checksum(canvas))
        }
        Result.Err(message) => likh_pankti(message)
    }
}

pradarshay()
"#;
        return Ok(vec![
            ("ram.toml".to_string(), manifest),
            ("src/main.ram".to_string(), main.to_string()),
            ("tests/gui_test.ram".to_string(), test.to_string()),
            ("examples/hello.ram".to_string(), example.to_string()),
            (".gitignore".to_string(), gitignore),
        ]);
    }
    Err(format!(
        "unknown project template `{}` (available: cli, tui, gui)",
        template
    ))
}

pub fn new_project(target: &Path, template: &str) -> Result<(), String> {
    if target.exists() {
        return Err(format!(
            "destination `{}` already exists (use `ram init` inside an existing directory)",
            target.display()
        ));
    }
    let raw_name = target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "project destination needs a directory name".to_string())?;
    let mut name = String::new();
    for ch in raw_name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            name.push(ch);
        } else {
            name.push('_');
        }
    }
    if name.is_empty() || !is_valid_package_name(&name) {
        return Err(format!(
            "cannot derive a valid package name from directory `{}`; rename the directory or create ram.toml manually",
            raw_name
        ));
    }
    let files = template_files(&name, template)?;
    fs::create_dir_all(target)
        .map_err(|e| format!("cannot create `{}`: {}", target.display(), e))?;
    for (rel, content) in files {
        write_new(&target.join(rel), &content)?;
    }
    Ok(())
}

pub fn init_project(target: &Path) -> Result<(), String> {
    if target.join("ram.toml").exists() {
        return Err(format!(
            "`{}` already contains a ram.toml project",
            target.display()
        ));
    }
    let root = if target.as_os_str().is_empty() {
        Path::new(".")
    } else {
        target
    };
    let raw_name = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_else(|| "ram_project".to_string());
    let mut name = String::new();
    for ch in raw_name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            name.push(ch);
        } else {
            name.push('_');
        }
    }
    if name.is_empty() || !is_valid_package_name(&name) {
        name = "ram_project".to_string();
    }
    for (rel, content) in template_files(&name, "cli")? {
        let path = root.join(&rel);
        if path.exists() {
            if rel == ".gitignore" {
                continue;
            }
            return Err(format!(
                "cannot initialize project: `{}` already exists",
                path.display()
            ));
        }
        write_new(&path, &content)?;
    }
    Ok(())
}

/// Build a stable cache key from target, compiler/runtime version, options,
/// link metadata and generated C. Target selection is part of the key so cross
/// builds for different triples never share cached binaries.
pub fn build_cache_key(
    tag: &str,
    target: &str,
    opt: &str,
    c_code: &str,
    links: &LinkOptions,
) -> String {
    let link_key = links.cache_key();
    let mut h1: u64 = 0xcbf29ce484222325;
    for part in [
        tag.as_bytes(),
        b"|",
        env!("CARGO_PKG_VERSION").as_bytes(),
        b"|target:",
        target.as_bytes(),
        b"|",
        opt.as_bytes(),
        b"|",
        std::env::consts::OS.as_bytes(),
        b"|",
        std::env::consts::ARCH.as_bytes(),
        b"|",
        link_key.as_bytes(),
        b"|",
        c_code.as_bytes(),
    ] {
        h1 ^= part.len() as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        for b in part {
            h1 ^= *b as u64;
            h1 = h1.wrapping_mul(0x100000001b3);
        }
    }
    format!("{:016x}", h1)
}

/// Default output path for `ram build`: host builds keep the historical
/// `target/<package>` location, while explicit/cross targets get their own
/// `target/<triple>/<package><suffix>` directory.
pub fn default_binary_path(project: &Project, target: TargetSpec, explicit: bool) -> PathBuf {
    if !explicit && target.is_host() {
        project
            .root
            .join("target")
            .join(format!("{}{}", project.name, target.exe_suffix))
    } else {
        project
            .root
            .join("target")
            .join(target.triple)
            .join(format!("{}{}", project.name, target.exe_suffix))
    }
}

pub fn collect_ram_files(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("ram") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out
}
