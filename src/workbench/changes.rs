mod groups;
mod lists;
mod toolbar;
mod tree;

pub(super) use tree::ChangeTreeState;

use std::rc::Rc;

use bushlark_core::{
    ChangeAction, ChangedFile, CommitOptions, CommitPlan, CommitSource, HeadState, WorktreeSession,
};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    input::{Escape, Input, Textarea},
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
    notification::Notification,
    resizable::{resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{Panel, Workbench};
use crate::settings::{Settings, language, save_settings};
use crate::ui::{
    copy_text,
    form::Form,
    icon, menu_item, short_oid,
    theme::{Region, palette},
    tool,
};
use groups::{has_index, has_worktree};

impl Workbench {
    pub(super) fn file_action(
        &mut self,
        action: ChangeAction,
        id: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == ChangeAction::Discard {
            self.rollback_files(vec![id], w, cx);
            return;
        }
        let title = if action == ChangeAction::Stage {
            "git add"
        } else {
            "git reset --"
        };
        self.write(title, w, cx, move |s| s.update_file(action, &id));
    }

    fn file_menu(
        &self,
        mut menu: PopupMenu,
        file: &ChangedFile,
        staged: bool,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let tr = language(cx);
        let id = file.id.clone();
        let path = file.path.clone();
        menu = menu
            .item(menu_item(
                owner,
                if file.unmerged {
                    tr("Resolve Conflicts…", "解决冲突…")
                } else {
                    tr("Show Diff", "显示差异")
                },
                move |this, w, cx| this.open_change(id.clone(), staged, w, cx),
            ))
            .item(
                PopupMenuItem::new(tr("Copy Path", "复制路径"))
                    .on_click(move |_, _, cx| copy_text(path.clone(), cx)),
            );
        if file.unmerged {
            return menu;
        }
        if has_worktree(file) {
            let id = file.id.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Stage", "暂存"),
                move |this, w, cx| this.file_action(ChangeAction::Stage, id.clone(), w, cx),
            ));
        }
        if has_index(file) {
            let id = file.id.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Unstage", "取消暂存"),
                move |this, w, cx| this.file_action(ChangeAction::Unstage, id.clone(), w, cx),
            ));
        }
        if matches!(file.worktree_status, 'M' | 'D' | 'T') {
            let id = file.id.clone();
            menu = menu.item(
                menu_item(
                    owner,
                    tr("Discard Unstaged Changes…", "还原未暂存改动…"),
                    move |this, w, cx| this.file_action(ChangeAction::Discard, id.clone(), w, cx),
                )
                .danger(),
            );
        }
        if file.worktree_status == '?' {
            let id = file.id.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Add to .gitignore", ".gitignore 忽略此文件"),
                move |this, w, cx| {
                    let id = id.clone();
                    this.write(".gitignore", w, cx, move |s| s.ignore_untracked(&id));
                },
            ));
        }
        if file.worktree_status != 'D' && file.index_status != 'D' {
            let id = file.id.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Edit Working Copy", "编辑工作区文件"),
                move |this, w, cx| this.edit_file(id.clone(), w, cx),
            ));
        }
        let id = file.id.clone();
        menu = menu.separator().item(menu_item(
            owner,
            tr("Stash File…", "贮藏此文件…"),
            move |this, w, cx| this.stash_form(vec![id.clone()], w, cx),
        ));
        if file.worktree_status == 'M' {
            let id = file.id.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Shelve File…", "搁置此文件…"),
                move |this, w, cx| this.shelve(vec![id.clone()], w, cx),
            ));
        }
        if file.worktree_status != '?' {
            let path = file.path.clone();
            let annotate = path.clone();
            let list = path.clone();
            menu = menu
                .item(menu_item(
                    owner,
                    tr("File History", "文件历史"),
                    move |this, w, cx| this.file_history(path.clone(), w, cx),
                ))
                .item(
                    menu_item(owner, tr("Annotate", "逐行注释"), move |this, w, cx| {
                        this.annotate(annotate.clone(), None, w, cx)
                    })
                    .disabled(file.worktree_status == 'D'),
                )
                .separator()
                .item(menu_item(
                    owner,
                    tr("New Changelist…", "新建更改列表…"),
                    move |this, w, cx| this.list_form(None, Some(list.clone()), w, cx),
                ));
            let lists = &cx.global::<Settings>().repositories[self.session.root()].lists;
            if !lists.is_empty() {
                for target in std::iter::once(None).chain(lists.keys().cloned().map(Some)) {
                    let path = file.path.clone();
                    let caption = format!(
                        "{} {}",
                        tr("Move to", "移至"),
                        target.as_deref().unwrap_or(tr("Changes", "更改"))
                    );
                    menu = menu.item(menu_item(owner, caption, move |this, w, cx| {
                        this.move_file(&path, target.as_deref(), w, cx)
                    }));
                }
            }
        }
        let path = self.session.root().join(&file.path);
        menu.item(
            PopupMenuItem::new(tr("Reveal in Finder", "在访达中显示"))
                .on_click(move |_, _, cx| cx.reveal_path(&path)),
        )
    }

    pub(super) fn focus_message(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_panel(Panel::Changes, w, cx);
        self.message.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn toggle_amend(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.data.status.head.oid().is_none() || self.data.operation.is_some() {
            return;
        }
        self.amend = !self.amend;
        if self.amend && self.message.read(cx).value().is_empty() {
            self.query(
                w,
                cx,
                |s| s.head_message(),
                |this, text, w, cx| {
                    if this.amend && this.message.read(cx).value().is_empty() {
                        this.message.update(cx, |field, cx| {
                            field.set_value(text.trim_end().to_owned(), w, cx)
                        });
                    }
                },
            );
        }
        self.focus_message(w, cx);
    }

    pub(super) fn submit_commit(&mut self, push: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        self.focus_message(w, cx);
        let message = self.message.read(cx).value().trim().to_owned();
        if message.is_empty() {
            w.push_notification(
                Notification::warning(tr("Enter a commit message.", "请输入提交说明。")),
                cx,
            );
            return;
        }
        let index = self.checked.read(cx).uses_index(cx);
        let source = if index {
            CommitSource::Index
        } else {
            self.checked.read(cx).source(self.amend)
        };
        let options = CommitOptions {
            message,
            source,
            amend: self.amend,
            signoff: self.signoff,
            author: self.author.clone(),
            checks: self.checks,
        };
        if self.busy.is_some() || w.has_active_dialog(cx) {
            return;
        }
        let head = self.data.status.head.clone();
        let files = self.data.status.files.clone();
        let question = if options.amend {
            Some(tr("Amend the last commit?", "修订最近提交？"))
        } else if matches!(head, HeadState::Detached { .. }) {
            Some(tr("Commit on detached HEAD?", "在分离的 HEAD 上提交？"))
        } else {
            None
        };
        let skip_hooks = options.checks.skip_hooks;
        let message = options.message.clone();
        self.query(
            w,
            cx,
            move |s| s.prepare_commit(options, &head, &files),
            move |this, plan, w, cx| {
                if question.is_some() || !plan.warnings.is_empty() || skip_hooks {
                    if !this.active || w.has_active_dialog(cx) {
                        return;
                    }
                    let owner = cx.weak_entity();
                    let mut notes = vec![
                        this.session.root().display().to_string(),
                        this.branch.clone(),
                    ];
                    if skip_hooks {
                        notes.push(
                            tr(
                                "Skip pre-commit and commit-msg hooks once.",
                                "本次跳过 pre-commit 和 commit-msg 钩子。",
                            )
                            .into(),
                        );
                    }
                    notes.extend(plan.warnings.iter().cloned());
                    Form::new(
                        question.unwrap_or_else(|| tr("Review Commit Checks", "检查提交内容")),
                        tr("Commit", "提交"),
                    )
                    .note(notes.join("\n"))
                    .open(w, cx, move |_, w, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if this.active {
                                this.commit(plan.clone(), message.clone(), push, w, cx);
                            }
                        });
                        true
                    });
                } else {
                    this.commit(plan, message, push, w, cx);
                }
            },
        );
    }

    fn commit(
        &mut self,
        plan: CommitPlan,
        message: String,
        push: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.checks.skip_hooks = false;
        self.write_then(
            "git commit",
            w,
            cx,
            move |s| s.commit_prepared(plan),
            move |this, oid, w, cx| {
                if this.message.read(cx).value().trim() == message {
                    this.message
                        .update(cx, |input, cx| input.set_value("", w, cx));
                }
                let messages = &mut cx
                    .global_mut::<Settings>()
                    .repositories
                    .get_mut(this.session.root())
                    .unwrap()
                    .messages;
                messages.retain(|m| m != &message);
                messages.insert(0, message);
                messages.truncate(20);
                save_settings(w, cx);
                this.amend = false;
                this.checked.update(cx, |selection, cx| {
                    selection.clear();
                    cx.notify();
                });
                this.log.selected = None;
                let tr = language(cx);
                w.push_notification(
                    Notification::success(format!(
                        "{} {}",
                        tr("Committed", "已提交"),
                        short_oid(&oid)
                    )),
                    cx,
                );
                if push && this.active {
                    this.push_form(w, cx);
                } else if push {
                    w.push_notification(
                        Notification::warning(format!(
                            "{}  {}",
                            this.name,
                            tr(
                                "Committed. Return to this repository to push.",
                                "提交已完成，请切回该仓库再推送。"
                            )
                        )),
                        cx,
                    );
                }
            },
        );
    }

    pub(super) fn message_history(&self, w: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::command::{Command, CommandItem, CommandState};
        use gpui_kit::component::dialog::DialogEntrance;
        use std::cell::Cell;

        let tr = language(cx);
        let owner = cx.weak_entity();
        let messages = cx.global::<Settings>().repositories[self.session.root()]
            .messages
            .clone();
        let entries = Rc::new(messages);
        let state = cx.new(|cx| CommandState::new(w, cx));
        let first = Cell::new(true);
        w.open_dialog(cx, move |dialog, w, cx| {
            if first.replace(false) {
                state.focus_handle(cx).focus(w, cx);
            }
            let owner = owner.clone();
            let entries = entries.clone();
            let messages = entries.iter().map(|text| {
                let title = text
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(80)
                    .collect::<String>();
                CommandItem::new().label(title)
            });
            let template =
                CommandItem::new().label(tr("Load Git commit template", "读取 Git 提交模板"));
            let command = Command::new(&state)
                .bordered(false)
                .max_h(px(290.))
                .searchable(true)
                .placeholder(tr("Find a message", "搜索提交说明"))
                .items(messages.chain([template]))
                .on_confirm(move |index, w, cx| {
                    w.close_dialog(cx);
                    let _ = owner.update(cx, |this, cx| {
                        if let Some(message) = entries.get(index.row) {
                            this.message
                                .update(cx, |field, cx| field.replace_all(message.clone(), w, cx));
                            this.focus_message(w, cx);
                        } else {
                            let draft = this.message.read(cx).value();
                            this.query(
                                w,
                                cx,
                                WorktreeSession::commit_message_template,
                                move |this, message, w, cx| {
                                    if this.active && this.message.read(cx).value() == draft {
                                        this.message.update(cx, |field, cx| {
                                            field.replace_all(message, w, cx)
                                        });
                                        this.focus_message(w, cx);
                                    }
                                },
                            );
                        }
                    });
                });
            dialog
                .title(tr("Commit Message History", "提交说明历史"))
                .w(px(500.))
                .centered()
                .entrance(DialogEntrance::Fade)
                .child(command)
        });
    }

    fn compose(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let history = tool(
            "message-history",
            Glyph::Clock,
            tr("Commit message history  ⌃M", "提交说明历史  ⌃M"),
        )
        .with_size(px(20.))
        .size(px(24.))
        .disabled(self.busy.is_some())
        .on_click(cx.listener(|this, _, w, cx| this.message_history(w, cx)));
        let owner = cx.weak_entity();
        let options = tool(
            "commit-options",
            Glyph::Settings,
            tr("Commit options", "提交选项"),
        )
        .with_size(px(21.))
        .size(px(26.))
        .text_color(p.muted)
        .on_click(cx.listener(move |this, _, w, cx| {
            let owner = owner.clone();
            Form::new(tr("Commit Options", "提交选项"), tr("Apply", "应用"))
                .field(
                    tr("Author (Name <email>)", "作者 (姓名 <邮箱>)"),
                    this.author.clone().unwrap_or_default(),
                )
                .check("Signed-off-by", this.signoff)
                .check(
                    tr(
                        "Sign with configured GPG or SSH key",
                        "使用已配置的 GPG 或 SSH 密钥签名",
                    ),
                    this.checks.sign,
                )
                .check(
                    tr("Run Git hooks", "运行 Git 钩子"),
                    !this.checks.skip_hooks,
                )
                .check(
                    tr(
                        "Check whitespace and conflict markers",
                        "检查空白字符和冲突标记",
                    ),
                    this.checks.whitespace,
                )
                .check(
                    tr(
                        "Check added TODO and FIXME comments",
                        "检查新增的 TODO 和 FIXME",
                    ),
                    this.checks.todos,
                )
                .open(w, cx, move |values, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.author = values.fields.into_iter().next().filter(|s| !s.is_empty());
                        this.signoff = values.checks[0];
                        this.checks.sign = values.checks[1];
                        this.checks.skip_hooks = !values.checks[2];
                        this.checks.whitespace = values.checks[3];
                        this.checks.todos = values.checks[4];
                        cx.notify();
                    });
                    true
                });
        }));
        let index = self.checked.read(cx).uses_index(cx);
        let has_contents = if index {
            self.data.status.files.iter().any(has_index)
        } else {
            !self.checked.read(cx).is_empty()
        };
        let disabled = self.busy.is_some()
            || (!has_contents && !self.amend)
            || self.data.status.files.iter().any(|f| f.unmerged);
        let commit = if self.amend {
            tr("Amend", "修订")
        } else {
            tr("Commit", "提交")
        };
        let head = self.data.status.head.oid();
        let last_commit = head.map(|oid| {
            let owner = cx.weak_entity();
            let oid = oid.to_owned();
            Button::new("last-commit")
                .ghost()
                .small()
                .h(px(24.))
                .px(px(4.))
                .text_color(p.accent)
                .label(tr("last commit", "最近提交"))
                .child(icon(Glyph::ChevronDown).size(px(12.)).text_color(p.muted))
                .dropdown_menu(move |menu, _, cx| {
                    let summary = owner
                        .read_with(cx, |this, _| {
                            this.log
                                .rows()
                                .iter()
                                .find(|row| row.oid == oid)
                                .map(|row| row.summary.clone())
                        })
                        .unwrap();
                    let title = match summary {
                        Some(summary) => format!("{}  {summary}", short_oid(&oid)),
                        None => short_oid(&oid).to_owned(),
                    };
                    let revision = oid.clone();
                    let patch = oid.clone();
                    menu.max_w(px(360.))
                        .label(title)
                        .item(menu_item(
                            &owner,
                            tr("Show in Log", "在提交记录中显示"),
                            move |this, w, cx| this.navigate_to(revision.clone(), w, cx),
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Show Diff", "显示差异"),
                            move |this, w, cx| this.open_commit_patch(patch.clone(), w, cx),
                        ))
                })
        });
        let submit = |id: &'static str, label: &'static str, push| {
            Button::new(id)
                .small()
                .outline()
                .h(px(28.))
                .px(px(12.))
                .rounded(px(4.))
                .label(label)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, w, cx| this.submit_commit(push, w, cx)))
        };
        v_flex()
            .size_full()
            .px(px(12.))
            .pt(px(6.))
            .pb(px(7.))
            .gap(px(9.))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .h(px(24.))
                    .child(
                        Checkbox::new("amend")
                            .label(tr("Amend", "修订"))
                            .checked(self.amend)
                            .disabled(head.is_none() || self.data.operation.is_some())
                            .on_change(cx.listener(|this, _, w, cx| this.toggle_amend(w, cx))),
                    )
                    .children(last_commit)
                    .child(history),
            )
            .child(
                div()
                    .key_context("CommitMessage")
                    .font_family(Region::Diff.font(cx))
                    .flex_1()
                    .min_h_0()
                    .child(
                        Textarea::new(&self.message)
                            .aria_label(tr("Commit message", "提交说明"))
                            .h(relative(1.))
                            .rounded(px(4.))
                            .disabled(self.busy.is_some()),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(submit("commit", commit, false))
                            .child(submit(
                                "commit-push",
                                tr("Commit and Push…", "提交并推送…"),
                                true,
                            )),
                    )
                    .child(options),
            )
            .into_any_element()
    }

    pub(super) fn changes_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let tree = Rc::new(self.change_rows(cx));
        v_flex()
            .size_full()
            .bg(palette(cx).surface)
            .rounded_b(px(9.))
            .child(self.changes_toolbar(&tree, cx))
            .when(self.show_filter, |el| {
                el.child(
                    div()
                        .px(px(12.))
                        .pb_1()
                        .capture_action(cx.listener(|this, _: &Escape, w, cx| {
                            if this.file_filter.read(cx).is_composing() {
                                cx.propagate();
                                return;
                            }
                            cx.stop_propagation();
                            this.toggle_filter(w, cx);
                        }))
                        .child(
                            Input::new(&self.file_filter)
                                .small()
                                .cleanable(true)
                                .prefix(icon(Glyph::Search))
                                .aria_label(tr("Filter files", "筛选文件")),
                        ),
                )
            })
            .child(
                div().flex_1().min_h_0().child(
                    v_resizable("commit-split")
                        .child(
                            resizable_panel()
                                .flex_basis(relative(0.57))
                                .size_range(px(48.)..px(4000.))
                                .child(self.tree_view(tree, cx)),
                        )
                        .child(
                            resizable_panel()
                                .flex_basis(relative(0.43))
                                .size_range(px(122.)..px(1800.))
                                .child(self.compose(cx)),
                        ),
                ),
            )
            .into_any_element()
    }
}
