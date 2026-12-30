//! Platform app packaging for RAM projects.
//!
//! `ram package` (and `ram build --package`) turns a project into a platform
//! bundle using only RAM's own code and normal OS/SDK command-line tools:
//! Linux desktop bundle + zip, Windows executable bundle + zip, Android APK
//! (aapt2/zipalign/apksigner + NativeActivity glue) and unsigned iOS `.app`
//! bundles. No third-party Rust crates or UI runtimes are used.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::project::{LinkOptions, Project};
use crate::target::{self, TargetFamily, TargetSpec};

const ANDROID_ACTIVITY_GLUE: &str = include_str!("codegen/c_runtime/android_activity.inc");
const ANDROID_MIN_SDK: &str = "24";
const ANDROID_TARGET_SDK: &str = "35";

#[derive(Clone, Debug)]
pub struct PackageOptions {
    pub target: TargetSpec,
    pub release: bool,
    pub dry_run: bool,
    pub keep_c: bool,
    pub extra_links: LinkOptions,
}

#[derive(Clone, Debug)]
pub struct PackageReport {
    pub target: String,
    pub stage_dir: PathBuf,
    pub artifacts: Vec<PathBuf>,
    pub notes: Vec<String>,
    pub dry_run: bool,
}

struct Resources {
    icon: Option<(PathBuf, String)>,
    assets: BTreeMap<String, PathBuf>,
}

fn normalize_rel(raw: &str, what: &str) -> Result<String, String> {
    let replaced = raw.replace('\\', "/");
    if replaced.is_empty() || replaced.starts_with('/') || replaced.as_bytes().get(1) == Some(&b':')
    {
        return Err(format!(
            "[app] {what} path `{raw}` must be relative to the project root"
        ));
    }
    let mut parts = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(format!("[app] {what} path `{raw}` must not contain `..`"));
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err(format!("[app] {what} path `{raw}` is empty"));
    }
    Ok(parts.join("/"))
}

fn canonical_resource(proj: &Project, rel: &str, what: &str) -> Result<PathBuf, String> {
    let root = proj.root.canonicalize().map_err(|e| {
        format!(
            "cannot resolve project root `{}`: {}",
            proj.root.display(),
            e
        )
    })?;
    let source = proj.root.join(rel);
    let canon = source.canonicalize().map_err(|e| {
        format!(
            "cannot read [app] {what} `{rel}` ({}): {}",
            source.display(),
            e
        )
    })?;
    if !canon.starts_with(&root) {
        return Err(format!(
            "[app] {what} path `{rel}` resolves outside the project root"
        ));
    }
    Ok(canon)
}

fn collect_tree(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read directory `{}`: {}", dir.display(), e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for path in entries {
        let meta = fs::metadata(&path)
            .map_err(|e| format!("cannot inspect `{}`: {}", path.display(), e))?;
        if meta.is_dir() {
            collect_tree(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|_| format!("cannot relativize `{}`", path.display()))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Ok(())
}

fn collect_resources(proj: &Project) -> Result<Resources, String> {
    let icon = match &proj.app.icon {
        Some(raw) => {
            let rel = normalize_rel(raw, "icon")?;
            let canon = canonical_resource(proj, &rel, "icon")?;
            if !canon.is_file() {
                return Err(format!("[app] icon `{raw}` is not a regular file"));
            }
            let ext = canon
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            Some((canon, ext))
        }
        None => None,
    };
    let mut assets = BTreeMap::new();
    for raw in &proj.app.assets {
        let rel = normalize_rel(raw, "asset")?;
        let canon = canonical_resource(proj, &rel, "asset")?;
        let base = rel.strip_prefix("assets/").unwrap_or(&rel).to_string();
        if canon.is_dir() {
            let mut files = Vec::new();
            collect_tree(&canon, &canon, &mut files)?;
            for (sub, path) in files {
                let dest = if base.is_empty() {
                    sub
                } else {
                    format!("{base}/{sub}")
                };
                if let Some(prev) = assets.insert(dest.clone(), path.clone()) {
                    return Err(format!(
                        "[app] assets collide at `assets/{dest}` (`{}` and `{}`)",
                        prev.display(),
                        path.display()
                    ));
                }
            }
        } else if canon.is_file() {
            if let Some(prev) = assets.insert(base.clone(), canon.clone()) {
                return Err(format!(
                    "[app] assets collide at `assets/{base}` (`{}` and `{}`)",
                    prev.display(),
                    canon.display()
                ));
            }
        } else {
            return Err(format!(
                "[app] asset `{raw}` is not a regular file or directory"
            ));
        }
    }
    Ok(Resources { icon, assets })
}

fn ensure_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
        }
    }
    Ok(())
}

