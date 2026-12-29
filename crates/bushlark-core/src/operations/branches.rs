use std::collections::BTreeMap;

use crate::git::run;
use crate::{CommandError, HeadState, IntegrationAction, MergeMode, WorktreeSession};

#[derive(Clone, PartialEq, Eq)]
pub struct TrackedBranch {
    pub name: String,
    pub upstream: String,
    oid: String,
    remote: String,
    checked_out: bool,
}

pub enum BranchUpdate {
    Updated,
    Current,
    NoUpstream,
    InUse,
    Diverged,
    Changed,
    Failed(CommandError),
}

impl WorktreeSession {
    pub fn tracked_branches(&self) -> Result<Vec<TrackedBranch>, CommandError> {
        let output = self.inspect(&[
            "for-each-ref",
            "--format=%(refname:strip=2)%00%(objectname)%00%(upstream)%00%(upstream:remotename)%00%(if)%(worktreepath)%(then)used%(end)",
            "refs/heads/",
        ])?;
        output
            .lines()
            .map(|line| {
                let fields = line.split('\0').collect::<Vec<_>>();
                let [name, oid, upstream, remote, used] = fields.as_slice() else {
                    return Err(CommandError::new("git_failed", "无法读取分支跟踪信息。"));
                };
                Ok(TrackedBranch {
                    name: (*name).to_owned(),
                    oid: (*oid).to_owned(),
                    upstream: (*upstream).to_owned(),
                    remote: (*remote).to_owned(),
                    checked_out: *used == "used",
                })
            })
            .collect()
    }

    pub fn update_branches(
        &self,
        expected_head: &HeadState,
        selected: &[TrackedBranch],
    ) -> Result<Vec<(String, BranchUpdate)>, CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        if &state.head != expected_head || self.current_operation(&state)?.is_some() {
            return Err(CommandError::new(
                "stale_selection",
                "分支或 Git 操作已变化，请刷新后重试。",
            ));
        }
        let mut fetched = BTreeMap::new();
        for branch in selected {
            let remote = branch.remote.as_str();
            if remote.is_empty() || remote == "." || fetched.contains_key(remote) {
                continue;
            }
            let result = self.check_remote(remote).and_then(|_| {
                self.operation_output(&["fetch", "--no-recurse-submodules", "--", remote])
            });
            fetched.insert(remote, result);
        }
        let current = self.tracked_branches()?;
        let by_name = current
            .iter()
            .map(|item| (item.name.as_str(), item))
            .collect::<BTreeMap<_, _>>();
        diff.active = None;
        let mut report = Vec::new();
        for branch in selected {
            let outcome = if by_name.get(branch.name.as_str()).copied() != Some(branch) {
                BranchUpdate::Changed
            } else if branch.upstream.is_empty() {
                BranchUpdate::NoUpstream
            } else if let Some(Err(error)) = fetched.get(branch.remote.as_str()) {
                BranchUpdate::Failed(error.clone())
            } else {
                self.fast_forward(expected_head, branch)
                    .unwrap_or_else(BranchUpdate::Failed)
            };
            report.push((branch.name.clone(), outcome));
        }
        Ok(report)
    }

    fn fast_forward(
        &self,
        head: &HeadState,
        branch: &TrackedBranch,
    ) -> Result<BranchUpdate, CommandError> {
        let current =
            matches!(head, HeadState::Attached { branch: name, .. } if name == &branch.name);
        if branch.checked_out && !current {
            return Ok(BranchUpdate::InUse);
        }
        let target = self.resolve_commit(&branch.upstream)?;
        if target == branch.oid {
            return Ok(BranchUpdate::Current);
        }
        let check = run(
            self.git.as_ref(),
            Some(&self.root),
            &["merge-base", "--is-ancestor", &branch.oid, &target],
        )?;
        if check.status.code() == Some(1) {
            return Ok(BranchUpdate::Diverged);
        }
        if !check.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法检查分支关系。",
                &check,
            ));
        }
        if current {
            self.integrate_at(
                head,
                IntegrationAction::Merge {
                    target,
                    mode: MergeMode::FfOnly,
                },
            )?;
        } else {
            // A local fetch checks both fast-forward ancestry and linked worktree ownership at write time.
            let destination = format!("refs/heads/{}", branch.name);
            if self.resolve_commit(&destination)? != branch.oid {
                return Ok(BranchUpdate::Changed);
            }
            let refspec = format!("{target}:{destination}");
            self.operation_output(&[
                "fetch",
                "--no-recurse-submodules",
                "--no-tags",
                "--no-write-fetch-head",
                "--",
                ".",
                &refspec,
            ])?;
        }
        Ok(BranchUpdate::Updated)
    }
}
