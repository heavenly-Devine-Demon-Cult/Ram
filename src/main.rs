//! RAM command line interface.
//!
//!   ram new <dir> [--template]     create a project (cli by default, tui or gui)
//!   ram init [dir]                 initialize a project in an existing directory
//!   ram run [file.ram] [-- args]   interpret a file or the project entry point
//!   ram build [file.ram] [-o exe]  compile natively via C + clang/gcc
//!   ram package [options]          package Linux/Windows/Android/iOS apps
//!   ram test [--interp|--native]   discover and run tests/test_*.ram functions
//!   ram check [file.ram] [--all]   parse + static check
//!   ram fmt [file.ram] [--all]     format source (comment-preserving)
//!   ram lint [file.ram] [--all]    report common lint warnings
//!   ram emit-c [file.ram]          print generated C to stdout
//!   ram doc [file.ram]             print Markdown API documentation
//!   ram lsp                        start the stdio language server
//!   ram repl                       start an interactive REPL session
//!   ram bench <file.ram>           benchmark interpreter vs native execution
//!   ram clean [--cache]            remove target/ and .ram/cache build artifacts
//!   ram version                    print version
//!
//! RAM is an independent project: Sanskrit-native, English-aliased,
//! general-purpose and designed for performance and portability.

mod ast;
mod bench;
mod builtins;
mod codegen;
mod concurrency;
mod doc;
mod fmt;
mod gui;
mod interp;
mod lexer;
mod lexicon;
mod lint;
mod loader;
mod lsp;
mod match_check;
mod netlib;
mod package;
mod parser;
mod project;
mod repl;
mod stdlib;
mod target;
mod term;
mod test_runner;
mod token;

use std::fs;
use std::path::{Path, PathBuf};

