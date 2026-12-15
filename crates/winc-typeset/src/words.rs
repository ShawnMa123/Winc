//! 词与词之间不写空格的文字（泰文、老挝文、高棉文、缅甸文）的词边界。
//!
//! 离线精简版已移除 `icu_segmenter` 东南亚语词典依赖，保留接口但始终返回无词边界。

/// 离线精简版不做东南亚语词典断词，始终返回 `false`。
pub(crate) fn spaceless(_c: char) -> bool {
    false
}

/// 离线精简版不做东南亚语词典断词，始终返回空表。
pub(crate) fn word_breaks(_text: &str) -> Vec<usize> {
    Vec::new()
}