fn reset_dir(path: &Path) -> Result<(), String> {
    if path.exists() {
        if path.is_dir() {
            fs::remove_dir_all(path)
                .map_err(|e| format!("cannot remove `{}`: {}", path.display(), e))?;
        } else {
            fs::remove_file(path)
                .map_err(|e| format!("cannot remove `{}`: {}", path.display(), e))?;
        }
    }
    fs::create_dir_all(path).map_err(|e| format!("cannot create `{}`: {}", path.display(), e))
}

fn copy_file(source: &Path, dest: &Path) -> Result<(), String> {
    ensure_parent(dest)?;
    fs::copy(source, dest).map_err(|e| {
        format!(
            "cannot copy `{}` to `{}`: {}",
            source.display(),
            dest.display(),
            e
        )
    })?;
    Ok(())
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    ensure_parent(path)?;
    fs::write(path, text).map_err(|e| format!("cannot write `{}`: {}", path.display(), e))
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn safe_component(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "app".to_string()
    } else {
        out
    }
}

fn bundle_stem(proj: &Project, spec: TargetSpec) -> String {
    format!(
        "{}-{}-{}-{}",
        safe_component(&proj.name),
        safe_component(&proj.version),
        spec.family.label(),
        spec.arch
    )
}

fn stage_path(proj: &Project, spec: TargetSpec) -> PathBuf {
    let stem = bundle_stem(proj, spec);
    let name = match spec.family {
        TargetFamily::Ios | TargetFamily::IosSimulator => format!("{stem}.app"),
        _ => stem,
    };
    proj.root.join("target").join(spec.triple).join(name)
}

fn json_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn xml_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn plist_string(text: &str) -> String {
    format!("<string>{}</string>", xml_escape(text))
}

fn desktop_escape(text: &str) -> String {
    text.replace('\r', " ").replace('\n', " ")
}

