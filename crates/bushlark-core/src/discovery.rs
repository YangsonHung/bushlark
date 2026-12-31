use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::process::Output;

use crate::git::{ObjectView, exact_pathspec, io_failed, line, run};
use crate::{CommandError, GitRequest, WorktreeSession, cancel_history};

pub(crate) fn comparison_path(bytes: &[u8]) -> PathBuf {
    let name = String::from_utf8_lossy(bytes).to_lowercase();
    PathBuf::from(
        icu_normalizer::ComposingNormalizer::new_nfc()
            .normalize(&name)
            .as_ref(),
    )
}

const MAX_DEPTH: usize = 4;
const MAX_ENTRIES: usize = 10_000;
const SKIP_DIRECTORIES: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".build",
    "build",
    "dist",
    ".venv",
    ".next",
    "out",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmoduleInfo {
    pub path: String,
    pub expected_oid: String,
    pub current_oid: Option<String>,
    pub conflicted: bool,
}

impl WorktreeSession {
    fn inspect_repository(&self, root: &Path, args: &[&str]) -> Result<Output, CommandError> {
        self.ensure_open()?;
        let mut command = vec![
            "--no-lazy-fetch",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ];
        command.extend_from_slice(args);
        run(self.git.as_ref(), Some(root), &command)
    }

