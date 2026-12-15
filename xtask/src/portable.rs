//! 纯 Rust 便携版构建与离线合规审计（`cargo xtask portable`）。
//!
//! 替代外部 `.ps1` / `.py` 脚本，在企业内网环境完成：
//! 1. 仓库零禁用脚本（`.ps1` / `.py` / `.bat` / `.cmd` / `.vbs`）审计；
//! 2. `Cargo.lock` 依赖裁剪与 Nexus 隔离版本防误升校验；
//! 3. `cargo build --release --locked -p winc` 单主程序发布构建；
//! 4. 组装 `dist/winc-portable/` 单目录便携包（含同级 `data/` 便携数据目录）。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 仓库内禁止出现的外部脚本扩展名（按小写匹配）。
const FORBIDDEN_EXTENSIONS: &[&str] = &["ps1", "py", "bat", "cmd", "vbs"];

/// 离线精简版中必须移除的外部 crate 名称。
const FORBIDDEN_CRATES: &[&str] = &["ed25519-dalek", "sha2", "icu_segmenter"];

/// 公司内网 Nexus 处于隔离期的已知版本，严禁意外升版。
const QUARANTINED_VERSIONS: &[(&str, &str)] = &[
    ("autocfg", "1.5.2"),
    ("pxfm", "0.2.2"),
    ("tracing", "0.1.45"),
];

/// 解析后的 `portable` 子命令参数。
struct Options<'a> {
    /// 只做静态离线合规审计，不触发编译和打包。
    audit_only: bool,
    /// 透传 `--offline` 给 `cargo build`。
    offline: bool,
    /// 可选交叉编译目标三元组。
    target: Option<&'a str>,
}

/// 执行 `cargo xtask portable`：先做离线合规审计，再构建 Release 并组装单目录便携包。
///
/// 支持参数：
/// - `--audit-only`：仅运行静态合规与依赖审计，不执行构建；
/// - `--offline`：向 `cargo build` 透传 `--offline`；
/// - `--target <triple>`：指定交叉编译目标。
///
/// # Errors
///
/// 参数非法、合规审计不通过、Release 编译失败或复制便携产物失败时返回错误说明。
pub fn run(args: &[String]) -> Result<bool, String> {
    let options = parse_options(args)?;
    let root = crate::root();

    let report = audit(&root)?;
    println!(
        "离线合规审计通过：0 个禁用脚本，Cargo.lock 共 {} 个包，已确认无 ed25519-dalek / sha2 / icu_segmenter，锁定版本 {}",
        report.package_count,
        report.pinned_summary()
    );
    if options.audit_only {
        return Ok(true);
    }

    build_winc(&root, options.offline, options.target)?;
    assemble(&root, options.target)?;
    Ok(true)
}

/// 解析 `portable` 子命令的参数。
fn parse_options(args: &[String]) -> Result<Options<'_>, String> {
    let mut audit_only = false;
    let mut offline = false;
    let mut target = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--audit-only" => audit_only = true,
            "--offline" => offline = true,
            "--target" => {
                target = Some(
                    iter.next()
                        .ok_or_else(|| "--target 后面需要跟目标三元组".to_owned())?
                        .as_str(),
                );
            }
            other => return Err(format!("portable 不认识参数 {other}")),
        }
    }
    Ok(Options {
        audit_only,
        offline,
        target,
    })
}

/// 离线合规审计结果摘要。
struct AuditReport {
    /// `Cargo.lock` 中 `[[package]]` 总条数。
    package_count: usize,
    /// 关键锁定包及其当前版本号。
    pinned: Vec<(String, String)>,
}

