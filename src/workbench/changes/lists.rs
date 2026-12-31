use std::rc::Rc;

use bushlark_core::{ChangeAction, ChangedFile};
use gpui_kit::component::{WindowExt, menu::PopupMenu, notification::Notification};
use gpui_kit::*;

use super::tree::Scope;
use crate::settings::{Locale, Settings, language, save_settings};
use crate::ui::{form::Form, menu_item};
use crate::workbench::Workbench;

impl Workbench {
    pub(super) fn move_changes(
        &mut self,
        files: Vec<ChangedFile>,
        list: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repo = &cx.global::<Settings>().repositories[self.session.root()];
        if !self.can_move_changes(cx)
            || files.is_empty()
            || list
                .as_ref()
                .is_some_and(|name| !repo.lists.contains_key(name))
        {
            return;
        }
        let add = files
            .iter()
            .filter(|file| file.worktree_status == '?')
            .map(|file| file.id.clone())
            .collect::<Vec<_>>();
        let paths = files.into_iter().map(|file| file.path).collect::<Vec<_>>();
        if add.is_empty() {
            self.assign_list(paths, list.as_deref(), w, cx);
            return;
        }

        // A new file becomes tracked only after Git has accepted it. Never
        // re-stage tracked members, which may have partial index changes.
        self.write_then(
            "git add",
            w,
            cx,
            move |repo| repo.update_files(ChangeAction::Stage, &add),
            move |this, (), w, cx| {
                this.assign_list(paths, list.as_deref(), w, cx);
            },
        );
    }

    fn assign_list(
        &mut self,
        paths: Vec<String>,
        list: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repo = cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap();
        if list.is_some_and(|name| !repo.lists.contains_key(name)) {
            return;
        }
        let mut changed = false;
        for path in paths {
            if repo.list_for(&path) == list {
                continue;
            }
            changed = true;
            for entries in repo.lists.values_mut() {
                entries.remove(&path);
            }
            repo.default_files.remove(&path);
            if let Some(name) = list {
                repo.lists.get_mut(name).unwrap().insert(path);
            } else if repo.active_list.is_some() {
                repo.default_files.insert(path);
            }
        }
        if changed {
            save_settings(w, cx);
            cx.notify();
        }
    }