fn app_metadata_json(
    proj: &Project,
    opts: &PackageOptions,
    executable: Option<&str>,
    icon: Option<&str>,
    assets: &[String],
) -> String {
    let id = proj.app.id_or(&proj.name);
    let display = proj.app.display_name_or(&proj.name);
    let json_opt = |value: Option<&str>| match value {
        Some(v) => format!("\"{}\"", json_escape(v)),
        None => "null".to_string(),
    };
    let asset_json = assets
        .iter()
        .map(|a| format!("\"{}\"", json_escape(a)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{{\n  \"package\": \"{}\",\n  \"version\": \"{}\",\n  \"id\": \"{}\",\n  \"display_name\": \"{}\",\n  \"target\": \"{}\",\n  \"family\": \"{}\",\n  \"arch\": \"{}\",\n  \"release\": {},\n  \"executable\": {},\n  \"icon\": {},\n  \"assets\": [{}]\n}}\n",
        json_escape(&proj.name),
        json_escape(&proj.version),
        json_escape(&id),
        json_escape(display),
        json_escape(opts.target.triple),
        json_escape(opts.target.family.label()),
        json_escape(opts.target.arch),
        opts.release,
        json_opt(executable),
        json_opt(icon),
        asset_json
    )
}

fn copy_assets(stage: &Path, resources: &Resources) -> Result<Vec<String>, String> {
    let mut listed = Vec::new();
    for (rel, source) in &resources.assets {
        let dest = stage.join("assets").join(rel);
        copy_file(source, &dest)?;
        listed.push(format!("assets/{rel}"));
    }
    Ok(listed)
}

fn write_metadata(
    stage: &Path,
    proj: &Project,
    opts: &PackageOptions,
    executable: Option<&str>,
    icon: Option<&str>,
    assets: &[String],
) -> Result<String, String> {
    let text = app_metadata_json(proj, opts, executable, icon, assets);
    write_text(&stage.join("ram-app.json"), &text)?;
    Ok(text)
}

// ---- Minimal deterministic store-only ZIP writer (no external crates) ----

struct ZipItem {
    name: String,
    data: Vec<u8>,
    mode: u32,
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

fn push_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn write_zip_items(path: &Path, items: &[ZipItem]) -> Result<(), String> {
    ensure_parent(path)?;
    let mut local = Vec::new();
    let mut central = Vec::new();
    let mut count: u16 = 0;
    for item in items {
        let name = item.name.replace('\\', "/");
        if name.is_empty() {
            continue;
        }
        if name.len() > u16::MAX as usize {
            return Err(format!("ZIP entry name too long: `{name}`"));
        }
        if item.data.len() > u32::MAX as usize {
            return Err(format!("ZIP entry too large: `{name}`"));
        }
        let offset = local.len();
        if offset > u32::MAX as usize {
            return Err("ZIP output exceeds 4 GiB".to_string());
        }
        let crc = crc32(&item.data);
        let size = item.data.len() as u32;
        let date = 0x0021u16; // 1980-01-01, deterministic
        let time = 0u16;
        let flags = 0x0800u16; // UTF-8 names
        push_u32(&mut local, 0x0403_4b50);
        push_u16(&mut local, 20);
        push_u16(&mut local, flags);
        push_u16(&mut local, 0); // stored
        push_u16(&mut local, time);
        push_u16(&mut local, date);
        push_u32(&mut local, crc);
        push_u32(&mut local, size);
        push_u32(&mut local, size);
        push_u16(&mut local, name.len() as u16);
        push_u16(&mut local, 0);
        local.extend_from_slice(name.as_bytes());
        local.extend_from_slice(&item.data);

        push_u32(&mut central, 0x0201_4b50);
        push_u16(&mut central, (3 << 8) | 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, flags);
        push_u16(&mut central, 0);
        push_u16(&mut central, time);
        push_u16(&mut central, date);
        push_u32(&mut central, crc);
        push_u32(&mut central, size);
        push_u32(&mut central, size);
        push_u16(&mut central, name.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, (item.mode & 0xffff) << 16);
        push_u32(&mut central, offset as u32);
        central.extend_from_slice(name.as_bytes());
        count = count
            .checked_add(1)
            .ok_or_else(|| "ZIP has too many entries".to_string())?;
    }
    let cd_offset = local.len();
    if cd_offset > u32::MAX as usize || central.len() > u32::MAX as usize {
        return Err("ZIP output exceeds 4 GiB".to_string());
    }
    local.extend_from_slice(&central);
    push_u32(&mut local, 0x0605_4b50);
    push_u16(&mut local, 0);
    push_u16(&mut local, 0);
    push_u16(&mut local, count);
    push_u16(&mut local, count);
    push_u32(&mut local, central.len() as u32);
    push_u32(&mut local, cd_offset as u32);
    push_u16(&mut local, 0);
    fs::write(path, local).map_err(|e| format!("cannot write `{}`: {}", path.display(), e))
}

fn file_mode(path: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            return meta.permissions().mode() & 0o777;
        }
    }
    let _ = path;
    if path.extension().and_then(|s| s.to_str()) == Some("so")
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|n| n.ends_with(".exe"))
            .unwrap_or(false)
    {
        0o755
    } else {
        0o644
    }
}

fn collect_zip_dir(root: &Path, prefix: &str, items: &mut Vec<ZipItem>) -> Result<(), String> {
    fn walk(base: &Path, dir: &Path, prefix: &str, items: &mut Vec<ZipItem>) -> Result<(), String> {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .map_err(|e| format!("cannot read directory `{}`: {}", dir.display(), e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for path in entries {
            let meta = fs::metadata(&path)
                .map_err(|e| format!("cannot inspect `{}`: {}", path.display(), e))?;
            if meta.is_dir() {
                walk(base, &path, prefix, items)?;
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .map_err(|_| format!("cannot relativize `{}`", path.display()))?
                    .to_string_lossy()
                    .replace('\\', "/");
                let name = if prefix.is_empty() {
                    rel
                } else if prefix.ends_with('/') {
                    format!("{prefix}{rel}")
                } else {
                    format!("{prefix}/{rel}")
                };
                let data = fs::read(&path)
                    .map_err(|e| format!("cannot read `{}`: {}", path.display(), e))?;
                items.push(ZipItem {
                    name,
                    data,
                    mode: file_mode(&path),
                });
            }
        }
        Ok(())
    }
    walk(root, root, prefix, items)
}

fn zip_stage(stage: &Path, archive: &Path, prefix: &str) -> Result<(), String> {
    let mut items = Vec::new();
    collect_zip_dir(stage, prefix, &mut items)?;
    write_zip_items(archive, &items)
}

// ---- Platform bundles ----

fn build_native(
    build_proj: &Project,
    target: TargetSpec,
    binary_path: &Path,
    opts: &PackageOptions,
    links: &LinkOptions,
) -> Result<(), String> {
    let selected = target::SelectedTarget {
        spec: target,
        explicit: true,
    };
    crate::build_project(
        build_proj,
        Some(binary_path.to_path_buf()),
        opts.keep_c,
        links,
        &selected,
    )
}

fn package_linux(
    proj: &Project,
    build_proj: &Project,
    resources: &Resources,
    links: &LinkOptions,
    opts: &PackageOptions,
) -> Result<PackageReport, String> {
    let spec = opts.target;
    let stage = stage_path(proj, spec);
    reset_dir(&stage)?;
    let assets = copy_assets(&stage, resources)?;
    let id = proj.app.id_or(&proj.name);
    let display = proj.app.display_name_or(&proj.name);
    let ext = resources
        .icon
        .as_ref()
        .map(|(_, e)| e.clone())
        .unwrap_or_default();
    let icon_rel = resources
        .icon
        .as_ref()
        .map(|_| format!("share/icons/{}{}", proj.name, ext));
    if let (Some((source, _)), Some(rel)) = (&resources.icon, &icon_rel) {
        copy_file(source, &stage.join(rel))?;
    }
    let executable_rel = format!("bin/{}", proj.name);
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName={}\nComment={} (RAM application)\nExec={}\nIcon={}\nTerminal=false\nCategories=Utility;\nX-RAM-AppId={}\nX-RAM-Binary={}\n",
        desktop_escape(display),
        desktop_escape(display),
        proj.name,
        proj.name,
        id,
        executable_rel
    );
    write_text(
        &stage
            .join("share/applications")
            .join(format!("{}.desktop", proj.name)),
        &desktop,
    )?;
    write_metadata(
        &stage,
        proj,
        opts,
        Some(&executable_rel),
        icon_rel.as_deref(),
        &assets,
    )?;
    let archive = proj
        .root
        .join("target")
        .join(spec.triple)
        .join(format!("{}.zip", bundle_stem(proj, spec)));
    if opts.dry_run {
        return Ok(PackageReport {
            target: spec.triple.to_string(),
            stage_dir: stage,
            artifacts: Vec::new(),
            notes: vec![
                "dry-run: skipped compiling the Linux executable and writing the zip archive"
                    .to_string(),
            ],
            dry_run: true,
        });
    }
    let binary = stage.join(&executable_rel);
    build_native(build_proj, spec, &binary, opts, links)?;
    make_executable(&binary);
    let prefix = stage
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| bundle_stem(proj, spec));
    zip_stage(&stage, &archive, &prefix)?;
    Ok(PackageReport {
        target: spec.triple.to_string(),
        stage_dir: stage,
        artifacts: vec![archive],
        notes: vec![
            "Linux bundle contains the executable, desktop entry, icon and assets".to_string(),
        ],
        dry_run: false,
    })
}

fn windows_version(version: &str) -> String {
    let nums: Vec<u32> = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    format!(
        "{}.{}.{}.0",
        nums.first().copied().unwrap_or(0),
        nums.get(1).copied().unwrap_or(0),
        nums.get(2).copied().unwrap_or(0)
    )
}

fn package_windows(
    proj: &Project,
    build_proj: &Project,
    resources: &Resources,
    links: &LinkOptions,
    opts: &PackageOptions,
) -> Result<PackageReport, String> {
    let spec = opts.target;
    let stage = stage_path(proj, spec);
    reset_dir(&stage)?;
    let assets = copy_assets(&stage, resources)?;
    let id = proj.app.id_or(&proj.name);
    let display = proj.app.display_name_or(&proj.name);
    let ext = resources
        .icon
        .as_ref()
        .map(|(_, e)| e.clone())
        .unwrap_or_default();
    let icon_rel = resources
        .icon
        .as_ref()
        .map(|_| format!("icons/{}{}", proj.name, ext));
    if let (Some((source, _)), Some(rel)) = (&resources.icon, &icon_rel) {
        copy_file(source, &stage.join(rel))?;
    }
    let executable_rel = format!("{}.exe", proj.name);
    let manifest = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\">\n  <assemblyIdentity type=\"win32\" name=\"{}\" version=\"{}\" processorArchitecture=\"amd64\"/>\n  <description>{}</description>\n  <trustInfo xmlns=\"urn:schemas-microsoft-com:asm.v3\">\n    <security><requestedPrivileges><requestedExecutionLevel level=\"asInvoker\" uiAccess=\"false\"/></requestedPrivileges></security>\n  </trustInfo>\n  <compatibility xmlns=\"urn:schemas-microsoft-com:compatibility.v1\">\n    <application><supportedOS Id=\"{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}\"/></application>\n  </compatibility>\n</assembly>\n",
        xml_escape(&id),
        xml_escape(&windows_version(&proj.version)),
        xml_escape(display)
    );
    write_text(&stage.join(format!("{}.manifest", proj.name)), &manifest)?;
    write_metadata(
        &stage,
        proj,
        opts,
        Some(&executable_rel),
        icon_rel.as_deref(),
        &assets,
    )?;
    let archive = proj
        .root
        .join("target")
        .join(spec.triple)
        .join(format!("{}.zip", bundle_stem(proj, spec)));
    if opts.dry_run {
        return Ok(PackageReport {
            target: spec.triple.to_string(),
            stage_dir: stage,
            artifacts: Vec::new(),
            notes: vec![
                "dry-run: skipped compiling the Windows executable and writing the zip archive"
                    .to_string(),
            ],
            dry_run: true,
        });
    }
    let binary = stage.join(&executable_rel);
    build_native(build_proj, spec, &binary, opts, links)?;
    let prefix = stage
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| bundle_stem(proj, spec));
    zip_stage(&stage, &archive, &prefix)?;
    Ok(PackageReport {
        target: spec.triple.to_string(),
        stage_dir: stage,
        artifacts: vec![archive],
        notes: vec!["Windows bundle contains the .exe, application manifest, icon/assets metadata and zip archive".to_string()],
        dry_run: false,
    })
}

