use std::path::PathBuf;

use bushlark_core::{
    HistoryRef, HistoryRefKind, RemoteRefAction, RepositoryOperation as Op, StashEntry,
    StoredSource, WorktreeSession,
};
use gpui_kit::component::{
    Disableable, Selectable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    Panel, Workbench, WorkbenchEvent,
    diff::{Content, Origin},
};
use crate::settings::{Settings, language, save_settings};
use crate::ui::{
    copy_text,
    form::Form,
    icon, key_label, label, menu_item, short_oid,
    theme::{Region, palette},
    tool,
};

impl Workbench {
    fn favorite(&self, reference: &HistoryRef, cx: &App) -> bool {
        cx.global::<Settings>().repositories[self.session.root()]
            .favorites
            .contains(&reference.id)
    }

    pub(super) fn branch_menu(
        &self,
        mut menu: PopupMenu,
        reference: &HistoryRef,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let tr = language(cx);
        let name = reference.name.clone();
        let current = reference.kind == HistoryRefKind::Local && self.branch == name;
        let selected = reference.id.clone();
        match reference.kind {
            HistoryRefKind::Local => {
                let branch = name.clone();
                menu = menu.item(
                    menu_item(owner, tr("Check Out", "签出"), move |this, w, cx| {
                        this.op(
                            "git switch",
                            Op::SwitchBranch {
                                name: branch.clone(),
                            },
                            w,
                            cx,
                        )
                    })
                    .icon(icon(Glyph::Check))
                    .disabled(current),
                );
            }
            HistoryRefKind::Remote => {
                let branch = name.clone();
                let source = name.clone();
                menu = menu
                    .item(menu_item(
                        owner,
                        tr("Track and Check Out…", "跟踪并签出…"),
                        move |this, w, cx| {
                            let remote = branch.clone();
                            let local = this
                                .data
                                .info
                                .remote_branch(&branch)
                                .map(|(_, local)| local)
                                .unwrap_or_else(|| branch.clone());
                            this.op_form(
                                Form::new(tr("Track Branch", "跟踪分支"), tr("Check Out", "签出"))
                                    .note(remote.clone())
                                    .field(tr("Local branch", "本地分支"), local),
                                "git switch --track",
                                w,
                                cx,
                                move |values| Op::TrackBranch {
                                    name: values.fields[0].clone(),
                                    remote_branch: remote.clone(),
                                },
                            );
                        },
                    ))
                    .item(menu_item(
                        owner,
                        tr("Pull into Current…", "拉取到当前分支…"),
                        move |this, w, cx| this.pull_form(Some(source.clone()), w, cx),
                    ));
            }
            HistoryRefKind::Tag => {
                let oid = reference.oid.clone();
                let tag = reference.clone();
                menu = menu
                    .item(menu_item(
                        owner,
                        tr("Check Out Tag…", "签出标签…"),
                        move |this, w, cx| this.checkout_revision(oid.clone(), w, cx),
                    ))
                    .item(menu_item(
                        owner,
                        tr("Push Tag…", "推送标签…"),
                        move |this, w, cx| {
                            this.tag_action(tag.clone(), RemoteRefAction::PushTag, w, cx)
                        },
                    ));
            }
        }
        let start = reference.id.clone();
        let add_tree = if reference.kind == HistoryRefKind::Local {
            name.clone()
        } else {
            reference.id.clone()
        };
        let compare = reference.oid.clone();
        let branches = reference.clone();
        let local = reference.oid.clone();
        let copy = name.clone();
        let favorite = reference.id.clone();
        let merge = reference.id.clone();
        let rebase = reference.id.clone();
        menu = menu
            .item(menu_item(
                owner,
                tr("Show History", "查看历史"),
                move |this, w, cx| this.select_scope(Some(selected.clone()), false, w, cx),
            ))
            .item(menu_item(
                owner,
                tr("New Branch from Here…", "从此处新建分支…"),
                move |this, w, cx| this.create_branch(Some(start.clone()), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("New Worktree…", "新建工作树…"),
                move |this, w, cx| this.worktree_form(Some(add_tree.clone()), w, cx),
            ))
            .separator()
            .item(
                menu_item(
                    owner,
                    tr("Compare Branch Histories", "比较分支历史"),
                    move |this, w, cx| this.compare_branches(branches.clone(), w, cx),
                )
                .disabled(current),
            )
            .item(menu_item(
                owner,
                tr("Compare with HEAD", "与 HEAD 比较"),
                move |this, w, cx| this.compare(compare.clone(), Some("HEAD".into()), w, cx),
            ))
            .item(menu_item(
                owner,
                tr("Compare with Working Tree", "与工作树比较"),
                move |this, w, cx| this.compare(local.clone(), None, w, cx),
            ))
            .item(
                menu_item(
                    owner,
                    tr("Merge into Current…", "合并到当前分支…"),
                    move |this, w, cx| this.integration_form(false, merge.clone(), w, cx),
                )
                .disabled(current),
            )
            .item(
                menu_item(
                    owner,
                    tr("Rebase Current onto This…", "将当前分支变基到此处…"),
                    move |this, w, cx| this.integration_form(true, rebase.clone(), w, cx),
                )
                .disabled(current),
            )
            .separator()
            .item(
                menu_item(owner, tr("Favorite", "收藏"), move |this, w, cx| {
                    let favorites = &mut cx
                        .global_mut::<Settings>()
                        .repositories
                        .get_mut(this.session.root())
                        .unwrap()
                        .favorites;
                    if !favorites.remove(&favorite) {
                        favorites.insert(favorite.clone());
                    }
                    save_settings(w, cx);
                    cx.notify();
                })
                .checked(self.favorite(reference, cx)),
            )
            .item(
                PopupMenuItem::new(tr("Copy Name", "复制名称"))
                    .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
            );
        if reference.kind == HistoryRefKind::Local {
            let name = name.clone();
            menu = menu.item(menu_item(
                owner,
                tr("Rename…", "重命名…"),
                move |this, w, cx| {
                    let old = name.clone();
                    this.op_form(
                        Form::new(tr("Rename Branch", "重命名分支"), tr("Rename", "重命名"))
                            .field(tr("New name", "新名称"), old.clone()),
                        "git branch -m",
                        w,
                        cx,
                        move |v| Op::RenameBranch {
                            name: old.clone(),
                            new_name: v.fields[0].clone(),
                        },
                    );
                },
            ));
        }
        match reference.kind {
            HistoryRefKind::Local if !current => {
                let oid = reference.object_oid.clone();
                menu = menu.item(
                    menu_item(owner, tr("Delete…", "删除…"), move |this, w, cx| {
                        let name = name.clone();
                        let oid = oid.clone();
                        this.op_form(
                            Form::new(tr("Delete Branch?", "删除分支？"), tr("Delete", "删除"))
                                .danger()
                                .note(name.clone()),
                            "git branch -d",
                            w,
                            cx,
                            move |_| Op::DeleteBranch {
                                name: name.clone(),
                                oid: oid.clone(),
                            },
                        );
                    })
                    .danger(),
                );
            }
            HistoryRefKind::Tag => {
                let local = reference.clone();
                let remote = reference.clone();
                menu = menu
                    .separator()
                    .item(
                        menu_item(
                            owner,
                            tr("Delete Local Tag…", "删除本地标签…"),
                            move |this, w, cx| this.delete_tag(local.clone(), w, cx),
                        )
                        .danger(),
                    )
                    .item(
                        menu_item(
                            owner,
                            tr("Delete Remote Tag…", "删除远程标签…"),
                            move |this, w, cx| {
                                this.tag_action(remote.clone(), RemoteRefAction::Delete, w, cx);
                            },
                        )
                        .disabled(self.data.info.remotes.is_empty())
                        .danger(),
                    );
            }
            HistoryRefKind::Remote => {
                if let Some((index, branch)) = self.data.info.remote_branch(&reference.name) {
                    let remote = self.data.info.remotes[index].name.clone();
                    let reference = reference.clone();
                    menu = menu.item(
                        menu_item(
                            owner,
                            tr("Delete Remote Branch…", "删除远程分支…"),
                            move |this, w, cx| {
                                this.confirm_remote_ref(
                                    remote.clone(),
                                    reference.clone(),
                                    RemoteRefAction::Delete,
                                    w,
                                    cx,
                                );
                            },
                        )
                        .disabled(bushlark_core::protected_branch(&branch))
                        .danger(),
                    );
                }
            }
            _ => {}
        }
        menu
    }

    fn update_branches(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let head = self.data.status.head.clone();
        self.query(
            w,
            cx,
            WorktreeSession::tracked_branches,
            move |this, branches, w, cx| {
                if !this.active || branches.is_empty() {
                    return;
                }
                let owner = cx.weak_entity();
                let mut form = Form::new(
                    tr("Update Branches", "更新分支"),
                    tr("Fast-Forward", "快进更新"),
                );
                for branch in &branches {
                    let name = branch
                        .upstream
                        .strip_prefix("refs/remotes/")
                        .or_else(|| branch.upstream.strip_prefix("refs/heads/"))
                        .unwrap_or(tr("No upstream", "没有上游"));
                    form = form.check(
                        format!("{}  ←  {name}", branch.name),
                        branch.name == this.branch,
                    );
                }
                form.open(w, cx, move |values, w, cx| {
                    let selected: Vec<_> = branches
                        .iter()
                        .zip(values.checks)
                        .filter(|(_, on)| *on)
                        .map(|(item, _)| item.clone())
                        .collect();
                    if selected.is_empty() {
                        return false;
                    }
                    let head = head.clone();
                    let _ = owner.update(cx, |this, cx| {
                        this.write_then(
                            "git fetch / fast-forward",
                            w,
                            cx,
                            move |s| s.update_branches(&head, &selected),
                            |this, report, w, cx| this.report_branch_updates(report, w, cx),
                        );
                    });
                    true
                });
            },
        );
    }

    fn report_branch_updates(
        &mut self,
        report: Vec<(String, bushlark_core::BranchUpdate)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use bushlark_core::BranchUpdate;
        let tr = language(cx);
        let mut lines = Vec::new();
        for (branch, outcome) in report {
            let status = match outcome {
                BranchUpdate::Updated => tr("Updated", "已快进"),
                BranchUpdate::Current => tr("Up to date", "已是最新"),
                BranchUpdate::NoUpstream => tr("No upstream", "没有上游"),
                BranchUpdate::InUse => tr("Checked out elsewhere", "在其他工作树使用中"),
                BranchUpdate::Diverged => tr("Cannot fast-forward", "无法快进"),
                BranchUpdate::Changed => tr("Branch changed", "分支已变化"),
                BranchUpdate::Failed(ref error) => &error.message,
            };
            lines.push(format!("{branch}  {status}"));
        }
        self.console.extend(lines.iter().cloned());
        if lines.len() > 6 {
            lines.truncate(6);
            lines.push(tr("See all results in Console", "在控制台查看完整结果").into());
        }
        w.push_notification(Notification::new().message(lines.join("\n")), cx);
    }

    fn branch_view(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let search = self.branch_filter.read(cx).value().to_lowercase();
        let mut list = v_flex()
            .id("references")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .px_1()
            .child(
                Button::new("scope-all")
                    .ghost()
                    .small()
                    .selected(self.log.filters.all_branches)
                    .label(tr("All branches", "全部分支"))
                    .on_click(cx.listener(|this, _, w, cx| this.select_scope(None, true, w, cx))),
            )
            .child(
                Button::new("scope-head")
                    .ghost()
                    .small()
                    .selected(self.log.scope.is_none() && !self.log.filters.all_branches)
                    .label("HEAD")
                    .on_click(cx.listener(|this, _, w, cx| this.select_scope(None, false, w, cx))),
            );
        for (kind, group, glyph) in [
            (
                HistoryRefKind::Local,
                tr("Local", "本地分支"),
                Glyph::GitBranch,
            ),
            (
                HistoryRefKind::Remote,
                tr("Remote", "远程分支"),
                Glyph::Cloud,
            ),
            (HistoryRefKind::Tag, tr("Tags", "标签"), Glyph::Tag),
        ] {
            let mut refs = self
                .data
                .references
                .iter()
                .filter(|r| r.kind == kind && r.name.to_lowercase().contains(&search))
                .collect::<Vec<_>>();
            if refs.is_empty() {
                continue;
            }
            refs.sort_by_key(|r| !self.favorite(r, cx));
            let collapsed = self.collapsed.contains(group) && search.is_empty();
            list = list.child(
                h_flex()
                    .id(group)
                    .px_1()
                    .gap_1()
                    .h(px(27.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .child(
                        icon(if collapsed {
                            Glyph::ChevronRight
                        } else {
                            Glyph::ChevronDown
                        })
                        .size(px(13.)),
                    )
                    .child(label(group).font_weight(FontWeight::SEMIBOLD))
                    .child(key_label(refs.len().to_string(), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(group) {
                            this.collapsed.insert(group.to_owned());
                        }
                        cx.notify();
                    })),
            );
            if collapsed {
                continue;
            }
            let mut prefix = String::new();
            for reference in refs {
                let selected = self.log.scope.as_ref() == Some(&reference.id);
                let current = kind == HistoryRefKind::Local && self.branch == reference.name;
                let (folder, leaf) = reference
                    .name
                    .rsplit_once('/')
                    .unwrap_or(("", &reference.name));
                if !folder.is_empty() && prefix != folder {
                    list = list.child(
                        h_flex()
                            .h(px(24.))
                            .gap_1()
                            .pl_4()
                            .flex_shrink_0()
                            .text_color(p.muted)
                            .child(icon(Glyph::Folder))
                            .child(label(folder.to_owned())),
                    );
                }
                prefix = folder.into();
                let id = reference.id.clone();
                let name = leaf.to_owned();
                let owner = cx.weak_entity();
                let menu_owner = owner.clone();
                let target = reference.clone();
                let context = target.clone();
                let more = tool(
                    SharedString::from(format!("ref-actions-{id}")),
                    Glyph::Ellipsis,
                    tr("Branch actions", "分支操作"),
                )
                .xsmall()
                .dropdown_menu(move |menu, _, cx| {
                    menu_owner
                        .read_with(cx, |this, cx| {
                            this.branch_menu(menu, &target, &menu_owner, cx)
                        })
                        .unwrap()
                });
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("ref-{id}")))
                        .pl(px(if folder.is_empty() { 18. } else { 34. }))
                        .pr_1()
                        .gap_1()
                        .h(px(25.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .when_else(
                            selected,
                            |el| el.bg(p.accent_light),
                            |el| el.hover(|el| el.bg(p.hover)),
                        )
                        .child(
                            icon(if current { Glyph::Check } else { glyph })
                                .size(px(14.))
                                .text_color(if current { p.patch_add } else { p.muted }),
                        )
                        .child(
                            label(name)
                                .flex_1()
                                .when(current, |el| el.font_weight(FontWeight::SEMIBOLD)),
                        )
                        .when(self.favorite(reference, cx), |el| {
                            el.child(icon(Glyph::Star).text_color(p.warn))
                        })
                        .child(more)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.select_scope(Some(id.clone()), false, w, cx)
                        }))
                        .context_menu(move |menu, _, cx| {
                            owner
                                .read_with(cx, |this, cx| {
                                    this.branch_menu(menu, &context, &owner, cx)
                                })
                                .unwrap()
                        }),
                );
            }
        }
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .gap_1()
                    .p_2()
                    .child(
                        Input::new(&self.branch_filter)
                            .small()
                            .cleanable(true)
                            .prefix(icon(Glyph::Search)),
                    )
                    .child(
                        tool(
                            "update-branches",
                            Glyph::ArrowDownLeft,
                            tr("Update Branches…", "更新分支…"),
                        )
                        .disabled(
                            self.busy.is_some()
                                || !self
                                    .data
                                    .references
                                    .iter()
                                    .any(|r| r.kind == HistoryRefKind::Local),
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.update_branches(w, cx))),
                    )
                    .child(
                        tool(
                            "new-branch",
                            Glyph::GitBranchPlus,
                            tr("New Branch", "新建分支"),
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.create_branch(None, w, cx))),
                    )
                    .child(
                        tool("new-tag", Glyph::Tag, tr("New Tag", "新建标签"))
                            .on_click(cx.listener(|this, _, w, cx| this.create_tag(None, w, cx))),
                    ),
            )
            .when_some(self.deleted_tag.clone(), |panel, tag| {
                panel.child(
                    Button::new("restore-tag")
                        .ghost()
                        .small()
                        .icon(icon(Glyph::Undo2))
                        .child(
                            label(format!("{}  {}", tr("Restore tag", "恢复标签"), tag.name))
                                .max_w(px(195.)),
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            let action = Op::RestoreTag {
                                name: tag.name.clone(),
                                oid: tag.object_oid.clone(),
                            };
                            this.write_then(
                                "git update-ref",
                                w,
                                cx,
                                move |s| s.perform_operation(action),
                                |this, (), _, cx| {
                                    this.deleted_tag = None;
                                    cx.notify();
                                },
                            );
                        })),
                )
            })
            .child(list)
            .into_any_element()
    }

    fn stash_item(&self, entry: &StashEntry, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let stash = entry.clone();
        let viewer = stash.clone();
        let owner = cx.weak_entity();
        v_flex()
            .id(("stash", entry.index))
            .p_2()
            .gap_1()
            .flex_shrink_0()
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|el| el.bg(p.hover))
            .child(
                h_flex()
                    .gap_1()
                    .child(icon(Glyph::Archive))
                    .child(label(format!("stash@{{{}}}", entry.index)).flex_1())
                    .child(
                        tool(
                            ("stash-menu", entry.index),
                            Glyph::Ellipsis,
                            tr("Stash actions", "贮藏操作"),
                        )
                        .dropdown_menu(move |menu, _, _| {
                            let apply = stash.clone();
                            let pop = stash.clone();
                            let drop = stash.clone();
                            let branch = stash.clone();
                            let files = stash.clone();
                            menu.item(menu_item(
                                &owner,
                                tr("Apply…", "应用…"),
                                move |this, w, cx| this.apply_stash(apply.clone(), false, w, cx),
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Pop…", "弹出…"),
                                move |this, w, cx| this.apply_stash(pop.clone(), true, w, cx),
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Choose Files…", "选择文件…"),
                                move |this, w, cx| {
                                    this.choose_stored_files(
                                        StoredSource::Stash(files.clone()),
                                        None,
                                        w,
                                        cx,
                                    )
                                },
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Create Branch from Stash…", "从贮藏创建分支…"),
                                move |this, w, cx| {
                                    let stash = branch.clone();
                                    this.op_form(
                                        Form::new(
                                            tr("Restore on a New Branch", "在新分支中恢复"),
                                            tr("Create and Apply", "创建并应用"),
                                        )
                                        .field(tr("Branch", "分支"), "")
                                        .note(tr("The stash will be kept.", "保留贮藏记录。")),
                                        "git switch / git stash apply",
                                        w,
                                        cx,
                                        move |v| Op::BranchFromStash {
                                            stash: stash.clone(),
                                            name: v.fields[0].clone(),
                                        },
                                    );
                                },
                            ))
                            .separator()
                            .item(
                                menu_item(
                                    &owner,
                                    tr("Drop…", "丢弃…"),
                                    move |this, w, cx| {
                                        let stash = drop.clone();
                                        this.op_form(
                                            Form::new(
                                                tr("Drop stash?", "丢弃贮藏？"),
                                                tr("Drop", "丢弃"),
                                            )
                                            .danger()
                                            .note(stash.message.clone()),
                                            "git stash drop",
                                            w,
                                            cx,
                                            move |_| Op::StashDrop {
                                                stash: stash.clone(),
                                            },
                                        );
                                    },
                                )
                                .danger(),
                            )
                        }),
                    ),
            )
            .child(key_label(entry.message.clone(), cx))
            .on_click(cx.listener(move |this, _, w, cx| {
                let entry = viewer.clone();
                this.query(
                    w,
                    cx,
                    move |s| {
                        Ok(Content::patch(
                            format!("stash@{{{}}}", entry.index),
                            s.read_stash_diff(&entry)?,
                            Origin::ReadOnly,
                        ))
                    },
                    |this, content, w, cx| this.open_diff(content, w, cx),
                );
            }))
            .into_any_element()
    }

    fn remote_items(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let tr = language(cx);
        let p = palette(cx);
        self.data
            .info
            .remotes
            .iter()
            .enumerate()
            .map(|(i, remote)| {
                let name = remote.name.clone();
                let owner = cx.weak_entity();
                v_flex()
                    .w_full()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(icon(Glyph::Cloud))
                            .child(label(name.clone()).flex_1())
                            .child(
                                tool(
                                    ("remote-menu", i),
                                    Glyph::Ellipsis,
                                    tr("Remote actions", "远程操作"),
                                )
                                .dropdown_menu(
                                    move |menu, _, _| {
                                        let (fetch, url, rename, remove) = (
                                            name.clone(),
                                            name.clone(),
                                            name.clone(),
                                            name.clone(),
                                        );
                                        menu.item(menu_item(
                                            &owner,
                                            tr("Fetch", "获取"),
                                            move |this, w, cx| {
                                                this.op(
                                                    "git fetch",
                                                    Op::Fetch {
                                                        remote: Some(fetch.clone()),
                                                    },
                                                    w,
                                                    cx,
                                                )
                                            },
                                        ))
                                        .item(menu_item(
                                            &owner,
                                            tr("Edit URL…", "更改地址…"),
                                            move |this, w, cx| {
                                                this.remote_form(Some(url.clone()), w, cx)
                                            },
                                        ))
                                        .item(menu_item(
                                            &owner,
                                            tr("Rename…", "重命名…"),
                                            move |this, w, cx| {
                                                let name = rename.clone();
                                                this.op_form(
                                                    Form::new(
                                                        tr("Rename Remote", "重命名远程仓库"),
                                                        tr("Rename", "重命名"),
                                                    )
                                                    .field(tr("New name", "新名称"), name.clone()),
                                                    "git remote rename",
                                                    w,
                                                    cx,
                                                    move |values| Op::RenameRemote {
                                                        name: name.clone(),
                                                        new_name: values.fields[0].clone(),
                                                    },
                                                );
                                            },
                                        ))
                                        .item(
                                            menu_item(
                                                &owner,
                                                tr("Remove…", "移除…"),
                                                move |this, w, cx| {
                                                    let name = remove.clone();
                                                    this.op_form(
                                                        Form::new(
                                                            tr("Remove Remote?", "移除远程仓库？"),
                                                            tr("Remove", "移除"),
                                                        )
                                                        .note(name.clone())
                                                        .danger(),
                                                        "git remote remove",
                                                        w,
                                                        cx,
                                                        move |_| Op::RemoveRemote {
                                                            name: name.clone(),
                                                        },
                                                    );
                                                },
                                            )
                                            .danger(),
                                        )
                                    },
                                ),
                            ),
                    )
                    .child(key_label(remote.url.clone(), cx).text_ellipsis_middle())
                    .into_any_element()
            })
            .collect()
    }

    fn worktree_items(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let tr = language(cx);
        let p = palette(cx);
        self.data
            .info
            .worktrees
            .iter()
            .enumerate()
            .map(|(i, tree)| {
                let path = tree.path.clone();
                let expected = tree.clone();
                let open = path.clone();
                let locked = tree.locked;
                let owner = cx.weak_entity();
                let header = h_flex()
                    .gap_1()
                    .child(icon(if locked {
                        Glyph::Lock
                    } else {
                        Glyph::FolderGit2
                    }))
                    .child(
                        label(
                            tree.branch
                                .as_deref()
                                .unwrap_or_else(|| short_oid(&tree.oid))
                                .to_owned(),
                        )
                        .flex_1(),
                    )
                    .when(i > 0 && !tree.current, |el| {
                        el.child(
                            tool(
                                ("worktree-menu", i),
                                Glyph::Ellipsis,
                                tr("Worktree actions", "工作树操作"),
                            )
                            .dropdown_menu(move |menu, _, _| {
                                let (lock, rename, remove) =
                                    (path.clone(), path.clone(), expected.clone());
                                menu.item(menu_item(
                                    &owner,
                                    if locked {
                                        tr("Unlock", "解锁")
                                    } else {
                                        tr("Lock", "锁定")
                                    },
                                    move |this, w, cx| {
                                        let op = if locked {
                                            Op::UnlockWorktree { path: lock.clone() }
                                        } else {
                                            Op::LockWorktree { path: lock.clone() }
                                        };
                                        this.op("git worktree", op, w, cx);
                                    },
                                ))
                                .item(
                                    menu_item(
                                        &owner,
                                        tr("Move…", "移动…"),
                                        move |this, w, cx| {
                                            let path = rename.clone();
                                            this.op_form(
                                                Form::new(
                                                    tr("Move Worktree", "移动工作树"),
                                                    tr("Move", "移动"),
                                                )
                                                .field(tr("Destination", "新路径"), path.clone()),
                                                "git worktree move",
                                                w,
                                                cx,
                                                move |v| Op::MoveWorktree {
                                                    path: path.clone(),
                                                    destination: v.fields[0].clone(),
                                                },
                                            );
                                        },
                                    )
                                    .disabled(locked),
                                )
                                .item(
                                    menu_item(
                                        &owner,
                                        tr("Remove…", "移除…"),
                                        move |this, w, cx| {
                                            let expected = remove.clone();
                                            this.op_form(
                                                Form::new(
                                                    tr(
                                                        "Remove Worktree and Files?",
                                                        "移除工作树及其文件？",
                                                    ),
                                                    tr("Remove", "移除"),
                                                )
                                                .danger()
                                                .note(expected.path.clone()),
                                                "git worktree remove",
                                                w,
                                                cx,
                                                move |_| Op::RemoveWorktree {
                                                    expected: expected.clone(),
                                                },
                                            );
                                        },
                                    )
                                    .disabled(locked)
                                    .danger(),
                                )
                            }),
                        )
                    });
                v_flex()
                    .id(("worktree", i))
                    .gap_1()
                    .p_2()
                    .w_full()
                    .cursor_pointer()
                    .rounded(px(6.))
                    .when_else(
                        tree.current,
                        |el| el.bg(p.accent_light),
                        |el| el.hover(|el| el.bg(p.hover)),
                    )
                    .child(header)
                    .child(key_label(tree.path.clone(), cx).text_ellipsis_start())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(WorkbenchEvent::Open(PathBuf::from(&open)))
                    }))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn sidebar_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let mut header = h_flex()
            .w_full()
            .h(px(40.))
            .flex_shrink_0()
            .px_2()
            .gap(px(4.))
            .border_b_1()
            .border_color(p.line);
        if matches!(self.panel, Panel::Changes | Panel::Stashes | Panel::Shelves) {
            let count = self.data.info.stashes.len();
            for (panel, id, title) in [
                (Panel::Changes, "commit-page", tr("Commit", "提交")),
                (Panel::Stashes, "stash-page", tr("Stash", "贮藏")),
            ] {
                let active = self.panel == panel;
                header = header.child(
                    h_flex()
                        .id(id)
                        .role(Role::Tab)
                        .aria_selected(active)
                        .tab_index(0)
                        .focus_visible(|el| el.border_color(p.focus))
                        .aria_label(title)
                        .cursor_pointer()
                        .gap_1()
                        .px(px(9.))
                        .h(px(24.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(if active { p.line } else { transparent_black() })
                        .when_else(
                            active,
                            |el| el.bg(p.paper),
                            |el| el.hover(|el| el.bg(p.hover)),
                        )
                        .child(label(title))
                        .when(panel == Panel::Stashes && count > 0, |el| {
                            el.child(key_label(count.to_string(), cx))
                        })
                        .on_click(cx.listener(move |this, _, w, cx| this.open_panel(panel, w, cx)))
                        .test_support(),
                );
            }
            header = header.child(div().flex_1()).child(
                tool("open-shelf", Glyph::Layers, tr("Shelf", "搁置"))
                    .selected(self.panel == Panel::Shelves)
                    .on_click(cx.listener(|this, _, w, cx| this.open_panel(Panel::Shelves, w, cx))),
            );
        } else {
            header = header.child(
                label(self.panel.name(tr))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_1(),
            );
        }
        let mut list = v_flex()
            .id("side-list")
            .size_full()
            .overflow_y_scroll()
            .p_1()
            .gap_1();
        let body = match self.panel {
            Panel::Files => self.files.clone().into_any_element(),
            Panel::Changes => self.changes_view(cx),
            Panel::Branches => self.branch_view(cx),
            Panel::Stashes => {
                header = header
                    .child(
                        tool("refresh-stashes", Glyph::RefreshCw, tr("Refresh", "刷新"))
                            .on_click(cx.listener(|this, _, w, cx| this.refresh(true, w, cx))),
                    )
                    .child(
                        tool("stash-add", Glyph::Plus, tr("Stash Changes", "贮藏更改"))
                            .on_click(cx.listener(|this, _, w, cx| this.stash_form(vec![], w, cx))),
                    );
                if self.data.info.stashes.is_empty() {
                    list = list.child(key_label(tr("No stashes", "没有贮藏"), cx).p_3());
                }
                list.children(
                    self.data
                        .info
                        .stashes
                        .iter()
                        .map(|entry| self.stash_item(entry, cx)),
                )
                .into_any_element()
            }
            Panel::Shelves => {
                header = header.child(
                    tool("shelve", Glyph::Plus, tr("Shelve Changes…", "搁置更改…"))
                        .on_click(cx.listener(|this, _, w, cx| this.shelve_selected(w, cx))),
                );
                self.shelf_view(cx)
            }
            Panel::Worktrees => {
                header = header
                    .child(
                        tool(
                            "prune",
                            Glyph::Eraser,
                            tr("Prune missing worktrees", "清理缺失的工作树"),
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.op_form(
                                Form::new(
                                    tr("Prune missing worktrees?", "清理缺失的工作树？"),
                                    tr("Prune", "清理"),
                                )
                                .danger(),
                                "git worktree prune",
                                w,
                                cx,
                                |_| Op::PruneWorktrees,
                            )
                        })),
                    )
                    .child(
                        tool("add-tree", Glyph::Plus, tr("New Worktree", "新建工作树")).on_click(
                            cx.listener(|this, _, w, cx| this.worktree_form(None, w, cx)),
                        ),
                    );
                list.children(self.worktree_items(cx))
                    .child(self.nested_view(cx))
                    .into_any_element()
            }
            Panel::Remotes => {
                if self.shallow {
                    header = header.child(
                        tool(
                            "unshallow",
                            Glyph::Download,
                            tr("Get Complete History", "获取完整历史"),
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.complete_history(w, cx))),
                    );
                }
                header = header.child(
                    tool("add-remote", Glyph::Plus, tr("Add Remote", "添加远程仓库"))
                        .on_click(cx.listener(|this, _, w, cx| this.remote_form(None, w, cx))),
                );
                if self.data.info.remotes.is_empty() {
                    list = list.child(
                        Button::new("configure-remote")
                            .ghost()
                            .small()
                            .label(tr("Add Remote…", "添加远程仓库…"))
                            .on_click(cx.listener(|this, _, w, cx| this.remote_form(None, w, cx))),
                    );
                }
                list.children(self.remote_items(cx)).into_any_element()
            }
        };
        v_flex()
            .size_full()
            .bg(p.surface)
            .rounded(px(9.))
            .font_family(Region::Sidebar.font(cx))
            .child(header)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .into_any_element()
    }
}
