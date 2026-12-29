use std::ffi::{OsStr, OsString};
use std::fmt::Write;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::documents::TextBlob;
use crate::git::{CommandError, GitRunner, line, run};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HeadState {
    Attached { branch: String, oid: String },
    Detached { oid: String },
    Unborn { branch: String },
}

impl HeadState {
    pub fn oid(&self) -> Option<&str> {
        match self {
            Self::Attached { oid, .. } | Self::Detached { oid } => Some(oid),
            Self::Unborn { .. } => None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeSummary {
    pub worktree_id: String,
    pub root_path: String,
    pub git_version: String,
    pub head: HeadState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeSnapshot {
    pub worktree_id: String,
    pub head: HeadState,
    pub files: Vec<ChangedFile>,
    pub rebase: RebaseState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub id: String,
    pub path: String,
    pub index_status: char,
    pub worktree_status: char,
    pub unmerged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RebaseState {
    Idle,
    Conflicted {
        #[serde(rename = "fileIds")]
        file_ids: Vec<String>,
    },
    CanContinue,
}

pub(crate) struct WorktreeState {
    pub(crate) head: HeadState,
    pub(crate) files: Vec<FileEntry>,
    pub(crate) rebase: RebaseState,
}

impl WorktreeState {
    pub(crate) fn read(git: &dyn GitRunner, root: &Path) -> Result<Self, CommandError> {
        let status = run(
            git,
            Some(root),
            &["status", "--porcelain=v2", "--untracked-files=all", "-z"],
        )?;
        if !status.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "Git 读取工作树状态失败。",
                &status,
            ));
        }
        let files = parse_status(&status.stdout)?;
        Ok(Self {
            head: read_head(git, root)?,
            rebase: read_rebase(git, root, &files)?,
            files,
        })
    }

    pub(crate) fn file(&self, id: &str) -> Option<&FileEntry> {
        self.files.iter().find(|file| file.view.id == id)
    }

    pub(crate) fn snapshot(self, worktree_id: &str) -> WorktreeSnapshot {
        WorktreeSnapshot {
            worktree_id: worktree_id.to_owned(),
            head: self.head,
            files: self.files.into_iter().map(|file| file.view).collect(),
            rebase: self.rebase,
        }
    }
}

pub(crate) fn open_root(git: &dyn GitRunner, path: &Path) -> Result<PathBuf, CommandError> {
    if path.as_os_str().is_empty() {
        return Err(CommandError::new("invalid_request", "工作树路径不能为空。"));
    }
    let root = run(git, Some(path), &["rev-parse", "--show-toplevel"])?;
    if !root.status.success() {
        return Err(CommandError::from_git(
            "not_worktree",
            "所选目录不属于 Git 工作树。",
            &root,
        ));
    }
    let path = PathBuf::from(OsString::from_vec(line(&root.stdout).to_vec()));
    if !path.is_absolute() {
        return Err(CommandError::new(
            "git_failed",
            "Git 未返回工作树的绝对路径。",
        ));
    }
    Ok(path)
}

pub(crate) fn read_head(git: &dyn GitRunner, root: &Path) -> Result<HeadState, CommandError> {
    let reference = run(git, Some(root), &["symbolic-ref", "--quiet", "HEAD"])?;
    let branch = if reference.status.success() {
        let full_ref = line(&reference.stdout);
        Some((
            OsStr::from_bytes(full_ref),
            String::from_utf8_lossy(full_ref.strip_prefix(b"refs/heads/").unwrap_or(full_ref))
                .into_owned(),
        ))
    } else if reference.status.code() == Some(1) {
        None
    } else {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 读取 HEAD 引用失败。",
            &reference,
        ));
    };

    let commit = run(
        git,
        Some(root),
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
    )?;
    if commit.status.success() {
        let oid = String::from_utf8_lossy(line(&commit.stdout)).into_owned();
        return Ok(match branch {
            Some((_, branch)) => HeadState::Attached { branch, oid },
            None => HeadState::Detached { oid },
        });
    }

    if let Some((reference_name, branch)) = branch
        && commit.status.code() == Some(1)
    {
        let verify = git.run(crate::git::GitRequest {
            root: Some(root),
            args: &[
                OsStr::new("for-each-ref"),
                OsStr::new("--format=%(refname)"),
                OsStr::new("--"),
                reference_name,
            ],
            input: None,
            editor: None,
        })?;
        if verify.status.success()
            && verify.stderr.is_empty()
            && !verify
                .stdout
                .split(|byte| *byte == b'\n')
                .any(|name| name == reference_name.as_bytes())
        {
            return Ok(HeadState::Unborn { branch });
        }
    }
    Err(CommandError::from_git(
        "git_failed",
        "Git 读取 HEAD 提交失败。",
        &commit,
    ))
}

