use super::{CommitOptions, CommitSource};
use crate::git::{io_failed, line};
use crate::{CommandError, WorktreeSession};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

impl WorktreeSession {
    pub fn commit_message_template(&self) -> Result<String, CommandError> {
        self.ensure_open()?;
        let output = self.record_output(
            None,
            &["config", "--path", "--get", "commit.template"],
            None,
        )?;
        if output.status.code() == Some(1) {
            return Err(CommandError::new("no_template", "未配置 Git 提交模板。"));
        }
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法读取提交模板配置。",
                &output,
            ));
        }
        let path = self.root.join(OsStr::from_bytes(line(&output.stdout)));
        let metadata = fs::symlink_metadata(&path).map_err(io_failed)?;
        if !metadata.is_file() || metadata.len() > 1024 * 1024 {
            return Err(CommandError::new(
                "invalid_request",
                "提交说明必须为不超过 1 MB 的文本文件。",
            ));
        }
        let text = fs::read_to_string(path).map_err(io_failed)?;
        if text.contains('\0') {
            return Err(CommandError::new("invalid_request", "提交模板不是文本。"));
        }
        let clean = self.record_git(
            None,
            &["stripspace", "--strip-comments"],
            Some(text.as_bytes()),
        )?;
        if clean.is_empty() {
            return Err(CommandError::new("no_template", "提交模板不含可用文本。"));
        }
        Ok(String::from_utf8_lossy(line(&clean)).into_owned())
    }

    pub(super) fn check_commit_contents(
        &self,
        index: Option<&Path>,
        options: &CommitOptions,
    ) -> Result<Vec<String>, CommandError> {
        let mut warnings = Vec::new();
        if matches!(options.source, CommitSource::MessageOnly) {
            return Ok(warnings);
        }
        if options.checks.whitespace {
            let output = self.record_output(
                index,
                &[
                    "diff",
                    "--cached",
                    "--check",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--",
                ],
                None,
            )?;
            if !output.status.success() {
                if output.status.code() != Some(2) || output.stdout.is_empty() {
                    return Err(CommandError::from_git(
                        "git_failed",
                        "无法检查暂存内容。",
                        &output,
                    ));
                }
                for line in String::from_utf8_lossy(&output.stdout).lines().take(40) {
                    warnings.push(line.chars().take(160).collect());
                }
            }
        }
        if options.checks.todos {
            let changes = self.record_git(
                index,
                &[
                    "-c",
                    "core.quotepath=false",
                    "diff",
                    "--cached",
                    "--unified=0",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-prefix",
                    "--output-indicator-new=>",
                    "--",
                ],
                None,
            )?;
            let mut path = "";
            let mut number = 0;
            for line in String::from_utf8_lossy(&changes).lines() {
                if let Some(name) = line.strip_prefix("+++ ") {
                    path = name.trim_end();
                } else if line.starts_with("@@ ") {
                    number = line
                        .split_whitespace()
                        .nth(2)
                        .and_then(|range| range.split(',').next())
                        .and_then(|position| position.parse::<usize>().ok())
                        .unwrap_or_default();
                } else if let Some(added) = line.strip_prefix('>') {
                    if added
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .any(|word| {
                            word.eq_ignore_ascii_case("TODO") || word.eq_ignore_ascii_case("FIXME")
                        })
                    {
                        let excerpt: String = added.trim().chars().take(120).collect();
                        warnings.push(format!("{path}:{number}  {excerpt}"));
                        if warnings.len() >= 60 {
                            break;
                        }
                    }
                    number += 1;
                } else if line.starts_with(' ') {
                    number += 1;
                }
            }
        }
        Ok(warnings)
    }
}
