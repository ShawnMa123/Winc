//! 远端服务进程：连接时按远端主机的系统上传本地已放置的程序（离线精简版已禁用联网下载）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use winc_backend::remote::Program;

/// 构建时记下的各个系统的服务进程：以空白分隔的 `系统:字节数:SHA-256`，SHA-256 为小写十六进制。
const MANIFEST: Option<&str> = option_env!("WINC_REMOTE_SERVERS");

/// 指定服务进程所在目录的环境变量；未设置时在安装位置中查找（见 [`server_dirs`]）。
const SERVER_DIR: &str = "WINC_SERVER_DIR";

/// 服务进程的文件名前缀，其后是它所运行的系统（写法见 [`Program::system`]）。
const SERVER_PREFIX: &str = "winc-server-";

/// 清单中的一个服务进程。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    /// 系统和架构，如 `Linux-x86_64`。
    system: String,
    /// 字节数。
    size: u64,
    /// 内容的 SHA-256，小写十六进制。
    sha256: String,
}

impl Listed {
    /// 远端上传目录中的目录名：SHA-256 的前 16 位，不同版本的程序互不覆盖。
    fn digest(&self) -> &str {
        &self.sha256[..16]
    }

    /// `content` 是否就是这个程序。
    #[cfg(test)]
    fn matches(&self, content: &[u8]) -> bool {
        content.len() as u64 == self.size && sha256(content) == self.sha256
    }
}

/// 解析清单 `text`（写法见 [`MANIFEST`]）；有一项写错时整个清单无效，返回空。
fn parse_manifest(text: &str) -> Vec<Listed> {
    let entry = |word: &str| {
        let mut parts = word.split(':');
        let (system, size, sha256) = (parts.next()?, parts.next()?, parts.next()?);
        let hex = sha256.len() == 64
            && sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let size = size.parse().ok()?;
        (is_system(system) && hex && parts.next().is_none()).then(|| Listed {
            system: system.to_owned(),
            size,
            sha256: sha256.to_owned(),
        })
    };
    text.split_whitespace()
        .map(entry)
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// 返回内容 `bytes` 的 SHA-256，小写十六进制。
fn sha256(bytes: &[u8]) -> String {
    winc_core::hash::sha256_hex(bytes)
}

/// `name` 是否为「系统-架构」的写法（如 `Linux-x86_64`）：目录中名字相近的其他文件不算
/// 服务进程。
pub(super) fn is_system(name: &str) -> bool {
    let word = |part: &str| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    name.split_once('-')
        .is_some_and(|(system, machine)| word(system) && word(machine))
}

/// 返回可能放有服务进程的目录，按查找的顺序。
fn server_dirs() -> Vec<PathBuf> {
    if let Some(dir) = std::env::var_os(SERVER_DIR) {
        return vec![PathBuf::from(dir)];
    }
    let program = std::env::current_exe().ok();
    let Some(beside) = program.as_deref().and_then(Path::parent) else {
        return Vec::new();
    };
    let mut dirs = vec![beside.to_path_buf()];
    if let Some(prefix) = beside.parent() {
        if cfg!(target_os = "macos") {
            dirs.push(prefix.join("Resources"));
        } else if cfg!(unix) {
            dirs.push(prefix.join("lib/winc"));
        }
    }
    dirs
}

/// 返回连接时可以上传的各个系统的服务进程。
pub(super) fn programs() -> Vec<Program> {
    let listed = parse_manifest(MANIFEST.unwrap_or_default());
    if listed.is_empty() {
        return installed_programs();
    }
    (listed.into_iter())
        .map(|listed| Program {
            system: listed.system.clone(),
            digest: listed.digest().to_owned(),
            size: listed.size,
            fetch: Arc::new(move || fetch(&listed)),
        })
        .collect()
}

/// 读取安装位置中各个系统的服务进程；同一个系统的程序出现在多个目录中时取先找到的。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：服务进程在本程序的安装位置中"
)]
fn installed_programs() -> Vec<Program> {
    let entries = server_dirs()
        .into_iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten();
    let mut programs: Vec<Program> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let system = name.to_str().and_then(|n| n.strip_prefix(SERVER_PREFIX));
        let Some(system) = system.filter(|system| is_system(system)) else {
            continue;
        };
        if programs.iter().any(|known| known.system == system) {
            continue;
        }
        let Ok(content) = std::fs::read(entry.path()) else {
            continue;
        };
        let digest = sha256(&content)[..16].to_owned();
        programs.push(Program::with_content(system.to_owned(), digest, content));
    }
    programs
}

/// 离线精简版禁止从网络拉取远端服务进程，始终返回离线网络失败。
fn fetch(_listed: &Listed) -> Result<Vec<u8>, String> {
    Err(crate::web::Failure::Network.message())
}

/// 离线精简版不在后台预拉或联网维护远端服务进程，无操作。
pub(crate) fn maintain(_prefetch: bool) {}

/// 读出 `path` 处的程序；不存在或不是 `listed` 时返回 `None`。
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：服务进程在安装位置和本机缓存中"
)]
fn read(path: &Path, listed: &Listed) -> Option<Vec<u8>> {
    let content = std::fs::read(path).ok()?;
    listed.matches(&content).then_some(content)
}

#[cfg(test)]
mod tests;
