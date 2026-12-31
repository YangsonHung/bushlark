use std::sync::Arc;

use bushlark_core::{
    CommandError, HeadState, HistoryRef, PullMode, RemoteRefAction, RepositoryOperation as Op,
    StashEntry, WorktreeSession,
};
use gpui_kit::component::{WindowExt, notification::Notification};
use gpui_kit::*;

use super::{
    Workbench, WorkbenchEvent,
    diff::{Content, Origin},
    push::PushReview,
};
use crate::settings::language;
use crate::ui::form::{Answers, Form};
use crate::workspace::Projects;

impl Workbench {
    pub(super) fn identity_form(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        self.query(w, cx, WorktreeSession::repository_identity, move |this, identity, w, cx| {
            if !this.active || w.has_active_dialog(cx) {
                return;
            }
            let owner = cx.weak_entity();
            let formats = ["", "openpgp", "ssh", "x509"];
            let signing = [None, Some(true), Some(false)];
            let format = formats.iter().position(|name| *name == identity.signing_format).unwrap();
            let sign = signing.iter().position(|flag| *flag == identity.sign_commits).unwrap();
            let inherit = tr("Inherit", "继承上级配置");
            Form::new(tr("Repository Identity and Signing", "仓库身份与签名"), tr("Save", "保存"))
                .note(format!("{}\n{}", this.name, tr(
                    "Applies to all worktrees of this repository. Blank fields inherit Git settings.",
                    "对本仓库的全部工作树生效。留空继承上级 Git 配置。",
                )))
                .field(tr("Name", "姓名"), identity.name.clone())
                .field(tr("Email", "邮箱"), identity.email.clone())
                .field(tr("Key ID or public key path", "密钥 ID 或公钥路径"), identity.signing_key.clone())
                .choice(tr("Signing format", "签名格式"), [inherit, "OpenPGP", "SSH", "X.509"], format)
                .choice(tr("Sign commits", "默认签名"), [inherit, tr("Always", "开启"), tr("Never", "关闭")], sign)
                .open(w, cx, move |values, w, cx| {
                    let next = bushlark_core::GitIdentity {
                        name: values.fields[0].clone(),
                        email: values.fields[1].clone(),
                        signing_key: values.fields[2].clone(),
                        signing_format: formats[values.choices[0]].to_owned(),
                        sign_commits: signing[values.choices[1]],
                    };
                    let original = identity.clone();
                    let _ = owner.update(cx, |this, cx| {
                        if this.active && next != original {
                            this.write_then("git config --local", w, cx,
                                move |session| session.save_repository_identity(&original, &next),
                                move |_, (), w, cx| {
                                    w.push_notification(Notification::success(tr("Repository settings saved", "已保存仓库设置")), cx);
                                }
                            );
                        }
                    });
                    true
                });
        });
    }

