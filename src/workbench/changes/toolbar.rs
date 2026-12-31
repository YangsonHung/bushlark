use std::sync::Arc;

use bushlark_core::{ChangeAction, ChangedFile};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt, h_flex,
    menu::{DropdownMenu, PopupMenu},
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::groups::{Layer, Tree, has_index, has_worktree};
use super::tree::Scope;
use crate::settings::{Preferences, Settings, language, prefs, save_settings};
use crate::ui::{form::Form, menu_item, theme::palette, tool};
use crate::workbench::{Panel, Workbench};

fn restorable(f: &ChangedFile) -> bool {
    !f.unmerged && matches!(f.worktree_status, 'M' | 'D' | 'T')
}

impl Workbench {
    fn file_ids(&self, indices: &[usize], eligible: fn(&ChangedFile) -> bool) -> Vec<String> {
        indices
            .iter()
            .map(|&i| &self.data.status.files[i])
            .filter(|f| eligible(f))
            .map(|f| f.id.clone())
            .collect()
    }

    fn update_ids(
        &mut self,
        ids: Vec<String>,
        action: ChangeAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        let label = if action == ChangeAction::Stage {
            "git add"
        } else {
            "git reset --"
        };
        self.write(label, w, cx, move |s| s.update_files(action, &ids));
    }

    pub(super) fn update_indices(
        &mut self,
        indices: &[usize],
        action: ChangeAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let test = if action == ChangeAction::Stage {
            has_worktree
        } else {
            has_index
        };
        self.update_ids(self.file_ids(indices, test), action, w, cx);
    }

