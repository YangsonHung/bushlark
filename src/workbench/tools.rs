use std::sync::Arc;

use bushlark_core::{
    ChangedFile, RepositoryOperation as Op, StoredSource, SubmoduleInfo, WorktreeSession,
};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt, button::Button, h_flex, menu::DropdownMenu,
    notification::Notification, v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    Panel, Workbench, WorkbenchEvent,
    diff::{Content, Origin},
};
use crate::settings::language;
use crate::ui::{
    form::Form, icon, key_label, label, menu_item, short_oid, theme::palette, timestamp, tool,
};

impl Workbench {
    pub(super) fn choose_stored_files(
        &self,
        source: StoredSource,
        initial: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let revision = matches!(source, StoredSource::Commit { .. });
        let title = match &source {
            StoredSource::Stash(stash) => format!("stash@{{{}}}", stash.index),
            StoredSource::Shelf(entry) => entry.title.clone(),
            StoredSource::Commit { oid, reverse } => {
                let action = if *reverse {
                    tr("Reverse Changes", "反向应用更改")
                } else {
                    tr("Apply Changes", "应用更改")
                };
                format!("{action}  {}", short_oid(oid))
            }
        };
        self.query(
            w,
            cx,
            move |s| s.stored_changes(source),
            move |this, data, w, cx| {
                if !this.active {
                    return;
                }
                let tr = language(cx);
                let owner = cx.weak_entity();
                let mut form = Form::new(title.clone(), tr("Continue", "继续")).choice(
                    tr("Action", "操作"),
                    [
                        tr("Show Diff", "显示差异"),
                        if revision {
                            tr("Apply to Working Tree", "应用到工作区")
                        } else {
                            tr("Apply and Keep Record", "应用并保留记录")
                        },
                        tr("Apply to Index Only", "仅应用到暂存区"),
                    ],
                    usize::from(revision),
                );
                for path in data.paths() {
                    form = form.check(path.to_owned(), initial.as_deref() == Some(path));
                }
                let data = Arc::new(data);
                form.open(w, cx, move |v, w, cx| {
                    if !v.checks.iter().any(|on| *on) {
                        w.push_notification(
                            Notification::warning(tr("Select files first.", "请先选择文件。")),
                            cx,
                        );
                        return false;
                    }
                    let data = data.clone();
                    let _ = owner.update(cx, |this, cx| {
                        if v.choices[0] == 0 {
                            let title = title.clone();
                            this.query(
                                w,
                                cx,
                                move |_| data.selected_patch(&v.checks),
                                move |this, patch, w, cx| {
                                    this.open_diff(
                                        Content::patch(title, patch, Origin::ReadOnly),
                                        w,
                                        cx,
                                    );
                                },
                            );
                        } else {
                            let staged = v.choices[0] == 2;
                            this.write(
                                if staged {
                                    "git apply --cached"
                                } else {
                                    "git apply"
                                },
                                w,
                                cx,
                                move |s| s.apply_stored_changes(&data, &v.checks, staged),
                            );
                        }
                    });
                    true
                });
            },
        );
    }

    pub(super) fn update_panel(&self, w: &mut Window, cx: &mut Context<Self>) {
        match self.panel {
            Panel::Shelves => self.query(
                w,
                cx,
                WorktreeSession::list_shelves,
                |this, entries, _, _| this.shelves = entries,
            ),
            Panel::Remotes => {
                self.query(w, cx, WorktreeSession::is_shallow, |this, shallow, _, _| {
                    this.shallow = shallow
                })
            }
            _ => {}
        }
    }

    pub(super) fn shelve_selected(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        self.pick_local_files(
            tr("Shelve Changes", "搁置更改"),
            |f| !f.unmerged && f.worktree_status == 'M',
            Self::shelve,
            w,
            cx,
        );
    }

    pub(super) fn pick_local_files(
        &self,
        title: &'static str,
        eligible: fn(&ChangedFile) -> bool,
        accept: fn(&Self, Vec<String>, &mut Window, &mut Context<Self>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let candidates = self
            .matching_changes(cx)
            .filter(|file| eligible(file))
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            w.push_notification(
                Notification::new().message(tr(
                    "No tracked files have unstaged edits.",
                    "没有已跟踪文件的未暂存修改。",
                )),
                cx,
            );
            return;
        }
        let owner = cx.weak_entity();
        let mut form = Form::new(title, tr("Preview", "预览"));
        let mut ids = vec![];
        for file in candidates {
            form = form.check(file.path.clone(), self.checked.read(cx).includes(&file.id));
            ids.push(file.id.clone());
        }
        form.open(w, cx, move |values, w, cx| {
            let picked = ids
                .iter()
                .zip(values.checks)
                .filter(|(_, on)| *on)
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            if picked.is_empty() {
                return false;
            }
            let _ = owner.update(cx, |this, cx| accept(this, picked, w, cx));
            true
        });
    }

