mod files;
pub use files::{FileRewrite, FileRewriteAction, FileRewritePlan};

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt::Write;

use super::{checked, stale, unavailable};
use crate::git::ObjectView;
use crate::{CommandError, GitRequest, HeadState, WorktreeSession};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodoAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

#[derive(Clone, Debug)]
pub struct RebaseEntry {
    pub oid: String,
    pub message: String,
    pub action: TodoAction,
}

#[derive(Clone, Debug)]
pub struct RebasePlan {
    pub entries: Vec<RebaseEntry>,
    worktree_id: String,
    head: HeadState,
    parent: Option<String>,
    original: Vec<String>,
}

impl RebasePlan {
    pub fn includes_root(&self) -> bool {
        self.parent.is_none()
    }

    fn editor_input(&self, prefix: &str) -> Result<String, CommandError> {
        let mut pending: HashSet<&str> = self.original.iter().map(String::as_str).collect();
        let mut input = self.original.join("\n");
        writeln!(input, "\ntodo\n{prefix}").unwrap();
        let mut has_previous = false;
        for entry in &self.entries {
            if !pending.remove(entry.oid.as_str()) {
                return Err(stale());
            }
            let instruction = match entry.action {
                TodoAction::Pick => "pick",
                TodoAction::Reword => "reword",
                TodoAction::Edit => "edit",
                TodoAction::Squash | TodoAction::Fixup if !has_previous => {
                    return Err(unavailable("压缩或修补前必须保留一个提交。"));
                }
                TodoAction::Squash => "squash",
                TodoAction::Fixup => "fixup",
                TodoAction::Drop => "drop",
            };
            has_previous |= entry.action != TodoAction::Drop;
            writeln!(input, "{instruction} {}", entry.oid).unwrap();
            if entry.action == TodoAction::Reword {
                if entry.message.trim().is_empty() || entry.message.contains('\0') {
                    return Err(CommandError::new(
                        "invalid_request",
                        "请输入有效的提交说明。",
                    ));
                }
                for line in entry.message.lines() {
                    writeln!(input, ":{line}").unwrap();
                }
                input.push_str(".\n");
            }
        }
        if !pending.is_empty() {
            return Err(stale());
        }
        if !has_previous && self.parent.is_none() {
            return Err(unavailable("从根提交开始变基时至少保留一个提交。"));
        }
        input.push_str("end\n");
        Ok(input)
    }
}

const SEQUENCE_EDITOR: &str = r#"/bin/sh -ec '
while read -r command oid rest; do
    test "$command" = pick || break
    IFS= read -r expected <&3
    test "$oid" = "$expected"
done 3<&0 < "$1"
IFS= read -r marker
test "$marker" = todo
IFS= read -r prefix
printf "%s" "$prefix" > "${1%/*}/bushlark-comment"
while read -r action oid; do
    test "$action" != end || exit 0
    printf "%s %s\n" "$action" "$oid"
    if test "$action" = reword; then
        while IFS= read -r line; do
            test "$line" != . || break
            printf "%s\n" "${line#?}"
        done > "${1%/*}/bushlark-message-$oid"
    fi
done > "$1"
exit 1
' bushlark"#;

// Git keeps the rebase directory through conflicts, including when the app
// closes. Git removes the messages together with that directory on completion.
pub(super) const MESSAGE_EDITOR: &str = r#"/bin/sh -ec '
dir=$(/usr/bin/git rev-parse --git-path rebase-merge)
test -f "$dir/done" || exit 0
last=$(/usr/bin/tail -n 1 "$dir/done")
case "$last" in
    "reword "*|"r "*) rest=${last#* }; oid=${rest%% *} ;;
    *) exit 0 ;;
esac
case "$oid" in *[!a-f0-9]*|"") exit 1 ;; esac
file="$dir/bushlark-message-$oid"
test -f "$file" || exit 0
/bin/cat "$file" > "$1"
' bushlark"#;

impl WorktreeSession {
    pub(crate) fn check_rewrite_target(
        &self,
        head: &HeadState,
        first_oid: &str,
    ) -> Result<(), CommandError> {
        let HeadState::Attached { branch, .. } = head else {
            return Ok(());
        };
        if !crate::protected_branch(branch) {
            return Ok(());
        }
        let remote_branches = self.inspect(&[
            "--no-replace-objects",
            "for-each-ref",
            "--format=%(refname)",
            "--contains",
            first_oid,
            "refs/remotes/",
        ])?;
        let remotes = self.remote_info()?;
        let suffix = format!("/{branch}");
        if remote_branches.lines().any(|reference| {
            remotes
                .iter()
                .any(|remote| remote.source_branch(reference).as_ref() == Some(branch))
                || reference
                    .strip_prefix("refs/remotes/")
                    .and_then(|name| name.strip_suffix(&suffix))
                    .is_some_and(|remote| {
                        !remote.contains('/') && !remotes.iter().any(|config| config.name == remote)
                    })
        }) {
            return Err(unavailable("受保护分支上已推送的提交不能改写。"));
        }
        Ok(())
    }