impl AuditReport {
    /// 格式化关键锁定包版本摘要。
    fn pinned_summary(&self) -> String {
        if self.pinned.is_empty() {
            return "（无）".to_owned();
        }
        self.pinned
            .iter()
            .map(|(name, version)| format!("{name}={version}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// 扫描仓库工作树与根目录 `Cargo.lock`，校验离线合规红线。
fn audit(root: &Path) -> Result<AuditReport, String> {
    let mut forbidden_files = Vec::new();
    scan_forbidden_scripts(root, root, &mut forbidden_files)?;
    if !forbidden_files.is_empty() {
        forbidden_files.sort();
        return Err(format!(
            "发现禁止的外部脚本文件：\n  {}",
            forbidden_files.join("\n  ")
        ));
    }

    let lock_path = root.join("Cargo.lock");
    let lock_text =
        fs::read_to_string(&lock_path).map_err(|e| format!("无法读取 Cargo.lock：{e}"))?;
    audit_lockfile(&lock_text)
}

/// 递归扫描工作树（跳过 `.git` 与 `target`），收集所有禁止扩展名的文件路径。
fn scan_forbidden_scripts(
    root: &Path,
    dir: &Path,
    found: &mut Vec<String>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("无法读取目录 {}：{e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("遍历目录 {} 失败：{e}", dir.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("读取文件类型 {} 失败：{e}", path.display()))?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        if file_type.is_dir() {
            if name == ".git" || name == "target" {
                continue;
            }
            scan_forbidden_scripts(root, &path, found)?;
        } else if is_forbidden_script(&path) {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            found.push(rel.display().to_string());
        }
    }
    Ok(())
}

/// 判断路径是否具有被企业安全网关禁止的脚本扩展名。
fn is_forbidden_script(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            FORBIDDEN_EXTENSIONS
                .iter()
                .any(|banned| ext.eq_ignore_ascii_case(banned))
        })
}

/// 校验 `Cargo.lock` 内容：不含已移除依赖，且关键传递包未误升至 Nexus 隔离版本。
fn audit_lockfile(lock_text: &str) -> Result<AuditReport, String> {
    let packages = parse_lock_packages(lock_text);
    let mut violations = Vec::new();
    let mut pinned = Vec::new();

    for (name, version) in &packages {
        if FORBIDDEN_CRATES.contains(&name.as_str()) {
            violations.push(format!("Cargo.lock 仍包含应移除的依赖 {name} {version}"));
        }
        for &(crate_name, banned_version) in QUARANTINED_VERSIONS {
            if name == crate_name {
                pinned.push((name.clone(), version.clone()));
                if version == banned_version {
                    violations.push(format!(
                        "Cargo.lock 中 {name} 被意外升版为 Nexus 隔离版本 {banned_version}"
                    ));
                }
            }
        }
    }

    if !violations.is_empty() {
        return Err(format!(
            "Cargo.lock 离线合规检查失败：\n  {}",
            violations.join("\n  ")
        ));
    }

    pinned.sort();
    Ok(AuditReport {
        package_count: packages.len(),
        pinned,
    })
}

/// 从 `Cargo.lock` 文本中提取所有 `[[package]]` 的 `(name, version)` 列表。
fn parse_lock_packages(lock_text: &str) -> Vec<(String, String)> {
    let mut packages = Vec::new();
    let mut in_package = false;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;

    let flush = |packages: &mut Vec<(String, String)>,
                 name: &mut Option<String>,
                 version: &mut Option<String>| {
        if let (Some(n), Some(v)) = (name.take(), version.take()) {
            packages.push((n, v));
        } else {
            *name = None;
            *version = None;
        }
    };

    for raw in lock_text.lines() {
        let line = raw.trim();
        if line == "[[package]]" {
            flush(&mut packages, &mut name, &mut version);
            in_package = true;
            continue;
        }
        if line.starts_with('[') {
            flush(&mut packages, &mut name, &mut version);
            in_package = false;
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some(val) = parse_quoted_field(line, "name") {
            name = Some(val.to_owned());
        } else if let Some(val) = parse_quoted_field(line, "version") {
            version = Some(val.to_owned());
        }
    }
    flush(&mut packages, &mut name, &mut version);
    packages
}

/// 解析形如 `key = "value"` 的 TOML 字符串字段。
fn parse_quoted_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key)?.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    rest.strip_prefix('"')?.strip_suffix('"')
}

