//! RAM command line interface.
//!
//!   ram run <file.ram>            interpret (development / quick tests)
//!   ram build <file.ram> [-o exe] compile to native via C + clang/gcc
//!   ram emit-c <file.ram>         print generated C to stdout
//!   ram check <file.ram>          parse + static check (via the C backend)
//!   ram version                   print version
//!
//! RAM is an independent project: Sanskrit-native, English-aliased,
//! general-purpose and designed for performance and portability.

mod ast;
mod builtins;
mod codegen;
mod doc;
mod interp;
mod lexer;
mod lexicon;
mod loader;
mod match_check;
mod parser;
mod token;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    eprintln!(
        "RAM {VERSION} - Sanskrit-rooted, English-aliased programming language

USAGE:
    ram run <file.ram> [args...]     Interpret a RAM program (args go to args()/yukti())
    ram build <file.ram> [-o <out>]  Compile to a native binary (via C + clang/gcc)
    ram emit-c <file.ram>            Print the generated C code
    ram check <file.ram>             Parse and statically check a program
    ram doc <file.ram>               Print Markdown API documentation
    ram version                      Print version
    ram help                         Show this help

BUILD OPTIONS:
    -o <out>     Output binary path (default: input path without its extension)
    --keep-c     Keep the generated .c file next to the output
"
    );
}

fn die(msg: &str) -> ! {
    eprintln!("error: {}", loader::humanize_error(msg));
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        usage();
        std::process::exit(1);
    }
    match args[1].as_str() {
        "version" | "--version" | "-V" => {
            println!("ram {}", VERSION);
        }
        "help" | "--help" | "-h" => usage(),
        "run" => {
            if args.len() < 3 {
                die("usage: ram run <file.ram> [args...]");
            }
            let prog = loader::load_program(&args[2]).unwrap_or_else(|e| die(&e));
            if let Err(e) = interp::run(&prog, &args[3..]) {
                die(&e);
            }
        }
        "check" => {
            if args.len() != 3 {
                die("usage: ram check <file.ram>");
            }
            let prog = loader::load_program(&args[2]).unwrap_or_else(|e| die(&e));
            interp::static_validate(&prog).unwrap_or_else(|e| die(&e));
            codegen::generate(&prog).unwrap_or_else(|e| die(&e));
            println!("ok: {}", args[2]);
        }
        "emit-c" => {
            if args.len() != 3 {
                die("usage: ram emit-c <file.ram>");
            }
            let prog = loader::load_program(&args[2]).unwrap_or_else(|e| die(&e));
            interp::static_validate(&prog).unwrap_or_else(|e| die(&e));
            let c = codegen::generate(&prog).unwrap_or_else(|e| die(&e));
            print!("{}", c);
        }
        "doc" => {
            if args.len() != 3 {
                die("usage: ram doc <file.ram>");
            }
            let prog = loader::load_program(&args[2]).unwrap_or_else(|e| die(&e));
            interp::static_validate(&prog).unwrap_or_else(|e| die(&e));
            let title = Path::new(&args[2])
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| args[2].clone());
            print!("{}", doc::generate(&prog, &title));
        }
        "build" => {
            if args.len() < 3 {
                die("usage: ram build <file.ram> [-o <out>] [--keep-c]");
            }
            let input = args[2].clone();
            let mut output: Option<PathBuf> = None;
            let mut keep_c = false;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" => {
                        if i + 1 >= args.len() {
                            die("missing value after -o");
                        }
                        output = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "--keep-c" => {
                        keep_c = true;
                        i += 1;
                    }
                    other => die(&format!("unknown build option `{}`", other)),
                }
            }
            let prog = loader::load_program(&input).unwrap_or_else(|e| die(&e));
            interp::static_validate(&prog).unwrap_or_else(|e| die(&e));
            let c_code = codegen::generate(&prog).unwrap_or_else(|e| die(&e));

            let in_path = Path::new(&input);
            let out_path = match output {
                Some(p) => p,
                None => {
                    if in_path.extension().is_some() {
                        in_path.with_extension("")
                    } else {
                        let stem = in_path
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "ram_out".to_string());
                        in_path.with_file_name(format!("{}.bin", stem))
                    }
                }
            };
            let c_path = out_path.with_extension("c");
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = fs::create_dir_all(parent);
                }
            }
            fs::write(&c_path, &c_code)
                .unwrap_or_else(|e| die(&format!("cannot write `{}`: {}", c_path.display(), e)));

            let compiler = ["clang", "gcc", "cc"]
                .iter()
                .find(|cc| {
                    Command::new(cc)
                        .arg("--version")
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                })
                .copied()
                .unwrap_or_else(|| {
                    die("no C compiler found (looked for clang, gcc, cc). Generated C kept at the output path with .c extension")
                });

            let status = Command::new(compiler)
                .arg("-O3")
                .arg("-std=gnu11")
                .arg("-w")
                .arg(&c_path)
                .arg("-o")
                .arg(&out_path)
                .arg("-lm")
                .status()
                .unwrap_or_else(|e| die(&format!("failed to run `{}`: {}", compiler, e)));
            if !status.success() {
                die(&format!(
                    "C compiler `{}` failed; generated C kept at `{}`",
                    compiler,
                    c_path.display()
                ));
            }
            if !keep_c {
                let _ = fs::remove_file(&c_path);
            }
            println!("built {} -> {}", input, out_path.display());
        }
        other => die(&format!("unknown command `{}` (try `ram help`)", other)),
    }
}
