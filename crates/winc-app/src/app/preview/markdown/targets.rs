//! 预览中图片和链接地址的去向：本地文件的路径、网络图片的下载和缓存。

use std::path::{Path, PathBuf};

use winc_i18n::t;
use winc_preview::image::{self, Picture};
use winc_preview::svg;

use crate::app::preview::images::system_glyphs;

/// 网址图片的下载缓存目录，文件名为网址的哈希。
const REMOTE_CACHE: &str = "winc-markdown-images";

/// `url` 是否为需要联网的地址。
pub(super) fn is_remote(url: &str) -> bool {
    let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// 对图片地址计算 FNV-1a 64 位哈希，用作稳定的缓存键。
fn url_hash(url: &str) -> u64 {
    url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// 返回文档 `doc`（未保存过的文档为 `None`）中图片地址 `url` 对应的文件：内联 `data:image/...`
/// 映射为基于内容哈希的虚拟键（未保存文档和关闭远程图片时均可用）；本地图片见 [`local_target`]；
/// 网址的图片为下载的缓存文件，`remote` 为假（不允许联网）时返回 `None`。
pub(crate) fn image_path(doc: Option<&Path>, url: &str, remote: bool) -> Option<PathBuf> {
    if image::is_data_url(url) {
        return Some(PathBuf::from(format!(
            "data-image://{hash:016x}",
            hash = url_hash(url)
        )));
    }
    if is_remote(url) {
        // FNV-1a：同一网址在每次启动时都映射到同一个文件，已下载的图片无需重新下载。
        let hash = url_hash(url);
        // 扩展名统一按位图写，读取时按内容判断真实格式。
        return remote.then(|| {
            std::env::temp_dir()
                .join(REMOTE_CACHE)
                .join(format!("{hash:016x}.png"))
        });
    }
    local_target(doc?, url)
}

/// 解码 `data:image/...` 内联图片：SVG 走矢量渲染，其余按位图解码。
pub(super) fn load_data_image(url: &str) -> Result<Picture, String> {
    let (is_svg, bytes) =
        image::decode_data_url(url).ok_or_else(|| "invalid data image url".to_owned())?;
    if is_svg {
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        return svg::load(text, None, Some(system_glyphs()));
    }
    image::load_bytes(&bytes)
}

/// 离线精简版禁止下载外链图片，始终返回失败。
pub(super) fn download(_url: &str, _path: &Path) -> Result<(), String> {
    Err(t!("preview-markdown-download-failed").to_owned())
}

/// 读取下载的图片：内容为 SVG（徽章多为 SVG）时按 SVG 读取，否则按位图读取。
///
/// SVG 中的文字（徽章上的字）用系统字体绘制，与直接预览 SVG 文件时相同。
#[allow(clippy::disallowed_methods, reason = "只访问本机：图片缓存在本机")]
pub(super) fn load_downloaded(path: &Path) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let head = &bytes[..bytes.len().min(1024)];
    if head.windows(4).any(|w| w == b"<svg") {
        let text = String::from_utf8_lossy(&bytes);
        return svg::load(&text, None, Some(system_glyphs()));
    }
    image::load(path)
}

/// 返回 `url` 指向的文件；绝对路径以文档 `doc` 所在的主机为准。网址、`mailto:` 等返回 `None`。
///
/// 去掉 `#…`、`?…`，相对路径按文档所在目录解析，并还原 `%20` 等转义。`file://主机/路径`
/// 取其中的路径：本地文件都在编辑区中打开，不交给系统，因为系统打开 `.app`、`.command`
/// 时会运行这些文件。
pub(crate) fn local_target(doc: &Path, url: &str) -> Option<PathBuf> {
    let url = match url.strip_prefix("file://") {
        Some(rest) => &rest[rest.find('/')?..],
        None if url.is_empty()
            || url.contains("://")
            || url.starts_with("mailto:")
            || url.starts_with("data:") =>
        {
            return None;
        }
        None => url,
    };
    let path = url.split(['#', '?']).next().unwrap_or_default();
    if path.is_empty() {
        return None;
    }
    let path = percent_decode(path);
    if winc_backend::names_host(&path) {
        return None;
    }
    if winc_backend::is_remote(doc) {
        return winc_backend::resolve(doc.parent()?, &path);
    }
    let path = match path.strip_prefix('/') {
        Some(drive) if cfg!(windows) && drive_path(&path) => Path::new(drive),
        _ => Path::new(&path),
    };
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        doc.parent()?.join(path)
    })
}

/// `path` 是否为 `/C:/…` 形式的盘符路径：文件 URI 中的 Windows 路径这样写。
fn drive_path(path: &str) -> bool {
    matches!(path.as_bytes(), [b'/', drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

/// 还原网址里 `%xx` 形式的转义；不是合法 UTF-8 时原样返回。
pub(crate) fn percent_decode(text: &str) -> String {
    if !text.contains('%') {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                bytes.get(i + 1).copied().and_then(hex),
                bytes.get(i + 2).copied().and_then(hex),
            )
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}