/// 调用 `cargo build --release --locked -p winc` 构建单主程序。
fn build_winc(root: &Path, offline: bool, target: Option<&str>) -> Result<(), String> {
    let mut command = Command::new(env!("CARGO"));
    command
        .args(["build", "--release", "--locked", "-p", "winc"])
        .current_dir(root);
    if offline {
        command.arg("--offline");
    }
    if let Some(triple) = target {
        command.args(["--target", triple]);
    }
    crate::run(&mut command)
}

/// 组装 `dist/winc-portable/` 单目录便携包并打印大小与 SHA-256 摘要。
fn assemble(root: &Path, target: Option<&str>) -> Result<(), String> {
    let windows_target = target.map_or(cfg!(windows), |triple| triple.contains("windows"));
    let bin_name = if windows_target { "winc.exe" } else { "winc" };
    let source = match target {
        Some(triple) => root.join("target").join(triple).join("release").join(bin_name),
        None => root.join("target").join("release").join(bin_name),
    };
    if !source.is_file() {
        return Err(format!("未找到构建产物：{}", source.display()));
    }

    let out_dir = root.join("dist").join("winc-portable");
    let data_dir = out_dir.join("data");
    fs::create_dir_all(&data_dir)
        .map_err(|e| format!("无法创建便携数据目录 {}：{e}", data_dir.display()))?;

    let dest: PathBuf = out_dir.join(bin_name);
    fs::copy(&source, &dest).map_err(|e| {
        format!(
            "无法复制 {} 到 {}：{e}",
            source.display(),
            dest.display()
        )
    })?;

    let bytes =
        fs::read(&dest).map_err(|e| format!("无法读取产物 {} 计算摘要：{e}", dest.display()))?;
    let size = bytes.len();
    let mib = size as f64 / (1024.0 * 1024.0);
    let sha256 = winc_core::hash::sha256_hex(&bytes);

    println!("便携包已生成：{}", out_dir.display());
    println!("  主程序：{}", dest.display());
    println!("  数据目录：{}", data_dir.display());
    println!("  文件大小：{size} 字节（{mib:.2} MiB）");
    println!("  SHA-256：{sha256}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_forbidden_script_extensions_case_insensitively() {
        assert!(is_forbidden_script(Path::new("update.ps1")));
        assert!(is_forbidden_script(Path::new("SCRIPT.PS1")));
        assert!(is_forbidden_script(Path::new("build.py")));
        assert!(is_forbidden_script(Path::new("run.cmd")));
        assert!(is_forbidden_script(Path::new("install.bat")));
        assert!(is_forbidden_script(Path::new("legacy.vbs")));
        assert!(!is_forbidden_script(Path::new("portable.rs")));
        assert!(!is_forbidden_script(Path::new("helper.mjs")));
    }

    #[test]
    fn rejects_removed_crates_and_quarantined_versions() {
        let ok_lock = r#"
[[package]]
name = "autocfg"
version = "1.5.1"

[[package]]
name = "pxfm"
version = "0.1.30"

[[package]]
name = "tracing"
version = "0.1.44"
"#;
        let report = audit_lockfile(ok_lock).unwrap();
        assert_eq!(report.package_count, 3);
        assert_eq!(
            report.pinned_summary(),
            "autocfg=1.5.1, pxfm=0.1.30, tracing=0.1.44"
        );

        let bad_crate = "[[package]]\nname = \"sha2\"\nversion = \"0.10.9\"\n";
        assert!(audit_lockfile(bad_crate).is_err());

        let bad_version = "[[package]]\nname = \"tracing\"\nversion = \"0.1.45\"\n";
        assert!(audit_lockfile(bad_version).is_err());
    }
}
