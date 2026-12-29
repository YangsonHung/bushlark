use std::ffi::{OsStr, OsString};
use std::fmt::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use serde::Serialize;

use crate::documents::{DiffDocuments, TextBlob};
use crate::git::{CommandError, GitRequest, GitRunner, exact_pathspec, run};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub worktree_id: String,
    pub history_id: String,
    pub oid: String,
    pub parent_oids: Vec<String>,
    pub base_oid: Option<String>,
    pub author_name: String,
    pub committed_at: i64,
    pub message: String,
    pub files: Vec<CommitFile>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitFile {
    pub file_id: String,
    pub path: String,
    pub status: char,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDiff {
    pub worktree_id: String,
    pub history_id: String,
    pub oid: String,
    pub file_id: String,
    pub text: String,
    pub documents: Option<DiffDocuments>,
}

pub(crate) struct CommitFileEntry {
    pub(crate) view: CommitFile,
    pub(crate) before: Option<TextBlob>,
    pub(crate) after: Option<TextBlob>,
    path: OsString,
    old_path: Option<OsString>,
}

pub(crate) fn read_commit_message(
    git: &dyn GitRunner,
    root: &Path,
    oid: &str,
) -> Result<String, CommandError> {
    let output = run(
        git,
        Some(root),
        &[
            "show",
            "--no-patch",
            "--no-color",
            "--no-notes",
            "--no-show-signature",
            "-z",
            "--format=%B",
            oid,
            "--",
        ],
    )?;
    if !output.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 读取提交消息失败。",
            &output,
        ));
    }
    let message = output
        .stdout
        .strip_suffix(b"\0")
        .ok_or_else(|| CommandError::new("git_failed", "Git 返回了不完整的提交消息。"))?;
    Ok(String::from_utf8_lossy(message).into_owned())
}

pub(crate) fn read_commit_files(
    git: &dyn GitRunner,
    root: &Path,
    oid: &str,
    base_oid: Option<&str>,
) -> Result<Vec<CommitFileEntry>, CommandError> {
    let mut args = vec![
        "diff-tree",
        "--no-commit-id",
        "-r",
        "-M",
        "--raw",
        "--no-abbrev",
        "-z",
    ];
    args.extend([base_oid.unwrap_or("--root"), oid, "--"]);
    let output = run(git, Some(root), &args)?;
    if !output.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 读取提交文件失败。",
            &output,
        ));
    }
    parse_commit_files(oid, &output.stdout)
}

pub(crate) fn parse_commit_files(
    oid: &str,
    data: &[u8],
) -> Result<Vec<CommitFileEntry>, CommandError> {
    if data.is_empty() {
        return Ok(Vec::new());
    }

    let records = data.strip_suffix(b"\0").ok_or_else(malformed_files)?;
    let mut fields = records.split(|byte| *byte == 0);
    let mut files = Vec::new();
    while let Some(metadata) = fields.next() {
        let metadata = metadata.strip_prefix(b":").ok_or_else(malformed_files)?;
        let attributes = metadata.split(|byte| *byte == b' ').collect::<Vec<_>>();
        let [before_mode, after_mode, before_oid, after_oid, status] = attributes.as_slice() else {
            return Err(malformed_files());
        };
        let status = status
            .first()
            .filter(|status| status.is_ascii_uppercase())
            .copied()
            .map(char::from)
            .ok_or_else(malformed_files)?;
        let first_path = fields
            .next()
            .filter(|path| !path.is_empty())
            .ok_or_else(malformed_files)?;
        let (old_path, path) = if matches!(status, 'R' | 'C') {
            let path = fields
                .next()
                .filter(|path| !path.is_empty())
                .ok_or_else(malformed_files)?;
            (Some(first_path), path)
        } else {
            (None, first_path)
        };
        let mut file_id = format!("{oid}:{status}:");
        for byte in path {
            write!(&mut file_id, "{byte:02x}").expect("writing to String cannot fail");
        }
        files.push(CommitFileEntry {
            view: CommitFile {
                file_id,
                path: String::from_utf8_lossy(path).into_owned(),
                status,
                old_path: old_path.map(|path| String::from_utf8_lossy(path).into_owned()),
            },
            before: TextBlob::from_git(before_mode, before_oid),
            after: TextBlob::from_git(after_mode, after_oid),
            path: OsStr::from_bytes(path).to_owned(),
            old_path: old_path.map(|path| OsStr::from_bytes(path).to_owned()),
        });
    }
    Ok(files)
}

fn malformed_files() -> CommandError {
    CommandError::new("git_failed", "Git 返回了不完整的提交文件记录。")
}

pub(crate) fn read_commit_patch(
    git: &dyn GitRunner,
    root: &Path,
    oid: &str,
    base_oid: Option<&str>,
    file: &CommitFileEntry,
) -> Result<String, CommandError> {
    let mut args = vec![OsStr::new("--no-literal-pathspecs")];
    if base_oid.is_some() {
        args.push(OsStr::new("diff"));
    } else {
        args.extend(
            [
                "show",
                "--format=",
                "--root",
                "--no-notes",
                "--no-show-signature",
            ]
            .map(OsStr::new),
        );
    }
    args.extend(
        [
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "-M",
            "--binary",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ]
        .map(OsStr::new),
    );
    if let Some(base_oid) = base_oid {
        args.push(OsStr::new(base_oid));
    }
    args.extend([OsStr::new(oid), OsStr::new("--")]);
    let paths = file
        .old_path
        .iter()
        .chain(std::iter::once(&file.path))
        .map(|path| exact_pathspec(path))
        .collect::<Vec<_>>();
    args.extend(paths.iter().map(OsString::as_os_str));
    let output = git.run(GitRequest {
        root: Some(root),
        args: &args,
        input: None,
        editor: None,
    })?;
    if !output.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 读取历史 diff 失败。",
            &output,
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