fn plist_text(proj: &Project, opts: &PackageOptions, icon_name: Option<&str>) -> String {
    let id = proj.app.id_or(&proj.name);
    let display = proj.app.display_name_or(&proj.name);
    let simulator = opts.target.family == TargetFamily::IosSimulator;
    let platform = if simulator {
        "iPhoneSimulator"
    } else {
        "iPhoneOS"
    };
    let icon_entry = match icon_name {
        Some(name) => format!("  <key>CFBundleIconFile</key>\n  {}\n", plist_string(name)),
        None => String::new(),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>CFBundleDevelopmentRegion</key>\n  <string>en</string>\n  <key>CFBundleDisplayName</key>\n  {}\n  <key>CFBundleExecutable</key>\n  {}\n  <key>CFBundleIdentifier</key>\n  {}\n  <key>CFBundleInfoDictionaryVersion</key>\n  <string>6.0</string>\n  <key>CFBundleName</key>\n  {}\n  <key>CFBundlePackageType</key>\n  <string>APPL</string>\n  <key>CFBundleShortVersionString</key>\n  {}\n  <key>CFBundleSupportedPlatforms</key>\n  <array><string>{}</string></array>\n  <key>CFBundleVersion</key>\n  {}\n  <key>LSRequiresIPhoneOS</key>\n  <true/>\n  <key>MinimumOSVersion</key>\n  <string>13.0</string>\n  <key>UIDeviceFamily</key>\n  <array><integer>1</integer><integer>2</integer></array>\n  <key>UISupportedInterfaceOrientations</key>\n  <array><string>UIInterfaceOrientationPortrait</string><string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string></array>\n  <key>UIRequiresFullScreen</key>\n  <true/>\n{}  <key>DTPlatformName</key>\n  <string>{}</string>\n</dict>\n</plist>\n",
        plist_string(display),
        plist_string(&proj.name),
        plist_string(&id),
        plist_string(display),
        plist_string(&proj.version),
        platform,
        plist_string(&proj.version),
        icon_entry,
        if simulator { "iphonesimulator" } else { "iphoneos" }
    )
}