    pub(in crate::workbench) fn stage_selection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let rows = self.change_rows(cx);
        let targets = self.change_tree.targets(&rows, None, Scope::Worktree);
        self.update_indices(&targets, ChangeAction::Stage, w, cx);
    }

    pub(in crate::workbench) fn rollback_selection(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.change_rows(cx);
        let targets = self.change_tree.targets(&rows, None, Scope::Worktree);
        self.rollback_files(self.file_ids(&targets, restorable), w, cx);
    }

    pub(super) fn rollback_files(&self, ids: Vec<String>, w: &mut Window, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        self.query(
            w,
            cx,
            move |session| session.preview_discard(&ids),
            |this, preview, w, cx| {
                if !this.active || w.has_active_dialog(cx) {
                    return;
                }
                let tr = language(cx);
                let owner = cx.weak_entity();
                let note = preview.paths.join("\n");
                let preview = Arc::new(preview);
                Form::new(
                    tr("Discard unstaged changes?", "还原未暂存的更改？"),
                    tr("Discard", "还原"),
                )
                .note(note)
                .danger()
                .open(w, cx, move |_, w, cx| {
                    let preview = preview.clone();
                    let _ = owner.update(cx, |this, cx| {
                        this.write("git apply --reverse", w, cx, move |session| {
                            session.discard_files(&preview)
                        })
                    });
                    true
                });
            },
        );
    }

    pub(super) fn selection_menu(
        &self,
        mut menu: PopupMenu,
        tree: &Tree,
        index: usize,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let tr = language(cx);
        let row = &tree.rows[index];
        let group = &tree.groups[row.group];
        if row.depth == 0 && group.layer == Layer::Checked {
            menu = self
                .list_menu(menu, group.list.clone(), owner, cx)
                .separator();
        }
        let targets = self.change_tree.targets(tree, Some(index), Scope::Worktree);
        let indexed = self.change_tree.targets(tree, Some(index), Scope::Index);
        let stage = self.file_ids(&targets, has_worktree);
        let unstage = self.file_ids(&indexed, has_index);
        let restore = self.file_ids(&targets, restorable);
        let shelf = self.file_ids(&targets, |f| !f.unmerged && f.worktree_status == 'M');
        if !stage.is_empty() {
            menu = menu.item(menu_item(
                owner,
                tr("Stage", "暂存"),
                move |this, w, cx| this.update_ids(stage.clone(), ChangeAction::Stage, w, cx),
            ));
        }
        if !unstage.is_empty() {
            menu = menu.item(menu_item(
                owner,
                tr("Unstage", "取消暂存"),
                move |this, w, cx| this.update_ids(unstage.clone(), ChangeAction::Unstage, w, cx),
            ));
        }
        if !shelf.is_empty() {
            menu = menu.item(menu_item(
                owner,
                tr("Shelve Changes…", "搁置更改…"),
                move |this, w, cx| this.shelve(shelf.clone(), w, cx),
            ));
        }
        if !restore.is_empty() {
            menu = menu.item(
                menu_item(
                    owner,
                    tr("Rollback Unstaged Changes…", "还原未暂存改动…"),
                    move |this, w, cx| this.rollback_files(restore.clone(), w, cx),
                )
                .danger(),
            );
        }
        if row.depth == 0 && group.layer == Layer::Checked {
            return menu;
        }
        let files = self
            .change_tree
            .targets(tree, Some(index), Scope::Commit)
            .into_iter()
            .map(|i| self.data.status.files[i].clone())
            .collect();
        self.move_menu(menu, files, owner, cx)
    }

    fn view_options(&self, mut menu: PopupMenu, owner: &WeakEntity<Self>, cx: &App) -> PopupMenu {
        let tr = language(cx);
        let p = prefs(cx);
        let staging = self.checked.read(cx).uses_index(cx);
        let option = |title: &'static str, checked: bool, change: fn(&mut Preferences, bool)| {
            menu_item(owner, title, move |this, w, cx| {
                cx.global_mut::<Settings>()
                    .update_preferences(|p| change(p, !checked));
                save_settings(w, cx);
                this.change_tree.clear_selection();
                this.selected_file = None;
                cx.refresh_windows();
            })
            .checked(checked)
        };
        menu = menu.label(tr("Group By", "分组依据")).item(option(
            tr("Directory", "目录"),
            !p.flat_changes,
            |p, on| p.flat_changes = !on,
        ));
        if !staging {
            menu = menu.item(option(
                tr("Staging State", "暂存状态"),
                p.group_by_stage,
                |p, on| p.group_by_stage = on,
            ));
            if !p.group_by_stage {
                menu = menu.item(option(
                    tr("Show Unversioned Files Separately", "单独显示未跟踪文件"),
                    !p.mix_untracked,
                    |p, on| p.mix_untracked = !on,
                ));
            }
        }
        menu = menu
            .separator()
            .item(
                option(
                    tr("Use the staging area", "使用暂存区提交"),
                    staging,
                    |p, on| p.staging = on,
                )
                .disabled(self.data.operation.is_some()),
            )
            .item(
                menu_item(owner, tr("Preview Diff", "预览差异"), |this, w, cx| {
                    this.toggle_preview(w, cx)
                })
                .checked(p.preview_diff),
            )
            .item(
                menu_item(
                    owner,
                    tr("Filter Files…", "筛选文件…"),
                    |this, w, cx| this.toggle_filter(w, cx),
                )
                .checked(self.show_filter),
            )
            .item(menu_item(
                owner,
                tr("Show All Changes", "显示所有变更"),
                |this, w, cx| this.combined(w, cx),
            ))
            .separator();
        if !staging {
            menu = menu.item(menu_item(
                owner,
                tr("New Changelist…", "新建更改列表…"),
                |this, w, cx| this.list_form(None, vec![], w, cx),
            ));
            let busy = self.busy.is_some() || self.data.status.files.iter().any(|f| f.unmerged);
            for (title, action, has_files) in [
                (
                    tr("Stage All", "全部暂存"),
                    ChangeAction::Stage,
                    self.matching_changes(cx).any(has_worktree),
                ),
                (
                    tr("Unstage All", "全部取消暂存"),
                    ChangeAction::Unstage,
                    self.matching_changes(cx).any(has_index),
                ),
            ] {
                menu = menu.item(
                    menu_item(owner, title, move |this, w, cx| {
                        this.update_every_file(action, w, cx)
                    })
                    .disabled(busy || !has_files),
                );
            }
        }
        menu.item(menu_item(
            owner,
            tr("Stash Changes…", "贮藏更改…"),
            |this, w, cx| this.stash_form(vec![], w, cx),
        ))
        .item(menu_item(owner, tr("Shelf", "搁置"), |this, w, cx| {
            this.open_panel(Panel::Shelves, w, cx)
        }))
    }

    pub(in crate::workbench) fn toggle_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_filter = !self.show_filter;
        if self.show_filter {
            self.file_filter.focus_handle(cx).focus(w, cx);
        } else {
            self.file_filter
                .update(cx, |input, cx| input.set_value("", w, cx));
            self.filter_changed(cx);
            self.changes_focus.focus(w, cx);
        }
        cx.notify();
    }

    pub(in crate::workbench) fn matching_changes(
        &self,
        cx: &App,
    ) -> impl Iterator<Item = &ChangedFile> {
        let filter = if self.panel == Panel::Changes {
            self.file_filter.read(cx).value().to_lowercase()
        } else {
            String::new()
        };
        self.data
            .status
            .files
            .iter()
            .filter(move |file| filter.is_empty() || file.path.to_lowercase().contains(&filter))
    }

    fn update_every_file(&mut self, action: ChangeAction, w: &mut Window, cx: &mut Context<Self>) {
        if !self.file_filter.read(cx).value().is_empty() {
            let eligible = if action == ChangeAction::Stage {
                has_worktree
            } else {
                has_index
            };
            let ids = self
                .matching_changes(cx)
                .filter(|file| eligible(file))
                .map(|file| file.id.clone())
                .collect();
            self.update_ids(ids, action, w, cx);
            return;
        }
        let label = if action == ChangeAction::Stage {
            "git add -A"
        } else {
            "git reset --"
        };
        self.write(label, w, cx, move |s| s.update_all(action));
    }

    fn toggle_preview(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let enabled = !prefs(cx).preview_diff;
        cx.global_mut::<Settings>()
            .update_preferences(|p| p.preview_diff = enabled);
        save_settings(w, cx);
        if enabled {
            if self.selected_file.is_some() {
                self.changes_focus.focus(w, cx);
                self.load_change(true, w, cx);
            }
        } else if let Some(index) = self.preview_tab() {
            self.remove_tab(index, w, cx);
        }
        cx.refresh_windows();
    }

    pub(super) fn changes_toolbar(&self, tree: &Tree, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let files = &self.data.status.files;
        let selected = self.change_tree.targets(tree, None, Scope::Worktree);
        let has_selection = self.change_tree.selected(tree);
        let show_file = self
            .selected_file
            .as_ref()
            .is_some_and(|id| files.iter().any(|file| file.id == *id));
        let rollback = self.file_ids(&selected, restorable);
        let shelf = self.file_ids(&selected, |f| !f.unmerged && f.worktree_status == 'M');
        let can_restore = if has_selection {
            !rollback.is_empty()
        } else {
            self.matching_changes(cx).any(restorable)
        };
        let can_shelve = if has_selection {
            !shelf.is_empty()
        } else {
            self.matching_changes(cx)
                .any(|f| !f.unmerged && f.worktree_status == 'M')
        };
        let staging = self.checked.read(cx).uses_index(cx);
        let blocked = self.busy.is_some() || files.iter().any(|f| f.unmerged);
        let owner = cx.weak_entity();
        let path = self
            .selected_path(cx)
            .map(|(path, _)| path)
            .filter(|path| files.iter().any(|f| f.path == *path));
        let p = palette(cx);
        let action = |id: &'static str, glyph, hint: &'static str| {
            tool(id, glyph, hint)
                .with_size(px(21.))
                .size(px(if staging { 21. } else { 25. }))
                .rounded(px(4.))
                .accessibility_label(hint)
        };
        h_flex()
            .id("change-tools")
            .w_full()
            .h(px(36.))
            .px(px(7.))
            .flex_shrink_0()
            .text_color(p.muted)
            .overflow_x_scroll()
            .child(
                action("refresh-changes", Glyph::RefreshCw, tr("Refresh", "刷新"))
                    .on_click(cx.listener(|this, _, w, cx| this.refresh(true, w, cx))),
            )
            .when(staging, |bar| {
                bar.child(
                    action("stage-all", Glyph::Plus, tr("Stage All", "全部暂存"))
                        .disabled(blocked || !self.matching_changes(cx).any(has_worktree))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.update_every_file(ChangeAction::Stage, w, cx)
                        })),
                )
                .child(
                    action(
                        "unstage-all",
                        Glyph::Minus,
                        tr("Unstage All", "全部取消暂存"),
                    )
                    .disabled(blocked || !self.matching_changes(cx).any(has_index))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.update_every_file(ChangeAction::Unstage, w, cx)
                    })),
                )
            })
            .child(
                action(
                    "rollback-changes",
                    Glyph::Undo2,
                    tr("Rollback Unstaged Changes…", "还原未暂存改动…"),
                )
                .disabled(self.busy.is_some() || !can_restore)
                .on_click(cx.listener(move |this, _, w, cx| {
                    if has_selection {
                        this.rollback_files(rollback.clone(), w, cx);
                    } else {
                        this.pick_local_files(
                            tr("Rollback Unstaged Changes", "还原未暂存改动"),
                            restorable,
                            Self::rollback_files,
                            w,
                            cx,
                        );
                    }
                })),
            )
            .child(
                action(
                    "show-change-diff",
                    Glyph::ArrowLeftRight,
                    if show_file {
                        tr("Show Diff", "显示差异")
                    } else {
                        tr("Show All Changes", "显示所有变更")
                    },
                )
                .when(show_file, |button| {
                    button.tooltip(crate::shortcuts::hint(
                        tr("Show Diff", "显示差异"),
                        &crate::shortcuts::OpenDiff,
                        cx,
                    ))
                })
                .disabled(files.is_empty())
                .on_click(cx.listener(move |this, _, w, cx| {
                    if show_file {
                        this.load_change(false, w, cx);
                    } else {
                        this.combined(w, cx);
                    }
                })),
            )
            .child(
                action(
                    "shelve-changes",
                    Glyph::ArrowDownToLine,
                    tr("Shelve Changes…", "搁置更改…"),
                )
                .disabled(self.busy.is_some() || !can_shelve)
                .on_click(cx.listener(move |this, _, w, cx| {
                    if !has_selection {
                        this.shelve_selected(w, cx)
                    } else {
                        this.shelve(shelf.clone(), w, cx)
                    }
                })),
            )
            .child(
                action("view-options", Glyph::Eye, tr("View Options", "视图选项")).dropdown_menu(
                    move |menu, _, cx| {
                        owner
                            .read_with(cx, |this, cx| this.view_options(menu, &owner, cx))
                            .unwrap()
                    },
                ),
            )
            .child(
                div()
                    .mx(px(3.))
                    .w(px(1.))
                    .h(px(20.))
                    .flex_shrink_0()
                    .bg(p.line),
            )
            .child(
                action(
                    "locate-change",
                    Glyph::Crosshair,
                    tr("Select Opened File", "定位当前文件"),
                )
                .disabled(path.is_none())
                .on_click(cx.listener(move |this, _, w, cx| {
                    if let Some(path) = path.as_ref() {
                        this.reveal_change(path, w, cx)
                    }
                })),
            )
            .child(
                action(
                    "expand-changes",
                    Glyph::ChevronsUpDown,
                    tr("Expand All", "全部展开"),
                )
                .on_click(cx.listener(|this, _, _, cx| this.expand_changes(true, cx))),
            )
            .child(
                action(
                    "collapse-changes",
                    Glyph::ChevronsDownUp,
                    tr("Collapse All", "全部折叠"),
                )
                .on_click(cx.listener(|this, _, _, cx| this.expand_changes(false, cx))),
            )
            .into_any_element()
    }
}
