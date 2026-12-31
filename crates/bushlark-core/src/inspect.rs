mod blame;
pub use blame::{Annotation, AnnotationRow, FileRevision, align_annotations};

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::ops::Range;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use crate::diff::read_patch;
use crate::git::{CommandError, GitRequest, ObjectView, line, run};
use crate::{HeadState, WorktreeSession};

#[derive(Clone, Debug)]
pub struct WorkingCopy {
    pub text: String,
    pub path: String,
    worktree_id: String,
    disk_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct CommitIdentity {
    pub email: String,
    pub committer: String,
    pub branches: Vec<String>,
}

pub struct SignatureVerification {
    pub verified: bool,
    pub detail: String,
}

#[derive(Clone, Copy, Default)]
pub enum Whitespace {
    #[default]
    Exact,
    IgnoreAmount,
    IgnoreAll,
    IgnoreEol,
}

pub enum CompareTarget<'a> {
    Path(&'a Path),
    Clipboard(&'a str),
}

fn file_error(error: std::io::Error) -> CommandError {
    CommandError::new("file_error", error.to_string())
}

fn relative_file(path: &str) -> Result<(), CommandError> {
    if path.is_empty()
        || path.contains('\0')
        || Path::new(path)
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(CommandError::new("invalid_request", "请选择仓库中的文件。"));
    }
    Ok(())
}

impl WorktreeSession {
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn common_dir(&self) -> Result<PathBuf, CommandError> {
        self.ensure_open()?;
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法定位 Git 目录。",
                &output,
            ));
        }
        fs::canonicalize(OsStr::from_bytes(line(&output.stdout))).map_err(file_error)
    }

    pub(crate) fn inspect(&self, args: &[&str]) -> Result<String, CommandError> {
        self.ensure_open()?;
        let output = run(self.git.as_ref(), Some(&self.root), args)?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法读取 Git 数据。",
                &output,
            ));
        }
        String::from_utf8(output.stdout).map_err(|_| invalid_encoding())
    }

    pub fn resolve_commit(&self, revision: &str) -> Result<String, CommandError> {
        let name = format!("{}^{{commit}}", revision.trim());
        let oid = self.inspect(&["rev-parse", "--verify", "--end-of-options", &name])?;
        Ok(oid.trim_end().to_owned())
    }

    /// A checkout may include team settings. Keep the local workspace file
    /// out of the index, even when an existing .gitignore is customized.
    pub fn check_project_settings(&self) -> Result<(), CommandError> {
        let dir = self.root.join(".bushlark");
        let workspace = ".bushlark/workspace.json";
        if dir.is_symlink() || dir.join(".git").exists() {
            return Err(CommandError::new("invalid_path", ".bushlark"));
        }
        let ignore = ".bushlark/.gitignore";
        let tracked = self.inspect(&["ls-files", "-z", "--", workspace, ignore])?;
        if tracked.split('\0').any(|path| path == workspace) {
            return Err(CommandError::new(
                "tracked_file",
                "Git 正在跟踪 .bushlark/workspace.json。",
            ));
        }
        if dir.join(".gitignore").is_file() {
            let output = run(
                self.git.as_ref(),
                Some(&self.root),
                &["check-ignore", "-q", "--", workspace],
            )?;
            if !output.status.success() {
                return Err(CommandError::new(
                    "not_ignored",
                    ".bushlark/.gitignore 未排除 workspace.json。",
                ));
            }
        } else if tracked.split('\0').any(|path| path == ignore) {
            return Err(CommandError::new(
                "tracked_file",
                "Git 正在跟踪已删除的 .bushlark/.gitignore。",
            ));
        }
        Ok(())
    }

    pub fn commit_parents(&self, revision: &str) -> Result<Vec<String>, CommandError> {
        let oid = self.resolve_commit(revision)?;
        let record = self.inspect(&["rev-list", "--parents", "-n", "1", &oid, "--"])?;
        Ok(record
            .split_whitespace()
            .skip(1)
            .map(str::to_owned)
            .collect())
    }

    pub fn commit_identity(&self, oid: &str) -> Result<CommitIdentity, CommandError> {
        let oid = self.resolve_commit(oid)?;
        let authors = self.inspect(&[
            "show",
            "-s",
            "--no-show-signature",
            "--no-notes",
            "--format=%ae%x00%cn <%ce>",
            &oid,
            "--",
        ])?;
        let (email, committer) = authors
            .trim_end()
            .split_once('\0')
            .ok_or_else(|| CommandError::new("git_failed", "Git 返回的提交者信息不完整。"))?;
        let refs = self.inspect(&[
            "for-each-ref",
            "--format=%(refname:short)",
            "--contains",
            &oid,
            "refs/heads/",
            "refs/remotes/",
        ])?;
        Ok(CommitIdentity {
            email: email.into(),
            committer: committer.into(),
            branches: refs.lines().map(str::to_owned).collect(),
        })
    }

    pub fn verify_commit_signature(
        &self,
        revision: &str,
    ) -> Result<SignatureVerification, CommandError> {
        let oid = self.resolve_commit(revision)?;
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &["verify-commit", &oid],
        )?;
        Ok(SignatureVerification {
            verified: output.status.success(),
            detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }

    pub fn commit_patch(&self, revision: &str) -> Result<String, CommandError> {
        let oid = self.resolve_commit(revision)?;
        self.revision_patch(&oid, false, ObjectView::Repository)
    }

    pub(crate) fn revision_patch(
        &self,
        oid: &str,
        reverse: bool,
        view: ObjectView,
    ) -> Result<String, CommandError> {
        let mut args = vec![
            "show",
            "--format=",
            "--root",
            "--first-parent",
            "--find-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--binary",
            "--full-index",
            "--no-notes",
            "--no-show-signature",
        ];
        if view == ObjectView::Original {
            args.insert(0, "--no-replace-objects");
        }
        if reverse {
            args.push("-R");
        }
        args.extend([oid, "--"]);
        self.inspect(&args)
    }

    pub fn compare(
        &self,
        from: &str,
        to: Option<&str>,
        path: Option<&str>,
        space: Whitespace,
    ) -> Result<String, CommandError> {
        let base = self.resolve_commit(from)?;
        let target = to.map(|r| self.resolve_commit(r)).transpose()?;
        let mut args = vec![
            "--literal-pathspecs",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--binary",
            "--find-renames",
        ];
        match space {
            Whitespace::Exact => {}
            Whitespace::IgnoreAmount => args.push("--ignore-space-change"),
            Whitespace::IgnoreAll => args.push("--ignore-all-space"),
            Whitespace::IgnoreEol => args.push("--ignore-space-at-eol"),
        }
        args.push(&base);
        args.extend(target.as_deref());
        args.push("--");
        if let Some(path) = path {
            relative_file(path)?;
            args.push(path);
        }
        self.inspect(&args)
    }

    pub fn combined_changes(&self) -> Result<String, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let mut patch = match state.head {
            HeadState::Unborn { .. } => {
                let empty = self.inspect(&["hash-object", "-t", "tree", "/dev/null"])?;
                self.inspect(&[
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--binary",
                    empty.trim(),
                    "--",
                ])?
            }
            _ => self.compare("HEAD", None, None, Whitespace::Exact)?,
        };
        for file in state
            .files
            .iter()
            .filter(|file| file.view.worktree_status == '?')
        {
            let bytes = read_patch(self.git.as_ref(), &self.root, file, false)?;
            patch.push_str(std::str::from_utf8(&bytes).map_err(|_| invalid_encoding())?);
        }
        Ok(patch)
    }

    pub fn selected_history_lines(
        &self,
        revision: &str,
        path: &str,
        text: &str,
        selection: Range<usize>,
    ) -> Result<Option<(usize, usize)>, CommandError> {
        let bytes = self.revision_file(revision, Path::new(path))?;
        let baseline = std::str::from_utf8(&bytes).map_err(|_| invalid_encoding())?;
        if selection.start > selection.end || selection.end > text.len() || text.is_empty() {
            return Ok(None);
        }
        // An empty last editor row sits after the last line Git can annotate.
        let line_at = |byte: usize| {
            text.as_bytes()[..byte.min(text.len() - 1)]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
        };
        let start = line_at(selection.start);
        let end = line_at(selection.end.saturating_sub(1).max(selection.start)) + 1;
        let diff = similar::TextDiff::from_lines(baseline, text);
        let mut first = None;
        let mut last = 0;
        for op in diff.ops() {
            let (_, old, new) = op.as_tag_tuple();
            if new.start >= end {
                break;
            }
            if old.is_empty() || new.is_empty() || new.end <= start {
                continue;
            }
            let mapped = if old.len() == new.len() {
                old.start + start.saturating_sub(new.start)
                    ..old.start + (new.end.min(end) - new.start)
            } else {
                old
            };
            first.get_or_insert(mapped.start + 1);
            last = mapped.end;
        }
        Ok(first.map(|start| (start, last)))
    }

    pub fn working_copy(&self, file_id: &str) -> Result<WorkingCopy, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let file = state
            .file(file_id)
            .filter(|file| !file.view.unmerged && file.view.worktree_status != 'D')
            .ok_or_else(|| {
                CommandError::new("stale_selection", "文件状态已改变，请刷新后重试。")
            })?;
        self.load_file(Path::new(&file.path))
    }

    pub fn repository_files(&self, revision: Option<&str>) -> Result<Vec<PathBuf>, CommandError> {
        self.ensure_open()?;
        let revision = revision.map(|name| self.resolve_commit(name)).transpose()?;
        let args: &[&str] = match revision.as_deref() {
            Some(oid) => &[
                "ls-tree",
                "-r",
                "-z",
                "--name-only",
                "--full-tree",
                oid,
                "--",
            ],
            None => &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "--deduplicate",
                "-z",
            ],
        };
        let output = run(self.git.as_ref(), Some(&self.root), args)?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法列出仓库文件。",
                &output,
            ));
        }
        let mut paths = output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| PathBuf::from(OsString::from_vec(path.to_vec())))
            .collect::<Vec<_>>();
        paths.sort_unstable();
        paths.dedup();
        Ok(paths)
    }

    /// The project browser can show an empty, untracked directory before
    /// its first file exists. Keep these out of revision and path filters.
    pub fn project_directories(&self) -> Result<Vec<String>, CommandError> {
        self.ensure_open()?;
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &[
                "ls-files",
                "--others",
                "--directory",
                "--exclude-standard",
                "-z",
            ],
        )?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法读取项目目录。",
                &output,
            ));
        }
        Ok(output
            .stdout
            .split(|b| *b == 0)
            .filter_map(|name| name.strip_suffix(b"/"))
            .filter(|name| *name != b".bushlark")
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect())
    }

    pub fn create_project_entry(&self, name: &str, directory: bool) -> Result<(), CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        relative_file(name)?;
        let mut target = self.root.clone();
        for part in name.split('/') {
            if part.is_empty()
                || part == "."
                || part.eq_ignore_ascii_case(".git")
                || part.eq_ignore_ascii_case(".bushlark")
            {
                return Err(CommandError::new(
                    "invalid_request",
                    "请选择仓库内的普通路径。",
                ));
            }
            target.push(part);
            if target.is_symlink() || target.join(".git").exists() {
                return Err(CommandError::new(
                    "invalid_request",
                    "不能通过链接或其他工作树创建文件。",
                ));
            }
        }
        if self.submodule_at_path(name)? {
            return Err(CommandError::new(
                "invalid_request",
                "请打开对应的子模块后再创建文件。",
            ));
        }
        if directory {
            fs::create_dir(target).map_err(file_error)?;
        } else {
            fs::File::create_new(target).map_err(file_error)?;
        }
        Ok(())
    }

    pub fn revision_file(&self, revision: &str, relative: &Path) -> Result<Vec<u8>, CommandError> {
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(CommandError::new("invalid_request", "请选择仓库内的文件。"));
        }
        let mut spec = OsString::from(format!("{}:", self.resolve_commit(revision)?));
        spec.push(relative);
        let output = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &[OsStr::new("cat-file"), OsStr::new("blob"), &spec],
            input: None,
            editor: None,
        })?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法读取此版本的文件。",
                &output,
            ));
        }
        Ok(output.stdout)
    }

    pub fn compare_paths(
        &self,
        left: &Path,
        other: CompareTarget<'_>,
    ) -> Result<String, CommandError> {
        self.ensure_open()?;
        if !left.is_absolute() || matches!(other,CompareTarget::Path(p) if !p.is_absolute()) {
            return Err(CommandError::new("invalid_request", "请选择两个比较对象。"));
        }
        let mut args = [
            "diff",
            "--no-index",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--binary",
            "--",
        ]
        .map(OsStr::new)
        .to_vec();
        args.push(left.as_os_str());
        let (right, input) = match other {
            CompareTarget::Path(path) => (path.as_os_str(), None),
            CompareTarget::Clipboard(text) => (OsStr::new("-"), Some(text.as_bytes())),
        };
        args.push(right);
        let output = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input,
            editor: None,
        })?;
        if output.status.success() || output.status.code() == Some(1) && !output.stdout.is_empty() {
            return String::from_utf8(output.stdout).map_err(|_| invalid_encoding());
        }
        Err(CommandError::from_git(
            "git_failed",
            "无法比较文件。",
            &output,
        ))
    }

    pub fn open_file(&self, relative: &Path) -> Result<WorkingCopy, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.load_file(relative)
    }

    fn ordinary_file(&self, relative: &Path) -> Result<PathBuf, CommandError> {
        self.ensure_open()?;
        if relative.components().any(|part| {
            !matches!(part, Component::Normal(_)) || part.as_os_str().eq_ignore_ascii_case(".git")
        }) {
            return Err(CommandError::new("invalid_request", "请选择仓库内的文件。"));
        }
        let args = [
            "--literal-pathspecs",
            "ls-files",
            "--stage",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
        ];
        let mut args = args.map(OsStr::new).to_vec();
        args.push(relative.as_os_str());
        let result = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input: None,
            editor: None,
        })?;
        if !result.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法校验工作区文件。",
                &result,
            ));
        }
        let match_path = result.stdout.split(|b| *b == 0).any(|entry| {
            if entry == relative.as_os_str().as_bytes() {
                return true;
            }
            let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
                return false;
            };
            entry[..tab].ends_with(b" 0") && &entry[tab + 1..] == relative.as_os_str().as_bytes()
        });
        if !match_path {
            return Err(CommandError::new(
                "stale_selection",
                "该文件已移除、被忽略或正在解决冲突。",
            ));
        }
        let path = self.root.join(relative);
        let metadata = fs::symlink_metadata(&path).map_err(file_error)?;
        if !metadata.is_file()
            || metadata.nlink() != 1
            || path
                .ancestors()
                .take_while(|p| *p != self.root)
                .any(Path::is_symlink)
        {
            return Err(CommandError::new(
                "action_unavailable",
                "仅可编辑工作树内的普通文件。",
            ));
        }
        Ok(path)
    }

    pub fn working_bytes(&self, relative: &Path) -> Result<Vec<u8>, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        fs::read(self.ordinary_file(relative)?).map_err(file_error)
    }

    pub fn change_bytes(
        &self,
        preview: &crate::FileDiff,
    ) -> Result<[Option<Vec<u8>>; 3], CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let file = state
            .file(&preview.file_id)
            .filter(|f| !f.view.unmerged && self.id == preview.worktree_id)
            .ok_or_else(|| CommandError::new("stale_selection", "文件状态已改变。"))?;
        let mut versions = [None, None, None];
        if let Some(info) = &file.versions {
            if let Some(head) = &info.head {
                versions[0] = head.bytes(self.git.as_ref(), &self.root)?;
            }
            if let Some(index) = &info.index {
                versions[1] = index.bytes(self.git.as_ref(), &self.root)?;
            }
        }
        if file.view.worktree_status != 'D' && file.view.index_status != 'D' {
            let path = self.ordinary_file(Path::new(&file.path))?;
            versions[2] = Some(fs::read(path).map_err(file_error)?);
        }
        Ok(versions)
    }

    fn load_file(&self, relative: &Path) -> Result<WorkingCopy, CommandError> {
        let path = self.ordinary_file(relative)?;
        let text = fs::read_to_string(&path).map_err(file_error)?;
        if text.contains('\0') {
            return Err(CommandError::new(
                "action_unavailable",
                "不能在文本编辑器中修改二进制文件。",
            ));
        }
        Ok(WorkingCopy {
            text,
            path: relative.to_string_lossy().into_owned(),
            worktree_id: self.id.clone(),
            disk_path: path,
        })
    }

    pub fn save_working_copy(
        &self,
        original: &WorkingCopy,
        text: &str,
    ) -> Result<(), CommandError> {
        let mut guard = self.diff.lock().expect("worktree operation lock poisoned");
        let relative = original
            .disk_path
            .strip_prefix(&self.root)
            .map_err(|_| CommandError::new("stale_worktree", "工作树已变化。"))?;
        if self.id != original.worktree_id {
            return Err(CommandError::new("stale_worktree", "工作树已变化。"));
        }
        let current = self.load_file(relative)?;
        if current.disk_path != original.disk_path || current.text != original.text {
            return Err(CommandError::new(
                "stale_selection",
                "文件已在外部更改，请重新打开后再编辑。",
            ));
        }
        let path = current.disk_path;
        let mut temporary =
            tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(file_error)?;
        temporary.write_all(text.as_bytes()).map_err(file_error)?;
        let permissions = fs::metadata(&path).map_err(file_error)?.permissions();
        temporary
            .as_file()
            .set_permissions(permissions)
            .map_err(file_error)?;
        temporary.persist(path).map_err(|e| file_error(e.error))?;
        guard.active = None;
        Ok(())
    }

    pub fn ignore_untracked(&self, file_id: &str) -> Result<(), CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let name = state
            .file(file_id)
            .filter(|file| file.view.worktree_status == '?')
            .and_then(|file| file.path.to_str())
            .filter(|path| !path.contains(['\n', '\r']) && *path != ".gitignore")
            .ok_or_else(|| CommandError::new("invalid_request", "请选择未跟踪的普通文件。"))?;
        let path = self.root.join(".gitignore");
        if fs::symlink_metadata(&path).is_ok_and(|entry| !entry.is_file() || entry.nlink() != 1) {
            return Err(CommandError::new(
                "invalid_request",
                "不能写入非普通文件或链接 .gitignore。",
            ));
        }
        let mut rule = String::from("/");
        for ch in name.chars() {
            if matches!(ch, '\\' | '*' | '?' | '[' | ']' | ' ') {
                rule.push('\\');
            }
            rule.push(ch);
        }
        let previous = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(file_error(e)),
        };
        if !previous.is_empty() && !previous.ends_with(b"\n") {
            rule.insert(0, '\n');
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(file_error)?;
        writeln!(file, "{rule}").map_err(file_error)
    }

    pub fn apply_patch_text(
        &self,
        patch: &str,
        reverse: bool,
        staged: bool,
    ) -> Result<(), CommandError> {
        let mut guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        if !staged {
            crate::stored::check_worktree_patch(patch)?;
        }
        for check in [true, false] {
            let mut args = vec!["apply", "--whitespace=nowarn"];
            if check {
                args.push("--check");
            }
            if staged {
                args.push("--cached");
            }
            if reverse {
                args.push("--reverse");
            }
            args.push("-");
            let args = args.into_iter().map(OsStr::new).collect::<Vec<_>>();
            let output = self.git.run(GitRequest {
                root: Some(&self.root),
                args: &args,
                input: Some(patch.as_bytes()),
                editor: None,
            })?;
            if !output.status.success() {
                return Err(CommandError::from_git(
                    "git_failed",
                    "无法应用补丁。",
                    &output,
                ));
            }
        }
        guard.active = None;
        Ok(())
    }
}

fn invalid_encoding() -> CommandError {
    CommandError::new("invalid_encoding", "内容不是 UTF-8，无法无损生成文本补丁。")
}