use project::Project;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    eprintln!(
        "RAM {VERSION} - Sanskrit-rooted, English-aliased programming language

USAGE:
    ram new <dir> [--template cli|tui|gui] Create a new RAM project (default: cli)
    ram init [dir]                     Initialize a project in an existing directory
    ram run [file.ram] [-- args...]    Interpret a file, or the project entry
    ram build [file.ram] [options]     Compile to a native binary (via C + clang/gcc)
    ram package [options]              Package the project (Linux/Windows/Android/iOS)
    ram test [options]                 Discover and run tests/test_*.ram functions
    ram check [file.ram] [--all]       Parse and statically check a file or project
    ram fmt [file.ram] [--all] [--check] Format source (4-space style; preserves comments)
    ram lint [file.ram] [--all] [--deny-warnings] Report common lint warnings
    ram emit-c [file.ram] [--target <triple>] Print generated C code
    ram targets                        List supported build targets
    ram metadata                       Print project/application metadata
    ram doc [file.ram]                 Print Markdown API documentation
    ram lsp                            Start the stdio Language Server Protocol server
    ram repl                           Start an interactive REPL session
    ram bench <file.ram> [options]     Benchmark interpreter vs native (--runs, --json)
    ram clean [--cache]                Remove target/ and .ram/cache build artifacts
    ram version                        Print version
    ram help                           Show this help

PROJECT COMMANDS (run inside a directory containing ram.toml):
    ram run                            Runs [package] entry (default src/main.ram)
    ram build                          Builds target/<package>; uses .ram/cache when fresh
    ram build --package [options]      Alias for `ram package` (project only)
    ram package [--target <triple>] [--release] [--dry-run] [--keep-c]
                                       Builds a Linux/Windows zip bundle, Android APK or iOS .app
    ram check --all                    Checks src/, tests/ and examples/
    ram fmt --all [--check]            Formats or checks src/, tests/ and examples/
    ram lint --all [--deny-warnings]   Lints src/, tests/ and examples/
    ram test                           Runs every test_* function in interpreter + native
    ram test --interp | --native       Select one execution mode
    ram test --filter <text>           Only run tests whose file::name contains text
    ram test --list | --json           List tests or emit a JSON report
    ram test --fail-fast               Stop after the first failing test

BUILD OPTIONS:
    -o <out>          Output binary path (default: file without extension, or target/<package>)
    --target <triple> Build for a target triple (or `host`); default: current host
    --release         Optimize with -O3 (overrides [build] opt)
    --package         Package the project instead of building a raw binary
    --dry-run         With --package: write manifests/staging without compiling
    --keep-c          Keep the generated .c file next to the output
    --link-lib <name> Link a system/user library (repeatable; passed as -l<name>)
    --link-search <d> Add a library search directory (repeatable; passed as -L<d>)
    --link-object <f> Link an object/archive file (repeatable)

PACKAGE TOOLCHAIN (see `ram targets`; full diagnostics are printed on failure):
    Linux/Windows  C compiler or cross toolchain, same as `ram build --target`
    Android        NDK clang + aapt2, zipalign and android.jar from Android SDK
                   (set ANDROID_HOME/ANDROID_SDK_ROOT, ANDROID_BUILD_TOOLS, AAPT2,
                   ZIPALIGN, ANDROID_JAR; signing is optional via RAM_ANDROID_KEYSTORE,
                   RAM_ANDROID_KEY_ALIAS, RAM_ANDROID_KEYSTORE_PASS, RAM_ANDROID_KEY_PASS)
    iOS            macOS/Xcode for compile/link; signed IPA export is not generated

MANIFEST (ram.toml):
    [package]      name, version, optional entry (default src/main.ram) and src (default src)
    [dependencies] name = {{ path = \"../dep\" }} or {{ git = \"URL\", rev = \"...\" }}
    [app]          optional id, display_name, icon, assets (application metadata)
    [build]        optional opt = \"O0\"..\"O3\"|\"Os\", keep_c = true|false,
                   link_libs = [\"m\"], link_search = [\"native\"], link_objects = [\"native/helper.o\"]
    FFI / C interop: extern \"C\" {{ fn name(arg: Int) -> Int ... }} (native backend only)
    Compiler selection: set CC (host) or CC_<TARGET> (cross); see `ram targets`
    Package imports: import \"pkg:package/file.ram\" as alias
"
    );
}

fn die(msg: &str) -> ! {
    eprintln!("error: {}", loader::humanize_error(msg));
    std::process::exit(1);
}

fn print_package_report(report: &package::PackageReport) {
    if report.dry_run {
        println!("dry-run package stage -> {}", report.stage_dir.display());
    } else {
        println!("package stage -> {}", report.stage_dir.display());
        for artifact in &report.artifacts {
            println!("packaged {} -> {}", report.target, artifact.display());
        }
    }
    for note in &report.notes {
        println!("note: {}", note);
    }
}

fn project_from_cwd() -> Result<Project, String> {
    let cwd = std::env::current_dir()
        .map_err(|e| format!("cannot determine current directory: {}", e))?;
    let root = project::find_project_root(&cwd).ok_or_else(|| {
        format!(
            "no ram.toml found in `{}` or its parent directories (run `ram new <dir>` or `ram init`)",
            cwd.display()
        )
    })?;
    project::resolve_project(&root, true)
}

fn load_project_entry(proj: &Project) -> Result<Vec<ast::Stmt>, String> {
    let path = proj.entry.to_string_lossy().to_string();
    loader::load_program_with_packages(&path, Some(&proj.env), Some(&proj.name))
}

/// Load an explicit source file. If it lives inside a RAM project, resolve the
/// project first so `pkg:` imports and dependencies work for file arguments
/// too. Standalone files keep the historical behavior.
fn load_path(path: &str) -> Result<(Vec<ast::Stmt>, Option<Project>), String> {
    let p = Path::new(path);
    let start = match p.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    if let Some(root) = project::find_project_root(start) {
        let proj = project::resolve_project(&root, true)?;
        let pkg = project::package_for_file(&proj, p);
        let prog = loader::load_program_with_packages(path, Some(&proj.env), Some(&pkg))?;
        Ok((prog, Some(proj)))
    } else {
        Ok((loader::load_program(path)?, None))
    }
}

fn check_program(prog: &[ast::Stmt]) -> Result<String, String> {
    check_program_for(prog, target::RuntimePlatform::host())
}

fn check_program_for(
    prog: &[ast::Stmt],
    platform: target::RuntimePlatform,
) -> Result<String, String> {
    interp::static_validate(prog)?;
    codegen::generate_for_platform(prog, platform)
}

fn project_source_files(proj: &Project) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for sub in ["src", "tests", "examples"] {
        files.extend(project::collect_ram_files(&proj.root.join(sub)));
    }
    files.sort();
    files.dedup();
    files
}

fn build_project(
    proj: &Project,
    output: Option<PathBuf>,
    keep_c_flag: bool,
    extra_links: &project::LinkOptions,
    selected: &target::SelectedTarget,
) -> Result<(), String> {
    let prog = load_project_entry(proj)?;
    let target = selected.spec;
    let c_code = check_program_for(&prog, target.runtime)?;
    let out_path =
        output.unwrap_or_else(|| project::default_binary_path(proj, target, selected.explicit));
    let keep_c = keep_c_flag || proj.keep_c;
    let mut links = proj.link.clone();
    links.libs.extend(extra_links.libs.iter().cloned());
    links.search.extend(extra_links.search.iter().cloned());
    links.objects.extend(extra_links.objects.iter().cloned());
    let cache_dir = proj.root.join(".ram").join("cache").join("bin");
    let key = project::build_cache_key("bin", target.triple, &proj.opt, &c_code, &links);
    let cache_path = cache_dir.join(format!("{}{}", key, target.exe_suffix));
    let c_path = out_path.with_extension("c");
    let mut cached = false;
    if cache_path.is_file() {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
            }
        }
        fs::copy(&cache_path, &out_path).map_err(|e| {
            format!(
                "cannot copy cached binary to `{}`: {}",
                out_path.display(),
                e
            )
        })?;
        cached = true;
        if keep_c {
            fs::write(&c_path, &c_code)
                .map_err(|e| format!("cannot write `{}`: {}", c_path.display(), e))?;
        }
    } else {
        project::compile_c_code_for_target(&c_code, &c_path, &out_path, &proj.opt, &links, target)?;
        fs::create_dir_all(&cache_dir)
            .map_err(|e| format!("cannot create `{}`: {}", cache_dir.display(), e))?;
        fs::copy(&out_path, &cache_path)
            .map_err(|e| format!("cannot store build cache `{}`: {}", cache_path.display(), e))?;
        if !keep_c {
            let _ = fs::remove_file(&c_path);
        }
    }
    let input_display = proj
        .entry
        .strip_prefix(&proj.root)
        .unwrap_or(&proj.entry)
        .display();
    let target_note = if selected.explicit || !target.is_host() {
        format!(" [target {}]", target.triple)
    } else {
        String::new()
    };
    println!(
        "built {} -> {}{}{}",
        input_display,
        out_path.display(),
        if cached { " (cached)" } else { "" },
        target_note
    );
    Ok(())
}

