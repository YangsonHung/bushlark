use std::ffi::OsStr;

use super::{RebasePlan, checked, stale, unavailable};
use crate::git::{ObjectView, io_failed, line};
use crate::{CommandError, GitRequest, HeadState, StoredChanges, StoredSource, WorktreeSession};

pub enum FileRewriteAction<'a> {
    Extract(&'a str),
    Remove,
}

pub struct FileRewritePlan {
    history: RebasePlan,
    files: StoredChanges,
}

impl FileRewritePlan {
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.paths()
    }

    pub fn count(&self) -> usize {
        self.history.original.len()
    }
}

#[derive(Clone, Debug)]
pub struct FileRewrite {
    worktree_id: String,
    branch: String,
    before: String,
    after: String,
    kept: String,
    extracted: Option<String>,
}

impl FileRewrite {
    pub fn extracted_oid(&self) -> Option<&str> {
        self.extracted.as_deref()
    }
    pub fn new_head(&self) -> &str {
        &self.after
    }

    pub fn matches(&self, head: &HeadState) -> bool {
        matches!(head, HeadState::Attached { branch, oid } if *branch == self.branch && *oid == self.after)
    }
}

struct Revision<'a> {
    tree: &'a str,
    author: &'a str,
    email: &'a str,
    date: &'a str,
    message: &'a str,
}

impl<'a> Revision<'a> {
    fn read(raw: &'a str, parent: Option<&str>, sign: bool) -> Result<Self, CommandError> {
        let (headers, message) = raw.split_once("\n\n").ok_or_else(stale)?;
        let header = |key: &str| headers.lines().find_map(|line| line.strip_prefix(key));
        if header("parent ") != parent
            || headers
                .lines()
                .filter(|line| line.starts_with("parent "))
                .count()
                > 1
        {
            return Err(unavailable("此操作需要完整的线性提交范围。"));
        }
        if !sign && (header("gpgsig ").is_some() || header("gpgsig-sha256 ").is_some()) {
            return Err(unavailable(
                "该范围含已签名的提交。请启用重新签名后再重写。",
            ));
        }
        let author = header("author ").ok_or_else(stale)?;
        let (person, date) = author.rsplit_once("> ").ok_or_else(stale)?;
        let (author, email) = person.rsplit_once(" <").ok_or_else(stale)?;
        Ok(Self {
            tree: header("tree ").ok_or_else(stale)?,
            author,
            email,
            date,
            message,
        })
    }
}

impl WorktreeSession {
    pub fn prepare_file_rewrite(
        &self,
        expected: &HeadState,
        oid: &str,
    ) -> Result<FileRewritePlan, CommandError> {
        let history = self.read_rebase_plan(oid)?;
        if &history.head != expected {
            return Err(stale());
        }
        if !matches!(history.head, HeadState::Attached { .. }) {
            return Err(unavailable("请先签出要重写的本地分支。"));
        }
        let files = self.stored_changes(StoredSource::Commit {
            oid: oid.into(),
            reverse: false,
        })?;
        if files.paths().count() < 2 {
            return Err(unavailable(
                "请保留至少一个变更文件。要移除所有文件，请使用丢弃提交。。",
            ));
        }
        Ok(FileRewritePlan { history, files })
    }

    fn create_revision(
        &self,
        original: &Revision<'_>,
        tree: &str,
        parent: Option<&str>,
        message: &str,
        sign: bool,
    ) -> Result<String, CommandError> {
        let mut args = vec!["--no-replace-objects", "commit-tree", tree];
        if let Some(parent) = parent {
            args.extend(["-p", parent]);
        }
        if sign {
            args.push("-S");
        }
        args.extend(["-F", "-"]);
        let args = args.into_iter().map(OsStr::new).collect::<Vec<_>>();
        let raw = checked(self.git.run_with_author(
            GitRequest {
                root: Some(&self.root),
                args: &args,
                input: Some(message.as_bytes()),
                editor: None,
            },
            original.author,
            original.email,
            original.date,
        )?)?;
        Ok(std::str::from_utf8(line(&raw))
            .map_err(|_| stale())?
            .to_owned())
    }

    pub fn rewrite_commit_files(
        &self,
        plan: &FileRewritePlan,
        selected: &[bool],
        action: FileRewriteAction<'_>,
        sign: bool,
    ) -> Result<FileRewrite, CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let history = &plan.history;
        let HeadState::Attached {
            branch,
            oid: before,
        } = &history.head
        else {
            return Err(stale());
        };
        if self.id != history.worktree_id {
            return Err(stale());
        }
        if selected.iter().all(|v| *v) {
            return Err(unavailable("请给原提交保留至少一个文件。"));
        }
        if let FileRewriteAction::Extract(message) = &action
            && (message.trim().is_empty() || message.contains('\0'))
        {
            return Err(unavailable("请输入新提交说明。"));
        }
        let first = history.original.first().ok_or_else(stale)?;
        self.ensure_idle(&self.read_state()?, &history.head)?;
        self.check_rewrite_target(&history.head, first)?;
        // commit-tree needs an explicit -S even when commit.gpgSign is enabled.
        let sign = sign
            || self
                .inspect(&[
                    "config",
                    "--bool",
                    "--default=false",
                    "--get",
                    "commit.gpgSign",
                ])?
                .trim()
                == "true";
        let patch = plan.files.selected_patch(selected)?;
        if self.revision_patch(first, false, ObjectView::Original)? != plan.files.patch {
            return Err(unavailable(
                "本地替换对象改变了提交内容，无法按当前预览重写。",
            ));
        }
        let dir = tempfile::tempdir().map_err(io_failed)?;
        let path = dir.path().join("index");
        let index = Some(path.as_path());
        self.record_git(index, &["--no-replace-objects", "read-tree", first], None)?;
        self.record_git(
            index,
            &[
                "--no-replace-objects",
                "apply",
                "--cached",
                "--reverse",
                "--whitespace=nowarn",
                "-",
            ],
            Some(patch.as_bytes()),
        )?;
        let reduced = self.record_git(index, &["--no-replace-objects", "write-tree"], None)?;
        let reduced = std::str::from_utf8(line(&reduced)).map_err(|_| stale())?;
        self.record_git(
            index,
            &[
                "--no-replace-objects",
                "apply",
                "--cached",
                "--whitespace=nowarn",
                "-",
            ],
            Some(patch.as_bytes()),
        )?;
        let reapplied = self.record_git(index, &["--no-replace-objects", "write-tree"], None)?;

