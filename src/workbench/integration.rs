use std::sync::Arc;

use bushlark_core::{
    ConflictChoice, ConflictKind, HeadState, IntegrationAction, MergeMode, OperationKind,
    OperationStep, RebaseOptions, ResetMode, TodoAction,
};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{PopupMenu, PopupMenuItem},
    notification::Notification,
};
use gpui_kit::{assets::IconName as Glyph, *};

use super::{
    Workbench,
    merge::{MergeEditor, MergeEvent},
    rebase::{RebaseEditor, RebaseEvent},
    tabs::Document,
};
use crate::settings::language;
use crate::ui::{
    copy_text, form::Form, head_label, icon, label, menu_item, short_oid, theme::palette,
};

impl Workbench {
    pub(super) fn commit_menu(
        &self,
        mut menu: PopupMenu,
        oid: String,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let tr = language(cx);
        let summary = self
            .log
            .rows()
            .iter()
            .find(|r| r.oid == oid)
            .map(|r| r.summary.clone())
            .unwrap_or_default();
        let head = self.data.status.head.oid() == Some(&oid);
        let patch = oid.clone();
        let show = oid.clone();
        let compare = oid.clone();
        let browse = oid.clone();
        menu = menu
            .max_h(px(570.))
            .scrollable(true)
            .item(
                PopupMenuItem::new(tr("Copy Subject", "复制提交主题"))
                    .on_click(move |_, _, cx| copy_text(summary.clone(), cx)),
            )
            .item(menu_item(
                owner,
                tr("Show Changes", "显示更改"),
                move |this, w, cx| this.open_commit_patch(show.clone(), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("Browse Files at Revision", "浏览此版本的文件"),
                move |this, w, cx| this.browse_files(Some(browse.clone()), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("Create Patch…", "创建补丁…"),
                move |this, w, cx| {
                    let patch = patch.clone();
                    this.query(
                        w,
                        cx,
                        move |s| s.commit_patch(&patch),
                        |this, patch, w, cx| this.export_patch(patch, w, cx),
                    );
                },
            ))
            .item(menu_item(
                owner,
                tr("Compare with Working Tree", "与工作树比较"),
                move |this, w, cx| this.compare(compare.clone(), None, w, cx),
            ));
        if let Some(other) = self.log.compare.clone() {
            let oid = oid.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Compare Revisions", "比较两个版本"),
                move |this, w, cx| this.compare(other.clone(), Some(oid.clone()), w, cx),
            ));
        }
        let branch = oid.clone();
        let tag = oid.clone();
        let checkout = oid.clone();
        let pick = oid.clone();
        let revert = oid.clone();
        let reset = oid.clone();
        let reword = oid.clone();
        let drop = oid.clone();
        menu = menu
            .separator()
            .item(menu_item(
                owner,
                tr("New Branch…", "新建分支…"),
                move |this, w, cx| this.create_branch(Some(branch.clone()), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("New Tag…", "新建标签…"),
                move |this, w, cx| this.create_tag(Some(tag.clone()), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("Check Out Revision…", "签出提交…"),
                move |this, w, cx| this.checkout_revision(checkout.clone(), w, cx),
            ))
            .separator()
            .item(
                menu_item(
                    owner,
                    tr("Cherry-Pick…", "拣选…"),
                    move |this, w, cx| {
                        this.integration_confirm(IntegrationAction::CherryPick(pick.clone()), w, cx)
                    },
                )
                .disabled(head),
            )
            .item(menu_item(
                owner,
                tr("Revert Commit…", "还原提交…"),
                move |this, w, cx| {
                    this.integration_confirm(IntegrationAction::Revert(revert.clone()), w, cx)
                },
            ))
            .item(menu_item(
                owner,
                tr("Reset Current Branch to Here…", "将当前分支重置到此处…"),
                move |this, w, cx| this.reset_form(reset.clone(), w, cx),
            ))
            .separator()
            .item(menu_item(
                owner,
                tr("Edit Commit Message…", "编辑提交说明…"),
                move |this, w, cx| this.rewrite(reword.clone(), Some(TodoAction::Reword), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("Drop Commit…", "丢弃提交…"),
                move |this, w, cx| this.rewrite(drop.clone(), Some(TodoAction::Drop), w, cx),
            ));
        if head
            && self
                .log
                .current()
                .is_some_and(|r| !r.parent_oids.is_empty())
        {
            menu = menu.item(menu_item(
                owner,
                tr("Undo Last Commit…", "撤销最近提交…"),
                |this, w, cx| this.reset_preview("HEAD^".into(), ResetMode::Soft, w, cx),
            ));
        }
        menu.item(menu_item(
            owner,
            tr("Interactively Rebase from Here…", "从此处交互式变基…"),
            move |this, w, cx| this.rewrite(oid.clone(), None, w, cx),
        ))
    }

    pub(super) fn integration_form(
        &self,
        rebase: bool,
        target: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let head = self.data.status.head.clone();
        let title = if rebase {
            tr("Rebase", "变基")
        } else {
            tr("Merge", "合并")
        };
        let mut form = Form::new(title, title)
            .note(format!(
                "{}  {}",
                tr("Current branch", "当前分支"),
                self.branch
            ))
            .field(tr("Branch or revision", "分支或提交"), target);
        if rebase {
            form = form
                .field(tr("New base (optional)", "新基底（可选）"), "")
                .check(tr("Preserve merges", "保留合并结构"), false)
                .check(
                    tr("Keep originally empty commits", "保留原本为空的提交"),
                    true,
                );
        } else {
            form = form.choice(
                tr("Merge mode", "合并方式"),
                [
                    tr("Default", "默认"),
                    tr("No fast-forward", "禁止快进"),
                    tr("Fast-forward only", "仅快进"),
                    tr("Squash", "压缩合并"),
                    tr("No commit", "不提交"),
                ],
                0,
            );
        }
        form.open(w, cx, move |values, w, cx| {
            if values.fields[0].is_empty() {
                return false;
            }
            let target = values.fields[0].clone();
            let action = if rebase {
                IntegrationAction::Rebase {
                    target,
                    options: RebaseOptions {
                        onto: (!values.fields[1].is_empty()).then(|| values.fields[1].clone()),
                        rebase_merges: values.checks[0],
                        keep_empty: values.checks[1],
                    },
                }
            } else {
                let mode = [
                    MergeMode::Default,
                    MergeMode::NoFf,
                    MergeMode::FfOnly,
                    MergeMode::Squash,
                    MergeMode::NoCommit,
                ][values.choices[0]];
                IntegrationAction::Merge { target, mode }
            };
            let _ = owner.update(cx, |this, cx| {
                this.run_integration(head.clone(), action, w, cx)
            });
            true
        });
    }

    fn run_integration(
        &mut self,
        head: HeadState,
        action: IntegrationAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = match action {
            IntegrationAction::Merge { .. } => "git merge",
            IntegrationAction::Rebase { .. } => "git rebase",
            IntegrationAction::CherryPick(_)
            | IntegrationAction::ReplayMerge { revert: false, .. } => "git cherry-pick",
            IntegrationAction::Revert(_) | IntegrationAction::ReplayMerge { revert: true, .. } => {
                "git revert"
            }
        };
        self.write(title, w, cx, move |s| s.integrate(&head, action));
    }

    pub(super) fn integration_confirm(
        &self,
        action: IntegrationAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let head = self.data.status.head.clone();
        let (title, revision) = match &action {
            IntegrationAction::CherryPick(oid) => (tr("Cherry-pick", "拣选提交"), oid),
            IntegrationAction::Revert(oid) => (tr("Revert commit", "还原提交"), oid),
            _ => return,
        };
        let target = revision.clone();
        let revision = target.clone();
        self.query(
            w,
            cx,
            move |s| s.commit_parents(&revision),
            move |this, parents, w, cx| {
                if !this.active || w.has_active_dialog(cx) {
                    return;
                }
                let owner = cx.weak_entity();
                let mut form = Form::new(title, title).note(format!(
                    "{}  →  {}",
                    short_oid(&target),
                    head_label(&head)
                ));
                if parents.len() > 1 {
                    let options = parents
                        .iter()
                        .enumerate()
                        .map(|(index, id)| format!("{}  {}", index + 1, short_oid(id)));
                    form = form.choice(tr("Mainline parent", "主线父提交"), options, 0);
                }
                form.open(w, cx, move |values, w, cx| {
                    let selected = if parents.len() > 1 {
                        IntegrationAction::ReplayMerge {
                            target: target.clone(),
                            mainline: parents[values.choices[0]].clone(),
                            revert: matches!(action, IntegrationAction::Revert(_)),
                        }
                    } else {
                        action.clone()
                    };
                    let _ = owner.update(cx, |this, cx| {
                        this.run_integration(head.clone(), selected, w, cx)
                    });
                    true
                });
            },
        );
    }

    pub(super) fn reset_form(&self, target: String, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        Form::new(tr("Reset HEAD", "重置 HEAD"), tr("Review", "检查"))
            .field(tr("Revision", "目标提交"), target)
            .choice(tr("Mode", "模式"), ["Soft", "Mixed", "Hard", "Keep"], 1)
            .open(w, cx, move |values, w, cx| {
                let mode = [
                    ResetMode::Soft,
                    ResetMode::Mixed,
                    ResetMode::Hard,
                    ResetMode::Keep,
                ][values.choices[0]];
                let target = values.fields[0].clone();
                if target.is_empty() {
                    return false;
                }
                let _ = owner.update(cx, |this, cx| this.reset_preview(target, mode, w, cx));
                true
            });
    }

    fn reset_preview(
        &self,
        target: String,
        mode: ResetMode,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = self.data.status.head.clone();
        self.query(
            w,
            cx,
            move |s| s.prepare_reset(&head, &target, mode),
            |this, plan, w, cx| {
                if !this.active {
                    return;
                }
                let tr = language(cx);
                let explanation = match plan.mode {
                    ResetMode::Soft => tr("Keep index and working files.", "保留暂存区和工作区。"),
                    ResetMode::Mixed => tr(
                        "Replace the index. Keep working files.",
                        "重置暂存区，保留工作区文件。",
                    ),
                    ResetMode::Hard => tr(
                        "Discard tracked changes. Untracked files in the way may be removed.",
                        "丢弃已跟踪改动，挡住目标路径的未跟踪文件也可能被移除。",
                    ),
                    ResetMode::Keep => tr(
                        "Keep local edits. Stop on conflict.",
                        "保留本地改动，遇到冲突时停止。",
                    ),
                };
                let owner = cx.weak_entity();
                Form::new(
                    format!("{} {:?}", tr("Reset", "重置"), plan.mode),
                    tr("Reset", "重置"),
                )
                .danger()
                .note(format!(
                    "{}  →  {}\n\n{explanation}",
                    this.branch,
                    short_oid(&plan.target_oid)
                ))
                .open(w, cx, move |_, w, cx| {
                    let plan = plan.clone();
                    let _ = owner.update(cx, |this, cx| {
                        this.write("git reset", w, cx, move |s| s.reset(&plan))
                    });
                    true
                });
            },
        );
    }

    pub(super) fn rewrite(
        &self,
        oid: String,
        first: Option<TodoAction>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.query(
            w,
            cx,
            move |s| s.read_rebase_plan(&oid),
            move |this, mut plan, w, cx| {
                if let Some(action) = first
                    && let Some(entry) = plan.entries.first_mut()
                {
                    entry.action = action;
                }
                let editor = cx.new(|cx| RebaseEditor::new(plan, w, cx));
                cx.subscribe_in(&editor, w, |this, editor, event, w, cx| {
                    let editor = editor.clone();
                    let Some(index) = this
                        .tabs
                        .iter()
                        .position(|t| matches!(t,Document::Rebase(v) if *v==editor))
                    else {
                        return;
                    };
                    match event {
                        RebaseEvent::Cancel => this.close_tab(index, w, cx),
                        RebaseEvent::Run(plan) => {
                            let owner = cx.weak_entity();
                            let tr = language(cx);
                            let plan = plan.clone();
                            let dropped = plan
                                .entries
                                .iter()
                                .filter(|item| item.action == TodoAction::Drop)
                                .count();
                            let note = if tr("en", "zh") == "en" {
                                format!(
                                    "Rewrite {} commits on {}. {} commits will be dropped.",
                                    plan.entries.len(),
                                    this.branch,
                                    dropped
                                )
                            } else {
                                format!(
                                    "将重写 {} 上的 {} 个提交，其中丢弃 {} 个。",
                                    this.branch,
                                    plan.entries.len(),
                                    dropped
                                )
                            };
                            Form::new(
                                tr("Rewrite history?", "重写提交历史？"),
                                tr("Start Rebase", "开始变基"),
                            )
                            .danger()
                            .note(note)
                            .open(w, cx, move |_, w, cx| {
                                let (plan, editor) = (plan.clone(), editor.clone());
                                let _ = owner.update(cx, |this, cx| {
                                    this.save_and_close(
                                        editor.entity_id(),
                                        "git rebase -i",
                                        w,
                                        cx,
                                        move |s| s.interactive_rebase(&plan),
                                    );
                                });
                                true
                            });
                        }
                    }
                })
                .detach();
                this.open_tab(Document::Rebase(editor), w, cx);
            },
        );
    }

    pub(super) fn resolve_file(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.data.status.files.iter().find(|f| f.id == id)
            && let Some(i) = self
                .tabs
                .iter()
                .position(|t| matches!(t,Document::Merge{file,..} if file.path==entry.path))
        {
            self.select_tab(i, w, cx);
            return;
        }
        self.query(
            w,
            cx,
            move |s| s.read_conflict(&id),
            |this, file, w, cx| {
                let rebase = this
                    .data
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.kind == OperationKind::Rebase);
                let editor = cx.new(|cx| MergeEditor::new(file.clone(), rebase, w, cx));
                let file = Arc::new(file);
                cx.subscribe_in(&editor, w, |this, editor, event, w, cx| {
                    let editor = editor.clone();
                    let Some(index) = this
                        .tabs
                        .iter()
                        .position(|t| matches!(t,Document::Merge{editor:v,..} if *v==editor))
                    else {
                        return;
                    };
                    let MergeEvent::Resolve(choice) = event else {
                        this.close_tab(index, w, cx);
                        return;
                    };
                    let Document::Merge { file, .. } = &this.tabs[index] else {
                        return;
                    };
                    let file = file.clone();
                    let owner = cx.weak_entity();
                    let tr = language(cx);
                    let choice = choice.clone();
                    let delete = matches!(choice, ConflictChoice::Delete)
                        || matches!(choice, ConflictChoice::Ours) && file.ours.is_none()
                        || matches!(choice, ConflictChoice::Theirs) && file.theirs.is_none();
                    let mut prompt = if file.kind == ConflictKind::Submodule {
                        if delete {
                            Form::new(
                                tr("Remove submodule from the index?", "从索引移除子模块？"),
                                tr("Remove", "移除"),
                            )
                            .danger()
                        } else {
                            Form::new(
                                tr("Stage submodule commit?", "暂存选中的子模块提交？"),
                                tr("Stage", "暂存"),
                            )
                        }
                    } else if delete {
                        Form::new(
                            tr("Delete conflicted file?", "删除冲突文件？"),
                            tr("Delete", "删除"),
                        )
                        .danger()
                    } else {
                        Form::new(
                            tr("Apply and stage resolution?", "应用结果并暂存？"),
                            tr("Apply", "应用"),
                        )
                    };
                    let mut note = file.path.clone();
                    if file.kind == ConflictKind::Submodule {
                        let selected = match choice {
                            ConflictChoice::Ours => file.ours.as_ref(),
                            ConflictChoice::Theirs => file.theirs.as_ref(),
                            _ => None,
                        };
                        if let Some(oid) = selected {
                            note.push('\n');
                            note.push_str(&String::from_utf8_lossy(oid));
                        }
                        note.push_str(tr(
                            "\nFiles inside the submodule will stay unchanged.",
                            "\n子模块工作区的文件保持不变。",
                        ));
                    }
                    prompt = prompt.note(note);
                    prompt.open(w, cx, move |_, w, cx| {
                        let (file, choice, editor) = (file.clone(), choice.clone(), editor.clone());
                        let _ = owner.update(cx, |this, cx| {
                            this.save_and_close(
                                editor.entity_id(),
                                tr("Resolving conflict…", "正在解决冲突…"),
                                w,
                                cx,
                                move |s| s.resolve_conflict(&file, choice),
                            )
                        });
                        true
                    });
                })
                .detach();
                this.open_tab(Document::Merge { file, editor }, w, cx);
            },
        );
    }

    pub(super) fn first_conflict(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(file) = self.data.status.files.iter().find(|f| f.unmerged) {
            self.resolve_file(file.id.clone(), w, cx);
        } else {
            w.push_notification(
                Notification::new()
                    .message(language(cx)("No unresolved conflicts", "没有未解决的冲突")),
                cx,
            );
        }
    }

    fn resume(&mut self, step: OperationStep, w: &mut Window, cx: &mut Context<Self>) {
        let Some(expected) = self.data.operation.clone() else {
            return;
        };
        let tr = language(cx);
        let title = match step {
            OperationStep::Continue => tr("Continue", "继续"),
            OperationStep::Skip => tr("Skip this commit?", "跳过当前提交？"),
            OperationStep::Abort => tr("Abort operation?", "中止当前操作？"),
        };
        if step == OperationStep::Continue {
            self.write(
                format!("git {:?} --continue", expected.kind),
                w,
                cx,
                move |s| s.resume_operation(&expected, step),
            );
        } else {
            let owner = cx.weak_entity();
            let caption = if step == OperationStep::Skip {
                tr("Skip", "跳过")
            } else {
                tr("Abort", "中止")
            };
            Form::new(title, caption)
                .danger()
                .note(tr(
                    "Resolution edits for this step may be lost.",
                    "此步骤中的冲突解决改动可能丢失。",
                ))
                .open(w, cx, move |_, w, cx| {
                    let expected = expected.clone();
                    let _ = owner.update(cx, |this, cx| {
                        this.write(format!("{:?} {:?}", expected.kind, step), w, cx, move |s| {
                            s.resume_operation(&expected, step)
                        })
                    });
                    true
                });
        }
    }

    pub(super) fn recovery(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let op = self.data.operation.as_ref();
        let count = self.data.status.files.iter().filter(|f| f.unmerged).count();
        if op.is_none() && count == 0 {
            return None;
        }
        let tr = language(cx);
        let name = match op.map(|o| o.kind) {
            Some(OperationKind::Merge) => tr("Merge in progress", "正在合并"),
            Some(OperationKind::Rebase) => tr("Rebase in progress", "正在变基"),
            Some(OperationKind::CherryPick) => tr("Cherry-pick in progress", "正在拣选"),
            Some(OperationKind::Revert) => tr("Revert in progress", "正在还原提交"),
            None => tr("Conflicts", "冲突"),
        };
        let p = palette(cx);
        let busy = self.busy.is_some();
        let mut bar = h_flex()
            .h(px(36.))
            .w_full()
            .gap_2()
            .px_3()
            .bg(p.warn.opacity(0.12))
            .text_color(p.warn)
            .child(icon(Glyph::GitMergeConflict))
            .child(label(name))
            .child(div().flex_1());
        if count > 0 {
            bar = bar.child(
                Button::new("resolve-conflict")
                    .small()
                    .label(format!("{} ({count})", tr("Resolve", "解决冲突")))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| this.first_conflict(w, cx))),
            );
        }
        if let Some(op) = op {
            if op.kind != OperationKind::Merge {
                bar = bar.child(
                    Button::new("skip")
                        .small()
                        .label(tr("Skip", "跳过"))
                        .disabled(busy)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.resume(OperationStep::Skip, w, cx)),
                        ),
                );
            }
            bar = bar
                .child(
                    Button::new("abort")
                        .small()
                        .label(tr("Abort", "中止"))
                        .disabled(busy)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.resume(OperationStep::Abort, w, cx)),
                        ),
                )
                .child(
                    Button::new("continue")
                        .small()
                        .primary()
                        .label(tr("Continue", "继续"))
                        .disabled(busy || count > 0)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.resume(OperationStep::Continue, w, cx)
                        })),
                );
        }
        Some(bar.into_any_element())
    }
}
