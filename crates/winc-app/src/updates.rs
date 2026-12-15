//! 应用内更新（离线精简版已禁用）。

use crate::winc::UpdateState;

/// 找到新版本以后怎样取得它（离线版始终不会启用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Delivery {
    /// 由应用下载、核对后安装。
    Install,
    /// 由 pacman 更新。
    Pacman,
    /// 由 Scoop 更新。
    Scoop,
    /// 从下载页取得。
    Download,
}

/// 离线版不启用应用内更新，始终返回 `false`。
#[allow(dead_code)]
pub fn start(
    _found: impl Fn(Option<String>) + Send + Sync + 'static,
    _state: impl Fn(UpdateState) + Send + Sync + 'static,
    _tick: impl Fn() + Send + 'static,
) -> bool {
    false
}

/// 离线版始终返回 `None`。
pub fn delivery() -> Option<Delivery> {
    None
}

/// 离线版无操作。
pub fn check() {}

/// 离线版无操作。
pub fn install() {}

/// 离线版无操作。
pub fn restart() {}

/// 离线版无操作。
pub fn cancel_restart() {}

/// 离线版始终返回 `false`。
pub fn after_exit() -> bool {
    false
}

/// 离线便携版不作为安装包安装，始终返回 `false`。
#[cfg(windows)]
pub(crate) fn installed_per_user() -> bool {
    false
}
