use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::{OperationKind, OperationStep, checked, stale};
use crate::git::{ObjectView, io_failed, line};
use crate::{CommandError, GitRequest, WorktreeSession};

impl WorktreeSession {
    pub(super) fn check_replayed_commits(
        &self,
        commits: &str,
        reverse: bool,
        view: ObjectView,
    ) -> Result<(), CommandError> {
        if commits.is_empty() {
            return Ok(());
        }
        self.check_local_paths(&self.root, || {
            let mut args = vec![
                "log",
                "--root",
                "--no-walk",
                "--stdin",
                "--format=",
                "--no-show-signature",
                "--no-notes",
                "--no-color",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                "--name-only",
                "-z",
                "--diff-filter=ACMRT",
            ];
            if view == ObjectView::Original {
                args.insert(0, "--no-replace-objects");
            }
            if reverse {
                args.push("-R");
            }
            let args = args.into_iter().map(OsStr::new).collect::<Vec<_>>();
            checked(self.git.run(GitRequest {
                root: Some(&self.root),
                args: &args,
                input: Some(commits.as_bytes()),
                editor: None,
            })?)
        })
    }

    pub(super) fn check_rebase_range(&self, base: &str, tip: &str) -> Result<(), CommandError> {
        self.check_local_paths(&self.root, || {
            self.integration_git(&[
                "log",
                "--root",
                "--format=",
                "--no-show-signature",
                "--no-notes",
                "--no-color",
                "--no-renames",
                "--name-only",
                "-z",
                "--diff-filter=ACMRT",
                &format!("{base}..{tip}"),
                "--",
            ])
        })
    }

    pub(crate) fn check_recovery_paths(
        &self,
        kind: OperationKind,
        step: OperationStep,
    ) -> Result<(), CommandError> {
        let git_dir = self.integration_git(&["rev-parse", "--absolute-git-dir"])?;
        let dir = Path::new(OsStr::from_bytes(line(&git_dir)));
        let operation = match kind {
            OperationKind::Rebase if dir.join("rebase-merge").is_dir() => dir.join("rebase-merge"),
            OperationKind::Rebase => dir.join("rebase-apply"),
            _ => dir.join("sequencer"),
        };
        let read_oid = |name| {
            let raw = fs::read_to_string(operation.join(name)).map_err(io_failed)?;
            let oid = raw.trim();
            if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(stale());
            }
            Ok(oid.to_owned())
        };
        if step == OperationStep::Abort {
            let original = match kind {
                OperationKind::Rebase => read_oid("orig-head")?,
                _ if operation.join("head").is_file() => read_oid("head")?,
                _ => "HEAD".to_owned(),
            };
            return self.check_checkout_paths(&self.root, &original, ObjectView::Repository);
        }
        if step == OperationStep::Skip {
            self.check_checkout_paths(&self.root, "HEAD", ObjectView::Repository)?;
        }
        let todo = match kind {
            OperationKind::Merge => return Ok(()),
            OperationKind::Rebase if operation.ends_with("rebase-apply") => {
                return self.check_rebase_range(&read_oid("onto")?, &read_oid("orig-head")?);
            }
            OperationKind::Rebase => operation.join("git-rebase-todo"),
            _ => operation.join("todo"),
        };
        if !todo.try_exists().map_err(io_failed)? {
            return Ok(());
        }
        let instructions = fs::read(todo).map_err(io_failed)?;
        let mut commits = String::new();
        let instructions = String::from_utf8_lossy(&instructions);
        let mut pending_labels = HashSet::new();
        for line in instructions.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("label" | "l") => {
                    pending_labels.insert(fields.next().ok_or_else(stale)?);
                    continue;
                }
                Some("reset" | "t" | "merge" | "m") => {
                    let mut targets = fields.peekable();
                    if matches!(targets.peek(), Some(&"-C" | &"-c")) {
                        targets.next();
                        targets.next().ok_or_else(stale)?;
                    }
                    if targets.peek() == Some(&"[new") {
                        continue;
                    }
                    for target in targets.take_while(|field| !field.starts_with('#')) {
                        if pending_labels.contains(target) {
                            self.check_checkout_paths(&self.root, "HEAD", ObjectView::Repository)?;
                            continue;
                        }
                        let reference = format!("refs/rewritten/{target}");
                        let label = self.integration_git(&[
                            "for-each-ref",
                            "--format=%(refname)",
                            "--",
                            &reference,
                        ])?;
                        let oid = if label
                            .split(|b| *b == b'\n')
                            .any(|id| id == reference.as_bytes())
                        {
                            self.resolve_commit(&reference)?
                        } else if target == "onto" {
                            read_oid("onto")?
                        } else {
                            self.resolve_commit(target)?
                        };
                        self.check_checkout_paths(&self.root, &oid, ObjectView::Repository)?;
                    }
                    continue;
                }
                Some(
                    "pick" | "p" | "edit" | "e" | "reword" | "r" | "fixup" | "f" | "squash" | "s"
                    | "revert",
                ) => {}
                _ => continue,
            }
            let Some(oid) = fields.find(|field| !matches!(*field, "-C" | "-c")) else {
                return Err(stale());
            };
            if !oid.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(stale());
            }
            commits.push_str(oid);
            commits.push('\n');
        }
        self.check_replayed_commits(
            &commits,
            kind == OperationKind::Revert,
            ObjectView::Repository,
        )
    }
}
