//! Cross-target registry, compiler/linker/SDK discovery and build commands.
//!
//! RAM emits portable C plus one platform runtime layer selected by the target.
//! A target triple determines the generated platform layer, executable suffix,
//! default output directory and compiler/sysroot flags. All targets are
//! 64-bit little-endian in this release, which matches the C runtime layout.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::project::LinkOptions;

/// Which C runtime platform layer is emitted for a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimePlatform {
    Posix,
    Windows,
}

impl RuntimePlatform {
    pub fn host() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Posix
        }
    }

    pub fn marker(self) -> &'static str {
        match self {
            Self::Posix => "posix",
            Self::Windows => "windows",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetFamily {
    Linux,
    Windows,
    Android,
    Ios,
    IosSimulator,
    Macos,
}

impl TargetFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Android => "android",
            Self::Ios => "ios",
            Self::IosSimulator => "ios-simulator",
            Self::Macos => "macos",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TargetSpec {
    pub triple: &'static str,
    pub family: TargetFamily,
    pub arch: &'static str,
    pub exe_suffix: &'static str,
    pub runtime: RuntimePlatform,
    pub description: &'static str,
}

impl TargetSpec {
    pub fn is_host(self) -> bool {
        host_triple() == self.triple
    }
}

pub const SUPPORTED_TARGETS: &[TargetSpec] = &[
    TargetSpec {
        triple: "x86_64-unknown-linux-gnu",
        family: TargetFamily::Linux,
        arch: "x86_64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "Linux x86_64 (glibc; clang/gcc)",
    },
    TargetSpec {
        triple: "aarch64-unknown-linux-gnu",
        family: TargetFamily::Linux,
        arch: "aarch64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "Linux aarch64 (glibc; cross compiler needed on x86_64)",
    },
    TargetSpec {
        triple: "x86_64-pc-windows-gnu",
        family: TargetFamily::Windows,
        arch: "x86_64",
        exe_suffix: ".exe",
        runtime: RuntimePlatform::Windows,
        description: "Windows x86_64 (MinGW-w64 GNU ABI)",
    },
    TargetSpec {
        triple: "aarch64-linux-android",
        family: TargetFamily::Android,
        arch: "aarch64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "Android aarch64 (Termux host or NDK clang/sysroot)",
    },
    TargetSpec {
        triple: "x86_64-linux-android",
        family: TargetFamily::Android,
        arch: "x86_64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "Android x86_64 emulator (NDK clang/sysroot)",
    },
    TargetSpec {
        triple: "aarch64-apple-ios",
        family: TargetFamily::Ios,
        arch: "arm64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "iOS device arm64 (Xcode SDK on macOS)",
    },
    TargetSpec {
        triple: "aarch64-apple-ios-sim",
        family: TargetFamily::IosSimulator,
        arch: "arm64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "iOS simulator arm64 (Xcode SDK on macOS)",
    },
    TargetSpec {
        triple: "x86_64-apple-ios",
        family: TargetFamily::IosSimulator,
        arch: "x86_64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "iOS simulator x86_64 (Xcode SDK on macOS)",
    },
    TargetSpec {
        triple: "aarch64-apple-darwin",
        family: TargetFamily::Macos,
        arch: "arm64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "macOS arm64 (clang)",
    },
    TargetSpec {
        triple: "x86_64-apple-darwin",
        family: TargetFamily::Macos,
        arch: "x86_64",
        exe_suffix: "",
        runtime: RuntimePlatform::Posix,
        description: "macOS x86_64 (clang)",
    },
];

/// The triple of the platform this compiler binary is running on, when it is a
/// supported RAM target. Unknown host combinations fall back to a descriptive
/// `arch-os` string so native builds still work through the host C compiler.
pub fn host_triple() -> &'static str {
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    match (os, arch) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("android", "aarch64") => "aarch64-linux-android",
        ("android", "x86_64") => "x86_64-linux-android",
        ("windows", "x86_64") => "x86_64-pc-windows-gnu",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        _ => "host",
    }
}