fn package_ios(
    proj: &Project,
    build_proj: &Project,
    resources: &Resources,
    links: &LinkOptions,
    opts: &PackageOptions,
) -> Result<PackageReport, String> {
    let spec = opts.target;
    let stage = stage_path(proj, spec);
    reset_dir(&stage)?;
    let assets = copy_assets(&stage, resources)?;
    let ext = resources
        .icon
        .as_ref()
        .map(|(_, e)| e.clone())
        .unwrap_or_default();
    let icon_name = resources.icon.as_ref().map(|_| format!("AppIcon{ext}"));
    let icon_rel = icon_name.clone();
    if let (Some((source, _)), Some(name)) = (&resources.icon, &icon_name) {
        copy_file(source, &stage.join(name))?;
    }
    write_text(
        &stage.join("Info.plist"),
        &plist_text(proj, opts, icon_name.as_deref()),
    )?;
    write_metadata(
        &stage,
        proj,
        opts,
        Some(&proj.name),
        icon_rel.as_deref(),
        &assets,
    )?;
    if opts.dry_run {
        return Ok(PackageReport {
            target: spec.triple.to_string(),
            stage_dir: stage,
            artifacts: Vec::new(),
            notes: vec![
                "dry-run: skipped compiling the iOS executable and leaving an unsigned .app bundle"
                    .to_string(),
            ],
            dry_run: true,
        });
    }
    let binary = stage.join(&proj.name);
    build_native(build_proj, spec, &binary, opts, links)?;
    make_executable(&binary);
    Ok(PackageReport {
        target: spec.triple.to_string(),
        stage_dir: stage.clone(),
        artifacts: vec![stage],
        notes: vec!["unsigned iOS .app bundle; signed IPA export requires macOS, Xcode and an app signing identity/provisioning profile".to_string()],
        dry_run: false,
    })
}

fn android_lib_name(proj: &Project) -> String {
    let mut out = String::from("ram_");
    for ch in proj.name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

fn android_abi(arch: &str) -> &'static str {
    match arch {
        "aarch64" => "arm64-v8a",
        "x86_64" => "x86_64",
        _ => "arm64-v8a",
    }
}

fn android_version_code(version: &str) -> u32 {
    let mut nums = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok());
    let major = nums.next().unwrap_or(0);
    let minor = nums.next().unwrap_or(0).min(99);
    let patch = nums.next().unwrap_or(0).min(99);
    major
        .saturating_mul(10_000)
        .saturating_add(minor.saturating_mul(100))
        .saturating_add(patch)
        .max(1)
}

fn android_package_id(proj: &Project) -> String {
    let raw = proj.app.id_or(&proj.name);
    let mut segments = Vec::new();
    for part in raw.split('.') {
        let mut segment = String::new();
        for ch in part.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                segment.push(ch);
            } else {
                segment.push('_');
            }
        }
        if segment.is_empty() {
            segment.push_str("app");
        }
        if !segment.as_bytes()[0].is_ascii_alphabetic() {
            segment.insert(0, 'r');
        }
        segments.push(segment);
    }
    if segments.len() < 2 {
        return format!("org.ram.{}", segments.join("."));
    }
    segments.join(".")
}

