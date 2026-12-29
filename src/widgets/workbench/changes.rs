use std::rc::Rc;

use super::*;
use crate::entities::file_icon;
use crate::features::workbench::worktree::{
    ChangeRow, DraggedFile, Group, Layer, change_rows, groups, has_index, has_worktree,
};
use bushlark_core::{
    ChangeAction, ChangedFile, CommitOptions, CommitPlan, CommitSource, HeadState,
};
use gpui_kit::component::{
    checkbox::Checkbox,
    input::{Input, Textarea},
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
};

const CHANGE_ROW_HEIGHT: f32 = 25.;

impl Workbench {
    pub(super) fn file_action(
        &mut self,
        action: ChangeAction,
        id: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == ChangeAction::Discard {
            let Some(file) = self.data.status.files.iter().find(|f| f.id == id) else {
                return;
            };
            let path = file.path.clone();
            self.query(
                w,
                cx,
                move |s| s.read_diff(&id),
                move |this, diff, w, cx| {
                    if !this.active {
                        return;
                    }
                    let tr = language(cx);
                    let owner = cx.weak_entity();
                    let diff = Arc::new(diff);
                    Form::new(
                        tr("Discard unstaged changes?", "还原未暂存的更改？"),
                        tr("Discard", "还原"),
                    )
                    .note(path)
                    .danger()
                    .open(w, cx, move |_, w, cx| {
                        let diff = diff.clone();
                        let _ = owner.update(cx, |this, cx| {
                            this.write("git restore --worktree", w, cx, move |s| {
                                s.discard_file(&diff)
                            })
                        });
                        true
                    });
                },
            );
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

    fn change_row(
        &self,
        index: usize,
        layer: Layer,
        staging: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let file = &self.data.status.files[index];
        let p = palette(cx);
        let tr = language(cx);
        let staged = layer.shows_index(file);
        let status = if staged {
            file.index_status
        } else {
            file.worktree_status
        };
        let color = if file.unmerged {
            p.danger
        } else {
            match status {
                'A' | '?' => p.patch_add,
                'D' => p.patch_remove,
                'R' => p.warn,
                _ => p.accent,
            }
        };
        let selected_parts = self.checked.read(cx).part(&file.id);
        let partial = has_index(file) && has_worktree(file);
        let checked = self.checked.read(cx).includes(&file.id);
        let selected = self.selected_file.as_ref() == Some(&file.id)
            && (self.selected_staged == staged || !staging);
        let (directory, name) = file
            .path
            .rsplit_once('/')
            .unwrap_or(("", file.path.as_str()));
        let id = file.id.clone();
        let key = id.clone();
        let change = id.clone();
        let file_id = file.id.clone();
        let mut row = h_flex()
            .id(SharedString::from(format!("change-{layer:?}-{id}")))
            .gap(px(5.))
            .pl_3()
            .pr_1()
            .h(px(CHANGE_ROW_HEIGHT))
            .w_full()
            .flex_shrink_0()
            .rounded(px(4.))
            .cursor_pointer()
            .when_else(
                selected,
                |el| el.bg(p.accent_light),
                |el| el.hover(|el| el.bg(p.hover)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                this.selected_file = Some(id.clone());
                this.selected_staged = staged;
                this.changes_focus.focus(w, cx);
                if event.click_count() >= 2 {
                    this.open_change(id.clone(), staged, w, cx);
                }
                cx.notify();
            }));
        if !staging && !file.unmerged {
            row = row.child(
                Checkbox::new(("include", index))
                    .small()
                    .checked(checked)
                    .indeterminate(checked && partial || selected_parts.is_some())
                    .accessibility_label(file.path.clone())
                    .on_change(cx.listener(move |this, _, _, cx| {
                        this.checked.update(cx, |selection, cx| {
                            selection.toggle(&key);
                            cx.notify();
                        });
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        }
        row = row
            .child(file_icon(name, cx))
            .child(
                label(name.to_owned())
                    .text_color(color)
                    .id((if staged { "staged-name" } else { "work-name" }, index))
                    .test_support(),
            )
            .child(
                key_label(directory.to_owned(), cx)
                    .text_ellipsis_start()
                    .flex_1(),
            )
            .when(!staging && selected_parts.is_some(), |el| {
                el.child(icon(Glyph::ListChecks).size(px(14.)).text_color(p.accent))
            })
            .child(
                label(if partial {
                    format!("{}{}", file.index_status, file.worktree_status)
                } else {
                    status.to_string()
                })
                .text_size(px(11.))
                .text_color(color),
            );
        if !file.unmerged {
            let unstage = staged && (staging || !has_worktree(file));
            let action = if unstage {
                ChangeAction::Unstage
            } else {
                ChangeAction::Stage
            };
            let title = if unstage {
                tr("Unstage", "取消暂存")
            } else {
                tr("Stage", "暂存")
            };
            row = row.child(
                tool(
                    (if unstage { "unstage" } else { "stage" }, index),
                    if unstage { Glyph::Minus } else { Glyph::Plus },
                    title,
                )
                .xsmall()
                .disabled(self.busy.is_some())
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.file_action(action, change.clone(), w, cx);
                })),
            );
        }
        if layer == Layer::Checked {
            row = row.on_drag(
                DraggedFile {
                    session: self.session.id().into(),
                    path: file.path.clone(),
                },
                |drag, _, _, cx| cx.new(|_| drag.clone()),
            );
        }
        let owner = cx.weak_entity();
        row.context_menu(move |menu, _, cx| {
            owner
                .read_with(cx, |this, cx| {
                    let Some(file) = this.data.status.files.iter().find(|f| f.id == file_id) else {
                        return menu;
                    };
                    this.file_menu(menu, file, staged, &owner, cx)
                })
                .unwrap()
        })
        .into_any_element()
    }

    fn group_header(&self, group: &Group, staging: bool, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let title = group.title.clone();
        let toggle = group.key();
        let collapsed = self.collapsed.contains(&toggle);
        let mut row = h_flex()
            .id(SharedString::from(toggle.clone()))
            .w_full()
            .px_1()
            .h(px(CHANGE_ROW_HEIGHT))
            .gap_1()
            .flex_shrink_0()
            .cursor_pointer()
            .rounded(px(4.))
            .hover(|el| el.bg(palette(cx).hover))
            .child(
                icon(if collapsed {
                    Glyph::ChevronRight
                } else {
                    Glyph::ChevronDown
                })
                .size(px(14.)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.collapsed.remove(&toggle) {
                    this.collapsed.insert(toggle.clone());
                }
                cx.notify();
            }));
        if !staging && group.layer != Layer::Conflict && !group.files.is_empty() {
            let ids = group
                .files
                .iter()
                .map(|&i| self.data.status.files[i].id.clone())
                .collect::<Vec<_>>();
            let included = ids
                .iter()
                .filter(|id| self.checked.read(cx).includes(id))
                .count();
            let all = included == ids.len();
            row = row.child(
                Checkbox::new(SharedString::from(format!("all-{title}")))
                    .small()
                    .checked(all)
                    .indeterminate(included > 0 && !all)
                    .accessibility_label(title.clone())
                    .on_change(cx.listener(move |this, _, _, cx| {
                        this.checked.update(cx, |selection, cx| {
                            for id in &ids {
                                selection.set(id, !all);
                            }
                            cx.notify();
                        });
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        }
        row = row
            .child(label(title.clone()).font_weight(FontWeight::SEMIBOLD))
            .child(key_label(group.files.len().to_string(), cx));
        if group.layer == Layer::Checked {
            let default = title == tr("Changes", "更改");
            let name = (!default).then_some(title);
            let repo = &cx.global::<Settings>().repositories[self.session.root()];
            if name == repo.active_list && !repo.lists.is_empty() {
                row = row.child(
                    icon(Glyph::Check)
                        .size(px(13.))
                        .text_color(palette(cx).accent),
                );
            }
            let target = name.clone();
            row = row.on_drop(cx.listener(move |this, drag: &DraggedFile, w, cx| {
                if this.session.id() == drag.session {
                    this.move_file(&drag.path, target.as_deref(), w, cx);
                }
            }));
            let owner = cx.weak_entity();
            return row
                .context_menu(move |menu, _, cx| {
                    owner
                        .read_with(cx, |this, cx| {
                            this.list_menu(menu, name.clone(), &owner, cx)
                        })
                        .unwrap()
                })
                .into_any_element();
        }
        row.into_any_element()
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

    fn change_keys(
        &mut self,
        rows: &[ChangeRow],
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.changes_focus.is_focused(w) {
            return;
        }
        let files = &self.data.status.files;
        let staging = self.checked.read(cx).uses_index(cx);
        let mut order = rows.iter().enumerate().filter_map(|(row, item)| {
            let ChangeRow::File { index, layer } = *item else {
                return None;
            };
            let file = &files[index];
            Some((row, file, layer.shows_index(file)))
        });
        let Some((row, file, staged)) = order.clone().find(|&(_, file, staged)| {
            self.selected_file.as_ref() == Some(&file.id)
                && (!staging || staged == self.selected_staged)
        }) else {
            return;
        };
        match event.keystroke.key.as_str() {
            "enter" => self.open_change(file.id.clone(), staged, w, cx),
            "space" if !file.unmerged => {
                if staging {
                    let action = if staged {
                        ChangeAction::Unstage
                    } else {
                        ChangeAction::Stage
                    };
                    self.file_action(action, file.id.clone(), w, cx);
                } else {
                    self.checked.update(cx, |selection, cx| {
                        selection.toggle(&file.id);
                        cx.notify();
                    });
                }
            }
            "up" | "down" => {
                let next = if event.keystroke.key == "up" {
                    order.rfind(|&(position, _, _)| position < row)
                } else {
                    order.find(|&(position, _, _)| position > row)
                };
                let (position, file, staged) = next.unwrap_or((row, file, staged));
                self.selected_file = Some(file.id.clone());
                self.selected_staged = staged;
                self.changes_scroll
                    .scroll_to_item(position, ScrollStrategy::Nearest);
            }
            _ => return,
        }
        cx.notify();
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
            Glyph::ClockArrowDown,
            tr("Commit message history  ⌃M", "提交说明历史  ⌃M"),
        )
        .disabled(self.busy.is_some())
        .on_click(cx.listener(|this, _, w, cx| this.message_history(w, cx)));
        let owner = cx.weak_entity();
        let options = tool(
            "commit-options",
            Glyph::Settings2,
            tr("Commit options", "提交选项"),
        )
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
        v_flex()
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.line)
            .p_2()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Checkbox::new("amend")
                            .small()
                            .label(tr("Amend", "修订最近提交"))
                            .checked(self.amend)
                            .disabled(
                                self.data.status.head.oid().is_none()
                                    || self.data.operation.is_some(),
                            )
                            .on_change(cx.listener(|this, _, w, cx| this.toggle_amend(w, cx))),
                    )
                    .child(h_flex().child(history).child(options)),
            )
            .child(
                div()
                    .key_context("CommitMessage")
                    .font_family(prefs(cx).font(Region::Diff))
                    .child(
                        Textarea::new(&self.message)
                            .aria_label(tr("Commit message", "提交说明"))
                            .h(px(109.))
                            .disabled(self.busy.is_some()),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("commit")
                            .primary()
                            .small()
                            .label(commit)
                            .disabled(disabled)
                            .on_click(
                                cx.listener(|this, _, w, cx| this.submit_commit(false, w, cx)),
                            ),
                    )
                    .child(
                        Button::new("commit-push")
                            .small()
                            .label(tr("Commit and Push…", "提交并推送…"))
                            .disabled(disabled)
                            .on_click(
                                cx.listener(|this, _, w, cx| this.submit_commit(true, w, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn changes_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let staging = self.checked.read(cx).uses_index(cx);
        let files = &self.data.status.files;
        let bulk_disabled = self.busy.is_some() || files.iter().any(|file| file.unmerged);
        let toolbar = h_flex()
            .h(px(32.))
            .gap_px()
            .px_1()
            .flex_shrink_0()
            .child(
                tool("stage-all", Glyph::Plus, tr("Stage All", "全部暂存"))
                    .disabled(bulk_disabled || !files.iter().any(has_worktree))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.write("git add -A", w, cx, |s| s.update_all(ChangeAction::Stage))
                    })),
            )
            .child(
                tool(
                    "unstage-all",
                    Glyph::Minus,
                    tr("Unstage All", "全部取消暂存"),
                )
                .disabled(bulk_disabled || !files.iter().any(has_index))
                .on_click(cx.listener(|this, _, w, cx| {
                    this.write("git reset --", w, cx, |s| {
                        s.update_all(ChangeAction::Unstage)
                    })
                })),
            )
            .child(
                tool(
                    "combined",
                    Glyph::Files,
                    tr("Show All Changes", "显示所有变更"),
                )
                .on_click(cx.listener(|this, _, w, cx| this.combined(w, cx))),
            )
            .child(
                tool(
                    "stash-new",
                    Glyph::Archive,
                    tr("Stash Changes…", "贮藏更改…"),
                )
                .on_click(cx.listener(|this, _, w, cx| this.stash_form(vec![], w, cx))),
            )
            .when(!staging, |el| {
                el.child(
                    tool(
                        "changelist",
                        Glyph::ListPlus,
                        tr("New Changelist", "新建更改列表"),
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.list_form(None, None, w, cx))),
                )
            })
            .child(div().flex_1())
            .child(
                tool(
                    "staging-mode",
                    Glyph::Layers,
                    tr("Use the staging area", "使用暂存区提交"),
                )
                .selected(staging)
                .disabled(self.data.operation.is_some())
                .on_click(move |_, w, cx| {
                    cx.global_mut::<Settings>().preferences.staging = !staging;
                    save_settings(w, cx);
                    cx.refresh_windows();
                }),
            )
            .child(
                tool("find-file", Glyph::Search, tr("Filter files", "筛选文件"))
                    .selected(self.show_filter)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.show_filter = !this.show_filter;
                        if this.show_filter {
                            this.file_filter.focus_handle(cx).focus(w, cx);
                        } else {
                            this.file_filter
                                .update(cx, |input, cx| input.set_value("", w, cx));
                        }
                        cx.notify();
                    })),
            );
        let filter = self.file_filter.read(cx).value().to_lowercase();
        let groups = groups(
            files,
            &cx.global::<Settings>().repositories[self.session.root()],
            staging,
            &filter,
            tr,
        );
        let rows = Rc::new(change_rows(&groups, &self.collapsed));
        let key_rows = rows.clone();
        let mut list = v_flex()
            .id("change-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .px_1()
            .track_focus(&self.changes_focus)
            .key_context("ChangedFiles")
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.change_keys(&key_rows, event, window, cx)
            }));
        if files.is_empty() {
            list = list.child(
                key_label(
                    if self.refreshing {
                        tr("Loading…", "正在读取…")
                    } else {
                        tr("No local changes", "没有本地变更")
                    },
                    cx,
                )
                .p_3(),
            );
        } else if !rows.is_empty() {
            let owner = cx.weak_entity();
            let visible = uniform_list("change-rows", rows.len(), move |range, _, cx| {
                owner
                    .update(cx, |this, cx| {
                        range
                            .map(|i| match rows[i] {
                                ChangeRow::Header(group) => {
                                    this.group_header(&groups[group], staging, cx)
                                }
                                ChangeRow::File { index, layer } => {
                                    this.change_row(index, layer, staging, cx)
                                }
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .track_scroll(&self.changes_scroll)
            .size_full();
            list = list.child(visible);
        }
        v_flex()
            .size_full()
            .bg(p.surface)
            .child(toolbar)
            .when(self.show_filter, |el| {
                el.child(
                    div()
                        .px_2()
                        .pb_1()
                        .child(Input::new(&self.file_filter).small().cleanable(true)),
                )
            })
            .child(list)
            .child(self.compose(cx))
            .into_any_element()
    }
}