pub fn supported_list() -> String {
    SUPPORTED_TARGETS
        .iter()
        .map(|t| t.triple)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn find_target(triple: &str) -> Option<&'static TargetSpec> {
    SUPPORTED_TARGETS.iter().find(|t| t.triple == triple)
}

pub struct SelectedTarget {
    pub spec: TargetSpec,
    pub explicit: bool,
}

/// Resolve `--target <value>` (or the implicit host target). `host`/`native`
/// select the current host target explicitly.
pub fn select_target(requested: Option<&str>) -> Result<SelectedTarget, String> {
    let Some(raw) = requested else {
        let Some(spec) = find_target(host_triple()) else {
            return Err(format!(
                "unsupported host platform `{}` (`{}`); pass --target with one of: {}",
                host_triple(),
                env::consts::OS,
                supported_list()
            ));
        };
        return Ok(SelectedTarget {
            spec: *spec,
            explicit: false,
        });
    };
    let value = match raw.trim() {
        "host" | "native" | "current" => host_triple(),
        other => other,
    };
    let Some(spec) = find_target(value) else {
        return Err(format!(
            "unknown or unsupported target `{}` (supported targets: {})",
            raw,
            supported_list()
        ));
    };
    Ok(SelectedTarget {
        spec: *spec,
        explicit: true,
    })
}

pub struct Toolchain {
    pub compiler: String,
    pub prefix_args: Vec<String>,
    pub compile_flags: Vec<String>,
    pub link_args: Vec<String>,
    pub description: String,
}

/// Strip Windows extended-length (`\\?\`) prefixes before passing paths to
/// C compilers/linkers. Rust's `canonicalize` can produce those paths, but
/// MinGW GCC's `cc1`/binutils do not reliably accept them. UNC extended paths
/// (`\\?\UNC\server\share`) become normal UNC paths.
fn compiler_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix(r"UNC\") {
            return PathBuf::from(format!(r"\\{}", unc));
        }
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

impl Toolchain {
    pub fn command(
        &self,
        opt: &str,
        c_path: &Path,
        out_path: &Path,
        links: &LinkOptions,
    ) -> Command {
        let mut cmd = Command::new(&self.compiler);
        cmd.args(&self.prefix_args);
        cmd.arg(format!("-{}", opt));
        cmd.arg("-std=gnu11");
        cmd.args(&self.compile_flags);
        cmd.arg("-w");
        cmd.arg(compiler_path(c_path));
        cmd.arg("-o");
        cmd.arg(compiler_path(out_path));
        for dir in &links.search {
            cmd.arg(format!("-L{}", compiler_path(Path::new(dir)).display()));
        }
        for obj in &links.objects {
            cmd.arg(compiler_path(Path::new(obj)));
        }
        for lib in &links.libs {
            cmd.arg(format!("-l{}", lib));
        }
        cmd.args(&self.link_args);
        cmd
    }
}

fn probe(compiler: &str) -> bool {
    Command::new(compiler)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn env_compiler_for(triple: &str) -> Option<(String, String)> {
    let key = format!(
        "CC_{}",
        triple
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            })
            .collect::<String>()
    );
    if let Ok(v) = env::var(&key) {
        let v = v.trim().to_string();
        if !v.is_empty() {
            return Some((v, key));
        }
    }
    None
}

fn first_available(
    candidates: &[String],
    explicit: Option<(String, String)>,
) -> Result<String, String> {
    if let Some((cc, key)) = explicit {
        if probe(&cc) {
            return Ok(cc);
        }
        return Err(format!(
            "compiler from {}={{`{}`}} was not found or failed `--version`",
            key, cc
        ));
    }
    for cc in candidates {
        if probe(cc) {
            return Ok(cc.clone());
        }
    }
    Err(format!(
        "no compiler found (tried: {}); install one or set CC_<TARGET> / TARGET_CC",
        candidates.join(", ")
    ))
}

fn host_cc_candidates() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(cc) = env::var("CC") {
        let cc = cc.trim();
        if !cc.is_empty() {
            out.push(cc.to_string());
        }
    }
    if cfg!(windows) {
        out.extend(
            ["x86_64-w64-mingw32-gcc", "gcc", "clang", "cc"]
                .iter()
                .map(|s| s.to_string()),
        );
    } else {
        out.extend(["clang", "gcc", "cc"].iter().map(|s| s.to_string()));
    }
    out
}

