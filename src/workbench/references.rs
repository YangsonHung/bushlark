use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use bushlark_core::{
    HeadState, HistoryRef, HistoryRefKind, RemoteRefAction, RepositoryOperation as Op, StashEntry,
    StoredSource, WorktreeInfo, WorktreeSession,
};
use gpui_kit::component::{
    Disableable, Selectable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    notification::Notification,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    Panel, Workbench, WorkbenchEvent,
    diff::{Content, Origin},
};
use crate::settings::{Settings, language};
use crate::shortcuts::{
    CheckoutRevision, ManageRemotes, NewShelf, NewStash, NewTag, ShowShelves, ShowWorktrees,
};
use crate::ui::{
    copy_text,
    form::Form,
    icon, key_label, label, menu_item, short_oid,
    theme::{Region, palette},
    tool,
};
use crate::workspace::Projects;

struct BranchSource<'a> {
    repo: &'a Workbench,
    owner: WeakEntity<Workbench>,
    index: Option<usize>,
}

#[derive(Clone, Default)]
pub(super) struct BranchFolders {
    expand_all: Option<bool>,
    choices: HashMap<String, bool>,
}

impl BranchFolders {
    pub(super) fn all(expanded: bool) -> Self {
        Self {
            expand_all: Some(expanded),
            choices: HashMap::new(),
        }
    }
}

#[derive(Default)]
struct Folder<'a> {
    children: BTreeMap<&'a str, Folder<'a>>,
    pinned: Vec<&'a HistoryRef>,
    branches: Vec<&'a HistoryRef>,
    count: usize,
    contains_current: bool,
}

fn named_menu_item(id: &'static str, title: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| label(title).id(id).test_support())
        .accessibility_label(title)
}

fn reference_row(
    id: impl Into<ElementId>,
    indent: usize,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    h_flex()
        .id(id)
        .role(Role::TreeItem)
        .aria_selected(selected)
        .tab_index(0)
        .focus_visible(|row| row.bg(p.accent_light))
        .w_full()
        .h(px(24.))
        .pr_1()
        .gap(px(5.))
        .flex_shrink_0()
        .rounded(px(4.))
        .cursor_pointer()
        .when_else(
            selected,
            |row| row.bg(p.accent_light),
            |row| row.hover(|el| el.bg(p.hover)),
        )
        .child(
            div()
                .w(px(indent as f32 * 18.))
                .max_w(relative(0.30))
                .flex_shrink_0(),
        )
}

impl Workbench {
    fn favorite(&self, reference: &HistoryRef, cx: &App) -> bool {
        cx.global::<Settings>().repositories[self.session.root()]
            .project
            .favorites
            .contains(&reference.id)
    }

    fn toggle_favorite(&self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let favorites = &mut cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap()
            .project
            .favorites;
        if !favorites.remove(id) {
            favorites.insert(id.to_owned());
        }
        self.save_project(w, cx);
        cx.notify();
    }

    fn current_branch(&self, reference: &HistoryRef) -> bool {
        reference.kind == HistoryRefKind::Local && reference.name == self.branch
    }

    fn can_delete_reference(&self, reference: &HistoryRef) -> bool {
        match reference.kind {
            HistoryRefKind::Local => !self.current_branch(reference),
            HistoryRefKind::Tag => true,
            HistoryRefKind::Remote => self
                .data
                .info
                .remote_branch(&reference.name)
                .is_some_and(|(_, branch)| !bushlark_core::protected_branch(&branch)),
        }
    }