    pub fn fetch_remotes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        if self.busy.is_some() {
            w.push_notification(
                Notification::warning(format!(
                    "{}  {}",
                    self.name,
                    tr("Busy, fetch skipped", "正在执行操作，已跳过获取")
                )),
                cx,
            );
            return;
        }
        let root = self.session.root().display().to_string();
        self.write_then(
            "git fetch --all",
            w,
            cx,
            |s| s.perform_operation(Op::Fetch { remote: None }),
            move |_, (), w, cx| {
                w.push_notification(
                    Notification::success(format!("{}  {root}", tr("Fetched", "获取完成"))),
                    cx,
                );
            },
        );
    }

    pub(super) fn op(
        &mut self,
        name: &'static str,
        operation: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expected = self.data.status.head.clone();
        self.write(name, w, cx, move |s| {
            s.perform_operation_at(Some(&expected), operation)
        });
    }

    pub(super) fn op_form(
        &self,
        form: Form,
        name: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
        operation: impl Fn(Answers) -> Op + 'static,
    ) {
        let owner = cx.weak_entity();
        let expected = self.data.status.head.clone();
        form.open(w, cx, move |values, w, cx| {
            let op = operation(values);
            let removing = match &op {
                Op::RemoveWorktree { expected }
                | Op::RemoveWorktreeWithSettings { expected, .. } => {
                    Some(std::path::Path::new(&expected.path))
                }
                _ => None,
            };
            if let Some(path) = removing
                && cx
                    .global::<Projects>()
                    .open
                    .iter()
                    .flat_map(|p| &p.roots)
                    .any(|view| view.read(cx).session.root() == path)
            {
                let tr = language(cx);
                w.push_notification(
                    Notification::warning(tr(
                        "Close this worktree before removing it.",
                        "请先关闭要移除的工作树。",
                    )),
                    cx,
                );
                return true;
            }
            let head = expected.clone();
            let _ = owner.update(cx, |this, cx| {
                if this.active {
                    this.write(name, w, cx, move |s| {
                        s.perform_operation_at(Some(&head), op)
                    });
                }
            });
            true
        });
    }

    pub(super) fn create_branch(
        &self,
        start: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let title = tr("New Branch", "新建分支");
        let form = Form::new(title, tr("Create", "创建"))
            .field(tr("Branch name", "分支名"), "")
            .field(
                tr("Start point", "起点"),
                start.unwrap_or_else(|| "HEAD".into()),
            )
            .check(tr("Switch to the new branch", "切换到新分支"), true);
        self.op_form(form, "git branch", w, cx, |values| Op::CreateBranch {
            name: values.fields[0].clone(),
            start: Some(values.fields[1].clone()),
            switch: values.checks[0],
        });
    }

    pub(super) fn create_tag(
        &self,
        target: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let form = Form::new(tr("New Tag", "新建标签"), tr("Create", "创建"))
            .field(tr("Tag name", "标签名"), "")
            .field(
                tr("Revision", "目标提交"),
                target.unwrap_or_else(|| "HEAD".into()),
            )
            .field(tr("Annotation (optional)", "附注（可选）"), "");
        self.op_form(form, "git tag", w, cx, |values| Op::CreateTag {
            name: values.fields[0].clone(),
            target: Some(values.fields[1].clone()),
            message: Some(values.fields[2].clone()),
        });
    }

    pub(super) fn checkout_revision(&self, target: String, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let form = Form::new(
            tr("Check Out Detached HEAD", "以分离 HEAD 签出"),
            tr("Check Out", "签出"),
        )
        .field(tr("Branch, tag or commit", "分支、标签或提交"), target);
        self.op_form(form, "git switch --detach", w, cx, |values| {
            Op::CheckoutDetached {
                target: values.fields[0].clone(),
            }
        });
    }

    pub(super) fn remote_form(
        &self,
        remote: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        if let Some(name) = remote {
            let form = Form::new(
                tr("Change Remote URL", "更改远程地址"),
                tr("Change", "更改"),
            )
            .note(name.clone())
            .field(tr("New URL", "新地址"), "");
            self.op_form(form, "git remote set-url", w, cx, move |values| {
                Op::SetRemoteUrl {
                    name: name.clone(),
                    url: values.fields[0].clone(),
                }
            });
        } else {
            let form = Form::new(tr("Add Remote", "添加远程仓库"), tr("Add", "添加"))
                .field(
                    tr("Name", "名称"),
                    if self.data.info.remotes.is_empty() {
                        "origin"
                    } else {
                        ""
                    },
                )
                .field(tr("Repository URL", "仓库地址"), "");
            self.op_form(form, "git remote add", w, cx, |values| Op::AddRemote {
                name: values.fields[0].clone(),
                url: values.fields[1].clone(),
            });
        }
    }

    fn sync_target(&self) -> Option<(Vec<String>, usize, String)> {
        let remotes = self
            .data
            .info
            .remotes
            .iter()
            .map(|r| r.name.clone())
            .collect::<Vec<_>>();
        if remotes.is_empty() {
            return None;
        }
        if let Some(upstream) = &self.data.info.upstream
            && let Some((index, branch)) = self.data.info.remote_branch(&upstream.name)
        {
            return Some((remotes, index, branch));
        }
        let i = remotes
            .iter()
            .position(|name| name == "origin")
            .unwrap_or(0);
        Some((remotes, i, self.branch.clone()))
    }

    pub(super) fn pull_form(&self, source: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let Some((remotes, mut index, mut branch)) = self.sync_target() else {
            self.remote_form(None, w, cx);
            return;
        };
        if let Some(source) = source {
            let Some((i, name)) = self.data.info.remote_branch(&source) else {
                w.push_notification(
                    Notification::warning(tr(
                        "Check the fetch mapping for this remote branch.",
                        "请检查该远程分支的获取映射。",
                    )),
                    cx,
                );
                return;
            };
            index = i;
            branch = name;
        }
        let form = Form::new(tr("Pull", "拉取"), tr("Pull", "拉取"))
            .note(format!("{}  {}", tr("Into", "拉取到"), self.branch))
            .field(tr("Remote branch", "远程分支"), branch)
            .choice(tr("Remote", "远程仓库"), remotes.clone(), index)
            .choice(
                tr("Strategy", "拉取方式"),
                [
                    tr("Fast-forward only", "仅快进"),
                    tr("Merge", "合并"),
                    tr("Rebase", "变基"),
                    tr("Squash", "压缩"),
                    tr("Create a merge commit", "创建合并提交"),
                ],
                0,
            );
        self.op_form(form, "git pull", w, cx, move |values| {
            let mode = [
                PullMode::FastForwardOnly,
                PullMode::Merge,
                PullMode::Rebase,
                PullMode::Squash,
                PullMode::NoFastForward,
            ][values.choices[1]];
            Op::Pull {
                remote: remotes[values.choices[0]].clone(),
                branch: values.fields[0].clone(),
                mode,
            }
        });
    }

    pub(super) fn push_form(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        if !self.active {
            return;
        }
        let HeadState::Attached { branch, .. } = &self.data.status.head else {
            w.push_notification(
                Notification::warning(tr(
                    "Check out a branch with commits first.",
                    "请先签出包含提交的本地分支。",
                )),
                cx,
            );
            return;
        };
        let Some((remotes, index, target)) = self.sync_target() else {
            self.remote_form(None, w, cx);
            return;
        };
        let source = branch.clone();
        let owner = cx.weak_entity();
        Form::new(tr("Push Commits", "推送提交"), tr("Preview", "预览"))
            .note(format!(
                "{}\n{}  {}",
                self.session.root().display(),
                tr("Local branch", "本地分支"),
                branch
            ))
            .field(tr("Destination branch", "目标分支"), target)
            .choice(tr("Remote", "远程仓库"), remotes.clone(), index)
            .check(
                tr("Set upstream", "设置上游分支"),
                self.data.info.upstream.is_none(),
            )
            .open(w, cx, move |values, w, cx| {
                let target = values.fields[0].clone();
                if target.is_empty() {
                    return false;
                }
                let remote = remotes[values.choices[0]].clone();
                let source = source.clone();
                let destination = format!("{source}  →  {remote}/{target}");
                let protected = bushlark_core::protected_branch(&target);
                let upstream = values.checks[0];
                let _ = owner.update(cx, |this, cx| {
                    this.query(
                        w,
                        cx,
                        move |s| s.read_push_preview(&remote, &source, Some(&target)),
                        move |this, preview, w, cx| {
                            if !this.active {
                                return;
                            }
                            if upstream && !preview.can_track() {
                                w.push_notification(Notification::warning(tr(
                                    "No unique tracking ref. Check the fetch mapping or uncheck Set upstream.",
                                    "缺少唯一跟踪引用。请检查获取映射或取消勾选设置上游分支。",
                                )), cx);
                                return;
                            }
                            let count = preview.commits.len();
                            let preview = Arc::new(preview);
                            let review = cx.new(|cx| {
                                PushReview::new(preview.clone(), this.session.clone(), cx)
                            });
                            let mut note = format!("{}\n{destination}", this.session.root().display());
                            if !preview.same_endpoint() {
                                note.push_str(tr(
                                    "\nFetch and push destinations differ. Showing all reachable commits.",
                                    "\n推送与获取地址不一致，已展示本地分支的全部历史。"
                                ));
                            }
                            let mut form = Form::new(
                                format!("{} ({count})", tr("Push", "推送")),
                                tr("Push", "推送"),
                            )
                            .note(note)
                            .preview(review);
                            if !protected && preview.same_endpoint() && preview.can_track() {
                                form =
                                    form.check(tr("Force with lease", "强制推送（带租约）"), false);
                            }
                            this.op_form(form, "git push", w, cx, move |values| Op::Push {
                                preview: preview.as_ref().clone(),
                                set_upstream: upstream,
                                force_with_lease: values.checks.first() == Some(&true),
                            });
                        },
                    )
                });
                true
            });
    }

    pub(super) fn tag_action(
        &self,
        tag: HistoryRef,
        action: RemoteRefAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((remotes, index, _)) = self.sync_target() else {
            self.remote_form(None, w, cx);
            return;
        };
        let tr = language(cx);
        let owner = cx.weak_entity();
        let title = if action == RemoteRefAction::PushTag {
            tr("Push Tag", "推送标签")
        } else {
            tr("Delete Remote Tag", "删除远程标签")
        };
        Form::new(title, tr("Preview", "预览"))
            .note(tag.name.clone())
            .choice(tr("Remote", "远程仓库"), remotes.clone(), index)
            .open(w, cx, move |v, w, cx| {
                let remote = remotes[v.choices[0]].clone();
                let _ = owner.update(cx, |this, cx| {
                    this.confirm_remote_ref(remote, tag.clone(), action, w, cx);
                });
                true
            });
    }

    pub(super) fn confirm_remote_ref(
        &self,
        remote: String,
        reference: HistoryRef,
        action: RemoteRefAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        self.query(
            w,
            cx,
            move |s| s.plan_remote_ref(&remote, &reference, action),
            move |this, plan, w, cx| {
                if !this.active || w.has_active_dialog(cx) {
                    return;
                }
                let form = match action {
                    RemoteRefAction::PushTag => {
                        Form::new(tr("Push Tag", "推送标签"), tr("Push", "推送"))
                    }
                    RemoteRefAction::Delete => Form::new(
                        tr("Delete Remote Reference?", "删除远程引用？"),
                        tr("Delete", "删除"),
                    )
                    .danger(),
                };
                this.op_form(
                    form.note(plan.description()),
                    "git push",
                    w,
                    cx,
                    move |_| Op::PushRef(plan.clone()),
                );
            },
        );
    }

    pub(super) fn delete_tag(&self, tag: HistoryRef, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let tr = language(cx);
        Form::new(
            tr("Delete Local Tag?", "删除本地标签？"),
            tr("Delete", "删除"),
        )
        .note(tag.name.clone())
        .danger()
        .open(w, cx, move |_, w, cx| {
            let tag = tag.clone();
            let action = Op::DeleteTag {
                name: tag.name.clone(),
                oid: tag.object_oid.clone(),
            };
            let _ = owner.update(cx, |this, cx| {
                this.write_then(
                    "git tag -d",
                    w,
                    cx,
                    move |s| s.perform_operation(action),
                    move |this, (), _, cx| {
                        this.deleted_tag = Some(tag);
                        cx.notify();
                    },
                );
            });
            true
        });
    }

    pub(super) fn stash_form(&self, ids: Vec<String>, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let title = if ids.is_empty() {
            tr("Stash Changes", "贮藏更改")
        } else {
            tr("Stash Selected Files", "贮藏选中文件")
        };
        let untracked = self
            .data
            .status
            .files
            .iter()
            .any(|f| f.worktree_status == '?' && ids.contains(&f.id));
        let form = Form::new(title, tr("Stash", "贮藏"))
            .field(tr("Message (optional)", "说明（可选）"), "")
            .check(tr("Keep staged changes", "保留暂存区"), false)
            .check(tr("Include untracked files", "包括未跟踪文件"), untracked);
        self.op_form(form, "git stash push", w, cx, move |values| Op::StashPush {
            message: values.fields[0].clone(),
            keep_index: values.checks[0],
            include_untracked: values.checks[1],
            file_ids: ids.clone(),
        });
    }

    pub(super) fn apply_stash(
        &self,
        stash: StashEntry,
        pop: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let title = if pop {
            tr("Pop Stash", "弹出贮藏")
        } else {
            tr("Apply Stash", "应用贮藏")
        };
        let form = Form::new(title, title)
            .note(stash.message.clone())
            .check(tr("Restore staged state", "恢复暂存状态"), false);
        self.op_form(form, "git stash", w, cx, move |values| Op::StashApply {
            stash: stash.clone(),
            pop,
            restore_index: values.checks[0],
        });
    }

    pub(super) fn worktree_form(
        &self,
        target: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let path = self
            .session
            .root()
            .with_file_name(format!("{}-worktree", self.name));
        Form::new(tr("New Worktree", "新建工作树"), tr("Create", "创建"))
            .field(
                tr("Absolute path", "绝对路径"),
                path.to_string_lossy().to_string(),
            )
            .field(
                tr("Branch or revision", "分支或提交"),
                target.unwrap_or_else(|| "HEAD".into()),
            )
            .field(tr("New branch (optional)", "新分支（可选）"), "")
            .check(tr("Open after creation", "创建后打开"), true)
            .open(w, cx, move |values, w, cx| {
                let path = values.fields[0].clone();
                let op = Op::AddWorktree {
                    path: path.clone(),
                    target: Some(values.fields[1].clone()),
                    new_branch: Some(values.fields[2].clone()).filter(|s| !s.is_empty()),
                };
                let _ = owner.update(cx, |this, cx| {
                    this.write_then(
                        "git worktree add",
                        w,
                        cx,
                        move |s| s.perform_operation(op),
                        move |_, (), _, cx| {
                            if values.checks[0] {
                                cx.emit(WorkbenchEvent::Open(path.into()));
                            }
                        },
                    )
                });
                true
            });
    }

    pub(super) fn apply_patch(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let clipboard = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        let has_patch = clipboard.starts_with("diff --git ") || clipboard.starts_with("--- ");
        let prompt = Form::new(tr("Apply Patch", "应用补丁"), tr("Preview", "预览"))
            .field(tr("Patch file path", "补丁文件路径"), "")
            .check(tr("Use clipboard instead", "从剪贴板读取"), has_patch)
            .check(tr("Apply to index", "应用到暂存区"), false)
            .check(tr("Reverse patch", "反向应用"), false);
        prompt.open(w, cx, move |values, w, cx| {
            let from_clip = values.checks[0];
            let staged = values.checks[1];
            let reverse = values.checks[2];
            let clipboard = clipboard.clone();
            let path = values.fields[0].clone();
            if !from_clip && path.is_empty() {
                return false;
            }
            let _ = owner.update(cx, |this, cx| {
                this.query(
                    w,
                    cx,
                    move |_| {
                        if from_clip {
                            Ok(clipboard)
                        } else {
                            std::fs::read_to_string(path)
                                .map_err(|e| CommandError::new("file_error", e.to_string()))
                        }
                    },
                    move |this, text, w, cx| {
                        if !this.active {
                            return;
                        }
                        let owner = cx.weak_entity();
                        let target = if staged {
                            tr("Staging Area", "暂存区")
                        } else {
                            tr("Working Tree", "工作树")
                        };
                        let note = text.lines().take(60).collect::<Vec<_>>().join("\n");
                        let title = format!("{}  →  {}", tr("Patch", "补丁"), target);
                        this.open_diff(
                            Content::patch(title.clone(), text.clone(), Origin::ReadOnly),
                            w,
                            cx,
                        );
                        Form::new(title, tr("Apply", "应用")).note(note).open(
                            w,
                            cx,
                            move |_, w, cx| {
                                let text = text.clone();
                                let _ = owner.update(cx, |this, cx| {
                                    this.write("git apply", w, cx, move |s| {
                                        s.apply_patch_text(&text, reverse, staged)
                                    })
                                });
                                true
                            },
                        );
                    },
                )
            });
            true
        });
    }
}