fn find_android_ndk() -> Result<PathBuf, String> {
    for key in ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"] {
        if let Ok(v) = env::var(key) {
            let p = PathBuf::from(v.trim());
            if !v.trim().is_empty() && p.join("toolchains").is_dir() {
                return Ok(p);
            }
        }
    }
    if let Ok(home) = env::var("ANDROID_HOME").or_else(|_| env::var("ANDROID_SDK_ROOT")) {
        let ndk_dir = PathBuf::from(home.trim()).join("ndk");
        if let Ok(rd) = fs::read_dir(&ndk_dir) {
            let mut versions: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.join("toolchains").is_dir())
                .collect();
            versions.sort();
            if let Some(last) = versions.pop() {
                return Ok(last);
            }
        }
    }
    Err(
        "Android NDK not found: set ANDROID_NDK_HOME (or ANDROID_NDK_ROOT) to an installed NDK, or ANDROID_HOME with an SDK `ndk/<version>` directory"
            .to_string(),
    )
}

fn ndk_host_tag() -> &'static str {
    match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x86_64",
        ("windows", "x86_64") => "windows-x86_64",
        _ => "linux-x86_64",
    }
}

fn discover_android(spec: TargetSpec) -> Result<Toolchain, String> {
    if spec.is_host() {
        let candidates = host_cc_candidates();
        let compiler = first_available(&candidates, env_compiler_for(spec.triple))?;
        return Ok(Toolchain {
            compiler,
            prefix_args: Vec::new(),
            compile_flags: vec!["-pthread".to_string()],
            link_args: vec!["-lm".to_string()],
            description: format!("native Android/Termux compiler for {}", spec.triple),
        });
    }
    let ndk = find_android_ndk().map_err(|e| {
        format!(
            "cannot build for {}: {} (cross-compiling Android requires the NDK; native Termux builds do not)",
            spec.triple, e
        )
    })?;
    let api = env::var("ANDROID_API_LEVEL")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|v| (21..=99).contains(v))
        .unwrap_or(24);
    let prebuilt = ndk
        .join("toolchains")
        .join("llvm")
        .join("prebuilt")
        .join(ndk_host_tag());
    let bin = prebuilt.join("bin");
    let ar_prefix = match spec.arch {
        "aarch64" => "aarch64-linux-android",
        "x86_64" => "x86_64-linux-android",
        other => {
            return Err(format!(
                "unsupported Android architecture `{}` for {}",
                other, spec.triple
            ))
        }
    };
    let explicit = env_compiler_for(spec.triple);
    let compiler = if explicit.is_some() {
        first_available(&[], explicit)?
    } else {
        let versioned = bin.join(format!("{}{}-clang", ar_prefix, api));
        if versioned.is_file() {
            versioned.to_string_lossy().to_string()
        } else {
            let plain = bin.join("clang");
            if plain.is_file() {
                plain.to_string_lossy().to_string()
            } else {
                return Err(format!(
                    "cannot build for {}: Android NDK clang not found at `{}` (checked `{}` and `{}`); set ANDROID_NDK_HOME to a valid NDK and optionally ANDROID_API_LEVEL",
                    spec.triple,
                    versioned.display(),
                    versioned.display(),
                    plain.display()
                ));
            }
        }
    };
    let sysroot = prebuilt.join("sysroot");
    let mut compile_flags = vec!["-pthread".to_string()];
    let mut prefix_args = Vec::new();
    if compiler.ends_with("/clang") {
        prefix_args.push(format!("--target={}{}", ar_prefix, api));
    }
    if sysroot.is_dir() {
        prefix_args.push(format!("--sysroot={}", sysroot.display()));
    }
    compile_flags.push(format!("-D__ANDROID_API__={}", api));
    compile_flags.push("-DRAM_GUI_ANDROID_NATIVE=1".to_string());
    Ok(Toolchain {
        compiler,
        prefix_args,
        compile_flags,
        link_args: vec!["-landroid".to_string(), "-lm".to_string()],
        description: format!("Android NDK (API {}) for {}", api, spec.triple),
    })
}