    fn delete_reference(&self, reference: &HistoryRef, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        match reference.kind {
            HistoryRefKind::Local => {
                let name = reference.name.clone();
                let oid = reference.object_oid.clone();
                self.op_form(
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
            }
            HistoryRefKind::Tag => self.delete_tag(reference.clone(), w, cx),
            HistoryRefKind::Remote => {
                if let Some((index, _)) = self.data.info.remote_branch(&reference.name) {
                    self.confirm_remote_ref(
                        self.data.info.remotes[index].name.clone(),
                        reference.clone(),
                        RemoteRefAction::Delete,
                        w,
                        cx,
                    );
                }
            }
        }
    }

    pub(super) fn switch_branch_menu(
        &self,
        mut menu: PopupMenu,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let mut locals = self
            .data
            .references
            .iter()
            .filter(|r| r.kind == HistoryRefKind::Local)
            .peekable();
        if locals.peek().is_some() {
            for branch in locals {
                let name = branch.name.clone();
                let current = self.current_branch(branch);
                menu = menu.item(
                    menu_item(owner, name.clone(), move |this, w, cx| {
                        this.op("git switch", Op::SwitchBranch { name: name.clone() }, w, cx);
                    })
                    .checked(current)
                    .disabled(current),
                );
            }
            menu = menu.separator();
        }
        menu.item(menu_item(
            owner,
            language(cx)("New Branch…", "新建分支…"),
            |this, w, cx| this.create_branch(None, w, cx),
        ))
        .scrollable(true)
        .max_h(px(380.))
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
        let current = self.current_branch(reference);
        let selected = reference.id.clone();
        match reference.kind {
            HistoryRefKind::Local => {
                let branch = name.clone();
                menu = menu.item(
                    Self::root_menu_item(owner, tr("Check Out", "签出"), move |this, w, cx| {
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
                    .item(Self::root_menu_item(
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
                    .item(Self::root_menu_item(
                        owner,
                        tr("Pull into Current…", "拉取到当前分支…"),
                        move |this, w, cx| this.pull_form(Some(source.clone()), w, cx),
                    ));
            }
            HistoryRefKind::Tag => {
                let oid = reference.oid.clone();
                let tag = reference.clone();
                menu = menu
                    .item(Self::root_menu_item(
                        owner,
                        tr("Check Out Tag…", "签出标签…"),
                        move |this, w, cx| this.checkout_revision(oid.clone(), w, cx),
                    ))
                    .item(Self::root_menu_item(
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
            .item(Self::root_menu_item(
                owner,
                tr("Show History", "查看历史"),
                move |this, w, cx| this.select_scope(Some(selected.clone()), false, w, cx),
            ))
            .item(Self::root_menu_item(
                owner,
                tr("New Branch from Here…", "从此处新建分支…"),
                move |this, w, cx| this.create_branch(Some(start.clone()), w, cx),
            ))
            .item(Self::root_menu_item(
                owner,
                tr("New Worktree…", "新建工作树…"),
                move |this, w, cx| this.worktree_form(Some(add_tree.clone()), w, cx),
            ))
            .separator()
            .item(
                Self::root_menu_item(
                    owner,
                    tr("Compare Branch Histories", "比较分支历史"),
                    move |this, w, cx| this.compare_branches(branches.clone(), w, cx),
                )
                .disabled(current),
            )
            .item(Self::root_menu_item(
                owner,
                tr("Compare with HEAD", "与 HEAD 比较"),
                move |this, w, cx| this.compare(compare.clone(), Some("HEAD".into()), w, cx),
            ))
            .item(Self::root_menu_item(
                owner,
                tr("Compare with Working Tree", "与工作树比较"),
                move |this, w, cx| this.compare(local.clone(), None, w, cx),
            ))
            .item(
                Self::root_menu_item(
                    owner,
                    tr("Merge into Current…", "合并到当前分支…"),
                    move |this, w, cx| this.integration_form(false, merge.clone(), w, cx),
                )
                .disabled(current),
            )
            .item(
                Self::root_menu_item(
                    owner,
                    tr("Rebase Current onto This…", "将当前分支变基到此处…"),
                    move |this, w, cx| this.integration_form(true, rebase.clone(), w, cx),
                )
                .disabled(current),
            )
            .separator()
            .item(
                Self::root_menu_item(owner, tr("Favorite", "收藏"), move |this, w, cx| {
                    this.toggle_favorite(&favorite, w, cx);
                })
                .checked(self.favorite(reference, cx)),
            )
            .item(
                PopupMenuItem::new(tr("Copy Name", "复制名称"))
                    .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
            );
        if reference.kind == HistoryRefKind::Local {
            let name = name.clone();
            menu = menu.item(Self::root_menu_item(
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
        if !current {
            let target = reference.clone();
            let title = match reference.kind {
                HistoryRefKind::Local => tr("Delete…", "删除…"),
                HistoryRefKind::Remote => tr("Delete Remote Branch…", "删除远程分支…"),
                HistoryRefKind::Tag => tr("Delete Local Tag…", "删除本地标签…"),
            };
            menu = menu
                .when(reference.kind == HistoryRefKind::Tag, |menu| {
                    menu.separator()
                })
                .item(
                    Self::root_menu_item(owner, title, move |this, w, cx| {
                        this.delete_reference(&target, w, cx)
                    })
                    .disabled(!self.can_delete_reference(reference))
                    .danger(),
                );
        }
        if reference.kind == HistoryRefKind::Tag {
            let remote = reference.clone();
            menu = menu.item(
                Self::root_menu_item(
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
        menu
    }

    fn update_branches(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let head = self.data.status.head.clone();
        let selected = self
            .log
            .scope
            .as_deref()
            .and_then(|id| id.strip_prefix("refs/heads/"))
            .unwrap_or(&self.branch)
            .to_owned();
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
                        branch.name == selected,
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

    fn branch_folders_mut(&mut self) -> &mut BranchFolders {
        self.filtered_folders
            .as_mut()
            .unwrap_or(&mut self.branch_folders)
    }

    fn branch_folder(
        &self,
        source: &BranchSource<'_>,
        folder: Folder<'_>,
        name: &str,
        path: String,
        depth: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let state = self
            .filtered_folders
            .as_ref()
            .unwrap_or(&self.branch_folders);
        let repository = source.index.filter(|_| depth == 1);
        let expanded = state
            .choices
            .get(&path)
            .copied()
            .or(state.expand_all)
            .unwrap_or(depth == 0 || repository.is_some() || folder.contains_current);
        let key = path.clone();
        let row = reference_row(
            SharedString::from(format!("ref-folder-{path}")),
            depth,
            false,
            cx,
        )
        .aria_label(name.to_owned())
        .aria_expanded(expanded)
        .child(
            icon(if expanded {
                Glyph::ChevronDown
            } else {
                Glyph::ChevronRight
            })
            .size(px(13.))
            .text_color(p.muted),
        )
        .map(|row| match repository {
            Some(index) => row.child(Self::root_marker(index, cx)),
            None => row.child(icon(Glyph::Folder).size(px(15.)).text_color(p.muted)),
        })
        .child(label(name.to_owned()).flex_1().when(
            repository.is_some() && source.owner.entity_id() == cx.entity_id(),
            |name| name.font_weight(FontWeight::SEMIBOLD),
        ))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.branch_folders_mut()
                .choices
                .insert(key.clone(), !expanded);
            cx.notify();
        }))
        .test_support();
        if !expanded {
            return row.into_any_element();
        }
        v_flex()
            .w_full()
            .flex_shrink_0()
            .child(row)
            .children(
                folder
                    .pinned
                    .into_iter()
                    .map(|r| self.branch_leaf(source, r, depth + 1, cx)),
            )
            .children(folder.children.into_iter().map(|(name, child)| {
                self.branch_folder(source, child, name, format!("{path}/{name}"), depth + 1, cx)
            }))
            .children(
                folder
                    .branches
                    .into_iter()
                    .map(|r| self.branch_leaf(source, r, depth + 1, cx)),
            )
            .into_any_element()
    }

    fn branch_leaf(
        &self,
        source: &BranchSource,
        reference: &HistoryRef,
        depth: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let id = reference.id.clone();
        let key = source
            .index
            .map_or_else(|| id.clone(), |i| format!("{i}-{id}"));
        let selected =
            source.owner.entity_id() == cx.entity_id() && self.log.scope.as_ref() == Some(&id);
        let current = source.repo.current_branch(reference);
        let favorite = source.repo.favorite(reference, cx);
        let (glyph, color) = match reference.kind {
            _ if current => (Glyph::Tag, p.warn),
            _ if favorite => (Glyph::StarFill, p.warn),
            HistoryRefKind::Local => (Glyph::GitBranch, p.muted),
            HistoryRefKind::Remote => (Glyph::Cloud, p.muted),
            HistoryRefKind::Tag => (Glyph::Tag, p.muted),
        };
        let name = reference.name.rsplit('/').next().unwrap();
        let full_name = if current {
            format!("{} ({})", reference.name, tr("current", "当前"))
        } else {
            reference.name.clone()
        };
        let owner = source.owner.clone();
        let select = owner.clone();
        let menu_owner = owner.clone();
        let target = reference.clone();
        let context = target.clone();
        let more = tool(
            SharedString::from(format!("ref-actions-{key}")),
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
        reference_row(
            SharedString::from(format!("ref-{key}")),
            depth + 1,
            selected,
            cx,
        )
        .group("branch-row")
        .aria_label(reference.name.clone())
        .child(icon(glyph).size(px(15.)).text_color(color))
        .child(label(name.to_owned()).flex_1().text_ellipsis_start())
        .when(current && favorite, |row| {
            row.child(icon(Glyph::StarFill).size(px(14.)).text_color(p.warn))
        })
        .child(
            div()
                .when(!current && !selected, |el| {
                    el.invisible().group_hover("branch-row", |el| el.visible())
                })
                .child(more),
        )
        .tooltip(move |w, cx| Tooltip::new(full_name.clone()).build(w, cx))
        .on_click(move |_, w, cx| {
            let _ = select.update(cx, |this, cx| {
                this.select_scope(Some(id.clone()), false, w, cx);
                cx.emit(WorkbenchEvent::Activate);
            });
        })
        .test_support()
        .context_menu(move |menu, _, cx| {
            owner
                .read_with(cx, |this, cx| this.branch_menu(menu, &context, &owner, cx))
                .unwrap()
        })
        .into_any_element()
    }

    pub(super) fn branch_toolbar(&self, expanded: bool, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let action = |id: &'static str, glyph, title: &'static str| {
            tool(id, glyph, title)
                .with_size(px(21.))
                .size(px(25.))
                .rounded(px(4.))
                .flex_shrink_0()
                .accessibility_label(title)
        };
        let toggle = if expanded {
            action(
                "hide-branches",
                Glyph::ChevronLeft,
                tr("Hide Branches", "隐藏分支"),
            )
        } else {
            action(
                "branches-panel",
                Glyph::ChevronRight,
                tr("Show Branches", "显示分支"),
            )
        };
        let divider = || {
            div()
                .w(px(20.))
                .h(px(1.))
                .my(px(3.))
                .flex_shrink_0()
                .bg(p.line)
        };
        let mut bar = v_flex()
            .id("branch-tools")
            .w(px(36.))
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .items_center()
            .overflow_y_scroll()
            .bg(p.paper)
            .text_color(p.muted)
            .border_r_1()
            .border_color(p.line)
            .pt(px(5.))
            .gap(px(1.))
            .child(toggle.on_click(cx.listener(|this, _, w, cx| this.toggle_branches(w, cx))));
        if !expanded {
            return bar.into_any_element();
        }

        let selected = self.log.scope.as_ref().and_then(|id| {
            self.data
                .references
                .iter()
                .find(|reference| &reference.id == id)
        });
        let head = self.data.status.head.oid();
        let start = selected.map(|reference| reference.id.clone());
        let target = selected.map(|reference| reference.oid.clone());
        let favorite = selected.is_some_and(|reference| self.favorite(reference, cx));
        let busy = self.busy.is_some();
        let can_update = self
            .data
            .references
            .iter()
            .any(|r| r.kind == HistoryRefKind::Local);
        let can_create = !busy && (selected.is_some() || head.is_some());
        let focus = self.focus.clone();
        let delete_title = match selected.map(|reference| reference.kind) {
            Some(HistoryRefKind::Remote) => tr("Delete Remote Branch…", "删除远程分支…"),
            Some(HistoryRefKind::Tag) => tr("Delete Local Tag…", "删除本地标签…"),
            _ => tr("Delete Branch…", "删除分支…"),
        };
        bar = bar
            .child(divider())
            .child(
                action("new-branch", Glyph::Plus, tr("New Branch…", "新建分支…"))
                    .disabled(!can_create)
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.create_branch(start.clone(), w, cx)),
                    ),
            )
            .child(
                action(
                    "update-branches",
                    Glyph::ArrowDownLeft,
                    tr("Update Branches…", "更新分支…"),
                )
                .disabled(busy || self.data.operation.is_some() || !can_update)
                .on_click(cx.listener(|this, _, w, cx| this.update_branches(w, cx))),
            )
            .child(
                action("delete-branch", Glyph::Trash, delete_title)
                    .disabled(busy || !selected.is_some_and(|r| self.can_delete_reference(r)))
                    .when_some(selected.cloned(), |button, reference| {
                        button.on_click(cx.listener(move |this, _, w, cx| {
                            this.delete_reference(&reference, w, cx)
                        }))
                    }),
            )
            .child(
                action(
                    "compare-branch",
                    Glyph::ArrowLeftRight,
                    tr("Compare with Current Branch", "与当前分支比较"),
                )
                .disabled(head.is_none() || selected.is_none_or(|r| self.current_branch(r)))
                .when_some(selected.cloned(), |button, reference| {
                    button.on_click(cx.listener(move |this, _, w, cx| {
                        this.compare_branches(reference.clone(), w, cx)
                    }))
                }),
            )
            .child(
                action(
                    "focus-branch-search",
                    Glyph::Search,
                    tr("Search Branches and Tags", "搜索分支和标签"),
                )
                .on_click(
                    cx.listener(|this, _, w, cx| this.branch_filter.focus_handle(cx).focus(w, cx)),
                ),
            )
            .child(
                action(
                    "fetch-branches",
                    Glyph::CloudDownload,
                    tr("Fetch All Remotes", "获取所有远程仓库"),
                )
                .disabled(busy || self.data.info.remotes.is_empty())
                .on_click(cx.listener(|this, _, w, cx| this.fetch_remotes(w, cx))),
            )
            .child(
                action(
                    "favorite-branch",
                    if favorite {
                        Glyph::StarFill
                    } else {
                        Glyph::Star
                    },
                    tr("Favorite", "收藏"),
                )
                .disabled(selected.is_none())
                .selected(favorite)
                .when_some(selected.map(|r| r.id.clone()), |button, id| {
                    button.on_click(
                        cx.listener(move |this, _, w, cx| this.toggle_favorite(&id, w, cx)),
                    )
                }),
            )
            .child(
                action(
                    "locate-branch",
                    Glyph::Crosshair,
                    tr("Show in Log", "在日志中定位"),
                )
                .disabled(target.is_none())
                .when_some(target, |button, oid| {
                    button.on_click(
                        cx.listener(move |this, _, w, cx| this.navigate_to(oid.clone(), w, cx)),
                    )
                }),
            )
            .child(divider())
            .child(
                action(
                    "branch-options",
                    Glyph::Settings,
                    tr("Branch Options", "分支选项"),
                )
                .dropdown_menu(move |menu, _, _| {
                    menu.action_context(focus.clone())
                        .item(
                            named_menu_item("new-tag", tr("New Tag…", "新建标签…"))
                                .icon(icon(Glyph::Tag))
                                .disabled(busy)
                                .action(Box::new(NewTag)),
                        )
                        .item(
                            PopupMenuItem::new(tr("Check Out Revision…", "签出修订…"))
                                .disabled(busy)
                                .action(Box::new(CheckoutRevision)),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(tr("Worktrees", "工作树"))
                                .action(Box::new(ShowWorktrees)),
                        )
                        .item(
                            PopupMenuItem::new(tr("Remotes", "远程仓库"))
                                .action(Box::new(ManageRemotes)),
                        )
                }),
            );
        for (id, glyph, title, expand) in [
            (
                "expand-branches",
                Glyph::ChevronsUpDown,
                tr("Expand All", "全部展开"),
                true,
            ),
            (
                "collapse-branches",
                Glyph::ChevronsDownUp,
                tr("Collapse All", "全部折叠"),
                false,
            ),
        ] {
            bar = bar.child(
                action(id, glyph, title)
                    .disabled(self.data.references.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        *this.branch_folders_mut() = BranchFolders::all(expand);
                        cx.notify();
                    })),
            );
        }
        bar.into_any_element()
    }

    pub(super) fn branch_view(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let search = self.branch_filter.read(cx).value().to_lowercase();
        let head = match self.data.status.head {
            HeadState::Detached { .. } => tr("HEAD (Detached)", "HEAD（已分离）"),
            _ => tr("HEAD (Current Branch)", "HEAD（当前分支）"),
        };
        let mut list = v_flex()
            .id("references")
            .role(Role::Tree)
            .aria_label(tr("Branches and tags", "分支和标签"))
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_1();
        let grouped = self.combined_log(cx).is_some();
        let projects = Projects::roots(cx);
        let selected = !grouped && self.log.scope.is_none() && !self.log.filters.all_branches;
        list = list.child(
            reference_row("scope-head", 1, selected, cx)
                .aria_label(head)
                .child(label(head))
                .on_click(cx.listener(|this, _, w, cx| this.select_scope(None, false, w, cx)))
                .test_support(),
        );

        for (kind, group, path) in [
            (HistoryRefKind::Local, tr("Local", "本地分支"), "refs/heads"),
            (
                HistoryRefKind::Remote,
                tr("Remote", "远程分支"),
                "refs/remotes",
            ),
            (HistoryRefKind::Tag, tr("Tags", "标签"), "refs/tags"),
        ] {
            let grouped = projects.len() > 1;
            let mut trees = Vec::new();
            for (index, view) in projects.iter().enumerate() {
                let repo = if view.entity_id() == cx.entity_id() {
                    self
                } else {
                    view.read(cx)
                };
                let name = repo.root_label();
                let matches_root = grouped && name.to_lowercase().contains(&search);
                let mut root = Folder::default();
                for reference in repo.data.references.iter().filter(|r| r.kind == kind) {
                    if !matches_root
                        && !search.is_empty()
                        && !reference.name.to_lowercase().contains(&search)
                    {
                        continue;
                    }
                    root.count += 1;
                    let current = repo.current_branch(reference);
                    let mut folder = &mut root;
                    if let Some((parent, _)) = reference.name.rsplit_once('/') {
                        for part in parent.split('/') {
                            folder = folder.children.entry(part).or_default();
                            folder.contains_current |= current;
                        }
                    }
                    if current || repo.favorite(reference, cx) {
                        folder.pinned.push(reference);
                    } else {
                        folder.branches.push(reference);
                    }
                }
                if root.count == 0 && !(grouped && search.is_empty() && kind != HistoryRefKind::Tag)
                {
                    continue;
                }
                let source = BranchSource {
                    repo,
                    owner: view.downgrade(),
                    index: grouped.then_some(index),
                };
                if grouped {
                    trees.push(self.branch_folder(
                        &source,
                        root,
                        &name,
                        format!("{path}/{index}"),
                        1,
                        cx,
                    ));
                } else {
                    list = list.child(self.branch_folder(&source, root, group, path.into(), 0, cx));
                }
            }
            if !trees.is_empty() {
                let state = self
                    .filtered_folders
                    .as_ref()
                    .unwrap_or(&self.branch_folders);
                let expanded = state
                    .choices
                    .get(path)
                    .copied()
                    .or(state.expand_all)
                    .unwrap_or(true);
                list = list.child(
                    reference_row(
                        SharedString::from(format!("ref-folder-{path}")),
                        0,
                        false,
                        cx,
                    )
                    .aria_label(group)
                    .aria_expanded(expanded)
                    .child(
                        icon(if expanded {
                            Glyph::ChevronDown
                        } else {
                            Glyph::ChevronRight
                        })
                        .size(px(13.))
                        .text_color(p.muted),
                    )
                    .child(label(group).font_weight(FontWeight::SEMIBOLD))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.branch_folders_mut()
                            .choices
                            .insert(path.into(), !expanded);
                        cx.notify();
                    }))
                    .test_support(),
                );
                if expanded {
                    list = list.children(trees);
                }
            }
        }
        v_flex()
            .size_full()
            .bg(p.paper)
            .font_family(Region::Sidebar.font(cx))
            .text_size(px(13.))
            .child(
                h_flex()
                    .w_full()
                    .px(px(4.))
                    .h(px(36.))
                    .flex_shrink_0()
                    .child(
                        Input::new(&self.branch_filter)
                            .id("branch-search")
                            .aria_label(tr("Search branches and tags", "搜索分支和标签"))
                            .flex_1()
                            .min_w_0()
                            .small()
                            .min_h(px(30.))
                            .text_size(px(13.))
                            .rounded(px(4.))
                            .cleanable(true)
                            .prefix(icon(Glyph::Search).size(px(14.)).text_color(p.muted)),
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

    fn remove_worktree_form(&self, expected: WorktreeInfo, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let path = Path::new(&expected.path);
        let saved = cx.global::<Settings>().repositories.get(path);
        let (title, operation) = if let Some(saved) = saved {
            let workspace = serde_json::to_vec_pretty(&saved.project)
                .expect("project preferences are serializable");
            (
                tr(
                    "Remove Worktree, Files and Local Settings?",
                    "移除工作树、文件和本地项目设置？",
                ),
                Op::RemoveWorktreeWithSettings {
                    expected: expected.clone(),
                    workspace,
                },
            )
        } else {
            (
                tr("Remove Worktree and Files?", "移除工作树及其文件？"),
                Op::RemoveWorktree {
                    expected: expected.clone(),
                },
            )
        };
        self.op_form(
            Form::new(title, tr("Remove", "移除"))
                .danger()
                .note(expected.path),
            "git worktree remove",
            w,
            cx,
            move |_| operation.clone(),
        );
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
                                            this.remove_worktree_form(remove.clone(), w, cx);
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
        let commit_panel = matches!(self.panel, Panel::Changes | Panel::Stashes | Panel::Shelves);
        let mut header = h_flex()
            .w_full()
            .h(px(40.))
            .flex_shrink_0()
            .pl(px(8.))
            .pr(px(10.))
            .gap(px(2.))
            .text_size(px(13.))
            .border_b_1()
            .border_color(p.line);
        if commit_panel {
            let count = self.data.info.stashes.len();
            for (panel, id, title) in [
                (Panel::Changes, "commit-page", tr("Commit", "提交")),
                (Panel::Stashes, "stash-page", tr("Stash", "贮藏")),
                (Panel::Shelves, "shelf-page", tr("Shelf", "搁置")),
            ] {
                let active = self.panel == panel;
                if panel == Panel::Shelves && !active {
                    continue;
                }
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
                        .px(px(8.))
                        .h(px(28.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(transparent_black())
                        .when_else(
                            active,
                            |el| el.bg(p.accent_light).border_color(p.accent.opacity(0.35)),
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
            header = header.child(div().flex_1());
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
            Panel::Changes => self.changes_view(cx),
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
            Panel::Submodules => {
                header = header
                    .child(
                        tool(
                            "add-module",
                            Glyph::Plus,
                            tr("Add Submodule…", "添加子模块…"),
                        )
                        .disabled(self.busy.is_some())
                        .on_click(cx.listener(|this, _, w, cx| this.add_module(w, cx))),
                    )
                    .child(
                        tool("refresh-modules", Glyph::RefreshCw, tr("Refresh", "刷新"))
                            .on_click(cx.listener(|this, _, w, cx| this.refresh(true, w, cx))),
                    );
                list.when(self.modules.is_empty(), |el| {
                    el.child(key_label(tr("No submodules", "没有子模块"), cx).p_2())
                })
                .child(self.nested_view(cx))
                .into_any_element()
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
        if commit_panel {
            let focus = self.focus.clone();
            let shelf = self.panel == Panel::Shelves;
            header = header.child(
                tool(
                    "sidebar-options",
                    Glyph::EllipsisVertical,
                    tr("More Actions", "更多操作"),
                )
                .size(px(24.))
                .dropdown_menu(move |menu, _, _| {
                    menu.action_context(focus.clone())
                        .item(
                            named_menu_item("open-shelf", tr("Shelf", "搁置"))
                                .checked(shelf)
                                .action(Box::new(ShowShelves)),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(tr("Submodules", "子模块"))
                                .action(Box::new(crate::shortcuts::ShowSubmodules)),
                        )
                        .item(
                            PopupMenuItem::new(tr("Stash Changes…", "贮藏更改…"))
                                .action(Box::new(NewStash)),
                        )
                        .item(
                            PopupMenuItem::new(tr("Shelve Changes…", "搁置更改…"))
                                .action(Box::new(NewShelf)),
                        )
                }),
            );
        }
        header = header.child(
            tool("hide-sidebar", Glyph::Minus, tr("Hide Panel", "隐藏面板"))
                .size(px(24.))
                .on_click(cx.listener(|this, _, w, cx| {
                    this.hide_tool(super::Tool::Commit, w, cx);
                })),
        );
        v_flex()
            .size_full()
            .rounded(px(9.))
            .font_family(Region::Sidebar.font(cx))
            .child(header)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .into_any_element()
    }
}
