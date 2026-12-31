mod branches;
mod metadata;
mod refs;
pub use refs::{RemoteRefAction, RemoteRefPlan};

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::git::{ObjectView, exact_pathspec, io_failed, line, run};
use crate::{
    CommandError, GitRequest, HistoryRefKind, IntegrationAction, MergeMode, WorktreeSession,
    cancel_history,
};

pub use branches::{BranchUpdate, TrackedBranch};
pub use metadata::{
    PushCommit, RemoteInfo, RepositoryInfo, StashEntry, UpstreamInfo, WorktreeInfo,
};

pub const PROJECT_EXCLUDES: &[u8] = b"/.gitignore\n/workspace.json\n/workspace-*.tmp\n";

pub fn protected_branch(name: &str) -> bool {
    name.eq_ignore_ascii_case("main") || name.eq_ignore_ascii_case("master")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullMode {
    FastForwardOnly,
    Merge,
    NoFastForward,
    Rebase,
    Squash,
}

#[derive(Clone, PartialEq, Eq)]
struct PushTarget {
    worktree_id: String,
    remote: String,
    fetch_urls: String,
    push_urls: String,
    branch: String,
    target: String,
    source_oid: String,
    destination_oid: Option<String>,
    tracking_ref: Option<String>,
}

impl PushTarget {
    fn same_endpoint(&self) -> bool {
        self.fetch_urls == self.push_urls && self.push_urls.lines().count() == 1
    }
}

#[derive(Clone)]
pub struct PushPreview {
    pub commits: Vec<PushCommit>,
    target: PushTarget,
}

impl PushPreview {
    pub fn same_endpoint(&self) -> bool {
        self.target.same_endpoint()
    }

    pub fn can_track(&self) -> bool {
        self.target.tracking_ref.is_some()
    }
}

impl std::fmt::Debug for PushPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushPreview")
            .field("commits", &self.commits)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub enum RepositoryOperation {
    AddSubmodule {
        url: String,
        path: String,
    },
    SyncSubmodule(crate::SubmoduleInfo),
    CreateBranch {
        name: String,
        start: Option<String>,
        switch: bool,
    },
    SwitchBranch {
        name: String,
    },
    CheckoutDetached {
        target: String,
    },
    TrackBranch {
        name: String,
        remote_branch: String,
    },
    RenameBranch {
        name: String,
        new_name: String,
    },
    DeleteBranch {
        name: String,
        oid: String,
    },
    CreateTag {
        name: String,
        target: Option<String>,
        message: Option<String>,
    },
    DeleteTag {
        name: String,
        oid: String,
    },
    AddRemote {
        name: String,
        url: String,
    },
    SetRemoteUrl {
        name: String,
        url: String,
    },
    RenameRemote {
        name: String,
        new_name: String,
    },
    RemoveRemote {
        name: String,
    },
    Fetch {
        remote: Option<String>,
    },
    Pull {
        remote: String,
        branch: String,
        mode: PullMode,
    },
    Push {
        preview: PushPreview,
        set_upstream: bool,
        force_with_lease: bool,
    },
    PushRef(RemoteRefPlan),
    RestoreTag {
        name: String,
        oid: String,
    },
    StashPush {
        message: String,
        keep_index: bool,
        include_untracked: bool,
        file_ids: Vec<String>,
    },
    StashApply {
        stash: StashEntry,
        restore_index: bool,
        pop: bool,
    },
    StashDrop {
        stash: StashEntry,
    },
    BranchFromStash {
        stash: StashEntry,
        name: String,
    },
    AddWorktree {
        path: String,
        target: Option<String>,
        new_branch: Option<String>,
    },
    RemoveWorktree {
        expected: WorktreeInfo,
    },
    RemoveWorktreeWithSettings {
        expected: WorktreeInfo,
        workspace: Vec<u8>,
    },
    LockWorktree {
        path: String,
    },
    UnlockWorktree {
        path: String,
    },
    MoveWorktree {
        path: String,
        destination: String,
    },
    PruneWorktrees,
}

impl WorktreeSession {
    pub fn perform_operation(&self, operation: RepositoryOperation) -> Result<(), CommandError> {
        self.perform_operation_at(None, operation)
    }

    pub fn perform_operation_at(
        &self,
        expected: Option<&crate::HeadState>,
        operation: RepositoryOperation,
    ) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        if let Some(head) = expected
            && &crate::status::read_head(self.git.as_ref(), &self.root)? != head
        {
            return Err(CommandError::new(
                "stale_selection",
                "当前分支或 HEAD 已变化，请刷新后重新确认。",
            ));
        }
        let result = self.execute_operation(&operation);
        // A failed pull or stash application can still have changed HEAD, index and files.
        diff.active = None;
        let mut history = self.history.lock().expect("history state lock poisoned");
        cancel_history(&mut history.current);
        result
    }

    fn execute_operation(&self, operation: &RepositoryOperation) -> Result<(), CommandError> {
        use RepositoryOperation::*;
        match operation {
            AddSubmodule { url, path } => {
                check_url(url)?;
                // Git records the URL verbatim in the staged .gitmodules file.
                if let Some(("http" | "https", rest)) = url.split_once("://")
                    && rest
                        .split(['/', '?', '#'])
                        .next()
                        .is_some_and(|host| host.contains('@'))
                {
                    return Err(CommandError::new(
                        "invalid_request",
                        "子模块地址会写入 .gitmodules，请移除网址中的凭据并使用 Git 凭据助手。",
                    ));
                }
                self.check_new_module(path)?;
                self.operation_output(&["submodule", "add", "--", url, path])?;
            }
            SyncSubmodule(module) => self.sync_submodule(module)?,
            CreateBranch {
                name,
                start,
                switch,
            } => {
                self.check_name(name)?;
                let commit = self.target_commit(start.as_deref())?;
                if *switch {
                    self.operation_output(&[
                        "switch",
                        "--no-overwrite-ignore",
                        "-c",
                        name,
                        "--",
                        &commit,
                    ])?;
                } else {
                    self.operation_output(&["branch", "--", name, &commit])?;
                }
            }
            SwitchBranch { name } => {
                self.check_name(name)?;
                self.operation_output(&[
                    "switch",
                    "--no-overwrite-ignore",
                    "--no-guess",
                    "--",
                    name,
                ])?;
            }
            CheckoutDetached { target } => {
                let commit = self.target_commit(Some(target))?;
                self.operation_output(&[
                    "switch",
                    "--no-overwrite-ignore",
                    "--detach",
                    "--",
                    &commit,
                ])?;
            }
            TrackBranch {
                name,
                remote_branch,
            } => {
                self.check_name(name)?;
                self.check_name(remote_branch)?;
                let source = format!("refs/remotes/{remote_branch}");
                self.operation_output(&[
                    "switch",
                    "--no-overwrite-ignore",
                    "--track",
                    "-c",
                    name,
                    "--",
                    &source,
                ])?;
            }
            RenameBranch { name, new_name } => {
                self.check_name(name)?;
                self.check_name(new_name)?;
                self.operation_output(&["branch", "-m", "--", name, new_name])?;
            }
            DeleteBranch { name, oid } | DeleteTag { name, oid } => {
                self.check_name(name)?;
                let kind = if matches!(operation, DeleteBranch { .. }) {
                    HistoryRefKind::Local
                } else {
                    HistoryRefKind::Tag
                };
                let refs = self.read_history_refs()?;
                if !refs
                    .refs
                    .iter()
                    .any(|item| item.kind == kind && item.name == *name && item.object_oid == *oid)
                {
                    return Err(CommandError::new(
                        "stale_selection",
                        "分支或标签已变化，请重新选择。",
                    ));
                }
                if kind == HistoryRefKind::Tag {
                    let reference = format!("refs/tags/{name}");
                    self.operation_output(&["update-ref", "--no-deref", "-d", &reference, oid])?;
                } else {
                    self.operation_output(&["branch", "-d", "--", name])?;
                }
            }
            CreateTag {
                name,
                target,
                message,
            } => {
                self.check_name(name)?;
                let commit = self.target_commit(target.as_deref())?;
                if let Some(message) = message
                    .as_deref()
                    .filter(|message| !message.trim().is_empty())
                {
                    self.operation_output(&["tag", "-a", "-m", message, "--", name, &commit])?;
                } else {
                    self.operation_output(&["tag", "--", name, &commit])?;
                }
            }
            AddRemote { name, url } | SetRemoteUrl { name, url } => {
                self.check_name(name)?;
                check_url(url)?;
                let command = if matches!(operation, AddRemote { .. }) {
                    "add"
                } else {
                    "set-url"
                };
                self.operation_output(&["remote", command, "--", name, url])?;
            }
            RenameRemote { name, new_name } => {
                self.check_remote(name)?;
                self.check_name(new_name)?;
                self.operation_output(&["remote", "rename", "--", name, new_name])?;
            }
            RemoveRemote { name } => {
                self.check_remote(name)?;
                self.operation_output(&["remote", "remove", "--", name])?;
            }
            Fetch {
                remote: Some(remote),
            } => {
                self.check_remote(remote)?;
                self.operation_output(&["fetch", "--no-recurse-submodules", "--", remote])?;
            }
            Fetch { remote: None } => {
                self.operation_output(&["fetch", "--all", "--no-recurse-submodules"])?;
            }
            Pull {
                remote,
                branch,
                mode,
            } => {
                self.check_remote(remote)?;
                self.check_name(branch)?;
                let source = format!("refs/heads/{branch}");
                let head = crate::status::read_head(self.git.as_ref(), &self.root)?;
                self.operation_output(&[
                    "fetch",
                    "--no-recurse-submodules",
                    "--",
                    remote,
                    &source,
                ])?;
                let target = self.resolve_commit("FETCH_HEAD")?;
                let action = match mode {
                    PullMode::Rebase => IntegrationAction::Rebase {
                        target,
                        options: Default::default(),
                    },
                    PullMode::NoFastForward => IntegrationAction::Merge {
                        target,
                        mode: MergeMode::NoFf,
                    },
                    PullMode::FastForwardOnly => IntegrationAction::Merge {
                        target,
                        mode: MergeMode::FfOnly,
                    },
                    PullMode::Merge => IntegrationAction::Merge {
                        target,
                        mode: MergeMode::Default,
                    },
                    PullMode::Squash => IntegrationAction::Merge {
                        target,
                        mode: MergeMode::Squash,
                    },
                };
                self.integrate_at(&head, action)?;
            }
            Push {
                preview,
                set_upstream,
                force_with_lease,
            } => {
                self.push_preview(&preview.target, *set_upstream, *force_with_lease)?;
            }
            PushRef(plan) => self.push_remote_ref(plan)?,
            RestoreTag { name, oid } => {
                self.check_name(name)?;
                if !matches!(oid.len(), 40 | 64)
                    || !oid.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(CommandError::new("invalid_request", "标签对象无效。"));
                }
                let reference = format!("refs/tags/{name}");
                self.operation_output(&["update-ref", "--no-deref", &reference, oid, ""])?;
            }
            StashPush {
                message,
                keep_index,
                include_untracked,
                file_ids,
            } => {
                let mut args = vec!["stash", "push"];
                if *keep_index {
                    args.push("--keep-index");
                }
                if *include_untracked {
                    args.push("--include-untracked");
                }
                if !message.trim().is_empty() {
                    args.extend(["-m", message]);
                }
                if file_ids.is_empty() {
                    self.check_checkout_paths(&self.root, "HEAD", ObjectView::Repository)?;
                    if *keep_index {
                        self.check_local_paths(&self.root, || {
                            self.record_git(None, &["ls-files", "--cached", "-z"], None)
                        })?;
                    }
                    self.operation_output(&args)?;
                } else {
                    let paths = self.stash_paths(file_ids, *include_untracked)?;
                    args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
                    self.operation_git(&args, Some(&paths))?;
                }
            }
            StashApply {
                stash,
                restore_index,
                pop,
            } => {
                self.check_stash_paths(stash, *restore_index)?;
                let mut args = vec!["stash", "apply"];
                if *restore_index {
                    args.push("--index");
                }
                args.push(&stash.oid);
                self.operation_output(&args)?;
                if *pop {
                    self.stash_selector(stash)
                        .and_then(|selector| self.operation_output(&["stash", "drop", &selector]))
                        .map_err(|mut error| {
                            error.message =
                                format!("贮藏已应用，但未能移除原记录。{}", error.message);
                            error
                        })?;
                }
            }
            StashDrop { stash } => {
                let selector = self.stash_selector(stash)?;
                self.operation_output(&["stash", "drop", &selector])?;
            }
            BranchFromStash { stash, name } => {
                self.check_name(name)?;
                self.check_stash_paths(stash, true)?;
                let state = self.read_state()?;
                if !state.files.is_empty() || self.current_operation(&state)?.is_some() {
                    return Err(CommandError::new(
                        "action_unavailable",
                        "请先完成当前操作并清理工作区。",
                    ));
                }
                let base = format!("{}^1", stash.oid);
                self.operation_output(&[
                    "switch",
                    "--no-overwrite-ignore",
                    "-c",
                    name,
                    "--",
                    &base,
                ])?;
                self.operation_output(&["stash", "apply", "--index", &stash.oid])
                    .map_err(|mut e| {
                        e.message = format!("已创建分支 {name}，贮藏仍保留。{}", e.message);
                        e
                    })?;
            }
            AddWorktree {
                path,
                target,
                new_branch,
            } => {
                check_destination(path)?;
                let commit = self.target_commit(target.as_deref())?;
                if let Some(name) = new_branch {
                    self.check_name(name)?;
                    self.operation_output(&["worktree", "add", "-b", name, "--", path, &commit])?;
                } else if let Some(name) = target
                    && self
                        .read_history_refs()?
                        .refs
                        .iter()
                        .any(|item| item.kind == HistoryRefKind::Local && item.name == *name)
                {
                    self.operation_output(&["worktree", "add", "--", path, name])?;
                } else {
                    self.operation_output(&["worktree", "add", "--detach", "--", path, &commit])?;
                }
            }
            RemoveWorktree { expected } | RemoveWorktreeWithSettings { expected, .. } => {
                let path = &expected.path;
                if self.check_linked_worktree(path)? != *expected
                    || expected.locked
                    || expected.prunable
                {
                    return Err(CommandError::new(
                        "stale_selection",
                        "工作树状态已变化，请重新检查。",
                    ));
                }
                let output = run(
                    self.git.as_ref(),
                    Some(Path::new(path)),
                    &["rev-parse", "--absolute-git-dir"],
                )?;
                if !output.status.success() {
                    return Err(CommandError::from_git(
                        "git_failed",
                        "无法检查关联工作树。",
                        &output,
                    ));
                }
                let admin = Path::new(OsStr::from_bytes(line(&output.stdout)));
                if !admin.starts_with(self.common_dir()?.join("worktrees")) {
                    return Err(CommandError::new(
                        "stale_selection",
                        "所选工作树已不属于此仓库。",
                    ));
                }
                check_admin_dir(admin)?;
                let status = self.operation_output(&[
                    "-C",
                    path,
                    "status",
                    "--porcelain=v2",
                    "-z",
                    "--untracked-files=normal",
                    "--ignored=matching",
                    "--ignore-submodules=none",
                ])?;
                let clean = match operation {
                    _ if status.is_empty() => true,
                    RemoveWorktreeWithSettings { workspace, .. } => {
                        only_project_settings(Path::new(path), &status, workspace)?
                    }
                    _ => false,
                };
                if !clean {
                    return Err(CommandError::new(
                        "action_unavailable",
                        "工作树仍有改动、未跟踪文件或忽略文件，请先处理后再移除。",
                    ));
                }
                self.operation_output(&["worktree", "remove", "--", path])?;
            }
            LockWorktree { path } => {
                self.check_linked_worktree(path)?;
                self.operation_output(&["worktree", "lock", "--", path])?;
            }
            UnlockWorktree { path } => {
                self.check_linked_worktree(path)?;
                self.operation_output(&["worktree", "unlock", "--", path])?;
            }
            MoveWorktree { path, destination } => {
                self.check_linked_worktree(path)?;
                check_destination(destination)?;
                self.operation_output(&["worktree", "move", "--", path, destination])?;
            }
            PruneWorktrees => {
                self.check_prunable_worktrees()?;
                self.operation_output(&["worktree", "prune", "--expire=now"])?;
            }
        }
        Ok(())
    }

    fn check_prunable_worktrees(&self) -> Result<(), CommandError> {
        let worktrees = self.common_dir()?.join("worktrees");
        let entries = match fs::read_dir(&worktrees) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_failed(e)),
        };
        for entry in entries {
            let dir = entry.map_err(io_failed)?.path();
            let missing = match fs::read(dir.join("gitdir")) {
                Ok(bytes) => !dir.join(OsStr::from_bytes(line(&bytes))).is_file(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
                Err(e) => return Err(io_failed(e)),
            };
            if missing {
                check_admin_dir(&dir)?;
            }
        }
        Ok(())
    }

    fn check_linked_worktree(&self, path: &str) -> Result<WorktreeInfo, CommandError> {
        // Git lists the primary worktree first.
        self.worktree_info()?
            .into_iter()
            .skip(1)
            .find(|tree| tree.path == path && !tree.current)
            .ok_or_else(|| CommandError::new("stale_selection", "请重新选择其他关联工作树。"))
    }

    fn check_stash_paths(
        &self,
        stash: &StashEntry,
        include_index: bool,
    ) -> Result<(), CommandError> {
        self.stash_selector(stash)?;
        self.check_local_paths(&self.root, || {
            let mut files = self.inspect(&[
                "stash",
                "show",
                "--include-untracked",
                "--name-only",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                &stash.oid,
            ])?;
            if include_index {
                files.push('\0');
                files.push_str(&self.inspect(&[
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    "--no-ext-diff",
                    "--no-textconv",
                    &format!("{}^1", stash.oid),
                    &format!("{}^2", stash.oid),
                    "--",
                ])?);
            }
            Ok(files.into_bytes())
        })
    }

    fn stash_paths(
        &self,
        ids: &[String],
        include_untracked: bool,
    ) -> Result<Vec<u8>, CommandError> {
        let state = self.read_state()?;
        let mut paths = Vec::new();
        for id in ids {
            let file = state.file(id).ok_or_else(|| {
                CommandError::new("stale_selection", "所选文件已变化，请刷新后重试。")
            })?;
            if file.view.index_status == '?' && !include_untracked {
                return Err(CommandError::new(
                    "invalid_request",
                    "请勾选包含未跟踪文件。",
                ));
            }
            if matches!(file.view.index_status, 'D' | 'R') {
                return Err(CommandError::new(
                    "action_unavailable",
                    "已暂存的删除或重命名无法按路径储藏，请改用全部储藏。",
                ));
            }
            paths.extend_from_slice(exact_pathspec(&file.path).as_bytes());
            paths.push(0);
        }
        // Git always records the entire index, even for a path-limited stash.
        if state.files.iter().any(|file| {
            !matches!(file.view.index_status, '.' | '?') && !ids.contains(&file.view.id)
        }) {
            return Err(CommandError::new(
                "action_unavailable",
                "Git 也会储藏未选中的已暂存文件，请先取消暂存或一并选择。",
            ));
        }
        Ok(paths)
    }

    fn check_name(&self, name: &str) -> Result<(), CommandError> {
        let invalid = || CommandError::new("invalid_request", "请输入有效的 Git 名称。");
        if name.is_empty()
            || name.starts_with('-')
            || matches!(name, "@" | "HEAD")
            || name.contains('\0')
        {
            return Err(invalid());
        }
        let reference = format!("refs/heads/{name}");
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &["check-ref-format", &reference],
        )?;
        if !output.status.success() {
            return Err(invalid());
        }
        Ok(())
    }

    fn check_remote(&self, name: &str) -> Result<(), CommandError> {
        self.check_name(name)?;
        if !self
            .operation_output(&["remote"])?
            .lines()
            .any(|remote| remote == name)
        {
            return Err(CommandError::new(
                "stale_selection",
                "远程仓库已变化，请重新选择。",
            ));
        }
        Ok(())
    }

    fn target_commit(&self, target: Option<&str>) -> Result<String, CommandError> {
        let target = target.unwrap_or("HEAD");
        if target.is_empty() || target.starts_with('-') || target.contains(['\0', '\n', '\r']) {
            return Err(CommandError::new(
                "invalid_request",
                "请输入有效的提交或引用。",
            ));
        }
        self.resolve_commit(target)
    }

    fn push_target(
        &self,
        remote: &str,
        branch: &str,
        target: &str,
    ) -> Result<PushTarget, CommandError> {
        self.check_remote(remote)?;
        self.check_name(branch)?;
        if target != branch {
            self.check_name(target)?;
        }
        let source = format!("refs/heads/{branch}");
        let tracking_ref = self.remote_config(remote)?.tracking_ref(target);
        let refs = self.read_history_refs()?.refs;
        let source = refs
            .iter()
            .find(|item| item.id == source)
            .ok_or_else(|| CommandError::new("stale_selection", "请选择现有本地分支。"))?;
        let destination = refs
            .iter()
            .find(|item| Some(&item.id) == tracking_ref.as_ref());
        Ok(PushTarget {
            worktree_id: self.id.clone(),
            remote: remote.into(),
            fetch_urls: self.operation_output(&["remote", "get-url", "--all", "--", remote])?,
            push_urls: self
                .operation_output(&["remote", "get-url", "--push", "--all", "--", remote])?,
            branch: branch.into(),
            target: target.into(),
            source_oid: source.oid.clone(),
            tracking_ref,
            destination_oid: destination.map(|item| item.oid.clone()),
        })
    }

    fn push_preview(
        &self,
        preview: &PushTarget,
        set_upstream: bool,
        force_with_lease: bool,
    ) -> Result<(), CommandError> {
        let current = self.push_target(&preview.remote, &preview.branch, &preview.target)?;
        if current != *preview {
            return Err(CommandError::new(
                "stale_selection",
                "分支或远程地址已变化，请重新预览推送。",
            ));
        }
        if (force_with_lease || set_upstream) && preview.tracking_ref.is_none() {
            return Err(CommandError::new(
                "action_unavailable",
                "远程获取映射不明确，无法安全设置上游或强推。",
            ));
        }
        let destination = format!("refs/heads/{}", preview.target);
        let refspec = format!("{}:{destination}", preview.source_oid);
        let mut args = vec!["push", "--no-follow-tags", "--recurse-submodules=no"];
        let lease;
        if force_with_lease {
            if !preview.same_endpoint() {
                return Err(CommandError::new(
                    "action_unavailable",
                    "推送和获取地址不一致，无法确认强制推送的基准。",
                ));
            }
            if protected_branch(&preview.target) {
                return Err(CommandError::new(
                    "action_unavailable",
                    "不能强制推送到 main 或 master 分支。",
                ));
            }
            let expected = preview.destination_oid.as_deref().unwrap_or_default();
            lease = format!("--force-with-lease={destination}:{expected}");
            args.push(&lease);
        }
        args.extend(["--", &preview.remote, &refspec]);
        self.operation_output(&args)?;
        if set_upstream {
            // Git push -u ignores a source specified by object ID.
            let tracking = format!(
                "--set-upstream-to={}",
                preview.tracking_ref.as_deref().unwrap()
            );
            self.operation_output(&["branch", &tracking, "--", &preview.branch])
                .map_err(|mut err| {
                    err.message = format!("推送已完成，设置上游分支失败。\n{}", err.message);
                    err
                })?;
        }
        Ok(())
    }

    fn operation_output(&self, args: &[&str]) -> Result<String, CommandError> {
        self.operation_git(args, None)
    }

    fn operation_git(&self, args: &[&str], input: Option<&[u8]>) -> Result<String, CommandError> {
        self.ensure_open()?;
        let arguments = args.iter().map(OsStr::new).collect::<Vec<_>>();
        let output = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &arguments,
            input,
            editor: Some(OsStr::new("/usr/bin/true")),
        })?;
        self.ensure_open()?;
        if !output.status.success() {
            if matches!(args[0], "remote" | "fetch" | "pull" | "push" | "submodule") {
                return Err(CommandError {
                    code: "git_failed",
                    message: format!("Git {} 失败，请检查远程仓库、权限和分支状态。", args[0]),
                    git_exit_code: output.status.code(),
                });
            }
            return Err(CommandError::from_git(
                "git_failed",
                "Git 操作失败。",
                &output,
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn check_url(url: &str) -> Result<(), CommandError> {
    if url.trim().is_empty()
        || url != url.trim()
        || url.starts_with('-')
        || url.contains(['\0', '\n', '\r'])
        || url.split_once("://").map_or_else(
            || url.contains("::"),
            |(scheme, _)| !matches!(scheme, "https" | "http" | "ssh" | "git" | "file"),
        )
    {
        return Err(CommandError::new(
            "invalid_request",
            "请输入有效的远程仓库地址。",
        ));
    }
    Ok(())
}

fn check_destination(path: &str) -> Result<(), CommandError> {
    let path = Path::new(path);
    if !path.is_absolute()
        || path.file_name().is_none()
        || path.is_symlink()
        || path
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
    {
        return Err(CommandError::new(
            "invalid_request",
            "请选择有效的工作树绝对路径。",
        ));
    }
    Ok(())
}

// Git can collapse an ignored directory into a single record. Check the
// actual contents as well, including any extra files inside .bushlark.
fn only_project_settings(
    root: &Path,
    status: &str,
    workspace: &[u8],
) -> Result<bool, CommandError> {
    if !status.split_terminator('\0').all(|record| {
        matches!(
            record,
            "! .bushlark/" | "! .bushlark/.gitignore" | "! .bushlark/workspace.json"
        )
    }) {
        return Ok(false);
    }
    let dir = root.join(".bushlark");
    if !dir.symlink_metadata().map_err(io_failed)?.is_dir() {
        return Ok(false);
    }
    let mut count = 0;
    for entry in fs::read_dir(dir).map_err(io_failed)? {
        let entry = entry.map_err(io_failed)?;
        let expected = match entry.file_name().to_str() {
            Some(".gitignore") => PROJECT_EXCLUDES,
            Some("workspace.json") => workspace,
            _ => return Ok(false),
        };
        if !entry.file_type().map_err(io_failed)?.is_file()
            || fs::read(entry.path()).map_err(io_failed)? != expected
        {
            return Ok(false);
        }
        count += 1;
    }
    Ok(count == 2)
}

fn check_admin_dir(dir: &Path) -> Result<(), CommandError> {
    for marker in [
        "rebase-merge",
        "rebase-apply",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "sequencer",
        "BISECT_START",
    ] {
        if dir.join(marker).try_exists().map_err(io_failed)? {
            return Err(CommandError::new(
                "action_unavailable",
                "此工作树中还有未完成的 Git 操作。",
            ));
        }
    }
    let shelf = dir.join("bushlark-shelves");
    if shelf.try_exists().map_err(io_failed)?
        && fs::read_dir(&shelf).map_err(io_failed)?.next().is_some()
    {
        return Err(CommandError::new(
            "action_unavailable",
            format!(
                "工作树仍有搁置的改动，请先恢复或移除搁置记录。{}",
                shelf.display()
            ),
        ));
    }
    Ok(())
}