fn discover_ios(spec: TargetSpec) -> Result<Toolchain, String> {
    let explicit = env_compiler_for(spec.triple);
    let sdk_kind = if spec.family == TargetFamily::Ios {
        "iphoneos"
    } else {
        "iphonesimulator"
    };
    let override_sdk = env::var("IOS_SDK").ok().filter(|v| !v.trim().is_empty());
    let compiler = if let Some((cc, _)) = explicit.clone() {
        first_available(&[], Some((cc, format!("CC_{}", spec.triple))))?
    } else if let Ok(cc) = env::var("IOS_CC") {
        let cc = cc.trim().to_string();
        if !cc.is_empty() {
            cc
        } else {
            return Err(format!(
                "cannot build for {}: IOS_CC is empty; set IOS_CC or build on macOS with Xcode Command Line Tools",
                spec.triple
            ));
        }
    } else {
        let xcrun = Command::new("xcrun")
            .args(["--sdk", sdk_kind, "--find", "clang"])
            .output()
            .map_err(|e| {
                format!(
                    "cannot build for {}: iOS builds require macOS with Xcode Command Line Tools (`xcrun` unavailable: {}); set IOS_CC and IOS_SDK to override",
                    spec.triple, e
                )
            })?;
        if !xcrun.status.success() {
            return Err(format!(
                "cannot build for {}: `xcrun --sdk {} --find clang` failed (install Xcode or select it with xcode-select; set IOS_CC/IOS_SDK to override)",
                spec.triple,
                sdk_kind
            ));
        }
        String::from_utf8_lossy(&xcrun.stdout).trim().to_string()
    };
    let sdk = if let Some(path) = override_sdk {
        PathBuf::from(path.trim())
    } else {
        let out = Command::new("xcrun")
            .args(["--sdk", sdk_kind, "--show-sdk-path"])
            .output()
            .map_err(|e| {
                format!(
                    "cannot build for {}: failed to query the {} SDK with xcrun: {}; set IOS_SDK to the SDK path",
                    spec.triple, sdk_kind, e
                )
            })?;
        if !out.status.success() {
            return Err(format!(
                "cannot build for {}: `xcrun --sdk {} --show-sdk-path` failed; install the iOS SDK in Xcode or set IOS_SDK",
                spec.triple, sdk_kind
            ));
        }
        PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
    };
    if !sdk.is_dir() {
        return Err(format!(
            "cannot build for {}: iOS SDK directory `{}` does not exist (set IOS_SDK or install Xcode)",
            spec.triple,
            sdk.display()
        ));
    }
    let min_flag = if spec.family == TargetFamily::Ios {
        "-miphoneos-version-min=13.0"
    } else {
        "-mios-simulator-version-min=13.0"
    };
    Ok(Toolchain {
        compiler,
        prefix_args: vec![
            "-arch".to_string(),
            spec.arch.to_string(),
            "-isysroot".to_string(),
            sdk.to_string_lossy().to_string(),
            min_flag.to_string(),
        ],
        compile_flags: vec![
            "-pthread".to_string(),
            "-DRAM_GUI_IOS_UIKIT=1".to_string(),
            "-fobjc-arc".to_string(),
            "-x".to_string(),
            "objective-c".to_string(),
        ],
        link_args: vec![
            "-framework".to_string(),
            "UIKit".to_string(),
            "-framework".to_string(),
            "CoreGraphics".to_string(),
            "-framework".to_string(),
            "Foundation".to_string(),
            "-lm".to_string(),
        ],
        description: format!(
            "Xcode {} SDK ({}) for {}",
            sdk_kind,
            sdk.display(),
            spec.triple
        ),
    })
}