    fn is_worktree_root(&self, path: &Path) -> Result<bool, CommandError> {
        let marker = match fs::symlink_metadata(path.join(".git")) {
            Ok(marker) => marker,
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::PermissionDenied
                ) =>
            {
                return Ok(false);
            }
            Err(error) => return Err(io_failed(error)),
        };
        if !marker.is_file() && !marker.is_dir() {
            return Ok(false);
        }
        let output = self.inspect_repository(path, &["rev-parse", "--show-toplevel"])?;
        Ok(output.status.success() && line(&output.stdout) == path.as_os_str().as_bytes())
    }

    pub fn nested_repositories(&self) -> Result<Vec<PathBuf>, CommandError> {
        self.ensure_open()?;
        let mut roots = Vec::new();
        let mut pending = VecDeque::from([(self.root.clone(), 0)]);
        let mut budget = MAX_ENTRIES;
        'scan: while let Some((directory, depth)) = pending.pop_front() {
            self.ensure_open()?;
            let entries = match fs::read_dir(&directory) {
                Ok(entries) => entries,
                Err(error)
                    if depth > 0
                        && matches!(
                            error.kind(),
                            ErrorKind::NotFound | ErrorKind::PermissionDenied
                        ) =>
                {
                    continue;
                }
                Err(error) => return Err(io_failed(error)),
            };
            for entry in entries {
                if budget == 0 {
                    break 'scan;
                }
                budget -= 1;
                let entry = entry.map_err(io_failed)?;
                let name = entry.file_name();
                if !entry.file_type().map_err(io_failed)?.is_dir()
                    || SKIP_DIRECTORIES
                        .iter()
                        .any(|skip| name.eq_ignore_ascii_case(skip))
                {
                    continue;
                }
                let path = entry.path();
                if self.is_worktree_root(&path)? {
                    roots.push(path.clone());
                }
                if depth + 1 < MAX_DEPTH {
                    pending.push_back((path, depth + 1));
                }
            }
        }
        roots.sort();
        self.ensure_open()?;
        Ok(roots)
    }

    pub fn is_shallow(&self) -> Result<bool, CommandError> {
        let output =
            self.inspect_repository(&self.root, &["rev-parse", "--is-shallow-repository"])?;
        match line(&output.stdout) {
            b"true" if output.status.success() => Ok(true),
            b"false" if output.status.success() => Ok(false),
            _ => Err(CommandError::new("git_failed", "无法读取浅克隆状态。")),
        }
    }

    pub fn unshallow(&self, remote: &str) -> Result<(), CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        if !self.is_shallow()? {
            return Err(CommandError::new(
                "action_unavailable",
                "当前仓库不是浅克隆。",
            ));
        }
        let names = self.inspect_repository(&self.root, &["remote"])?;
        if remote.is_empty()
            || remote.starts_with('-')
            || !names.status.success()
            || !names
                .stdout
                .split(|b| *b == b'\n')
                .any(|name| name == remote.as_bytes())
        {
            return Err(CommandError::new("stale_selection", "请重新选择远程仓库。"));
        }
        self.ensure_open()?;
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &[
                "fetch",
                "--unshallow",
                "--no-recurse-submodules",
                "--",
                remote,
            ],
        )?;
        {
            let mut history = self.history.lock().expect("history state lock poisoned");
            cancel_history(&mut history.current);
        }
        if !output.status.success() || self.is_shallow()? {
            return Err(CommandError::new(
                "git_failed",
                "未能补全提交历史，请检查权限和远程仓库的历史深度。",
            ));
        }
        Ok(())
    }

    pub fn submodules(&self) -> Result<Vec<SubmoduleInfo>, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.read_submodules()
    }

    /// Open only a checked-out gitlink. Git must not silently walk up to the
    /// superproject when an empty or deinitialized directory is selected.
    pub fn open_submodule(
        &self,
        module: &SubmoduleInfo,
    ) -> Result<(Self, crate::WorktreeSummary), CommandError> {
        self.ensure_open()?;
        let directory = self.module_directory(&module.path)?;
        if module.current_oid.is_none() || !self.is_worktree_root(&directory)? {
            return Err(CommandError::new(
                "stale_selection",
                "子模块尚未初始化或已被移除。",
            ));
        }
        let id = format!("{}/{}", self.id, module.path);
        let (child, summary) = Self::open(id, &directory, self.git.clone())?;
        if child.root() != directory || summary.head.oid() != module.current_oid.as_deref() {
            return Err(CommandError::new(
                "stale_selection",
                "子模块已变化，请刷新后重试。",
            ));
        }
        Ok((child, summary))
    }

    fn read_submodules(&self) -> Result<Vec<SubmoduleInfo>, CommandError> {
        let output = self.inspect_repository(&self.root, &["ls-files", "--stage", "-z"])?;
        if !output.status.success() {
            return Err(CommandError::new("git_failed", "无法读取子模块列表。"));
        }
        let mut modules = Vec::<SubmoduleInfo>::new();
        for row in output.stdout.split(|byte| *byte == 0) {
            let Some(entry) = row.strip_prefix(b"160000 ") else {
                continue;
            };
            let malformed = || CommandError::new("git_failed", "无法解析子模块记录。");
            let entry = std::str::from_utf8(entry).map_err(|_| malformed())?;
            let (version, path) = entry.split_once('\t').ok_or_else(malformed)?;
            let (oid, stage) = version.split_once(' ').ok_or_else(malformed)?;
            if modules.last().is_some_and(|previous| previous.path == path) {
                continue;
            }
            let directory = self.module_directory(path)?;
            let current_oid = if self.is_worktree_root(&directory)? {
                let head =
                    self.inspect_repository(&directory, &["rev-parse", "--verify", "HEAD"])?;
                if !head.status.success() {
                    return Err(CommandError::new(
                        "git_failed",
                        "无法读取子模块的当前提交。",
                    ));
                }
                Some(String::from_utf8_lossy(line(&head.stdout)).into_owned())
            } else if directory.join(".git").symlink_metadata().is_ok() {
                return Err(CommandError::new(
                    "action_unavailable",
                    "子模块目录不属于所选工作树。",
                ));
            } else {
                None
            };
            modules.push(SubmoduleInfo {
                path: path.into(),
                expected_oid: oid.into(),
                current_oid,
                conflicted: stage != "0",
            });
        }
        self.ensure_open()?;
        Ok(modules)
    }

    fn module_directory(&self, path: &str) -> Result<PathBuf, CommandError> {
        if path.is_empty() || path.contains(['\0', '\r', '\n']) {
            return Err(CommandError::new("invalid_request", "子模块路径无效。"));
        }
        let mut directory = self.root.clone();
        for part in Path::new(path).components() {
            if !matches!(part, Component::Normal(_))
                || part.as_os_str().eq_ignore_ascii_case(".git")
            {
                return Err(CommandError::new("invalid_request", "子模块路径无效。"));
            }
            directory.push(part);
            if directory.is_symlink() {
                return Err(CommandError::new(
                    "action_unavailable",
                    "不能通过符号链接访问子模块。",
                ));
            }
        }
        Ok(directory)
    }

    pub(crate) fn submodule_at_path(&self, path: &str) -> Result<bool, CommandError> {
        Ok(self
            .read_submodules()?
            .iter()
            .any(|m| Path::new(path).starts_with(&m.path)))
    }

    pub(crate) fn check_new_module(&self, path: &str) -> Result<(), CommandError> {
        let directory = self.module_directory(path)?;
        if path.starts_with(['-', ':'])
            || path
                .split('/')
                .any(|part| part.eq_ignore_ascii_case(".bushlark"))
            || directory.try_exists().map_err(io_failed)?
        {
            return Err(CommandError::new(
                "invalid_request",
                "请选择仓库内尚不存在的子模块目录。",
            ));
        }
        let state = self.read_state()?;
        if self.current_operation(&state)?.is_some()
            || state
                .files
                .iter()
                .any(|file| file.view.unmerged || file.view.path == ".gitmodules")
        {
            return Err(CommandError::new(
                "action_unavailable",
                "请先处理 .gitmodules 的更改和当前 Git 操作。",
            ));
        }
        if self.submodule_at_path(path)? {
            return Err(CommandError::new(
                "invalid_request",
                "请在对应的子模块中添加嵌套仓库。",
            ));
        }
        Ok(())
    }

    pub(crate) fn sync_submodule(&self, selected: &SubmoduleInfo) -> Result<(), CommandError> {
        if selected.conflicted
            || selected.current_oid.is_none()
            || !self.read_submodules()?.contains(selected)
        {
            return Err(CommandError::new(
                "stale_selection",
                "子模块已变化或尚未初始化。",
            ));
        }
        let path = exact_pathspec(OsStr::new(&selected.path));
        let mut args = ["submodule", "sync", "--"].map(OsStr::new).to_vec();
        args.push(&path);
        let output = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input: None,
            editor: None,
        })?;
        if !output.status.success() {
            return Err(CommandError::new(
                "git_failed",
                "无法同步子模块的远程地址。",
            ));
        }
        self.ensure_open()
    }

    fn check_module_checkout(&self, selected: &SubmoduleInfo) -> Result<(), CommandError> {
        let directory = self.root.join(&selected.path);
        let collision = || {
            CommandError::new(
                "action_unavailable",
                "更新子模块可能覆盖未跟踪或已忽略的文件，请先移走冲突文件。",
            )
        };
        let Some(current) = &selected.current_oid else {
            return match fs::read_dir(directory) {
                Ok(mut entries) => match entries.next() {
                    None => Ok(()),
                    Some(_) => Err(collision()),
                },
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                Err(error) => Err(io_failed(error)),
            };
        };
        if current == &selected.expected_oid {
            return Ok(());
        }
        self.check_checkout_paths(&directory, &selected.expected_oid, ObjectView::Repository)
    }

    pub(crate) fn check_checkout_paths(
        &self,
        directory: &Path,
        target_oid: &str,
        view: ObjectView,
    ) -> Result<(), CommandError> {
        self.check_local_paths(directory, || {
            let mut args = vec!["ls-tree", "-r", "-z", "--name-only", target_oid];
            if view == ObjectView::Original {
                args.insert(0, "--no-replace-objects");
            }
            let tree = self.inspect_repository(directory, &args)?;
            if !tree.status.success() {
                return Err(CommandError::new(
                    "action_unavailable",
                    "本地缺少目标提交，无法检查文件冲突，请先获取提交。",
                ));
            }
            Ok(tree.stdout)
        })
    }

    pub(crate) fn check_local_paths(
        &self,
        directory: &Path,
        incoming: impl FnOnce() -> Result<Vec<u8>, CommandError>,
    ) -> Result<(), CommandError> {
        // Without --exclude-standard, Git includes ignored paths in --others.
        let local = self.inspect_repository(directory, &["ls-files", "--others", "-z"])?;
        if !local.status.success() || !local.stderr.is_empty() {
            return Err(CommandError::new(
                "git_failed",
                "无法检查工作树中的本地文件。",
            ));
        }
        if local.stdout.is_empty() {
            return Ok(());
        }
        let paths = local
            .stdout
            .split(|b| *b == 0)
            .filter(|path| !path.is_empty())
            .map(comparison_path)
            .collect::<BTreeSet<_>>();
        for entry in incoming()?
            .split(|b| *b == 0)
            .filter(|path| !path.is_empty())
        {
            let target = comparison_path(entry);
            let local_file = target.ancestors().any(|path| paths.contains(path));
            let local_directory = paths
                .range::<PathBuf, _>(&target..)
                .next()
                .is_some_and(|path| path.starts_with(&target));
            if local_file || local_directory {
                return Err(CommandError::new(
                    "action_unavailable",
                    "此操作会覆盖未跟踪或已忽略的文件，请先移走冲突文件。",
                ));
            }
        }
        Ok(())
    }

    pub fn update_submodule(&self, selected: &SubmoduleInfo) -> Result<(), CommandError> {
        let mut guard = self.diff.lock().expect("worktree operation lock poisoned");
        if selected.conflicted || !self.read_submodules()?.contains(selected) {
            return Err(CommandError::new(
                "stale_selection",
                "子模块已变化或存在冲突，请重新选择。",
            ));
        }
        self.check_module_checkout(selected)?;
        let path = exact_pathspec(OsStr::new(&selected.path));
        self.ensure_open()?;
        let mut args = ["submodule", "update", "--init", "--checkout", "--"]
            .map(OsStr::new)
            .to_vec();
        args.push(&path);
        let output = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input: None,
            editor: None,
        })?;
        guard.active = None;
        if !output.status.success() {
            return Err(CommandError::new(
                "git_failed",
                "子模块更新失败，请检查本地改动、仓库地址和访问权限。",
            ));
        }
        self.ensure_open()
    }
}
