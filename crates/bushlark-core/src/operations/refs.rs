use super::{metadata::display_url, protected_branch};
use crate::{CommandError, HistoryRef, HistoryRefKind, WorktreeSession};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteRefAction {
    PushTag,
    Delete,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RemoteRefPlan {
    action: RemoteRefAction,
    worktree_id: String,
    reference: HistoryRef,
    remote: String,
    destination: String,
    url: String,
}

impl std::fmt::Debug for RemoteRefPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteRefPlan")
            .field("action", &self.action)
            .field("reference", &self.reference)
            .field("remote", &self.remote)
            .finish_non_exhaustive()
    }
}

impl RemoteRefPlan {
    pub fn description(&self) -> String {
        format!(
            "{}  {}\n{}\n{}",
            self.remote,
            display_url(&self.url),
            self.destination,
            self.reference.object_oid
        )
    }
}

impl WorktreeSession {
    pub fn plan_remote_ref(
        &self,
        remote: &str,
        reference: &HistoryRef,
        action: RemoteRefAction,
    ) -> Result<RemoteRefPlan, CommandError> {
        self.check_remote(remote)?;
        if !self.read_history_refs()?.refs.contains(reference) {
            return Err(CommandError::new(
                "stale_selection",
                "引用已变化，请重新选择。",
            ));
        }
        let destination = match (reference.kind, action) {
            (HistoryRefKind::Tag, _) => reference.id.clone(),
            (HistoryRefKind::Remote, RemoteRefAction::Delete) => {
                let config = self.remote_config(remote)?;
                let branch = config.source_branch(&reference.id).ok_or_else(|| {
                    CommandError::new("invalid_request", "无法唯一确定远程跟踪分支的来源。")
                })?;
                if config.tracking_ref(&branch).as_deref() != Some(&reference.id) {
                    return Err(CommandError::new("invalid_request", "远程分支映射不唯一。"));
                }
                if protected_branch(&branch) {
                    return Err(CommandError::new(
                        "action_unavailable",
                        "不能删除远程受保护分支。",
                    ));
                }
                format!("refs/heads/{branch}")
            }
            _ => {
                return Err(CommandError::new(
                    "invalid_request",
                    "请选择远程分支或标签。",
                ));
            }
        };
        let url = self.inspect(&["remote", "get-url", "--push", "--all", "--", remote])?;
        if url.lines().count() != 1 {
            return Err(CommandError::new(
                "action_unavailable",
                "请选择只有一个推送地址的远程仓库。",
            ));
        }
        Ok(RemoteRefPlan {
            action,
            worktree_id: self.id.clone(),
            reference: reference.clone(),
            remote: remote.to_owned(),
            destination,
            url,
        })
    }

    pub(super) fn push_remote_ref(&self, plan: &RemoteRefPlan) -> Result<(), CommandError> {
        if &self.plan_remote_ref(&plan.remote, &plan.reference, plan.action)? != plan {
            return Err(CommandError::new(
                "stale_selection",
                "推送地址或引用已变化，请重新确认。",
            ));
        }
        let oid = &plan.reference.object_oid;
        let destination = &plan.destination;
        let mut args = vec!["push", "--no-follow-tags", "--recurse-submodules=no"];
        let lease;
        let refspec = match plan.action {
            RemoteRefAction::PushTag => format!("{oid}:{destination}"),
            RemoteRefAction::Delete => {
                lease = format!("--force-with-lease={destination}:{oid}");
                args.push(&lease);
                format!(":{destination}")
            }
        };
        args.extend(["--", &plan.remote, &refspec]);
        self.operation_output(&args)?;
        Ok(())
    }
}