fn discover_windows(spec: TargetSpec) -> Result<Toolchain, String> {
    let explicit = env_compiler_for(spec.triple);
    let candidates = if spec.is_host() {
        host_cc_candidates()
    } else if let Ok(cc) = env::var("TARGET_CC") {
        let cc = cc.trim().to_string();
        if cc.is_empty() {
            vec![
                "x86_64-w64-mingw32-gcc".to_string(),
                "x86_64-w64-mingw32-clang".to_string(),
            ]
        } else {
            vec![cc]
        }
    } else {
        vec![
            "x86_64-w64-mingw32-gcc".to_string(),
            "x86_64-w64-mingw32-clang".to_string(),
        ]
    };
    let compiler = first_available(&candidates, explicit).map_err(|e| {
        format!(
            "cannot build for {}: {}; install MinGW-w64 (x86_64-w64-mingw32-gcc) or set CC_{} to a MinGW compiler",
            spec.triple,
            e,
            "X86_64_PC_WINDOWS_GNU"
        )
    })?;
    Ok(Toolchain {
        compiler,
        prefix_args: Vec::new(),
        compile_flags: Vec::new(),
        link_args: vec![
            "-static".to_string(),
            "-lbcrypt".to_string(),
            "-luser32".to_string(),
            "-lgdi32".to_string(),
            "-lm".to_string(),
        ],
        description: format!("MinGW-w64 Windows toolchain for {}", spec.triple),
    })
}

fn discover_linux_or_macos(spec: TargetSpec) -> Result<Toolchain, String> {
    let explicit = env_compiler_for(spec.triple);
    let host_arch = format!("{}-{}", env::consts::ARCH, env::consts::OS);
    let native_arch = (spec.family == TargetFamily::Linux
        && env::consts::OS == "linux"
        && env::consts::ARCH == spec.arch)
        || (spec.family == TargetFamily::Macos
            && env::consts::OS == "macos"
            && env::consts::ARCH == spec.arch);
    let candidates = if native_arch {
        host_cc_candidates()
    } else if spec.family == TargetFamily::Linux {
        let prefix = format!("{}-linux-gnu-", spec.arch);
        vec![format!("{}gcc", prefix), format!("{}clang", prefix)]
    } else {
        host_cc_candidates()
    };
    let compiler = first_available(&candidates, explicit).map_err(|e| {
        format!(
            "cannot build for {} on host {}: {}; install a cross toolchain (for example aarch64-linux-gnu-gcc) or set CC_{}",
            spec.triple,
            host_arch,
            e,
            spec.triple
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
                .collect::<String>()
        )
    })?;
    let mut prefix_args = Vec::new();
    if spec.family == TargetFamily::Macos && !native_arch && compiler.ends_with("clang") {
        prefix_args.push(format!("--target={}", spec.triple));
        prefix_args.push("-arch".to_string());
        prefix_args.push(spec.arch.to_string());
    }
    let mut link_args = vec!["-lm".to_string()];
    if spec.family == TargetFamily::Linux {
        link_args.push("-ldl".to_string());
    }
    Ok(Toolchain {
        compiler,
        prefix_args,
        compile_flags: vec!["-pthread".to_string()],
        link_args,
        description: format!("{} compiler for {}", spec.family.label(), spec.triple),
    })
}

pub fn discover_toolchain(spec: TargetSpec) -> Result<Toolchain, String> {
    match spec.family {
        TargetFamily::Android => discover_android(spec),
        TargetFamily::Ios | TargetFamily::IosSimulator => discover_ios(spec),
        TargetFamily::Windows => discover_windows(spec),
        TargetFamily::Linux | TargetFamily::Macos => discover_linux_or_macos(spec),
    }
}

/// Compiler/linker profile for an Android shared library packaged as a
/// NativeActivity app. Normal `ram build` targets still produce standalone
/// executables; packaging adds PIC/shared flags and the NativeActivity hooks.
pub fn package_toolchain(spec: TargetSpec) -> Result<Toolchain, String> {
    let mut tc = discover_toolchain(spec)?;
    if spec.family == TargetFamily::Android {
        let add = |flags: &mut Vec<String>, flag: &str| {
            if !flags.iter().any(|f| f == flag) {
                flags.push(flag.to_string());
            }
        };
        add(&mut tc.compile_flags, "-fPIC");
        if !tc
            .compile_flags
            .iter()
            .any(|f| f.contains("RAM_GUI_ANDROID_NATIVE"))
        {
            tc.compile_flags
                .push("-DRAM_GUI_ANDROID_NATIVE=1".to_string());
        }
        add(&mut tc.link_args, "-shared");
        add(&mut tc.link_args, "-landroid");
        add(&mut tc.link_args, "-llog");
    }
    Ok(tc)
}