    pub(super) fn shelve(&self, ids: Vec<String>, w: &mut Window, cx: &mut Context<Self>) {
        self.query(
            w,
            cx,
            move |s| s.preview_shelf(&ids),
            |this, preview, w, cx| {
                if !this.active {
                    return;
                }
                let tr = language(cx);
                let owner = cx.weak_entity();
                let caption = tr("Shelve unstaged edits?", "搁置并撤回这些未暂存改动？");
                let name = preview.paths.first().cloned().unwrap_or_default();
                let note = preview.paths.join("\n");
                let preview = Arc::new(preview);
                Form::new(caption, tr("Shelve", "搁置"))
                    .note(note)
                    .field(tr("Name", "名称"), name)
                    .open(w, cx, move |values, w, cx| {
                        let preview = preview.clone();
                        let title = values.fields[0].clone();
                        if title.is_empty() {
                            return false;
                        }
                        let _ = owner.update(cx, |this, cx| {
                            this.write_then(
                                "Shelve",
                                w,
                                cx,
                                move |s| s.shelve(&preview, &title),
                                |this, (), w, cx| this.open_panel(Panel::Shelves, w, cx),
                            )
                        });
                        true
                    });
            },
        );
    }

    pub(super) fn shelf_view(&self, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        v_flex()
            .id("shelf-list")
            .size_full()
            .overflow_y_scroll()
            .p_1()
            .when(self.shelves.is_empty(), |el| {
                el.child(key_label(tr("No shelved changes", "没有搁置的更改"), cx).p_3())
            })
            .children(self.shelves.iter().enumerate().map(|(i, entry)| {
                let owner = cx.weak_entity();
                let item = entry.clone();
                let view = item.clone();
                v_flex()
                    .id(("shelf", i))
                    .w_full()
                    .gap_1()
                    .p_2()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|el| el.bg(p.hover))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(icon(Glyph::Layers))
                            .child(label(entry.title.clone()).flex_1())
                            .child(
                                tool(
                                    ("shelf-menu", i),
                                    Glyph::Ellipsis,
                                    tr("Shelf actions", "搁置操作"),
                                )
                                .dropdown_menu(
                                    move |menu, _, _| {
                                        let (restore, rename, remove) =
                                            (item.clone(), item.clone(), item.clone());
                                        let files = item.clone();
                                        menu.item(menu_item(
                                            &owner,
                                            tr("Unshelve…", "取消搁置…"),
                                            move |_, w, cx| {
                                                let owner = cx.weak_entity();
                                                let item = restore.clone();
                                                Form::new(
                                                    tr("Restore Shelved Files", "恢复搁置文件"),
                                                    tr("Restore", "恢复"),
                                                )
                                                .note(item.title.clone())
                                                .check(tr("Keep on shelf", "保留搁置记录"), false)
                                                .open(w, cx, move |v, w, cx| {
                                                    let entry = item.clone();
                                                    let _ = owner.update(cx, |this, cx| {
                                                        this.write("Unshelve", w, cx, move |s| {
                                                            s.restore_shelf(&entry, v.checks[0])
                                                        })
                                                    });
                                                    true
                                                });
                                            },
                                        ))
                                        .item(menu_item(
                                            &owner,
                                            tr("Choose Files…", "选择文件…"),
                                            move |this, w, cx| {
                                                this.choose_stored_files(
                                                    StoredSource::Shelf(files.clone()),
                                                    None,
                                                    w,
                                                    cx,
                                                );
                                            },
                                        ))
                                        .item(menu_item(
                                            &owner,
                                            tr("Rename…", "重命名…"),
                                            move |_, w, cx| {
                                                let owner = cx.weak_entity();
                                                let item = rename.clone();
                                                Form::new(
                                                    tr("Rename Shelf", "重命名搁置记录"),
                                                    tr("Rename", "重命名"),
                                                )
                                                .field(tr("Name", "名称"), item.title.clone())
                                                .open(w, cx, move |v, w, cx| {
                                                    let entry = item.clone();
                                                    let _ = owner.update(cx, |this, cx| {
                                                        this.write(
                                                            "Rename shelf",
                                                            w,
                                                            cx,
                                                            move |s| {
                                                                s.rename_shelf(&entry, &v.fields[0])
                                                            },
                                                        )
                                                    });
                                                    true
                                                });
                                            },
                                        ))
                                        .item(
                                            menu_item(
                                                &owner,
                                                tr("Delete…", "删除…"),
                                                move |_, w, cx| {
                                                    let owner = cx.weak_entity();
                                                    let item = remove.clone();
                                                    Form::new(
                                                        tr(
                                                            "Delete shelved changes?",
                                                            "删除搁置的改动？",
                                                        ),
                                                        tr("Delete", "删除"),
                                                    )
                                                    .note(item.title.clone())
                                                    .danger()
                                                    .open(w, cx, move |_, w, cx| {
                                                        let entry = item.clone();
                                                        let _ = owner.update(cx, |this, cx| {
                                                            this.write(
                                                                "Delete shelf",
                                                                w,
                                                                cx,
                                                                move |s| s.delete_shelf(&entry),
                                                            )
                                                        });
                                                        true
                                                    });
                                                },
                                            )
                                            .danger(),
                                        )
                                    },
                                ),
                            ),
                    )
                    .child(key_label(
                        format!(
                            "{}   {} {}",
                            timestamp(entry.created_at),
                            entry.file_count,
                            tr("files", "个文件")
                        ),
                        cx,
                    ))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let entry = view.clone();
                        this.query(
                            w,
                            cx,
                            move |s| {
                                Ok(Content::patch(
                                    entry.title.clone(),
                                    s.read_shelf(&entry)?,
                                    Origin::ReadOnly,
                                ))
                            },
                            |this, content, w, cx| this.open_diff(content, w, cx),
                        );
                    }))
                    .test_support()
            }))
            .into_any_element()
    }

    pub(super) fn add_module(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        self.op_form(
            Form::new(tr("Add Submodule…", "添加子模块…"), tr("Add", "添加"))
                .field(tr("Repository URL", "仓库地址"), "")
                .field(tr("Path in repository", "仓库内路径"), "")
                .note(tr(
                    "Git will stage .gitmodules and the submodule path.",
                    "Git 将暂存 .gitmodules 和子模块路径。",
                )),
            "git submodule add",
            w,
            cx,
            |values| Op::AddSubmodule {
                url: values.fields[0].clone(),
                path: values.fields[1].clone(),
            },
        );
    }

    fn sync_module(&self, module: SubmoduleInfo, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        self.op_form(
            Form::new(
                tr("Sync URL from .gitmodules?", "从 .gitmodules 同步地址？"),
                tr("Sync", "同步"),
            )
            .note(module.path.clone()),
            "git submodule sync",
            w,
            cx,
            move |_| Op::SyncSubmodule(module.clone()),
        );
    }

    pub(super) fn update_module(
        &mut self,
        selected: SubmoduleInfo,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        if selected.conflicted {
            self.first_conflict(w, cx);
            return;
        }
        let target = format!(
            "{}  →  {}",
            selected.path,
            short_oid(&selected.expected_oid)
        );
        let title = if selected.current_oid.is_none() {
            tr("Initialize Submodule?", "初始化子模块？")
        } else {
            tr("Update Submodule?", "更新子模块？")
        };
        Form::new(title, tr("Update", "更新"))
            .note(target)
            .open(w, cx, move |_, w, cx| {
                let module = selected.clone();
                let _ = owner.update(cx, |this, cx| {
                    let path = this.session.root().join(&module.path);
                    // A submodule can also be open in its own project window.
                    let mut children = cx
                        .global::<crate::workspace::Projects>()
                        .open
                        .iter()
                        .flat_map(|project| &project.roots)
                        .filter(|view| {
                            view.entity_id() != cx.entity_id()
                                && view.read(cx).session.root() == path
                        });
                    if children.clone().any(|child| {
                        let repo = child.read(cx);
                        repo.has_edits(cx) || repo.is_busy()
                    }) {
                        w.push_notification(
                            Notification::warning(tr(
                                "Finish work in the submodule before updating it.",
                                "请先保存子模块中的编辑并等待 Git 操作完成。",
                            )),
                            cx,
                        );
                        return;
                    }
                    let writes = children
                        .next()
                        .map(|child| child.read(cx).writes.clone())
                        .filter(|lock| !Arc::ptr_eq(lock, &this.writes));
                    this.write_then(
                        "git submodule update --init",
                        w,
                        cx,
                        move |s| {
                            let _write = writes
                                .as_ref()
                                .map(|lock| lock.lock().expect("submodule write lock poisoned"));
                            s.update_submodule(&module)
                        },
                        move |_, _, _, cx| {
                            for project in cx.global::<crate::workspace::Projects>().open.clone() {
                                for child in &project.roots {
                                    if child.entity_id() != cx.entity_id()
                                        && child.read(cx).session.root() == path
                                    {
                                        project.update(child, cx, |repo, w, cx| {
                                            repo.refresh(true, w, cx)
                                        });
                                    }
                                }
                            }
                        },
                    );
                });
                true
            });
    }

    pub(super) fn nested_view(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        v_flex()
            .w_full()
            .gap_2()
            .px_2()
            .pt_3()
            .when(
                self.panel == Panel::Worktrees && !self.modules.is_empty(),
                |el| el.child(label(tr("Submodules", "子模块")).font_weight(FontWeight::SEMIBOLD)),
            )
            .children(self.modules.iter().enumerate().map(|(i, module)| {
                let path = self.session.root().join(&module.path);
                let selected = module.clone();
                let sync = module.clone();
                let aligned =
                    !module.conflicted && module.current_oid.as_ref() == Some(&module.expected_oid);
                let current = module
                    .current_oid
                    .as_deref()
                    .map(short_oid)
                    .unwrap_or(tr("Not initialized", "未初始化"));
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(icon(Glyph::FolderGit2).text_color(p.accent))
                            .child(label(module.path.clone()).flex_1().text_ellipsis_start())
                            .child(
                                tool(
                                    ("sync-module", i),
                                    Glyph::RefreshCw,
                                    tr("Sync Submodule URL", "同步子模块地址"),
                                )
                                .disabled(
                                    module.current_oid.is_none()
                                        || module.conflicted
                                        || self.busy.is_some(),
                                )
                                .on_click(cx.listener(
                                    move |this, _, w, cx| this.sync_module(sync.clone(), w, cx),
                                )),
                            )
                            .child(
                                tool(("open-module", i), Glyph::FolderOpen, tr("Open", "打开"))
                                    .disabled(module.current_oid.is_none())
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(WorkbenchEvent::SelectRoot(path.clone()))
                                    })),
                            )
                            .child(
                                tool(
                                    ("update-module", i),
                                    Glyph::Download,
                                    if module.current_oid.is_some() {
                                        tr("Update Submodule", "更新子模块")
                                    } else {
                                        tr("Initialize Submodule", "初始化子模块")
                                    },
                                )
                                .disabled(module.conflicted || self.busy.is_some())
                                .on_click(cx.listener(
                                    move |this, _, w, cx| {
                                        this.update_module(selected.clone(), w, cx)
                                    },
                                )),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .pl(px(20.))
                            .when(aligned, |row| {
                                row.child(icon(Glyph::Check).size(px(13.)).text_color(p.patch_add))
                            })
                            .child(key_label(
                                if module.conflicted {
                                    tr("Conflicted", "有冲突").to_owned()
                                } else if aligned {
                                    current.to_owned()
                                } else {
                                    format!("{current}  →  {}", short_oid(&module.expected_oid))
                                },
                                cx,
                            )),
                    )
            }))
            .child(
                Button::new("discover")
                    .small()
                    .icon(icon(Glyph::FolderSearch))
                    .label(tr("Find Nested Repositories", "查找嵌套仓库"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.query(
                            w,
                            cx,
                            WorktreeSession::nested_repositories,
                            move |this, paths, w, cx| {
                                if paths.is_empty() {
                                    w.push_notification(
                                        Notification::new().message(tr(
                                            "No nested repositories found.",
                                            "未找到嵌套仓库。",
                                        )),
                                        cx,
                                    );
                                }
                                this.nested = paths;
                            },
                        );
                    })),
            )
            .children(self.nested.iter().enumerate().map(|(i, path)| {
                let name = path
                    .strip_prefix(self.session.root())
                    .unwrap_or(path)
                    .to_string_lossy()
                    .to_string();
                let path = path.clone();
                h_flex()
                    .id(("nested", i))
                    .rounded(px(4.))
                    .h(px(25.))
                    .gap_2()
                    .cursor_pointer()
                    .hover(|el| el.bg(p.hover))
                    .child(icon(Glyph::FolderGit2))
                    .child(label(name).text_ellipsis_start())
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(WorkbenchEvent::Open(path.clone()))),
                    )
                    .test_support()
            }))
            .into_any_element()
    }

    pub(super) fn complete_history(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        if self.data.info.remotes.is_empty() {
            self.remote_form(None, w, cx);
            return;
        }
        let owner = cx.weak_entity();
        let names = self
            .data
            .info
            .remotes
            .iter()
            .map(|r| r.name.clone())
            .collect::<Vec<_>>();
        Form::new(
            tr("Get Complete History", "获取完整历史"),
            tr("Fetch", "获取"),
        )
        .choice(tr("Remote", "远程仓库"), names.clone(), 0)
        .open(w, cx, move |v, w, cx| {
            let name = names[v.choices[0]].clone();
            let _ = owner.update(cx, |this, cx| {
                this.write("git fetch --unshallow", w, cx, move |s| s.unshallow(&name))
            });
            true
        });
    }
}