    pub fn read_rebase_plan(&self, first_oid: &str) -> Result<RebasePlan, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        self.ensure_idle(&state, &state.head)?;
        let head = state
            .head
            .oid()
            .ok_or_else(|| unavailable("当前分支还没有提交。"))?;
        if first_oid.len() != head.len() || !first_oid.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(CommandError::new(
                "invalid_request",
                "请选择完整的提交 ID。",
            ));
        }
        self.check_rewrite_target(&state.head, first_oid)?;
        let parents =
            self.integration_git(&["rev-list", "--parents", "-n", "1", first_oid, "--"])?;
        let parent = std::str::from_utf8(&parents)
            .map_err(|_| stale())?
            .split_whitespace()
            .nth(1)
            .map(str::to_owned);
        let range = match &parent {
            Some(parent) => format!("{parent}..{head}"),
            None => head.to_owned(),
        };
        let log = self.integration_git(&[
            "log",
            "--reverse",
            "--no-show-signature",
            "--no-notes",
            "--no-color",
            "--format=%H%x00%P%x00%B",
            "-z",
            &range,
            "--",
        ])?;
        let mut fields = log.split(|byte| *byte == 0);
        if fields.next_back() != Some(&[][..]) {
            return Err(stale());
        }
        let mut entries = Vec::new();
        while let Some(oid) = fields.next() {
            if oid.len() != head.len() || !oid.iter().all(u8::is_ascii_hexdigit) {
                return Err(stale());
            }
            let parents = fields.next().ok_or_else(stale)?;
            let message = fields.next().ok_or_else(stale)?;
            if parents.contains(&b' ') {
                return Err(unavailable("所选范围包含合并提交，仅支持线性变基。"));
            }
            entries.push(RebaseEntry {
                oid: std::str::from_utf8(oid).map_err(|_| stale())?.to_owned(),
                message: String::from_utf8_lossy(message).into_owned(),
                action: TodoAction::Pick,
            });
        }
        if entries.first().map(|entry| entry.oid.as_str()) != Some(first_oid) {
            return Err(unavailable("所选提交不在当前分支的线性历史中。"));
        }
        Ok(RebasePlan {
            worktree_id: self.id.clone(),
            head: state.head,
            parent,
            original: entries.iter().map(|entry| entry.oid.clone()).collect(),
            entries,
        })
    }

    pub fn interactive_rebase(&self, plan: &RebasePlan) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        if self.id != plan.worktree_id {
            return Err(stale());
        }
        let mut prefix = String::from("#Bushlark#");
        while plan
            .entries
            .iter()
            .any(|entry| entry.message.lines().any(|line| line.starts_with(&prefix)))
        {
            prefix.push('#');
        }
        let comment = format!("core.commentString={prefix}");
        let input = plan.editor_input(&prefix)?;
        self.ensure_idle(&self.read_state()?, &plan.head)?;
        self.check_rewrite_target(&plan.head, plan.original.first().ok_or_else(stale)?)?;
        if let Some(parent) = &plan.parent {
            self.check_checkout_paths(&self.root, parent, ObjectView::Repository)?;
        }
        let replay = plan
            .entries
            .iter()
            .filter(|item| item.action != TodoAction::Drop)
            .map(|item| item.oid.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        self.check_replayed_commits(&replay, false, ObjectView::Repository)?;
        let args = [
            "-c",
            &comment,
            "-c",
            "core.abbrev=no",
            "-c",
            "rebase.abbreviateCommands=false",
            "-c",
            "rebase.instructionFormat=%s",
            "rebase",
            "--interactive",
            "--no-autostash",
            "--no-autosquash",
            "--no-update-refs",
            "--no-rebase-merges",
            "--no-fork-point",
            "--empty=stop",
            plan.parent.as_deref().unwrap_or("--root"),
        ]
        .map(OsStr::new);
        self.ensure_open()?;
        diff.active = None;
        checked(self.git.run_with_sequence_editor(
            GitRequest {
                root: Some(&self.root),
                args: &args,
                input: Some(input.as_bytes()),
                editor: Some(OsStr::new(MESSAGE_EDITOR)),
            },
            OsStr::new(SEQUENCE_EDITOR),
        )?)?;
        Ok(())
    }
}