    pub(super) fn list_form(
        &self,
        old: Option<String>,
        files: Vec<ChangedFile>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let title = if old.is_some() {
            tr("Rename Changelist", "重命名更改列表")
        } else {
            tr("New Changelist", "新建更改列表")
        };
        let mut form = Form::new(title, tr("Save", "保存"))
            .field(tr("Name", "名称"), old.clone().unwrap_or_default());
        if old.is_none() {
            form = form.check(tr("Set active", "设为活动列表"), false);
        }
        form.open(w, cx, move |values, w, cx| {
            let name = &values.fields[0];
            if name.is_empty() {
                return false;
            }
            if old.as_ref() == Some(name) {
                return true;
            }
            owner
                .update(cx, |this, cx| {
                    let repo = cx
                        .global_mut::<Settings>()
                        .repositories
                        .get_mut(this.session.root())
                        .unwrap();
                    if Locale::ALL
                        .iter()
                        .any(|(locale, _)| locale.translator()("Changes", "更改") == name)
                        || repo.lists.contains_key(name)
                    {
                        w.push_notification(
                            Notification::error(tr("Name already in use", "名称已被使用")),
                            cx,
                        );
                        return false;
                    }
                    let entries = old
                        .as_ref()
                        .and_then(|key| repo.lists.remove(key))
                        .unwrap_or_default();
                    repo.lists.insert(name.clone(), entries);
                    if old.is_some() && repo.active_list == old {
                        repo.active_list = Some(name.clone());
                    }
                    if !files.is_empty() {
                        this.move_changes(files.clone(), Some(name.clone()), w, cx);
                    }
                    if values.checks.first() == Some(&true) {
                        this.activate_list(Some(name.clone()), w, cx);
                    } else {
                        save_settings(w, cx);
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false)
        });
    }

    fn activate_list(&mut self, name: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        let repo = cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap();
        repo.active_list = name;
        repo.default_files.clear();
        if repo.active_list.is_some() {
            repo.default_files = self
                .data
                .status
                .files
                .iter()
                .filter(|file| file.worktree_status != '?' && repo.list_for(&file.path).is_none())
                .map(|file| file.path.clone())
                .collect();
        }
        save_settings(w, cx);
        cx.notify();
    }

    fn check_list(&self, name: Option<&str>, cx: &mut Context<Self>) {
        self.checked.update(cx, |selection, cx| {
            let repo = &cx.global::<Settings>().repositories[self.session.root()];
            selection.select_list(&self.data.status.files, repo, name);
            cx.notify();
        });
    }

    pub(super) fn list_menu(
        &self,
        menu: PopupMenu,
        name: Option<String>,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let tr = language(cx);
        let repo = &cx.global::<Settings>().repositories[self.session.root()];
        let selected = name.clone();
        let active = name.clone();
        let menu = menu
            .item(menu_item(
                owner,
                tr("Commit Changelist…", "提交此列表…"),
                move |this, w, cx| {
                    this.check_list(selected.as_deref(), cx);
                    this.focus_message(w, cx);
                },
            ))
            .item(
                menu_item(
                    owner,
                    tr("Set Active", "设为活动列表"),
                    move |this, w, cx| this.activate_list(active.clone(), w, cx),
                )
                .disabled(name == repo.active_list),
            );
        let Some(name) = name else { return menu };
        let rename = name.clone();
        menu.separator()
            .item(menu_item(
                owner,
                tr("Rename…", "重命名…"),
                move |this, w, cx| this.list_form(Some(rename.clone()), vec![], w, cx),
            ))
            .item(menu_item(
                owner,
                tr("Remove List", "移除列表"),
                move |this, w, cx| {
                    let repo = cx
                        .global_mut::<Settings>()
                        .repositories
                        .get_mut(this.session.root())
                        .unwrap();
                    let paths = repo.lists.remove(&name).unwrap_or_default();
                    if repo.active_list.as_ref() == Some(&name) {
                        this.activate_list(None, w, cx);
                    } else {
                        if repo.active_list.is_some() {
                            repo.default_files.extend(paths);
                        }
                        save_settings(w, cx);
                        cx.notify();
                    }
                },
            ))
    }

    pub(super) fn move_menu(
        &self,
        mut menu: PopupMenu,
        files: Vec<ChangedFile>,
        owner: &WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        if files.is_empty() || !self.can_move_changes(cx) {
            return menu;
        }
        let tr = language(cx);
        let repo = &cx.global::<Settings>().repositories[self.session.root()];
        let files: Rc<[ChangedFile]> = files.into();
        let new_list = files.clone();
        menu = menu.separator().item(menu_item(
            owner,
            tr("New Changelist…", "新建更改列表…"),
            move |this, w, cx| this.list_form(None, new_list.to_vec(), w, cx),
        ));
        for target in std::iter::once(None).chain(repo.lists.keys().cloned().map(Some)) {
            if files.iter().all(|file| {
                file.worktree_status != '?' && repo.list_for(&file.path) == target.as_deref()
            }) {
                continue;
            }
            let files = files.clone();
            let caption = format!(
                "{} {}",
                tr("Move to", "移至"),
                target.as_deref().unwrap_or(tr("Changes", "更改"))
            );
            menu = menu.item(menu_item(owner, caption, move |this, w, cx| {
                this.move_changes(files.to_vec(), target.clone(), w, cx);
            }));
        }
        menu
    }

    pub(in crate::workbench) fn move_to_list(&self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_move_changes(cx) {
            return;
        }
        let tree = self.change_rows(cx);
        let files = self
            .change_tree
            .targets(&tree, None, Scope::Commit)
            .into_iter()
            .map(|i| self.data.status.files[i].clone())
            .collect::<Vec<_>>();
        let Some(first) = files.first() else { return };
        let tr = language(cx);
        let owner = cx.weak_entity();
        let repo = &cx.global::<Settings>().repositories[self.session.root()];
        if repo.lists.is_empty() && files.iter().all(|file| file.worktree_status != '?') {
            self.list_form(None, files, w, cx);
            return;
        }
        let mut names = vec![tr("Changes", "更改").to_owned()];
        names.extend(repo.lists.keys().cloned());
        let current = repo
            .list_for(&first.path)
            .and_then(|name| names.iter().position(|v| v == name))
            .unwrap_or(0);
        let note = if files.len() == 1 {
            first.path.clone()
        } else {
            super::file_count(files.len(), cx)
        };
        Form::new(tr("Move to Changelist", "移至更改列表"), tr("Move", "移动"))
            .note(note)
            .choice(tr("Changelist", "更改列表"), names.clone(), current)
            .open(w, cx, move |values, w, cx| {
                let index = values.choices[0];
                let target = (index > 0).then(|| names[index].clone());
                let _ = owner.update(cx, |this, cx| {
                    this.move_changes(files.clone(), target, w, cx)
                });
                true
            });
    }
}
