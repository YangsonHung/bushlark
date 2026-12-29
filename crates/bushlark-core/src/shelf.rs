use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::documents::read_worktree_documents;
use crate::git::{line, run};
use crate::{CommandError, GitRequest, HeadState, WorktreeSession, read_patch};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfPreview {
    pub patch: String,
    pub paths: Vec<String>,
    ids: Vec<String>,
    head: HeadState,
    worktree_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfEntry {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub file_count: usize,
    path: PathBuf,
    revision: u64,
}

fn stale() -> CommandError {
    CommandError::new("stale_selection", "工作区或搁置记录已变化，请刷新后重试。")
}

fn storage(error: std::io::Error) -> CommandError {
    CommandError::new("shelf_failed", format!("无法访问搁置记录：{error}"))
}

fn invalid_entry() -> CommandError {
    CommandError::new("shelf_failed", "搁置记录格式或存储路径无效。")
}

fn now() -> Result<u128, CommandError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|t| t.as_nanos())
        .map_err(|_| invalid_entry())
}

fn load(path: &Path) -> Result<(ShelfEntry, String), CommandError> {
    let id = path
        .file_stem()
        .and_then(OsStr::to_str)
        .ok_or_else(invalid_entry)?;
    let stamp = id.parse::<u128>().map_err(|_| invalid_entry())?;
    let metadata = fs::symlink_metadata(path).map_err(storage)?;
    if !metadata.is_file() || metadata.mode() & 0o077 != 0 {
        return Err(invalid_entry());
    }
    let mut file = File::open(path).map_err(storage)?;
    let opened = file.metadata().map_err(storage)?;
    if opened.ino() != metadata.ino() || opened.dev() != metadata.dev() {
        return Err(stale());
    }
    let mut data = String::new();
    file.read_to_string(&mut data).map_err(storage)?;
    let (title, patch) = data.split_once('\n').ok_or_else(invalid_entry)?;
    if title.is_empty() || !patch.starts_with("diff --git ") {
        return Err(invalid_entry());
    }
    let mut hash = DefaultHasher::new();
    data.hash(&mut hash);
    let entry = ShelfEntry {
        id: id.to_owned(),
        title: title.to_owned(),
        created_at: (stamp / 1_000_000_000) as i64,
        file_count: patch
            .lines()
            .filter(|line| line.starts_with("diff --git "))
            .count(),
        path: path.to_owned(),
        revision: hash.finish(),
    };
    Ok((entry, patch.to_owned()))
}

