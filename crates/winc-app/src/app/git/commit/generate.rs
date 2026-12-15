//! 用模型生成提交信息（离线精简版已禁用网络模型调用）。

use winc_editor::shell::Cancel;

use super::*;
use crate::app::NoticeKind;
use crate::app::lifecycle::notice::NoticeAction;
use crate::layout::Setting;

/// 内置的指示。
const INSTRUCTIONS: &str = "\
You write the Git commit message for the changes below.
Reply with the message only: a subject line of at most 72 characters, then, only if the change
needs explaining, a blank line and a short body wrapped at 72 characters.
Follow the language and conventions of the recent commit subjects, such as a `type: subject`
prefix; when there are none, write in {language}.
Say what changed and why rather than listing files. Do not use Markdown, quotes or code fences.";

/// 内置提示词中指示之后的部分：编辑自定义提示词时，初始内容为指示加这一段。
const CONTEXT: &str = "

Branch: {branch}

Recent commit subjects:
{recent_commits}

Changes to commit:
{diff}
";

/// 自定义提示词的文件名，位于配置文件所在的目录。
const PROMPT_FILE: &str = "commit-prompt.md";

/// 生成提交信息的进度。
#[derive(Debug, Default)]
pub(crate) struct Generating {
    /// 下一次生成的编号：结果按编号匹配，取消或切换仓库之后到达的结果丢弃。
    #[allow(dead_code)]
    next: u64,
    /// 正在进行的生成：编号和用于取消的句柄。
    running: Option<(u64, Cancel)>,
}

impl Generating {
    /// 是否正在生成。
    pub(crate) fn running(&self) -> bool {
        self.running.is_some()
    }

    /// 切换仓库时调用：取消正在进行的生成，保留编号。
    pub(super) fn carried(self) -> Generating {
        if let Some((_, cancel)) = &self.running {
            cancel.cancel();
        }
        Generating {
            next: self.next,
            running: None,
        }
    }
}

impl App {
    /// 离线精简版禁用「AI 生成提交信息」，始终返回 `false`。
    pub(crate) fn commit_generation_on(&self) -> bool {
        false
    }

    /// 返回自定义提示词的文件路径；没有配置目录时返回 `None`。
    pub(crate) fn commit_prompt_path(&self) -> Option<PathBuf> {
        let config = self.store.config_path.as_ref()?;
        Some(config.with_file_name(PROMPT_FILE))
    }

    /// 返回自定义的提示词；没有文件、内容为空或与内置的相同时返回 `Ok(None)`。
    #[allow(clippy::disallowed_methods, reason = "提示词文件只在本机的配置目录中")]
    pub(crate) fn read_commit_prompt(&self) -> std::io::Result<Option<String>> {
        let Some(path) = self.commit_prompt_path() else {
            return Ok(None);
        };
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let builtin = format!("{INSTRUCTIONS}{CONTEXT}");
                let own = !text.trim().is_empty() && text.trim() != builtin.trim();
                Ok(own.then_some(text))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 在编辑区打开自定义提示词；还没有文件时先写入内置的提示词。
    #[allow(clippy::disallowed_methods, reason = "提示词文件只在本机的配置目录中")]
    pub(crate) fn edit_commit_prompt(&mut self) {
        let Some(path) = self.commit_prompt_path() else {
            return;
        };
        if !path.exists() {
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
            let builtin = format!("{INSTRUCTIONS}{CONTEXT}");
            if let Err(e) = made.and_then(|()| std::fs::write(&path, builtin)) {
                let message = t!("git-generate-prompt-failed", error = e.to_string());
                self.notify(NoticeKind::Error, message);
                return;
            }
        }
        self.open_from_settings(path);
    }

    /// 恢复内置的提示词：自定义文件移到废纸篓。
    pub(crate) fn reset_commit_prompt(&mut self) {
        let Some(path) = self.commit_prompt_path() else {
            return;
        };
        match crate::system::move_to_trash(&path) {
            Ok(()) => self.settings.custom_commit_prompt = false,
            Err(e) => {
                let message = t!("git-generate-prompt-failed", error = e.to_string());
                self.notify(NoticeKind::Error, message);
            }
        }
        self.request_redraw();
    }

    /// 离线精简版禁止调用外部 AI 接口生成提交信息，直接提示并返回。
    pub(crate) fn generate_commit_message(&mut self) {
        if self.git.root.is_none() {
            return;
        }
        if let Some((_, cancel)) = self.git.commit.generating.running.take() {
            cancel.cancel();
            self.request_redraw();
            return;
        }
        self.notify(NoticeKind::Warning, "离线版已禁用 AI 生成提交信息");
        self.request_redraw();
    }

    /// 处理第 `id` 次生成的结果：成功时替换提交信息（可以撤销），失败时提示原因。已取消或已切换
    /// 仓库时丢弃。
    pub(super) fn generated(&mut self, id: u64, result: Result<String, (String, bool)>) {
        let generating = &mut self.git.commit.generating;
        if generating.running.as_ref().map(|(running, _)| *running) != Some(id) {
            return;
        }
        generating.running = None;
        match result {
            // 只换掉提交信息、不移动焦点：生成期间可能已经在别处输入。
            Ok(message) => {
                self.git.commit.message.set_text(&message);
                self.git.commit.message.set_caret(message.len(), false);
                self.reset_blink();
            }
            Err((error, certificate)) => {
                let message = t!("git-generate-failed", error = error);
                if certificate {
                    let action = NoticeAction::ShowSetting(Setting::AiVerifyCertificate);
                    self.notify_with(NoticeKind::Error, message, action);
                } else {
                    self.notify(NoticeKind::Error, message);
                }
            }
        }
        self.request_redraw();
    }
}