        let load = |oid: &str| self.inspect(&["--no-replace-objects", "cat-file", "commit", oid]);
        let raw = load(first)?;
        let revision = Revision::read(&raw, history.parent.as_deref(), sign)?;
        if line(&reapplied) != revision.tree.as_bytes() || reduced == revision.tree {
            return Err(stale());
        }
        let kept = self.create_revision(
            &revision,
            reduced,
            history.parent.as_deref(),
            revision.message,
            sign,
        )?;
        diff.active = None;
        let (extracted, after) = match action {
            FileRewriteAction::Extract(message) => {
                let extracted =
                    self.create_revision(&revision, revision.tree, Some(&kept), message, sign)?;
                let mut after = extracted.clone();
                for pair in history.original.windows(2) {
                    let raw = load(&pair[1])?;
                    let revision = Revision::read(&raw, Some(&pair[0]), sign)?;
                    after = self.create_revision(
                        &revision,
                        revision.tree,
                        Some(&after),
                        revision.message,
                        sign,
                    )?;
                }
                self.move_rewritten_branch(&history.head, first, &after, "split commit")?;
                (Some(extracted), after)
            }
            FileRewriteAction::Remove => {
                for pair in history.original.windows(2) {
                    let raw = load(&pair[1])?;
                    Revision::read(&raw, Some(&pair[0]), sign)?;
                }
                self.check_checkout_paths(&self.root, &kept, ObjectView::Original)?;
                self.check_replayed_commits(
                    &history.original[1..].join("\n"),
                    false,
                    ObjectView::Original,
                )?;
                self.require_clean_rewrite(&history.head, first)?;
                let mut args = vec![
                    "--no-replace-objects",
                    "rebase",
                    "--no-autostash",
                    "--no-update-refs",
                    "--no-fork-point",
                    "--no-autosquash",
                    "--no-rebase-merges",
                    "--reapply-cherry-picks",
                    "--empty=stop",
                ];
                if sign {
                    args.push("--gpg-sign");
                }
                args.extend(["--onto", &kept, first]);
                self.integration_write(&args, "/usr/bin/true")?;
                let after = match self.read_state()?.head {
                    HeadState::Attached {
                        branch: actual,
                        oid,
                    } if actual == *branch => oid,
                    _ => return Err(stale()),
                };
                (None, after)
            }
        };
        Ok(FileRewrite {
            worktree_id: self.id.clone(),
            branch: branch.clone(),
            before: before.clone(),
            after,
            kept,
            extracted,
        })
    }

    pub fn undo_file_rewrite(&self, edit: &FileRewrite) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let head = self.read_state()?.head;
        if edit.worktree_id != self.id || !edit.matches(&head) {
            return Err(stale());
        }
        if edit.extracted.is_some() {
            self.move_rewritten_branch(&head, &edit.kept, &edit.before, "undo split commit")?;
        } else {
            self.check_checkout_paths(&self.root, &edit.before, ObjectView::Original)?;
            self.require_clean_rewrite(&head, &edit.kept)?;
            self.integration_write(
                &[
                    "--no-replace-objects",
                    "reset",
                    "--keep",
                    &edit.before,
                    "--",
                ],
                "/usr/bin/true",
            )?;
        }
        diff.active = None;
        Ok(())
    }

    fn require_clean_rewrite(&self, head: &HeadState, first: &str) -> Result<(), CommandError> {
        let state = self.read_state()?;
        self.ensure_idle(&state, head)?;
        if state.files.iter().any(|file| file.view.index_status != '?') {
            return Err(unavailable("请先提交或贮藏已跟踪文件的改动。"));
        }
        self.check_rewrite_target(head, first)
    }

    fn move_rewritten_branch(
        &self,
        head: &HeadState,
        first: &str,
        replacement: &str,
        reason: &str,
    ) -> Result<(), CommandError> {
        let HeadState::Attached { branch, oid } = head else {
            return Err(stale());
        };
        self.ensure_open()?;
        self.ensure_idle(&self.read_state()?, head)?;
        self.check_rewrite_target(head, first)?;
        let tree = |oid: &str| {
            self.inspect(&[
                "--no-replace-objects",
                "rev-parse",
                &format!("{oid}^{{tree}}"),
            ])
        };
        if tree(oid)? != tree(replacement)? {
            return Err(stale());
        }
        self.integration_git(&[
            "update-ref",
            "-m",
            reason,
            &format!("refs/heads/{branch}"),
            replacement,
            oid,
        ])?;
        Ok(())
    }
}