/// Compile generated C plus packaging glue into a shared library.
pub fn compile_shared_library(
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
    let toolchain = package_toolchain(target)
        .map_err(|e| format!("{}; generated C kept at `{}`", e, c_path.display()))?;
    let mut cmd = toolchain.command(opt, c_path, out_path, links);
    let rendered = format!("{:?}", cmd);
    let status = cmd
        .status()
        .map_err(|e| format!("failed to run `{}`: {}", toolchain.compiler, e))?;
    if !status.success() {
        return Err(format!(
            "C compiler/linker for packaged target `{}` failed ({}); command: {}; generated C kept at `{}` (check toolchain/SDK discovery, `[build] link_libs`, `link_search` and `link_objects` for FFI libraries)",
            target.triple,
            toolchain.description,
            rendered,
            c_path.display()
        ));
    }
    Ok(())
}

pub fn target_status_line(spec: TargetSpec) -> String {
    let host = if spec.is_host() { " (host)" } else { "" };
    format!(
        "{:<28} {:<14} {:<8} {}{}",
        spec.triple,
        spec.family.label(),
        spec.runtime.marker(),
        spec.description,
        host
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_resolves_expected_profiles_and_aliases() {
        for triple in [
            "x86_64-unknown-linux-gnu",
            "x86_64-pc-windows-gnu",
            "aarch64-linux-android",
            "aarch64-apple-ios",
            "aarch64-apple-ios-sim",
        ] {
            let selected = select_target(Some(triple)).unwrap();
            assert_eq!(selected.spec.triple, triple);
            assert!(selected.explicit);
        }
        let win = select_target(Some("x86_64-pc-windows-gnu")).unwrap().spec;
        assert_eq!(win.exe_suffix, ".exe");
        assert_eq!(win.runtime, RuntimePlatform::Windows);
        let android = select_target(Some("aarch64-linux-android")).unwrap().spec;
        assert_eq!(android.runtime, RuntimePlatform::Posix);
        assert!(select_target(Some("not-a-target")).is_err());
        let host = select_target(None).unwrap();
        assert!(!host.explicit);
        if host_triple() != "host" {
            assert!(select_target(Some("host")).unwrap().spec.is_host());
        }
    }

    #[test]
    fn runtime_platform_markers_are_stable() {
        assert_eq!(RuntimePlatform::Posix.marker(), "posix");
        assert_eq!(RuntimePlatform::Windows.marker(), "windows");
    }

    #[test]
    fn windows_verbatim_paths_are_simplified_for_c_tools() {
        assert_eq!(
            compiler_path(Path::new(r"\\?\C:\work\app.c")),
            PathBuf::from(r"C:\work\app.c")
        );
        assert_eq!(
            compiler_path(Path::new(r"\\?\UNC\server\share\app.c")),
            PathBuf::from(r"\\server\share\app.c")
        );
        assert_eq!(
            compiler_path(Path::new("relative/app.c")),
            PathBuf::from("relative/app.c")
        );
    }

    #[test]
    fn build_cache_keys_include_the_target_triple() {
        let links = LinkOptions::default();
        let linux = crate::project::build_cache_key(
            "bin",
            "x86_64-unknown-linux-gnu",
            "O3",
            "int main(void){return 0;}",
            &links,
        );
        let windows = crate::project::build_cache_key(
            "bin",
            "x86_64-pc-windows-gnu",
            "O3",
            "int main(void){return 0;}",
            &links,
        );
        assert_ne!(linux, windows);
        let linux_again = crate::project::build_cache_key(
            "bin",
            "x86_64-unknown-linux-gnu",
            "O3",
            "int main(void){return 0;}",
            &links,
        );
        assert_eq!(linux, linux_again);
    }
}
