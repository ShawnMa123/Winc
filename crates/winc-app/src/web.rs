//! 联网请求接口（离线精简版已禁用全部外网访问）。
//!
//! 保留 [`Failure`]、[`SecretFailure`]、[`redact`] 与 [`command`] 等类型与辅助函数供上层接口兼容，
//! 所有拉取入口（[`fetch`]、[`fetch_with`]、[`fetch_secret`]）均直接返回离线失败，不启动任何外部
//! 网络进程。

use std::process::Command;

use winc_i18n::t;

/// 构造运行 `program` 的命令。
#[cfg(unix)]
#[allow(dead_code)]
pub(crate) fn command(program: &str) -> Command {
    Command::new(program)
}

/// 构造运行 `program` 的命令，不为它创建控制台窗口。
#[cfg(windows)]
#[allow(dead_code)]
pub(crate) fn command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW`：不为控制台程序创建窗口。
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// 联网请求失败的原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// 连不上代理服务器。
    Proxy,
    /// 代理服务器要求认证，或认证没有通过。
    ProxyAuth,
    /// 服务器的证书无法验证。
    Certificate,
    /// 超过了等待时间。
    Timeout,
    /// 连不上服务器。
    Network,
    /// 服务器返回了错误。
    Server,
    /// 请求频率受限（HTTP 403 或 429）。
    RateLimited,
    /// 取回的内容不对。
    Invalid,
    /// 其他原因：命令的错误输出，去掉了其中的用户名和密码。
    Other(String),
}

impl Failure {
    /// 按退出码 `code` 和错误输出 `stderr` 归类；`proxied` 是请求是否经过代理。
    pub(crate) fn from_curl(code: Option<i32>, stderr: &str, proxied: bool) -> Failure {
        let proxy = stderr.to_ascii_lowercase().contains("proxy");
        match code {
            _ if stderr.contains("407") => Failure::ProxyAuth,
            Some(5 | 97) => Failure::Proxy,
            Some(7) if proxied => Failure::Proxy,
            Some(56) if proxied && proxy => Failure::Proxy,
            Some(6 | 7 | 52 | 55 | 56) => Failure::Network,
            Some(22) if stderr.contains("403") || stderr.contains("429") => Failure::RateLimited,
            Some(22) => Failure::Server,
            Some(28) => Failure::Timeout,
            Some(35 | 51 | 58 | 60 | 77 | 83 | 90 | 91) => Failure::Certificate,
            _ => Failure::other(stderr, code),
        }
    }

    /// 没有归类的失败：错误输出的第一行，没有输出时为退出码。
    fn other(stderr: &str, code: Option<i32>) -> Failure {
        let line = stderr.lines().map(str::trim).find(|line| !line.is_empty());
        let code = code.map_or_else(|| "?".to_owned(), |code| code.to_string());
        Failure::Other(line.map_or_else(|| format!("exit {code}"), redact))
    }

    /// 给用户看的原因。
    pub fn message(&self) -> String {
        match self {
            Failure::Proxy => t!("net-proxy").to_owned(),
            Failure::ProxyAuth => t!("net-proxy-auth").to_owned(),
            Failure::Certificate => t!("net-certificate").to_owned(),
            Failure::Timeout => t!("net-timeout").to_owned(),
            Failure::Network => t!("net-network").to_owned(),
            Failure::Server => t!("net-server").to_owned(),
            Failure::RateLimited => t!("net-rate-limited").to_owned(),
            Failure::Invalid => t!("net-invalid").to_owned(),
            Failure::Other(message) => message.clone(),
        }
    }
}

/// 去掉 `text` 中网址里的用户名和密码（`scheme://用户:密码@主机` 中的 `用户:密码@`）。
pub(crate) fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tail.len());
        rest = match tail[..end].rfind('@') {
            Some(user) => &tail[user + 1..],
            None => tail,
        };
    }
    out.push_str(rest);
    out
}

/// 离线精简版禁用全部网络请求，始终返回 [`Failure::Network`]。
///
/// # Errors
///
/// 离线模式下始终返回 [`Failure::Network`]。
pub(crate) fn fetch(_url: &str, _timeout: u64, _limit: Option<u64>) -> Result<Vec<u8>, Failure> {
    Err(Failure::Network)
}

/// 离线精简版禁用全部网络请求，始终返回 [`Failure::Network`]。
///
/// # Errors
///
/// 离线模式下始终返回 [`Failure::Network`]。
pub(crate) fn fetch_with(
    _url: &str,
    _headers: &[&str],
    _timeout: u64,
    _limit: Option<u64>,
) -> Result<Vec<u8>, Failure> {
    Err(Failure::Network)
}

/// 带机密请求头的请求没有取回内容的原因。
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum SecretFailure {
    /// 本机没有支持机密请求头的下载工具。
    NoCurl,
    /// 服务器要求重定向。
    Redirected,
    /// 其他失败的原因。
    Failed(Failure),
}

/// 离线精简版禁用全部网络请求，始终返回 [`SecretFailure::Failed`]（[`Failure::Network`]）。
///
/// # Errors
///
/// 离线模式下始终返回 [`SecretFailure::Failed`]（[`Failure::Network`]）。
pub(crate) fn fetch_secret(
    _url: &str,
    _headers: &[&str],
    _secret: &str,
    _timeout: u64,
    _limit: Option<u64>,
) -> Result<Vec<u8>, SecretFailure> {
    Err(SecretFailure::Failed(Failure::Network))
}

#[cfg(test)]
mod tests;
