//! 重新启动 Winc：按正常流程退出全部窗口，进程结束后再次启动程序。
//!
//! 离线精简版在 Windows 平台禁用通过 PowerShell 子进程等待重启，避免触发企业终端防护告警；
//! 退出后由用户手动重新启动 `winc.exe`。

#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

/// 是否要求过退出后重新启动。
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// 要求进程退出后重新启动；调用方随后发起退出。
pub fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

/// 清除重新启动的要求：退出被取消（例如在保存确认中选了取消）时调用。
pub fn cancel() {
    REQUESTED.store(false, Ordering::Relaxed);
}

/// 事件循环结束、进程退出前调用：要求过重新启动时启动等待本进程结束的子进程，由它再次启动程序。
pub fn after_exit() {
    if !REQUESTED.load(Ordering::Relaxed) {
        return;
    }
    if let Err(e) = spawn_waiter() {
        eprintln!("winc: 无法重新启动：{e}");
    }
}

/// 要再次启动的程序：macOS 上为应用包（经 `open` 启动，系统按应用处理激活和权限），以 AppImage
/// 运行时为 AppImage 文件，其余为当前的可执行文件。
#[cfg(unix)]
fn program() -> std::io::Result<PathBuf> {
    #[cfg(target_os = "macos")]
    if let Some(bundle) = crate::macos::install::bundle_path() {
        return Ok(bundle);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(appimage) = crate::shell_command::current_appimage() {
        return Ok(appimage);
    }
    std::env::current_exe()
}

/// 启动等待本进程结束后运行 [`program`] 的子进程；参数经命令行或环境变量传递，不拼接进脚本。
#[cfg(unix)]
fn spawn_waiter() -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let program = program()?;
    // `$1` 为本进程号，`$2` 为要启动的程序；应用包经 `open` 启动。
    let launch = if program.extension().is_some_and(|e| e == "app") {
        r#"exec /usr/bin/open "$2""#
    } else {
        r#"exec "$2""#
    };
    let script = format!(r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; {launch}"#);
    Command::new("/bin/sh")
        .args(["-c", &script, "sh"])
        .arg(std::process::id().to_string())
        .arg(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
}

/// Windows 离线精简版禁用通过 PowerShell 拉起重启等待进程，由用户退出后手动重新启动 `winc.exe`。
#[cfg(windows)]
fn spawn_waiter() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "offline build disables powershell relaunch",
    ))
}
