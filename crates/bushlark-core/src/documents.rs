use std::path::Path;

use serde::Serialize;

use crate::diff::hunk_ranges;
use crate::git::{CommandError, GitRunner, run};
use crate::status::FileEntry;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DiffDocuments {
    pub before: String,
    pub after: String,
}

impl DiffDocuments {
    fn changed(before: String, after: String) -> Option<Self> {
        (before != after).then_some(Self { before, after })
    }
}

pub(crate) enum TextBlob {
    Absent,
    Object(String),
}

impl TextBlob {
    pub(crate) fn from_git(mode: &[u8], oid: &[u8]) -> Option<Self> {
        match mode {
            b"000000" => Some(Self::Absent),
            b"100644" | b"100755" if !oid.is_empty() && oid.iter().all(u8::is_ascii_hexdigit) => {
                std::str::from_utf8(oid)
                    .ok()
                    .map(|oid| Self::Object(oid.to_owned()))
            }
            _ => None,
        }
    }

    pub(crate) fn bytes(
        &self,
        git: &dyn GitRunner,
        root: &Path,
    ) -> Result<Option<Vec<u8>>, CommandError> {
        let Self::Object(oid) = self else {
            return Ok(None);
        };
        let output = run(git, Some(root), &["cat-file", "blob", oid])?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "Git 读取文件版本失败。",
                &output,
            ));
        }
        Ok(Some(output.stdout))
    }

    fn read(&self, git: &dyn GitRunner, root: &Path) -> Result<Option<String>, CommandError> {
        let bytes = self.bytes(git, root)?.unwrap_or_default();
        if bytes.contains(&0) {
            return Ok(None);
        }
        Ok(String::from_utf8(bytes).ok())
    }
}

fn has_text_hunks(patch: &[u8]) -> bool {
    patch
        .split(|byte| *byte == b'\n')
        .any(|line| line.starts_with(b"@@ "))
}

pub(crate) fn read_commit_documents(
    git: &dyn GitRunner,
    root: &Path,
    before: Option<&TextBlob>,
    after: Option<&TextBlob>,
    patch: &[u8],
) -> Result<Option<DiffDocuments>, CommandError> {
    if !has_text_hunks(patch) {
        return Ok(None);
    }
    let (Some(before), Some(after)) = (before, after) else {
        return Ok(None);
    };
    let Some(before) = before.read(git, root)? else {
        return Ok(None);
    };
    Ok(after
        .read(git, root)?
        .and_then(|after| DiffDocuments::changed(before, after)))
}

pub(crate) fn read_worktree_documents(
    git: &dyn GitRunner,
    root: &Path,
    file: &FileEntry,
    staged_patch: &[u8],
    unstaged_patch: &[u8],
) -> Result<(Option<DiffDocuments>, Option<DiffDocuments>), CommandError> {
    if file.view.worktree_status == '?' && has_text_hunks(unstaged_patch) {
        let document = reconstruct_worktree_text("", unstaged_patch)
            .and_then(|after| DiffDocuments::changed(String::new(), after));
        return Ok((None, document));
    }
    let Some(versions) = &file.versions else {
        return Ok((None, None));
    };
    let has_staged_text = versions.head.is_some() && has_text_hunks(staged_patch);
    let has_unstaged_text = versions.worktree_text && has_text_hunks(unstaged_patch);
    let Some(index) = versions
        .index
        .as_ref()
        .filter(|_| has_staged_text || has_unstaged_text)
    else {
        return Ok((None, None));
    };
    let Some(index) = index.read(git, root)? else {
        return Ok((None, None));
    };
    let unstaged = if has_unstaged_text {
        reconstruct_worktree_text(&index, unstaged_patch)
            .and_then(|after| DiffDocuments::changed(index.clone(), after))
    } else {
        None
    };
    let staged = match versions.head.as_ref().filter(|_| has_staged_text) {
        Some(head) => head
            .read(git, root)?
            .and_then(|before| DiffDocuments::changed(before, index)),
        None => None,
    };
    Ok((staged, unstaged))
}

fn reconstruct_worktree_text(before: &str, patch: &[u8]) -> Option<String> {
    let hunks = hunk_ranges(patch);
    let mut original = before.split_inclusive('\n');
    let mut original_line = 0;
    let mut after = String::new();
    for range in hunks {
        let mut lines = std::str::from_utf8(&patch[range])
            .ok()?
            .split_inclusive('\n')
            .peekable();
        let old_span = lines.next()?.strip_prefix("@@ -")?.split_once(' ')?.0;
        let (start, count) = old_span.split_once(',').unwrap_or((old_span, "1"));
        let start = start.parse::<usize>().ok()?;
        let count = count.parse::<usize>().ok()?;
        let hunk_line = if count == 0 {
            start
        } else {
            start.checked_sub(1)?
        };
        for _ in 0..hunk_line.checked_sub(original_line)? {
            after.push_str(original.next()?);
        }
        original_line = hunk_line;
        while let Some(line) = lines.next() {
            let (marker, content) = if line == "\n" {
                (" ", line)
            } else {
                line.split_at_checked(1)?
            };
            let content = if lines.peek().is_some_and(|line| line.starts_with("\\ ")) {
                lines.next();
                content.strip_suffix('\n')?
            } else {
                content
            };
            match marker {
                " " | "-" => {
                    if original.next()? != content {
                        return None;
                    }
                    original_line += 1;
                    if marker == " " {
                        after.push_str(content);
                    }
                }
                "+" if !content.as_bytes().contains(&0) => after.push_str(content),
                _ => return None,
            }
        }
        if original_line - hunk_line != count {
            return None;
        }
    }
    after.extend(original);
    Some(after)
}