fn android_manifest_text(proj: &Project, lib_name: &str, _icon_name: Option<&str>) -> String {
    let id = android_package_id(proj);
    let display = proj.app.display_name_or(&proj.name);
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\"\n    package=\"{}\">\n  <uses-sdk android:minSdkVersion=\"{}\" android:targetSdkVersion=\"{}\"/>\n  <application android:label=\"{}\" android:hasCode=\"false\" android:extractNativeLibs=\"true\">\n    <activity android:name=\"android.app.NativeActivity\"\n        android:exported=\"true\"\n        android:configChanges=\"orientation|screenSize|screenLayout|keyboardHidden\">\n      <meta-data android:name=\"android.app.lib_name\" android:value=\"{}\"/>\n      <intent-filter>\n        <action android:name=\"android.intent.action.MAIN\"/>\n        <category android:name=\"android.intent.category.LAUNCHER\"/>\n      </intent-filter>\n    </activity>\n  </application>\n</manifest>\n",
        xml_escape(&id),
        ANDROID_MIN_SDK,
        ANDROID_TARGET_SDK,
        xml_escape(display),
        xml_escape(lib_name)
    )
}

fn tool_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    #[cfg(windows)]
    {
        let exe = dir.join(format!("{name}.exe"));
        if exe.is_file() {
            return Some(exe);
        }
    }
    None
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        if let Some(found) = tool_in_dir(&dir, name) {
            return Some(found);
        }
    }
    None
}

fn find_android_tool(name: &str, env_key: &str) -> Option<PathBuf> {
    if let Ok(value) = env::var(env_key) {
        let value = value.trim();
        if !value.is_empty() {
            let p = PathBuf::from(value);
            if p.is_file() {
                return Some(p);
            }
            if !value.contains(std::path::MAIN_SEPARATOR) {
                if let Some(found) = tool_in_dir(&p, name).or_else(|| find_in_path(value)) {
                    return Some(found);
                }
            }
        }
    }
    if let Ok(dir) = env::var("ANDROID_BUILD_TOOLS") {
        if let Some(found) = tool_in_dir(Path::new(dir.trim()), name) {
            return Some(found);
        }
    }
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(home) = env::var(key) {
            let build_tools = PathBuf::from(home.trim()).join("build-tools");
            if let Ok(rd) = fs::read_dir(&build_tools) {
                let mut dirs: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort();
                for dir in dirs.into_iter().rev() {
                    if let Some(found) = tool_in_dir(&dir, name) {
                        return Some(found);
                    }
                }
            }
        }
    }
    find_in_path(name)
}