fn out_path_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

fn main() {
    // The tree-walking interpreter is recursive. Windows' default main-thread
    // stack is much smaller than the POSIX default, so run the CLI on a thread
    // with explicit headroom to keep debug and release behavior consistent.
    let child = std::thread::Builder::new()
        .name("ram-main".to_string())
        .stack_size(32 * 1024 * 1024)
        .spawn(run_cli)
        .expect("failed to start RAM CLI thread");
    if child.join().is_err() {
        std::process::exit(101);
    }
}

fn run_cli() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        usage();
        std::process::exit(1);
    }
    match args[1].as_str() {
        "lsp" => {
            if args.len() != 2 {
                die("usage: ram lsp");
            }
            match lsp::run() {
                Ok(code) => {
                    if code != 0 {
                        std::process::exit(code);
                    }
                }
                Err(e) => die(&e),
            }
        }
        "repl" => {
            if args.len() != 2 {
                die("usage: ram repl");
            }
            let code = repl::run();
            if code != 0 {
                std::process::exit(code);
            }
        }
        "bench" => {
            let mut file: Option<String> = None;
            let mut runs: usize = 5;
            let mut use_interp = false;
            let mut use_native = false;
            let mut json = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--runs" | "-n" => {
                        if i + 1 >= args.len() {
                            die("missing value after --runs");
                        }
                        runs = args[i + 1]
                            .parse::<usize>()
                            .unwrap_or_else(|_| die("invalid integer for --runs"));
                        i += 2;
                    }
                    "--interp" => {
                        use_interp = true;
                        i += 1;
                    }
                    "--native" => {
                        use_native = true;
                        i += 1;
                    }
                    "--json" => {
                        json = true;
                        i += 1;
                    }
                    a if a.starts_with('-') => {
                        die(&format!(
                            "unknown bench option `{}` (usage: ram bench <file.ram> [--runs N] [--interp|--native] [--json])",
                            a
                        ));
                    }
                    a => {
                        if file.is_some() {
                            die("usage: ram bench <file.ram> [--runs N] [--interp|--native] [--json]");
                        }
                        file = Some(a.to_string());
                        i += 1;
                    }
                }
            }
            let Some(file) = file else {
                die("usage: ram bench <file.ram> [--runs N] [--interp|--native] [--json]");
            };
            if !use_interp && !use_native {
                use_interp = true;
                use_native = true;
            }
            let opts = bench::BenchOptions {
                file,
                runs,
                interp: use_interp,
                native: use_native,
                json,
            };
            bench::run(&opts).unwrap_or_else(|e| die(&e));
        }
        "version" | "--version" | "-V" => {
            println!("ram {}", VERSION);
        }
        "help" | "--help" | "-h" => usage(),
        "new" => {
            let usage = "usage: ram new <dir> [--template cli|tui|gui]";
            let mut target: Option<PathBuf> = None;
            let mut template = "cli".to_string();
            let mut i = 2;
            while i < args.len() {
                let arg = &args[i];
                if arg == "--template" {
                    i += 1;
                    if i >= args.len() {
                        die(usage);
                    }
                    template = args[i].clone();
                } else if let Some(value) = arg.strip_prefix("--template=") {
                    template = value.to_string();
                } else if arg.starts_with('-') {
                    die(usage);
                } else if target.is_some() {
                    die(usage);
                } else {
                    target = Some(PathBuf::from(arg));
                }
                i += 1;
            }
            let Some(target) = target else {
                die(usage);
            };
            if template != "cli" && template != "tui" && template != "gui" {
                die(&format!(
                    "unknown project template `{}` (available: cli, tui, gui)",
                    template
                ));
            }
            project::new_project(&target, &template).unwrap_or_else(|e| die(&e));
            println!(
                "created RAM project at {} ({} template)",
                target.display(),
                template
            );
        }
        "init" => {
            if args.len() > 3 {
                die("usage: ram init [dir]");
            }
            let target = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            project::init_project(&target).unwrap_or_else(|e| die(&e));
            println!("initialized RAM project at {}", target.display());
        }
        "run" => {
            let raw = &args[2..];
            if raw.is_empty() || raw[0] == "--" {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let prog = load_project_entry(&proj).unwrap_or_else(|e| die(&e));
                let prog_args: &[String] = if raw.first().map(|s| s == "--").unwrap_or(false) {
                    &raw[1..]
                } else {
                    raw
                };
                if let Err(e) = interp::run(&prog, prog_args) {
                    die(&e);
                }
            } else {
                let input = &raw[0];
                let (prog, _) = load_path(input).unwrap_or_else(|e| die(&e));
                if let Err(e) = interp::run(&prog, &raw[1..]) {
                    die(&e);
                }
            }
        }
        "test" => {
            let mut filter: Option<String> = None;
            let mut use_interp = false;
            let mut use_native = false;
            let mut list = false;
            let mut json = false;
            let mut fail_fast = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--filter" | "-f" => {
                        if i + 1 >= args.len() {
                            die("missing value after --filter");
                        }
                        filter = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--interp" => {
                        use_interp = true;
                        i += 1;
                    }
                    "--native" => {
                        use_native = true;
                        i += 1;
                    }
                    "--list" => {
                        list = true;
                        i += 1;
                    }
                    "--json" => {
                        json = true;
                        i += 1;
                    }
                    "--fail-fast" => {
                        fail_fast = true;
                        i += 1;
                    }
                    other => die(&format!(
                        "unknown test option `{}` (usage: ram test [--interp|--native] [--filter <text>] [--list] [--json] [--fail-fast])",
                        other
                    )),
                }
            }
            if !use_interp && !use_native {
                use_interp = true;
                use_native = true;
            }
            let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
            let opts = test_runner::TestOptions {
                filter,
                interp: use_interp,
                native: use_native,
                list,
                json,
                fail_fast,
            };
            match test_runner::run_tests(&proj, &opts) {
                Ok(true) => {}
                Ok(false) => std::process::exit(1),
                Err(e) => die(&e),
            }
        }
        "fmt" => {
            let usage = "usage: ram fmt [file.ram] [--all] [--check]";
            let mut path: Option<String> = None;
            let mut all = false;
            let mut check = false;
            for arg in &args[2..] {
                match arg.as_str() {
                    "--all" => all = true,
                    "--check" => check = true,
                    other if other.starts_with('-') => die(usage),
                    other => {
                        if path.is_some() {
                            die(usage);
                        }
                        path = Some(other.to_string());
                    }
                }
            }
            if all && path.is_some() {
                die(usage);
            }
            let mut targets: Vec<(PathBuf, String)> = Vec::new();
            if all {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let files = project_source_files(&proj);
                if files.is_empty() {
                    die("no RAM files found in src/, tests/ or examples/");
                }
                for file in files {
                    let rel = file
                        .strip_prefix(&proj.root)
                        .unwrap_or(&file)
                        .to_string_lossy()
                        .to_string();
                    targets.push((file, rel));
                }
            } else if let Some(input) = path {
                let p = PathBuf::from(&input);
                targets.push((p, input));
            } else {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let rel = proj
                    .entry
                    .strip_prefix(&proj.root)
                    .unwrap_or(&proj.entry)
                    .to_string_lossy()
                    .to_string();
                targets.push((proj.entry.clone(), rel));
            }
            let mut needs_format = false;
            for (file, display) in targets {
                let src = fs::read_to_string(&file)
                    .unwrap_or_else(|e| die(&format!("cannot read `{}`: {}", display, e)));
                let formatted = fmt::format_source(&src)
                    .unwrap_or_else(|e| die(&format!("{}: {}", display, e)));
                if check {
                    if formatted != src {
                        needs_format = true;
                        println!("needs formatting: {}", display);
                    } else {
                        println!("ok: {}", display);
                    }
                } else if formatted != src {
                    fs::write(&file, &formatted)
                        .unwrap_or_else(|e| die(&format!("cannot write `{}`: {}", display, e)));
                    println!("formatted: {}", display);
                } else {
                    println!("ok: {}", display);
                }
            }
            if check && needs_format {
                std::process::exit(1);
            }
        }
        "lint" => {
            let usage = "usage: ram lint [file.ram] [--all] [--deny-warnings]";
            let mut path: Option<String> = None;
            let mut all = false;
            let mut deny_warnings = false;
            for arg in &args[2..] {
                match arg.as_str() {
                    "--all" => all = true,
                    "--deny-warnings" => deny_warnings = true,
                    other if other.starts_with('-') => die(usage),
                    other => {
                        if path.is_some() {
                            die(usage);
                        }
                        path = Some(other.to_string());
                    }
                }
            }
            if all && path.is_some() {
                die(usage);
            }
            let mut targets: Vec<(PathBuf, String, Option<Project>)> = Vec::new();
            if all {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let files = project_source_files(&proj);
                if files.is_empty() {
                    die("no RAM files found in src/, tests/ or examples/");
                }
                for file in files {
                    let display = file
                        .strip_prefix(&proj.root)
                        .unwrap_or(&file)
                        .to_string_lossy()
                        .to_string();
                    targets.push((file, display, Some(proj.clone())));
                }
            } else if let Some(input) = path {
                let p = PathBuf::from(&input);
                targets.push((p, input, None));
            } else {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let display = proj
                    .entry
                    .strip_prefix(&proj.root)
                    .unwrap_or(&proj.entry)
                    .to_string_lossy()
                    .to_string();
                targets.push((proj.entry.clone(), display, Some(proj.clone())));
            }
            let mut total_warnings = 0usize;
            let total_files = targets.len();
            for (file, display, proj_opt) in targets {
                let path_str = file.to_string_lossy().to_string();
                let (prog, _) = if let Some(proj) = &proj_opt {
                    let pkg = project::package_for_file(proj, &file);
                    let prog =
                        loader::load_program_with_packages(&path_str, Some(&proj.env), Some(&pkg))
                            .unwrap_or_else(|e| die(&e));
                    (prog, Some(proj.clone()))
                } else {
                    load_path(&path_str).unwrap_or_else(|e| die(&e))
                };
                interp::static_validate(&prog).unwrap_or_else(|e| die(&e));
                let src = fs::read_to_string(&file)
                    .unwrap_or_else(|e| die(&format!("cannot read `{}`: {}", display, e)));
                let warnings =
                    lint::lint_source(&src).unwrap_or_else(|e| die(&format!("{}: {}", display, e)));
                total_warnings += warnings.len();
                for warning in warnings {
                    println!(
                        "{}:{}:{}: warning[{}]: {}",
                        display, warning.line, warning.col, warning.code, warning.message
                    );
                }
            }
            if total_warnings == 0 {
                println!("ok: {} file(s), no lint warnings", total_files);
            } else {
                println!(
                    "lint: {} warning(s) in {} file(s)",
                    total_warnings, total_files
                );
            }
            if deny_warnings && total_warnings > 0 {
                std::process::exit(1);
            }
        }
        "check" => {
            if args.len() == 3 && args[2] != "--all" {
                let input = &args[2];
                let (prog, _) = load_path(input).unwrap_or_else(|e| die(&e));
                check_program(&prog).unwrap_or_else(|e| die(&e));
                println!("ok: {}", input);
            } else if args.len() == 3 && args[2] == "--all" {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let mut files = Vec::new();
                for sub in ["src", "tests", "examples"] {
                    files.extend(project::collect_ram_files(&proj.root.join(sub)));
                }
                files.sort();
                files.dedup();
                if files.is_empty() {
                    die("no RAM files found in src/, tests/ or examples/");
                }
                for file in files {
                    let rel = file.strip_prefix(&proj.root).unwrap_or(&file);
                    let path_str = file.to_string_lossy().to_string();
                    let prog = loader::load_program_with_packages(
                        &path_str,
                        Some(&proj.env),
                        Some(&proj.name),
                    )
                    .unwrap_or_else(|e| die(&e));
                    check_program(&prog).unwrap_or_else(|e| die(&e));
                    println!("ok: {}", rel.display());
                }
            } else if args.len() == 2 {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let prog = load_project_entry(&proj).unwrap_or_else(|e| die(&e));
                check_program(&prog).unwrap_or_else(|e| die(&e));
                let rel = proj.entry.strip_prefix(&proj.root).unwrap_or(&proj.entry);
                println!("ok: {}", rel.display());
            } else {
                die("usage: ram check [file.ram] [--all]");
            }
        }
        "emit-c" => {
            let mut input: Option<String> = None;
            let mut requested_target: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--target" => {
                        if i + 1 >= args.len() {
                            die("missing value after --target");
                        }
                        requested_target = Some(args[i + 1].clone());
                        i += 2;
                    }
                    other if other.starts_with("--target=") => {
                        requested_target = Some(other["--target=".len()..].to_string());
                        i += 1;
                    }
                    other if other.starts_with('-') => {
                        die(&format!("unknown emit-c option `{}`", other))
                    }
                    other => {
                        if input.is_some() {
                            die(&format!("unexpected emit-c argument `{}`", other));
                        }
                        input = Some(other.to_string());
                        i += 1;
                    }
                }
            }
            let selected =
                target::select_target(requested_target.as_deref()).unwrap_or_else(|e| die(&e));
            let prog = if let Some(file) = input {
                let (prog, _) = load_path(&file).unwrap_or_else(|e| die(&e));
                prog
            } else {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                load_project_entry(&proj).unwrap_or_else(|e| die(&e))
            };
            let c = check_program_for(&prog, selected.spec.runtime).unwrap_or_else(|e| die(&e));
            print!("{}", c);
        }
        "metadata" => {
            if args.len() != 2 {
                die("usage: ram metadata");
            }
            let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
            println!("name = {}", proj.name);
            println!("version = {}", proj.version);
            println!("id = {}", proj.app.id_or(&proj.name));
            println!("display_name = {}", proj.app.display_name_or(&proj.name));
            if let Some(icon) = &proj.app.icon {
                println!("icon = {}", icon);
            }
            if !proj.app.assets.is_empty() {
                println!("assets = {}", proj.app.assets.join(","));
            }
        }
        "clean" => {
            let mut cache_only = false;
            for arg in &args[2..] {
                match arg.as_str() {
                    "--cache" => cache_only = true,
                    other => die(&format!(
                        "unknown clean option `{}` (usage: ram clean [--cache])",
                        other
                    )),
                }
            }
            let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
            let mut targets: Vec<PathBuf> = vec![proj.root.join(".ram").join("cache")];
            if !cache_only {
                targets.push(proj.root.join("target"));
            }
            fn dir_size_bytes(path: &Path) -> u64 {
                let Ok(meta) = fs::metadata(path) else {
                    return 0;
                };
                if meta.is_file() {
                    return meta.len();
                }
                let Ok(entries) = fs::read_dir(path) else {
                    return 0;
                };
                let mut total = 0u64;
                for entry in entries.flatten() {
                    total += dir_size_bytes(&entry.path());
                }
                total
            }
            let mut removed = 0usize;
            let mut freed = 0u64;
            for p in targets {
                if p.exists() {
                    let bytes = dir_size_bytes(&p);
                    if let Err(e) = fs::remove_dir_all(&p) {
                        die(&format!("failed to remove `{}`: {}", p.display(), e));
                    }
                    let rel = p.strip_prefix(&proj.root).unwrap_or(&p);
                    println!("removed {} ({} bytes)", rel.display(), bytes);
                    removed += 1;
                    freed += bytes;
                }
            }
            if removed == 0 {
                println!("clean: nothing to remove");
            } else {
                println!("clean: removed {} director{} ({} bytes freed)", removed, if removed == 1 { "y" } else { "ies" }, freed);
            }
        }
        "targets" => {
            if args.len() != 2 {
                die("usage: ram targets");
            }
            println!("host: {}", target::host_triple());
            for spec in target::SUPPORTED_TARGETS {
                println!("{}", target::target_status_line(*spec));
            }
        }
        "doc" => {
            let (prog, title) = if args.len() == 2 {
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let prog = load_project_entry(&proj).unwrap_or_else(|e| die(&e));
                (prog, proj.name.clone())
            } else if args.len() == 3 {
                let (prog, _) = load_path(&args[2]).unwrap_or_else(|e| die(&e));
                let title = Path::new(&args[2])
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| args[2].clone());
                (prog, title)
            } else {
                die("usage: ram doc [file.ram]");
            };
            interp::static_validate(&prog).unwrap_or_else(|e| die(&e));
            print!("{}", doc::generate(&prog, &title));
        }
        "package" => {
            let mut requested_target: Option<String> = None;
            let mut release = false;
            let mut dry_run = false;
            let mut keep_c = false;
            let mut raw_links = project::LinkOptions::default();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--target" => {
                        if i + 1 >= args.len() {
                            die("missing value after --target");
                        }
                        requested_target = Some(args[i + 1].clone());
                        i += 2;
                    }
                    other if other.starts_with("--target=") => {
                        requested_target = Some(other["--target=".len()..].to_string());
                        i += 1;
                    }
                    "--release" => {
                        release = true;
                        i += 1;
                    }
                    "--dry-run" => {
                        dry_run = true;
                        i += 1;
                    }
                    "--keep-c" => {
                        keep_c = true;
                        i += 1;
                    }
                    "--link-lib" => {
                        if i + 1 >= args.len() {
                            die("missing value after --link-lib");
                        }
                        raw_links.libs.push(args[i + 1].clone());
                        i += 2;
                    }
                    "--link-search" => {
                        if i + 1 >= args.len() {
                            die("missing value after --link-search");
                        }
                        raw_links.search.push(args[i + 1].clone());
                        i += 2;
                    }
                    "--link-object" => {
                        if i + 1 >= args.len() {
                            die("missing value after --link-object");
                        }
                        raw_links.objects.push(args[i + 1].clone());
                        i += 2;
                    }
                    other if other.starts_with('-') => {
                        die(&format!("unknown package option `{}`", other))
                    }
                    other => die(&format!("unexpected package argument `{}`", other)),
                }
            }
            let selected =
                target::select_target(requested_target.as_deref()).unwrap_or_else(|e| die(&e));
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let extra_links = raw_links.resolved(&cwd);
            let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
            let opts = package::PackageOptions {
                target: selected.spec,
                release,
                dry_run,
                keep_c,
                extra_links,
            };
            match package::package_project(&proj, &opts) {
                Ok(report) => print_package_report(&report),
                Err(e) => die(&e),
            }
        }
        "build" => {
            let mut input: Option<String> = None;
            let mut output: Option<PathBuf> = None;
            let mut keep_c = false;
            let mut release = false;
            let mut package_mode = false;
            let mut dry_run = false;
            let mut requested_target: Option<String> = None;
            let mut raw_links = project::LinkOptions::default();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" => {
                        if i + 1 >= args.len() {
                            die("missing value after -o");
                        }
                        output = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "--target" => {
                        if i + 1 >= args.len() {
                            die("missing value after --target");
                        }
                        requested_target = Some(args[i + 1].clone());
                        i += 2;
                    }
                    other if other.starts_with("--target=") => {
                        requested_target = Some(other["--target=".len()..].to_string());
                        i += 1;
                    }
                    "--keep-c" => {
                        keep_c = true;
                        i += 1;
                    }
                    "--release" => {
                        release = true;
                        i += 1;
                    }
                    "--package" => {
                        package_mode = true;
                        i += 1;
                    }
                    "--dry-run" => {
                        dry_run = true;
                        i += 1;
                    }
                    "--link-lib" => {
                        if i + 1 >= args.len() {
                            die("missing value after --link-lib");
                        }
                        raw_links.libs.push(args[i + 1].clone());
                        i += 2;
                    }
                    "--link-search" => {
                        if i + 1 >= args.len() {
                            die("missing value after --link-search");
                        }
                        raw_links.search.push(args[i + 1].clone());
                        i += 2;
                    }
                    "--link-object" => {
                        if i + 1 >= args.len() {
                            die("missing value after --link-object");
                        }
                        raw_links.objects.push(args[i + 1].clone());
                        i += 2;
                    }
                    other if other.starts_with('-') => {
                        die(&format!("unknown build option `{}`", other))
                    }
                    other => {
                        if input.is_some() {
                            die(&format!("unexpected build argument `{}`", other));
                        }
                        input = Some(other.to_string());
                        i += 1;
                    }
                }
            }
            if dry_run && !package_mode {
                die("`--dry-run` is only valid with `ram build --package` or `ram package`");
            }
            let selected =
                target::select_target(requested_target.as_deref()).unwrap_or_else(|e| die(&e));
            let target = selected.spec;
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            if package_mode {
                if input.is_some() {
                    die("`ram build --package` packages the current project; remove the standalone file argument");
                }
                if output.is_some() {
                    die("`ram build --package` does not take -o; use `ram package` for default package outputs");
                }
                let extra_links = raw_links.resolved(&cwd);
                let proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                let opts = package::PackageOptions {
                    target,
                    release,
                    dry_run,
                    keep_c,
                    extra_links,
                };
                match package::package_project(&proj, &opts) {
                    Ok(report) => print_package_report(&report),
                    Err(e) => die(&e),
                }
                return;
            }
            if let Some(input) = input {
                let (prog, _) = load_path(&input).unwrap_or_else(|e| die(&e));
                let c_code = check_program_for(&prog, target.runtime).unwrap_or_else(|e| die(&e));
                let links = raw_links.resolved(&cwd);
                let in_path = Path::new(&input);
                let explicit_output = output.is_some();
                let mut out_path = match output {
                    Some(p) => p,
                    None => {
                        let base = if in_path.extension().is_some() {
                            in_path.with_extension("")
                        } else {
                            let stem = in_path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "ram_out".to_string());
                            in_path.with_file_name(format!("{}.bin", stem))
                        };
                        if !target.exe_suffix.is_empty() && base.extension().is_none() {
                            out_path_with_suffix(&base, target.exe_suffix)
                        } else {
                            base
                        }
                    }
                };
                if explicit_output
                    && !target.exe_suffix.is_empty()
                    && out_path.extension().is_none()
                {
                    out_path = out_path_with_suffix(&out_path, target.exe_suffix);
                }
                let c_path = out_path.with_extension("c");
                project::compile_c_code_for_target(
                    &c_code, &c_path, &out_path, "O3", &links, target,
                )
                .unwrap_or_else(|e| die(&e));
                if !keep_c {
                    let _ = fs::remove_file(&c_path);
                }
                let target_note = if selected.explicit || !target.is_host() {
                    format!(" [target {}]", target.triple)
                } else {
                    String::new()
                };
                println!("built {} -> {}{}", input, out_path.display(), target_note);
            } else {
                let extra_links = raw_links.resolved(&cwd);
                let mut proj = project_from_cwd().unwrap_or_else(|e| die(&e));
                if release {
                    proj.opt = "O3".to_string();
                }
                build_project(&proj, output, keep_c, &extra_links, &selected)
                    .unwrap_or_else(|e| die(&e));
            }
        }
        other => die(&format!("unknown command `{}` (try `ram help`)", other)),
    }
}
