use std::rc::Rc;

use bushlark_core::{CommitDetails, StoredSource};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    resizable::{resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{Settings, language, prefs, save_settings};
use crate::ui::{
    copy_text, icon,
    icons::file_icon,
    key_label, label, menu_item, short_oid,
    theme::{Region, palette},
    timestamp, tool,
};
use crate::workbench::{
    Workbench,
    file_tree::{TreeRow, file_tree},
};

impl Workbench {
    fn detail_row(&self, item: TreeRow, flat: bool, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let Some(details) = &self.log.details else {
            return div().into_any_element();
        };
        match item {
            TreeRow::Folder {
                path,
                name,
                depth,
                count,
            } => {
                let collapsed = self.log.collapsed.contains(&path);
                h_flex()
                    .id(SharedString::from(format!("dir-{path}")))
                    .pl(px(5. + 14. * depth as f32))
                    .h(px(24.))
                    .gap_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|el| el.bg(p.hover))
                    .flex_shrink_0()
                    .child(
                        icon(if collapsed {
                            Glyph::ChevronRight
                        } else {
                            Glyph::ChevronDown
                        })
                        .size(px(13.)),
                    )
                    .child(icon(Glyph::Folder).text_color(p.muted))
                    .child(label(name))
                    .child(key_label(count.to_string(), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.log.collapsed.remove(&path) {
                            this.log.collapsed.insert(path.clone());
                            if let Some(file) = this.log.details.as_ref().and_then(|details| {
                                this.log.file.and_then(|i| details.files.get(i))
                            }) && std::path::Path::new(&file.path).starts_with(&path)
                            {
                                this.log.file = None;
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            }
            TreeRow::File { index, depth } => {
                let file = &details.files[index];
                let name = if flat {
                    file.path.as_str()
                } else {
                    file.path.rsplit('/').next().unwrap_or("")
                };
                let color = match file.status {
                    'A' => p.patch_add,
                    'D' => p.patch_remove,
                    'R' => p.warn,
                    _ => p.accent,
                };
                let path = file.path.clone();
                let revision = details.oid.clone();
                let old_path = file.old_path.clone().unwrap_or_else(|| path.clone());
                let content_revision = if file.status == 'D' {
                    details.base_oid.clone().unwrap_or_else(|| revision.clone())
                } else {
                    revision.clone()
                };
                let owner = cx.weak_entity();
                h_flex()
                    .id(("commit-file", index))
                    .w_full()
                    .h(px(24.))
                    .flex_shrink_0()
                    .gap_1()
                    .pr_1()
                    .pl(px((if flat { 6. } else { 23. }) + depth as f32 * 14.))
                    .rounded(px(4.))
                    .when_else(
                        self.log.file == Some(index),
                        |el| el.bg(p.accent_light),
                        |el| el.hover(|el| el.bg(p.hover)),
                    )
                    .cursor_pointer()
                    .child(file_icon(name, cx))
                    .child(
                        label(name.to_owned())
                            .flex_1()
                            .text_color(color)
                            .id(("revision-file", index))
                            .test_support(),
                    )
                    .child(key_label(file.status.to_string(), cx))
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        this.log.file = Some(index);
                        this.file_focus.focus(w, cx);
                        if e.click_count() >= 2 {
                            this.open_commit_file(index, w, cx);
                        }
                        cx.notify();
                    }))
                    .context_menu(move |menu, _, _| {
                        let (path, revision) = (path.clone(), revision.clone());
                        let history = path.clone();
                        let copy = path.clone();
                        let open = path.clone();
                        let snapshot = content_revision.clone();
                        let annotation = content_revision.clone();
                        let apply = path.clone();
                        let undo = old_path.clone();
                        let from = revision.clone();
                        let reverse = revision.clone();
                        let extract = revision.clone();
                        let selected = path.clone();
                        let remove = revision.clone();
                        let remove_path = path.clone();
                        menu.item(menu_item(
                            &owner,
                            tr("Show Diff", "显示差异"),
                            move |this, w, cx| this.open_commit_file(index, w, cx),
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Open File at Revision", "打开此版本的文件"),
                            move |this, w, cx| {
                                this.open_path(open.clone().into(), Some(snapshot.clone()), w, cx)
                            },
                        ))
                        .item(menu_item(
                            &owner,
                            tr("File History", "文件历史"),
                            move |this, w, cx| {
                                this.log.scope = Some(format!("revision:{revision}"));
                                this.log.filters.all_branches = false;
                                this.file_history(history.clone(), w, cx);
                            },
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Annotate", "逐行注释"),
                            move |this, w, cx| {
                                this.annotate(path.clone(), Some(annotation.clone()), w, cx)
                            },
                        ))
                        .separator()
                        .item(menu_item(
                            &owner,
                            tr("Apply Selected Changes…", "应用所选更改…"),
                            move |this, w, cx| {
                                this.choose_stored_files(
                                    StoredSource::Commit {
                                        oid: from.clone(),
                                        reverse: false,
                                    },
                                    Some(apply.clone()),
                                    w,
                                    cx,
                                );
                            },
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Reverse Selected Changes…", "反向应用所选更改…"),
                            move |this, w, cx| {
                                this.choose_stored_files(
                                    StoredSource::Commit {
                                        oid: reverse.clone(),
                                        reverse: true,
                                    },
                                    Some(undo.clone()),
                                    w,
                                    cx,
                                );
                            },
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Extract Changes to a New Commit…", "提取更改到新提交…"),
                            move |this, w, cx| {
                                this.file_rewrite_dialog(
                                    extract.clone(),
                                    selected.clone(),
                                    false,
                                    w,
                                    cx,
                                )
                            },
                        ))
                        .item(
                            menu_item(
                                &owner,
                                tr("Remove Changes from Commit…", "从提交中移除更改…"),
                                move |this, w, cx| {
                                    this.file_rewrite_dialog(
                                        remove.clone(),
                                        remove_path.clone(),
                                        true,
                                        w,
                                        cx,
                                    )
                                },
                            )
                            .danger(),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(tr("Copy Path", "复制路径"))
                                .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    fn detail_key(
        &mut self,
        rows: &[TreeRow],
        key: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_focus.is_focused(w) {
            return;
        }
        let mut files = rows
            .iter()
            .enumerate()
            .filter_map(|(row, entry)| match entry {
                TreeRow::File { index, .. } => Some((row, *index)),
                _ => None,
            });
        let current = files
            .clone()
            .find(|(_, index)| Some(*index) == self.log.file);
        let next = match key.keystroke.key.as_str() {
            "enter" => {
                if let Some((_, index)) = current {
                    self.open_commit_file(index, w, cx);
                }
                return;
            }
            "up" => files.rfind(|(row, _)| current.is_none_or(|(pos, _)| *row < pos)),
            "down" => files.find(|(row, _)| current.is_none_or(|(pos, _)| *row > pos)),
            "home" => files.next(),
            "end" => files.next_back(),
            _ => return,
        };
        if let Some((row, index)) = next {
            self.log.file = Some(index);
            self.log
                .files_scroll
                .scroll_to_item(row, ScrollStrategy::Nearest);
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn detail_files(&self, details: &CommitDetails, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let flat = prefs(cx).flat_files;
        if details.files.is_empty() {
            return self.detail_placeholder(tr("No changed files", "没有更改的文件"), cx);
        }
        let rows = Rc::new(file_tree(
            details.files.iter().map(|file| file.path.as_str()),
            flat,
            |path| !self.log.collapsed.contains(path),
        ));
        let owner = cx.weak_entity();
        let entries = rows.clone();
        let revision = details.oid.clone();
        let files = uniform_list("commit-files", rows.len(), move |range, _, cx| {
            owner
                .update(cx, |this, cx| {
                    if this
                        .log
                        .details
                        .as_ref()
                        .is_none_or(|details| details.oid != revision)
                    {
                        return Vec::new();
                    }
                    entries[range]
                        .iter()
                        .cloned()
                        .map(|row| this.detail_row(row, flat, cx))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .track_scroll(&self.log.files_scroll)
        .size_full();
        div()
            .size_full()
            .px_1()
            .track_focus(&self.file_focus)
            .on_key_down(cx.listener(move |this, key: &KeyDownEvent, w, cx| {
                this.detail_key(&rows, key, w, cx)
            }))
            .child(files)
            .into_any_element()
    }

    fn detail_metadata(&self, details: &CommitDetails, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let hash = details.oid.clone();
        let mut metadata = v_flex()
            .w_full()
            .p_3()
            .gap_1()
            .child(
                div()
                    .text_size(px(13.))
                    .child(details.message.trim_end().to_owned()),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("copy-oid")
                            .ghost()
                            .small()
                            .label(short_oid(&hash).to_owned())
                            .tooltip(tr("Copy revision", "复制提交哈希"))
                            .on_click(move |_, _, cx| copy_text(hash.clone(), cx)),
                    )
                    .child(label(details.author_name.clone())),
            )
            .child(key_label(timestamp(details.committed_at), cx));
        if let Some(identity) = &self.log.identity {
            metadata = metadata.child(key_label(identity.email.clone(), cx));
            if identity.committer != format!("{} <{}>", details.author_name, identity.email) {
                metadata = metadata.child(key_label(
                    format!("{}  {}", tr("Committer", "提交者"), identity.committer),
                    cx,
                ));
            }
            if !identity.branches.is_empty() {
                metadata = metadata.child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.accent)
                        .child(identity.branches.join(", ")),
                );
            }
        }
        let revision = details.oid.clone();
        let signature = match &self.log.signature {
            None => tr("Verify signature", "验证签名"),
            Some(result) if result.verified => tr("Verified", "签名有效"),
            Some(result) if result.detail.is_empty() => {
                tr("No verifiable signature", "无可验证的签名")
            }
            Some(_) => tr("Verification failed", "验签失败"),
        };
        metadata = metadata.child(
            Button::new("verify-signature")
                .ghost()
                .small()
                .label(signature)
                .on_click(cx.listener(move |this, _, w, cx| {
                    let oid = revision.clone();
                    let selected = revision.clone();
                    this.query(
                        w,
                        cx,
                        move |session| session.verify_commit_signature(&oid),
                        move |this, result, _, _| {
                            if this
                                .log
                                .current()
                                .is_some_and(|entry| entry.oid == selected)
                            {
                                this.log.signature = Some(result);
                            }
                        },
                    );
                })),
        );
        if let Some(result) = &self.log.signature
            && !result.detail.is_empty()
        {
            metadata = metadata.child(
                div()
                    .text_size(px(12.))
                    .text_color(if result.verified { p.patch_add } else { p.warn })
                    .child(result.detail.clone()),
            );
        }
        for oid in &details.parent_oids {
            let oid = oid.clone();
            metadata = metadata.child(
                Button::new(SharedString::from(format!("parent-{oid}")))
                    .ghost()
                    .small()
                    .label(format!("{}  {}", tr("Parent", "父提交"), short_oid(&oid)))
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.navigate_to(oid.clone(), w, cx)),
                    ),
            );
        }
        metadata.into_any_element()
    }

    fn detail_placeholder(&self, text: &'static str, cx: &App) -> AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(palette(cx).muted)
            .text_size(px(13.))
            .px_2()
            .child(div().w_full().text_center().child(text))
            .into_any_element()
    }

    fn detail_toolbar(&self, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let flat = prefs(cx).flat_files;
        let details = self.log.details.as_ref();
        let can_diff = details.is_some_and(|details| !details.files.is_empty());
        let folders = !flat
            && details
                .is_some_and(|details| details.files.iter().any(|file| file.path.contains('/')));
        let action = |id: &'static str, glyph, hint: &'static str| {
            tool(id, glyph, hint)
                .with_size(px(21.))
                .size(px(23.))
                .rounded(px(5.))
                .accessibility_label(hint)
        };
        h_flex()
            .h(px(36.))
            .w_full()
            .px(px(7.))
            .gap(px(2.))
            .flex_shrink_0()
            .text_color(palette(cx).muted)
            .child(
                action(
                    "inspect-diff",
                    Glyph::ArrowLeftRight,
                    tr("Show Diff", "显示差异"),
                )
                .disabled(!can_diff)
                .on_click(cx.listener(|this, _, w, cx| {
                    if let Some(index) = this.log.file {
                        this.open_commit_file(index, w, cx);
                    } else if let Some(oid) = this.log.selected_oid() {
                        this.open_commit_patch(oid, w, cx);
                    }
                })),
            )
            .child(
                action(
                    "inspect-revert",
                    Glyph::Undo2,
                    tr("Revert Selected Changes…", "还原所选更改…"),
                )
                .disabled(!can_diff || self.log.file.is_none() || self.busy.is_some())
                .on_click(cx.listener(|this, _, w, cx| {
                    let Some(details) = &this.log.details else {
                        return;
                    };
                    let Some(file) = this.log.file.and_then(|i| details.files.get(i)) else {
                        return;
                    };
                    this.choose_stored_files(
                        StoredSource::Commit {
                            oid: details.oid.clone(),
                            reverse: true,
                        },
                        Some(file.old_path.as_ref().unwrap_or(&file.path).clone()),
                        w,
                        cx,
                    );
                })),
            )
            .child(
                action("flatten", Glyph::Eye, tr("View Options", "视图选项")).dropdown_menu(
                    move |mut menu, _, _| {
                        for (title, value) in [
                            (tr("Group by directory", "按目录分组"), false),
                            (tr("Flatten file tree", "平铺显示文件"), true),
                        ] {
                            menu = menu.item(
                                PopupMenuItem::new(title).checked(flat == value).on_click(
                                    move |_, w, cx| {
                                        cx.global_mut::<Settings>()
                                            .update_preferences(|p| p.flat_files = value);
                                        save_settings(w, cx);
                                        cx.refresh_windows();
                                    },
                                ),
                            );
                        }
                        menu
                    },
                ),
            )
            .child(div().flex_1())
            .child(
                action(
                    "expand-details",
                    Glyph::ChevronsUpDown,
                    tr("Expand All", "全部展开"),
                )
                .disabled(!folders || self.log.collapsed.is_empty())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.log.collapsed.clear();
                    cx.notify();
                })),
            )
            .child(
                action(
                    "collapse-details",
                    Glyph::ChevronsDownUp,
                    tr("Collapse All", "全部折叠"),
                )
                .disabled(!folders)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(details) = &this.log.details {
                        let rows =
                            file_tree(details.files.iter().map(|f| f.path.as_str()), false, |_| {
                                true
                            });
                        this.log.collapsed = rows
                            .into_iter()
                            .filter_map(|row| match row {
                                TreeRow::Folder { path, .. } => Some(path),
                                TreeRow::File { .. } => None,
                            })
                            .collect();
                        this.log.file = None;
                        cx.notify();
                    }
                })),
            )
    }

    pub(in crate::workbench) fn details_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let (files, metadata) = if let Some(details) = &self.log.details {
            (
                self.detail_files(details, cx),
                self.detail_metadata(details, cx),
            )
        } else {
            (
                self.detail_placeholder(
                    tr("Select a commit to view changes", "选择提交以查看更改"),
                    cx,
                ),
                self.detail_placeholder(tr("Commit details", "提交详情"), cx),
            )
        };
        let tree = v_flex()
            .size_full()
            .child(self.detail_toolbar(cx))
            .child(div().flex_1().min_h_0().child(files));
        div()
            .size_full()
            .font_family(Region::Details.font(cx))
            .bg(p.paper)
            .border_l_1()
            .border_color(p.line)
            .child(
                v_resizable("details")
                    .child(
                        resizable_panel()
                            .flex_basis(relative(0.7))
                            .size_range(px(100.)..px(1800.))
                            .child(tree),
                    )
                    .child(
                        resizable_panel()
                            .flex_basis(relative(0.3))
                            .size_range(px(84.)..px(1200.))
                            .child(
                                div()
                                    .id("commit-details")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .border_t_1()
                                    .border_color(p.line)
                                    .child(metadata),
                            ),
                    ),
            )
            .into_any_element()
    }
}