fn find_android_jar() -> Option<PathBuf> {
    if let Ok(value) = env::var("ANDROID_JAR") {
        let p = PathBuf::from(value.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(home) = env::var(key) {
            let platforms = PathBuf::from(home.trim()).join("platforms");
            if let Ok(rd) = fs::read_dir(&platforms) {
                let mut dirs: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort();
                for dir in dirs.into_iter().rev() {
                    let jar = dir.join("android.jar");
                    if jar.is_file() {
                        return Some(jar);
                    }
                }
            }
        }
    }
    None
}

fn run_tool(mut cmd: Command, label: &str) -> Result<(), String> {
    let rendered = format!("{:?}", cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("cannot run {label}: {e}; command: {rendered}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let detail = format!(
            "{}{}",
            stderr.trim(),
            if stdout.trim().is_empty() { "" } else { "\n" }
        );
        let detail = format!("{}{}", detail, stdout.trim());
        let detail = if detail.len() > 4000 {
            format!("{}...", &detail[..4000])
        } else {
            detail
        };
        return Err(format!(
            "{label} failed with status {}; command: {}; output: {}",
            out.status, rendered, detail
        ));
    }
    Ok(())
}

fn package_android(
    proj: &Project,
    build_proj: &Project,
    resources: &Resources,
    links: &LinkOptions,
    opts: &PackageOptions,
) -> Result<PackageReport, String> {
    let spec = opts.target;
    let stage = stage_path(proj, spec);
    reset_dir(&stage)?;
    let assets = copy_assets(&stage, resources)?;
    let ext = resources
        .icon
        .as_ref()
        .map(|(_, e)| e.clone())
        .unwrap_or_default();
    let icon_name = resources.icon.as_ref().map(|_| format!("icon{ext}"));
    if let (Some((source, _)), Some(name)) = (&resources.icon, &icon_name) {
        copy_file(source, &stage.join("assets").join(name))?;
    }
    let lib_name = android_lib_name(proj);
    write_text(
        &stage.join("AndroidManifest.xml"),
        &android_manifest_text(proj, &lib_name, icon_name.as_deref()),
    )?;
    let executable_rel = format!("lib/{}/lib{}.so", android_abi(spec.arch), lib_name);
    let icon_rel = icon_name.as_ref().map(|n| format!("assets/{n}"));
    let metadata = write_metadata(
        &stage,
        proj,
        opts,
        Some(&executable_rel),
        icon_rel.as_deref(),
        &assets,
    )?;
    write_text(&stage.join("assets/ram-app.json"), &metadata)?;
    if opts.dry_run {
        return Ok(PackageReport {
            target: spec.triple.to_string(),
            stage_dir: stage,
            artifacts: Vec::new(),
            notes: vec!["dry-run: wrote AndroidManifest.xml/resources and skipped compiling the NativeActivity .so and APK tools".to_string()],
            dry_run: true,
        });
    }

    let prog = crate::load_project_entry(build_proj)?;
    let c_code = crate::check_program_for(&prog, spec.runtime)?;
    let combined = format!("{c_code}\n{ANDROID_ACTIVITY_GLUE}");
    let lib_path = stage.join(&executable_rel);
    let c_path = stage.join(format!("{}.android.c", safe_component(&proj.name)));
    target::compile_shared_library(&combined, &c_path, &lib_path, &build_proj.opt, links, spec)
        .map_err(|e| {
            format!(
                "{e} (Android packaging stage kept at `{}`)",
                stage.display()
            )
        })?;
    if !opts.keep_c {
        let _ = fs::remove_file(&c_path);
    }

    let aapt2 = find_android_tool("aapt2", "AAPT2").ok_or_else(|| {
        "Android aapt2 not found: install Android SDK build-tools and set ANDROID_HOME/ANDROID_SDK_ROOT, ANDROID_BUILD_TOOLS or AAPT2".to_string()
    })?;
    let android_jar = find_android_jar().ok_or_else(|| {
        "Android platform android.jar not found: install an Android SDK platform and set ANDROID_HOME/ANDROID_SDK_ROOT (or ANDROID_JAR)".to_string()
    })?;
    let zipalign = find_android_tool("zipalign", "ZIPALIGN").ok_or_else(|| {
        "Android zipalign not found: install Android SDK build-tools and set ANDROID_HOME/ANDROID_SDK_ROOT, ANDROID_BUILD_TOOLS or ZIPALIGN".to_string()
    })?;

    let linked = stage.join("linked");
    reset_dir(&linked)?;
    let mut link = Command::new(&aapt2);
    link.arg("link")
        .arg("--output-to-dir")
        .arg("-o")
        .arg(&linked)
        .arg("--manifest")
        .arg(stage.join("AndroidManifest.xml"))
        .arg("-I")
        .arg(&android_jar)
        .arg("--min-sdk-version")
        .arg(ANDROID_MIN_SDK)
        .arg("--target-sdk-version")
        .arg(ANDROID_TARGET_SDK)
        .arg("--version-code")
        .arg(android_version_code(&proj.version).to_string())
        .arg("--version-name")
        .arg(&proj.version);
    run_tool(link, "aapt2 link")?;

    let mut items = Vec::new();
    collect_zip_dir(&linked, "", &mut items)?;
    collect_zip_dir(&stage.join("assets"), "assets", &mut items)?;
    collect_zip_dir(&stage.join("lib"), "lib", &mut items)?;
    items.sort_by(|a, b| a.name.cmp(&b.name));
    let unsigned = stage.join("unsigned.apk");
    write_zip_items(&unsigned, &items)?;
    let aligned = stage.join("aligned.apk");
    let mut align = Command::new(&zipalign);
    align.arg("-f").arg("4").arg(&unsigned).arg(&aligned);
    run_tool(align, "zipalign")?;

    let artifact = proj
        .root
        .join("target")
        .join(spec.triple)
        .join(format!("{}.apk", bundle_stem(proj, spec)));
    ensure_parent(&artifact)?;
    let mut notes = vec![format!(
        "NativeActivity APK contains lib/{}/lib{}.so and generated AndroidManifest.xml",
        android_abi(spec.arch),
        lib_name
    )];
    let keystore = env::var("RAM_ANDROID_KEYSTORE").unwrap_or_default();
    let keystore = keystore.trim();
    if keystore.is_empty() {
        fs::copy(&aligned, &artifact)
            .map_err(|e| format!("cannot write APK artifact `{}`: {}", artifact.display(), e))?;
        notes.push("unsigned APK: set RAM_ANDROID_KEYSTORE, RAM_ANDROID_KEY_ALIAS, RAM_ANDROID_KEYSTORE_PASS and RAM_ANDROID_KEY_PASS (or reuse the store password) to sign with apksigner".to_string());
    } else {
        let apksigner = find_android_tool("apksigner", "APKSIGNER").ok_or_else(|| {
            "RAM_ANDROID_KEYSTORE is set but apksigner was not found: install Android SDK build-tools or set APKSIGNER".to_string()
        })?;
        let alias = env::var("RAM_ANDROID_KEY_ALIAS")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "androiddebugkey".to_string());
        let store_pass = env::var("RAM_ANDROID_KEYSTORE_PASS").map_err(|_| {
            "RAM_ANDROID_KEYSTORE is set but RAM_ANDROID_KEYSTORE_PASS is missing".to_string()
        })?;
        let key_pass = env::var("RAM_ANDROID_KEY_PASS")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| store_pass.clone());
        let mut sign = Command::new(&apksigner);
        sign.arg("sign")
            .arg("--ks")
            .arg(keystore)
            .arg("--ks-key-alias")
            .arg(&alias)
            .arg("--ks-pass")
            .arg(format!("pass:{store_pass}"))
            .arg("--key-pass")
            .arg(format!("pass:{key_pass}"))
            .arg("--out")
            .arg(&artifact)
            .arg(&aligned);
        run_tool(sign, "apksigner sign")?;
        notes.push("APK signed with apksigner".to_string());
    }
    let _ = fs::remove_file(&unsigned);
    let _ = fs::remove_file(&aligned);
    Ok(PackageReport {
        target: spec.triple.to_string(),
        stage_dir: stage,
        artifacts: vec![artifact],
        notes,
        dry_run: false,
    })
}