fn save(path: &Path, title: &str, patch: &str) -> Result<(), CommandError> {
    let title = title.trim();
    if title.is_empty() || title.contains(['\n', '\r', '\0']) {
        return Err(CommandError::new("invalid_request", "请输入单行搁置名称。"));
    }
    let temporary = path.with_extension("writing");
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(storage)?;
    let result = (|| {
        writeln!(file, "{title}")?;
        file.write_all(patch.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(temporary);
        return Err(storage(error));
    }
    Ok(())
}

impl WorktreeSession {
    fn shelf_dir(&self, create: bool) -> Result<PathBuf, CommandError> {
        self.ensure_open()?;
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &["rev-parse", "--absolute-git-dir"],
        )?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法定位工作树的 Git 目录。",
                &output,
            ));
        }
        let root = Path::new(OsStr::from_bytes(line(&output.stdout)));
        let dir = root.join("bushlark-shelves");
        if create {
            match fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(storage(error)),
            }
        }
        match fs::symlink_metadata(&dir) {
            Ok(info) if info.is_dir() && info.mode() & 0o077 == 0 => Ok(dir),
            Ok(_) => Err(invalid_entry()),
            Err(error) if !create && error.kind() == ErrorKind::NotFound => Ok(dir),
            Err(error) => Err(storage(error)),
        }
    }

    pub fn preview_shelf(&self, selected_ids: &[String]) -> Result<ShelfPreview, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.shelf_preview(selected_ids)
    }

    fn shelf_preview(&self, selected_ids: &[String]) -> Result<ShelfPreview, CommandError> {
        self.ensure_open()?;
        if selected_ids.is_empty() {
            return Err(CommandError::new("invalid_request", "请选择要搁置的文件。"));
        }
        let state = self.read_state()?;
        let mut seen = HashSet::new();
        let mut patch = Vec::new();
        let mut paths = Vec::new();
        for id in selected_ids {
            let file = state.file(id).ok_or_else(stale)?;
            if !seen.insert(id) {
                return Err(CommandError::new("invalid_request", "所选文件重复。"));
            }
            if !file.can_stage {
                return Err(CommandError::new(
                    "action_unavailable",
                    "只能搁置已跟踪普通文本文件的未暂存修改。",
                ));
            }
            let bytes = read_patch(self.git.as_ref(), &self.root, file, false)?;
            let (_, documents) =
                read_worktree_documents(self.git.as_ref(), &self.root, file, &[], &bytes)?;
            let Some(documents) = documents else {
                return Err(CommandError::new(
                    "action_unavailable",
                    "仅支持搁置 UTF-8 文本修改。",
                ));
            };
            let path = self.root.join(&file.path);
            if path.canonicalize().map_err(storage)? != path
                || fs::read(&path).map_err(storage)? != documents.after.as_bytes()
            {
                return Err(CommandError::new(
                    "action_unavailable",
                    "工作区内容与 Git 补丁不一致，无法无损搁置。",
                ));
            }
            patch.extend(bytes);
            paths.push(file.view.path.clone());
        }
        Ok(ShelfPreview {
            patch: String::from_utf8(patch).map_err(|_| invalid_entry())?,
            paths,
            ids: selected_ids.to_vec(),
            head: state.head,
            worktree_id: self.id.clone(),
        })
    }

    pub(crate) fn apply_saved_patch(
        &self,
        patch: &str,
        options: &[&str],
    ) -> Result<Vec<u8>, CommandError> {
        let mut args = vec!["apply", "--whitespace=nowarn", "--no-ignore-space-change"];
        args.extend_from_slice(options);
        args.push("-");
        let args = args.into_iter().map(OsStr::new).collect::<Vec<_>>();
        self.shelf_git(&args, Some(patch.as_bytes()))
    }

    fn shelf_git(&self, args: &[&OsStr], input: Option<&[u8]>) -> Result<Vec<u8>, CommandError> {
        self.ensure_open()?;
        let output = self.git.run(GitRequest {
            root: Some(&self.root),
            args,
            input,
            editor: None,
        })?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "Git 无法应用补丁。",
                &output,
            ));
        }
        Ok(output.stdout)
    }

    pub(crate) fn verify_shelf_baselines(&self, patch: &str) -> Result<(), CommandError> {
        let stats = self.apply_saved_patch(patch, &["--numstat", "-z"])?;
        let mut paths = stats
            .strip_suffix(&[0])
            .ok_or_else(invalid_entry)?
            .split(|byte| *byte == 0);
        for header in patch.lines().filter_map(|line| line.strip_prefix("index ")) {
            let (old, _) = header.split_once("..").ok_or_else(invalid_entry)?;
            if old.is_empty() || !old.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(invalid_entry());
            }
            let path = paths
                .next()
                .and_then(|row| row.splitn(3, |byte| *byte == b'\t').nth(2))
                .ok_or_else(invalid_entry)?;
            let path = OsStr::from_bytes(path);
            let absolute = self.root.join(path);
            if !absolute.starts_with(&self.root)
                || absolute.canonicalize().map_err(storage)? != absolute
                || !absolute.is_file()
            {
                return Err(stale());
            }
            let mut index = OsString::from(":0:");
            index.push(path);
            let source = format!("{old}^{{blob}}");
            let refs = self.shelf_git(
                &[
                    OsStr::new("rev-parse"),
                    OsStr::new("--revs-only"),
                    OsStr::new("--no-flags"),
                    OsStr::new(&source),
                    &index,
                    OsStr::new("--"),
                ],
                None,
            )?;
            let mut oids = line(&refs).split(|byte| *byte == b'\n');
            let expected = oids.next().ok_or_else(invalid_entry)?;
            if oids.next() != Some(expected) {
                return Err(stale());
            }
            let working = self.shelf_git(
                &[
                    OsStr::new("hash-object"),
                    OsStr::new("--no-filters"),
                    OsStr::new("--"),
                    path,
                ],
                None,
            )?;
            if line(&working) != expected {
                return Err(stale());
            }
        }
        if paths.next().is_some() {
            return Err(invalid_entry());
        }
        Ok(())
    }

    pub fn shelve(&self, expected: &ShelfPreview, title: &str) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        if self.shelf_preview(&expected.ids)? != *expected {
            return Err(stale());
        }
        self.apply_saved_patch(&expected.patch, &["--reverse", "--check"])?;
        let path = self.shelf_dir(true)?.join(format!("{}.shelf", now()?));
        save(&path, title, &expected.patch)?;
        diff.active = None;
        self.apply_saved_patch(&expected.patch, &["--reverse"])
            .map(|_| ())
            .map_err(|mut error| {
                error.message = format!("补丁已保存，工作区撤回未完成。{}", error.message);
                error
            })
    }

    pub fn list_shelves(&self) -> Result<Vec<ShelfEntry>, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        let dir = self.shelf_dir(false)?;
        let files = match fs::read_dir(dir) {
            Ok(files) => files,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(vec![]),
            Err(error) => return Err(storage(error)),
        };
        let mut entries = Vec::new();
        for file in files {
            let path = file.map_err(storage)?.path();
            if path.extension() == Some(OsStr::new("shelf")) {
                entries.push(load(&path)?.0);
            }
        }
        entries.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(entries)
    }

    pub(crate) fn shelf_contents(&self, expected: &ShelfEntry) -> Result<String, CommandError> {
        if expected.path.parent() != Some(self.shelf_dir(false)?.as_path()) {
            return Err(stale());
        }
        let (entry, patch) = load(&expected.path)?;
        if &entry != expected {
            return Err(stale());
        }
        Ok(patch)
    }

    pub fn read_shelf(&self, entry: &ShelfEntry) -> Result<String, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.shelf_contents(entry)
    }

    pub fn rename_shelf(&self, entry: &ShelfEntry, title: &str) -> Result<(), CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        let patch = self.shelf_contents(entry)?;
        save(&entry.path, title, &patch)
    }

    pub fn delete_shelf(&self, entry: &ShelfEntry) -> Result<(), CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.shelf_contents(entry)?;
        fs::remove_file(&entry.path).map_err(storage)
    }

    pub fn restore_shelf(&self, entry: &ShelfEntry, keep: bool) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        let patch = self.shelf_contents(entry)?;
        self.verify_shelf_baselines(&patch)?;
        self.apply_saved_patch(&patch, &["--check"])?;
        diff.active = None;
        self.apply_saved_patch(&patch, &[])?;
        if !keep {
            self.shelf_contents(entry)
                .and_then(|_| fs::remove_file(&entry.path).map_err(storage))
                .map_err(|mut error| {
                    error.message = format!("补丁已恢复，但未能删除搁置记录。{}", error.message);
                    error
                })?;
        }
        Ok(())
    }
}
