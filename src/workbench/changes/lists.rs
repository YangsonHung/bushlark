use gpui_kit::component::{WindowExt, menu::PopupMenu, notification::Notification};
use gpui_kit::*;

use crate::settings::{Settings, language, save_settings};
use crate::ui::{form::Form, menu_item};
use crate::workbench::Workbench;

impl Workbench {
    pub(super) fn move_file(
        &mut self,
        path: &str,
        list: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repo = cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap();
        if repo.list_for(path) == list || list.is_some_and(|name| !repo.lists.contains_key(name)) {
            return;
        }
        for paths in repo.lists.values_mut() {
            paths.remove(path);
        }
        repo.default_files.remove(path);
        if let Some(name) = list {
            repo.lists.get_mut(name).unwrap().insert(path.to_owned());
        } else if repo.active_list.is_some() {
            repo.default_files.insert(path.to_owned());
        }
        let active = list == repo.active_list.as_deref();
        self.checked.update(cx, |selection, cx| {
            for file in self
                .data
                .status
                .files
                .iter()
                .filter(|file| file.path == path)
            {
                if !file.unmerged
                    && file.worktree_status != '?'
                    && selection.includes(&file.id) != active
                {
                    selection.set(&file.id, active);
                }
            }
            cx.notify();
        });
        save_settings(w, cx);
        cx.notify();
    }

    pub(super) fn list_form(
        &self,
        old: Option<String>,
        path: Option<String>,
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
                    if matches!(name.as_str(), "Changes" | "更改") || repo.lists.contains_key(name)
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
                    if let Some(path) = &path {
                        this.move_file(path, Some(name), w, cx);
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
        repo.active_list = name.clone();
        repo.default_files.clear();
        if name.is_some() {
            repo.default_files = self
                .data
                .status
                .files
                .iter()
                .filter(|file| file.worktree_status != '?' && repo.list_for(&file.path).is_none())
                .map(|file| file.path.clone())
                .collect();
        }
        self.check_list(name.as_deref(), true, cx);
        save_settings(w, cx);
        cx.notify();
    }

    fn check_list(&self, name: Option<&str>, follow_new_files: bool, cx: &mut Context<Self>) {
        self.checked.update(cx, |selection, cx| {
            let repo = &cx.global::<Settings>().repositories[self.session.root()];
            selection.select_list(&self.data.status.files, repo, name, follow_new_files);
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
                    this.check_list(selected.as_deref(), false, cx);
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
                move |this, w, cx| this.list_form(Some(rename.clone()), None, w, cx),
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

    pub(in crate::workbench) fn move_to_list(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.checked.read(cx).uses_index(cx) {
            return;
        }
        let Some(file) = self.data.status.files.iter().find(|file| {
            Some(&file.id) == self.selected_file.as_ref()
                && !file.unmerged
                && file.worktree_status != '?'
        }) else {
            return;
        };
        let tr = language(cx);
        let path = file.path.clone();
        let owner = cx.weak_entity();
        let repo = &cx.global::<Settings>().repositories[self.session.root()];
        if repo.lists.is_empty() {
            self.list_form(None, Some(path), w, cx);
            return;
        }
        let mut names = vec![tr("Changes", "更改").to_owned()];
        names.extend(repo.lists.keys().cloned());
        let current = repo
            .list_for(&path)
            .and_then(|name| names.iter().position(|v| v == name))
            .unwrap_or(0);
        Form::new(tr("Move to Changelist", "移至更改列表"), tr("Move", "移动"))
            .note(path.clone())
            .choice(tr("Changelist", "更改列表"), names.clone(), current)
            .open(w, cx, move |values, w, cx| {
                let index = values.choices[0];
                let target = (index > 0).then_some(names[index].as_str());
                let _ = owner.update(cx, |this, cx| this.move_file(&path, target, w, cx));
                true
            });
    }
}