pub fn package_project(proj: &Project, opts: &PackageOptions) -> Result<PackageReport, String> {
    if opts.target.family == TargetFamily::Macos {
        return Err(format!(
            "packaging for `{}` is not implemented yet; macOS raw builds still work with `ram build --target {}`",
            opts.target.triple, opts.target.triple
        ));
    }
    let resources = collect_resources(proj)?;
    let mut build_proj = proj.clone();
    if opts.release {
        build_proj.opt = "O3".to_string();
    }
    let mut links = proj.link.clone();
    links.libs.extend(opts.extra_links.libs.iter().cloned());
    links.search.extend(opts.extra_links.search.iter().cloned());
    links
        .objects
        .extend(opts.extra_links.objects.iter().cloned());
    match opts.target.family {
        TargetFamily::Linux => package_linux(proj, &build_proj, &resources, &links, opts),
        TargetFamily::Windows => package_windows(proj, &build_proj, &resources, &links, opts),
        TargetFamily::Android => package_android(proj, &build_proj, &resources, &links, opts),
        TargetFamily::Ios | TargetFamily::IosSimulator => {
            package_ios(proj, &build_proj, &resources, &links, opts)
        }
        TargetFamily::Macos => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_helpers_are_stable() {
        assert_eq!(windows_version("1.2.3"), "1.2.3.0");
        assert_eq!(windows_version("2"), "2.0.0.0");
        assert_eq!(android_version_code("1.2.3"), 10_203);
        assert_eq!(android_version_code("0.1.0"), 100);
        assert_eq!(android_version_code("bad"), 1);
        let hyphen_project = Project {
            root: PathBuf::from("."),
            name: "my-app".into(),
            version: "0.1.0".into(),
            entry: PathBuf::from("main.ram"),
            packages: Default::default(),
            env: Default::default(),
            opt: "O3".into(),
            keep_c: false,
            link: LinkOptions::default(),
            app: Default::default(),
        };
        assert_eq!(android_lib_name(&hyphen_project), "ram_my_app");
        assert_eq!(android_package_id(&hyphen_project), "org.ram.my_app");
    }

    #[test]
    fn xml_json_and_relative_paths_escape_safely() {
        assert_eq!(xml_escape("a&<b>\"'"), "a&amp;&lt;b&gt;&quot;&apos;");
        assert_eq!(json_escape("a\"\\\n"), "a\\\"\\\\\\n");
        assert!(normalize_rel("assets/icon.png", "icon").is_ok());
        assert!(normalize_rel("../outside", "icon").is_err());
        assert!(normalize_rel("/absolute", "icon").is_err());
        assert!(normalize_rel("C:\\absolute", "icon").is_err());
    }

    #[test]
    fn store_zip_writer_writes_valid_archive() {
        let dir = env::temp_dir().join(format!("ram_zip_unit_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zip = dir.join("test.zip");
        let items = vec![
            ZipItem {
                name: "dir/hello.txt".into(),
                data: b"namaste\n".to_vec(),
                mode: 0o644,
            },
            ZipItem {
                name: "run.sh".into(),
                data: b"#!/bin/sh\n".to_vec(),
                mode: 0o755,
            },
        ];
        write_zip_items(&zip, &items).unwrap();
        let bytes = fs::read(&zip).unwrap();
        assert_eq!(&bytes[0..4], b"PK\x03\x04");
        let name = b"dir/hello.txt";
        assert!(bytes.windows(name.len()).any(|w| w == name));
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        let _ = fs::remove_dir_all(&dir);
    }
}
