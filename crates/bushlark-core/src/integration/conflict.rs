use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use crate::git::{exact_pathspec, io_failed};
use crate::{CommandError, GitRequest, HeadState, WorktreeSession};

use super::{checked, stale, unavailable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    File,
    SymbolicLink,
    Submodule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictFile {
    pub path: String,
    pub kind: ConflictKind,
    pub base: Option<Vec<u8>>,
    pub ours: Option<Vec<u8>>,
    pub theirs: Option<Vec<u8>>,
    pub working: Option<Vec<u8>>,
    file_id: String,
    worktree_id: String,
    head: HeadState,
    path_bytes: OsString,
    working_mode: Option<u32>,
    stages: Vec<u8>,
}

#[derive(Clone, Debug)]
pub enum ConflictChoice {
    Ours,
    Theirs,
    Edited(String),
    Working,
    Delete,
}

impl WorktreeSession {
    pub fn read_conflict(&self, file_id: &str) -> Result<ConflictFile, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.conflict_file(file_id)
    }

    fn conflict_file(&self, file_id: &str) -> Result<ConflictFile, CommandError> {
        self.ensure_open()?;
        let state = self.read_state()?;
        let file = state
            .file(file_id)
            .filter(|file| file.view.unmerged)
            .ok_or_else(stale)?;
        let spec = exact_pathspec(&file.path);
        let stages = self.conflict_git(&["ls-files", "--unmerged", "-z", "--"], &spec)?;
        let mut base = None;
        let mut ours = None;
        let mut theirs = None;
        let mut kind = None;
        for entry in stages
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
        {
            let tab = entry
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or_else(stale)?;
            if &entry[tab + 1..] != file.path.as_encoded_bytes() {
                return Err(stale());
            }
            let header = std::str::from_utf8(&entry[..tab]).map_err(|_| stale())?;
            let mut fields = header.split(' ');
            let mode = match fields.next() {
                Some("100644" | "100755") => ConflictKind::File,
                Some("120000") => ConflictKind::SymbolicLink,
                Some("160000") => ConflictKind::Submodule,
                _ => return Err(unavailable("不支持该冲突文件模式。")),
            };
            if kind.replace(mode).is_some_and(|previous| previous != mode) {
                return Err(unavailable("文件类型冲突请先用 Git 解决。"));
            }
            let oid = fields.next().ok_or_else(stale)?;
            let side = match fields.next() {
                Some("1") => &mut base,
                Some("2") => &mut ours,
                Some("3") => &mut theirs,
                _ => return Err(stale()),
            };
            *side = Some(if mode == ConflictKind::Submodule {
                oid.as_bytes().to_vec()
            } else {
                self.integration_git(&["cat-file", "blob", oid])?
            });
        }
        let kind = kind.ok_or_else(stale)?;
        let path = self.root.join(&file.path);
        let parent = path.parent().ok_or_else(stale)?;
        if parent.canonicalize().map_err(io_failed)? != parent {
            return Err(unavailable("冲突路径经过符号链接，请在终端解决。"));
        }
        let (working, working_mode) = match fs::symlink_metadata(&path) {
            Ok(meta) if kind == ConflictKind::Submodule && meta.is_dir() => (None, None),
            Ok(meta) if kind == ConflictKind::File && meta.is_file() => {
                (Some(fs::read(&path).map_err(io_failed)?), Some(meta.mode()))
            }
            Ok(meta) if kind == ConflictKind::SymbolicLink && meta.is_symlink() => {
                let target = fs::read_link(&path).map_err(io_failed)?;
                (
                    Some(target.as_os_str().as_encoded_bytes().to_vec()),
                    Some(meta.mode()),
                )
            }
            Ok(_) => return Err(unavailable("工作区文件类型与冲突记录不一致。")),
            Err(error) if error.kind() == ErrorKind::NotFound => (None, None),
            Err(error) => return Err(io_failed(error)),
        };
        Ok(ConflictFile {
            path: file.view.path.clone(),
            kind,
            working_mode,
            base,
            ours,
            theirs,
            working,
            file_id: file_id.to_owned(),
            worktree_id: self.id.clone(),
            head: state.head.clone(),
            path_bytes: file.path.clone(),
            stages,
        })
    }

    pub fn resolve_conflict(
        &self,
        file: &ConflictFile,
        choice: ConflictChoice,
    ) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        if self.conflict_file(&file.file_id)? != *file {
            return Err(stale());
        }
        self.ensure_open()?;
        diff.active = None;
        if file.kind == ConflictKind::Submodule {
            let selected = match choice {
                ConflictChoice::Ours => file.ours.as_deref(),
                ConflictChoice::Theirs => file.theirs.as_deref(),
                ConflictChoice::Delete => None,
                _ => return Err(unavailable("请选择子模块提交。")),
            };
            // Resolve only the parent index. The nested worktree may contain unrelated edits.
            let mut entry = b"0 ".to_vec();
            let width = file
                .ours
                .as_ref()
                .or(file.theirs.as_ref())
                .or(file.base.as_ref())
                .ok_or_else(stale)?
                .len();
            entry.extend(std::iter::repeat_n(b'0', width));
            entry.push(b'\t');
            entry.extend_from_slice(file.path_bytes.as_encoded_bytes());
            entry.push(0);
            if let Some(oid) = selected {
                entry.extend_from_slice(b"160000 ");
                entry.extend_from_slice(oid);
                entry.push(b'\t');
                entry.extend_from_slice(file.path_bytes.as_encoded_bytes());
                entry.push(0);
            }
            checked(self.git.run(GitRequest {
                root: Some(&self.root),
                args: &["update-index", "-z", "--index-info"].map(OsStr::new),
                input: Some(&entry),
                editor: None,
            })?)?;
            return Ok(());
        }
        let spec = exact_pathspec(&file.path_bytes);
        let from_stage = match choice {
            ConflictChoice::Ours if file.ours.is_some() => Some("--ours"),
            ConflictChoice::Theirs if file.theirs.is_some() => Some("--theirs"),
            ConflictChoice::Edited(text) => {
                if file.kind != ConflictKind::File {
                    return Err(unavailable("符号链接冲突只能选择已有版本。"));
                }
                write_result(&self.root.join(&file.path_bytes), text.as_bytes())?;
                None
            }
            ConflictChoice::Working => {
                if file.working.is_none() {
                    return Err(unavailable("工作区文件不存在，请明确选择删除。"));
                }
                None
            }
            ConflictChoice::Ours | ConflictChoice::Theirs | ConflictChoice::Delete => {
                self.conflict_git(&["rm", "-f", "--"], &spec)?;
                return Ok(());
            }
        };
        if let Some(side) = from_stage {
            self.conflict_git(&["checkout", side, "--"], &spec)?;
        }
        self.conflict_git(&["add", "--"], &spec)?;
        Ok(())
    }

    fn conflict_git(&self, command: &[&str], spec: &OsStr) -> Result<Vec<u8>, CommandError> {
        let mut args = command.iter().map(OsStr::new).collect::<Vec<_>>();
        args.push(spec);
        checked(self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input: None,
            editor: None,
        })?)
    }
}

fn write_result(path: &Path, bytes: &[u8]) -> Result<(), CommandError> {
    let temp = path.with_file_name(format!(".bushlark-merge-{}", std::process::id()));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .map_err(io_failed)?;
    let result = (|| {
        out.write_all(bytes)?;
        match fs::symlink_metadata(path) {
            Ok(metadata) => out.set_permissions(metadata.permissions())?,
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::rename(&temp, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(temp);
        return Err(io_failed(error));
    }
    Ok(())
}