pub(crate) struct FileEntry {
    pub(crate) path: OsString,
    pub(crate) renamed_from: Option<OsString>,
    pub(crate) view: ChangedFile,
    pub(crate) can_stage: bool,
    pub(crate) versions: Option<FileVersions>,
}

pub(crate) struct FileVersions {
    pub(crate) head: Option<TextBlob>,
    pub(crate) index: Option<TextBlob>,
    pub(crate) index_mode: u32,
    pub(crate) worktree_text: bool,
}

fn parse_status(bytes: &[u8]) -> Result<Vec<FileEntry>, CommandError> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = bytes.strip_suffix(b"\0").ok_or_else(malformed_status)?;
    let mut entries = bytes.split(|byte| *byte == 0);
    let mut files = Vec::new();
    while let Some(entry) = entries.next() {
        let file = match entry.first() {
            Some(b'1') => tracked_file(entry, 9, None)?,
            Some(b'2') => {
                let source = entries.next().ok_or_else(malformed_status)?;
                tracked_file(entry, 10, Some(OsStr::from_bytes(source).to_owned()))?
            }
            Some(b'u') => tracked_file(entry, 11, None)?,
            Some(b'?') => {
                let path = entry.strip_prefix(b"? ").ok_or_else(malformed_status)?;
                file_entry(b'?', b"??", path, None, false, None)?
            }
            _ => return Err(malformed_status()),
        };
        files.push(file);
    }
    Ok(files)
}

fn tracked_file(
    entry: &[u8],
    field_count: usize,
    renamed_from: Option<OsString>,
) -> Result<FileEntry, CommandError> {
    let fields = entry
        .splitn(field_count, |byte| *byte == b' ')
        .collect::<Vec<_>>();
    if fields.len() != field_count {
        return Err(malformed_status());
    }
    let kind = entry[0];
    let index_mode = fields[4];
    let worktree_mode = fields[5];
    let normal = matches!(kind, b'1' | b'2');
    let can_stage = normal
        && fields[1].get(1) == Some(&b'M')
        && matches!(index_mode, b"100644" | b"100755")
        && index_mode == worktree_mode;
    let versions = normal.then(|| FileVersions {
        head: TextBlob::from_git(fields[3], fields[6]),
        index: TextBlob::from_git(index_mode, fields[7]),
        index_mode: match index_mode {
            b"100644" => 0o100644,
            b"100755" => 0o100755,
            _ => 0,
        },
        worktree_text: matches!(worktree_mode, b"000000" | b"100644" | b"100755"),
    });
    file_entry(
        kind,
        fields[1],
        fields[field_count - 1],
        renamed_from,
        can_stage,
        versions,
    )
}

fn file_entry(
    kind: u8,
    status: &[u8],
    path: &[u8],
    renamed_from: Option<OsString>,
    can_stage: bool,
    versions: Option<FileVersions>,
) -> Result<FileEntry, CommandError> {
    let [index_status, worktree_status] = status else {
        return Err(malformed_status());
    };
    if path.is_empty() {
        return Err(malformed_status());
    }
    let mut id = String::with_capacity(1 + path.len() * 2);
    id.push(char::from(kind));
    for byte in path {
        write!(&mut id, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(FileEntry {
        path: OsStr::from_bytes(path).to_owned(),
        renamed_from,
        view: ChangedFile {
            id,
            path: String::from_utf8_lossy(path).into_owned(),
            index_status: char::from(*index_status),
            worktree_status: char::from(*worktree_status),
            unmerged: kind == b'u',
        },
        can_stage,
        versions,
    })
}

fn malformed_status() -> CommandError {
    CommandError::new("git_failed", "Git 返回了不完整的工作树状态。")
}

fn read_rebase(
    git: &dyn GitRunner,
    root: &Path,
    files: &[FileEntry],
) -> Result<RebaseState, CommandError> {
    let path = run(
        git,
        Some(root),
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "rebase-merge",
        ],
    )?;
    if !path.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 读取 rebase 状态路径失败。",
            &path,
        ));
    }
    let path = Path::new(OsStr::from_bytes(line(&path.stdout)));
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(RebaseState::Idle),
        _ => {
            return Err(CommandError::new(
                "git_failed",
                "无法读取 rebase 状态目录。",
            ));
        }
    }
    let file_ids = files
        .iter()
        .filter(|file| file.view.unmerged)
        .map(|file| file.view.id.clone())
        .collect::<Vec<_>>();
    if file_ids.is_empty() {
        Ok(RebaseState::CanContinue)
    } else {
        Ok(RebaseState::Conflicted { file_ids })
    }
}
