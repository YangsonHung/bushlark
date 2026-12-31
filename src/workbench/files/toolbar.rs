use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        Disableable, Icon, Sizable, WindowExt, h_flex,
        menu::{DropdownMenu, PopupMenu, PopupMenuItem},
        notification::Notification,
        resizable::ResizableState,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};

use crate::{
    settings::{Preferences, Settings, language, prefs, save_settings},
    shortcuts::{self, NewDirectory, NewFile, OpenGuide, SearchHistory},
    ui::{icon, key_label, label, menu_item, short_oid, theme::palette, tool},
    workbench::{
        Workbench,
        rail::{Slot, Tool},
    },
};

fn option(
    title: &'static str,
    checked: bool,
    change: impl Fn(&mut Preferences) + 'static,
) -> PopupMenuItem {
    PopupMenuItem::new(title)
        .checked(checked)
        .on_click(move |_, window, cx| {
            cx.global_mut::<Settings>().update_preferences(&change);
            save_settings(window, cx);
            cx.refresh_windows();
        })
}

impl Workbench {
    pub(in crate::workbench) fn project_panel(
        &self,
        split: Entity<ResizableState>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let revision = self.files.read(cx).revision.clone();
        let slot = self.rail.slot(Tool::Project);
        let flat = prefs(cx).flat_files;
        let p = palette(cx);
        let button = |id, glyph, title: &'static str| {
            tool(id, glyph, title)
                .accessibility_label(title)
                .with_size(px(24.))
                .size(px(22.))
                .rounded(px(4.))
        };
        let toolbar = h_flex()
            .h(px(40.))
            .w_full()
            .px(px(11.))
            .gap(px(4.))
            .flex_shrink_0()
            .child(label(tr("Project", "项目")).font_weight(FontWeight::SEMIBOLD))
            .when_some(revision.as_deref(), |el, oid| {
                el.child(key_label(short_oid(oid).to_owned(), cx)).child(
                    button("reset-tree", Glyph::X, tr("Working Tree", "工作树"))
                        .on_click(cx.listener(|this, _, w, cx| this.browse_files(None, w, cx))),
                )
            })
            .child(div().flex_1())
            .when(revision.is_none(), |el| {
                el.child(
                    button(
                        "new-project-entry",
                        Glyph::Plus,
                        tr("New File or Directory…", "新建文件或目录…"),
                    )
                    .with_size(px(28.))
                    .p_0()
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .bottom(px(2.))
                            .right(px(2.))
                            .line_height(px(6.))
                            .text_size(px(6.))
                            .child("◢"),
                    )
                    .dropdown_menu(move |menu, _, _| {
                        menu.menu(tr("New File…", "新建文件…"), Box::new(NewFile))
                            .menu(tr("New Directory…", "新建目录…"), Box::new(NewDirectory))
                    }),
                )
                .child(div().mx(px(1.)).w_px().h(px(20.)).bg(p.line))
            })
            .child(
                button(
                    "expand-project",
                    Glyph::ChevronsUpDown,
                    tr("Expand All", "全部展开"),
                )
                .disabled(flat)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.files
                        .update(cx, |files, cx| files.expand_folders(true, w, cx));
                })),
            )
            .child(
                button(
                    "collapse-project",
                    Glyph::ChevronsDownUp,
                    tr("Collapse All", "全部折叠"),
                )
                .disabled(flat)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.files
                        .update(cx, |files, cx| files.expand_folders(false, w, cx));
                })),
            )
            .child(
                button(
                    "project-options",
                    Glyph::EllipsisVertical,
                    tr("View Options", "视图选项"),
                )
                .dropdown_menu(move |menu, w, cx| {
                    Self::project_options(menu, &owner, slot, split.clone(), w, cx)
                }),
            )
            .child(
                button("hide-project", Glyph::Minus, tr("Hide Project", "隐藏项目"))
                    .on_click(cx.listener(|this, _, w, cx| this.hide_tool(Tool::Project, w, cx))),
            );
        v_flex()
            .size_full()
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pt(px(5.))
                    .child(self.files.clone()),
            )
            .into_any_element()
    }

    fn locate_in_project(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, _)) = self.selected_path(cx)
            && self
                .files
                .update(cx, |files, cx| files.reveal(&path, w, cx))
        {
            return;
        }
        w.push_notification(
            Notification::info(language(cx)(
                "No matching file in this tree.",
                "当前文件树中没有对应文件。",
            )),
            cx,
        );
    }

    fn project_options(
        menu: PopupMenu,
        owner: &WeakEntity<Self>,
        slot: Slot,
        split: Entity<ResizableState>,
        w: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let tr = language(cx);
        let file_owner = owner.clone();
        let move_owner = owner.clone();
        let search_owner = owner.clone();
        let speed = tr("Speed Search", "快速搜索");
        let shortcut = shortcuts::hint("", &SearchHistory, cx);
        let hint = tr("{key} or any symbol", "{key} 或直接输入").replace("{key}", shortcut.trim());
        let icon_space = || Icon::empty().size(px(24.));
        let menu_icon = |glyph| icon(glyph).mx(px(4.));
        menu.min_w(px(287.))
            .submenu_with_icon(
                Some(icon_space()),
                tr("Behavior", "行为"),
                w,
                cx,
                move |menu, _, cx| {
                    let single = prefs(cx).open_files_on_single_click;
                    menu.item(option(
                        tr("Open Files with Single Click", "单击打开文件"),
                        single,
                        move |p| p.open_files_on_single_click = !single,
                    ))
                    .item(menu_item(
                        &file_owner,
                        tr("Select Opened File", "定位当前文件"),
                        |this, w, cx| this.locate_in_project(w, cx),
                    ))
                    .item(menu_item(
                        &file_owner,
                        tr("Reveal in Finder", "在访达中显示"),
                        |this, _, cx| cx.reveal_path(this.session.root()),
                    ))
                },
            )
            .submenu_with_icon(
                Some(icon_space()),
                tr("Appearance", "外观"),
                w,
                cx,
                move |menu, _, cx| {
                    let path = prefs(cx).hide_project_root_path;
                    let icons = prefs(cx).hide_project_file_icons;
                    menu.item(option(
                        tr("Show Root Path", "显示根目录路径"),
                        !path,
                        move |p| p.hide_project_root_path = !path,
                    ))
                    .item(option(
                        tr("Show File Icons", "显示文件图标"),
                        !icons,
                        move |p| p.hide_project_file_icons = !icons,
                    ))
                },
            )
            .submenu_with_icon(
                Some(icon_space()),
                tr("Sort By", "排序方式"),
                w,
                cx,
                move |menu, _, cx| {
                    let by_type = prefs(cx).sort_project_by_type;
                    menu.item(option(tr("Name", "名称"), !by_type, |p| {
                        p.sort_project_by_type = false
                    }))
                    .item(option(
                        tr("File Type", "文件类型"),
                        by_type,
                        |p| p.sort_project_by_type = true,
                    ))
                },
            )
            .separator()
            .item(
                PopupMenuItem::element(move |_, cx| {
                    h_flex()
                        .id("search-project")
                        .h(px(24.))
                        .test_support()
                        .w_full()
                        .gap_2()
                        .child(label(speed).flex_1())
                        .child(key_label(hint.clone(), cx))
                })
                .accessibility_label(speed)
                .icon(menu_icon(Glyph::Search))
                .on_click(move |_, w, cx| {
                    let _ = search_owner.update(cx, |this, cx| {
                        this.files.update(cx, |files, cx| files.search(true, w, cx));
                    });
                }),
            )
            .separator()
            .submenu_with_icon(
                Some(icon_space()),
                tr("View Mode", "视图模式"),
                w,
                cx,
                move |menu, _, cx| {
                    let flat = prefs(cx).flat_files;
                    menu.item(option(
                        tr("Group by Directory", "按目录分组"),
                        !flat,
                        |p| p.flat_files = false,
                    ))
                    .item(option(
                        tr("Flat List", "平铺列表"),
                        flat,
                        |p| p.flat_files = true,
                    ))
                },
            )
            .submenu_with_icon(
                Some(icon_space()),
                tr("Move to", "移到"),
                w,
                cx,
                move |mut menu, _, _| {
                    for target in Slot::ALL {
                        menu = menu.item(
                            menu_item(&move_owner, target.move_label(tr), move |this, w, cx| {
                                this.move_tool(Tool::Project, target, w, cx)
                            })
                            .checked(slot == target)
                            .disabled(slot == target),
                        );
                    }
                    menu
                },
            )
            .submenu_with_icon(
                Some(icon_space()),
                tr("Resize", "调整大小"),
                w,
                cx,
                move |mut menu, _, _| {
                    let (index, grow, shrink) = if slot == Slot::Bottom {
                        (
                            1,
                            tr("Increase Height", "增加高度"),
                            tr("Decrease Height", "减小高度"),
                        )
                    } else {
                        (
                            0,
                            tr("Increase Width", "增加宽度"),
                            tr("Decrease Width", "减小宽度"),
                        )
                    };
                    for (title, delta) in [(grow, 40.), (shrink, -40.)] {
                        let split = split.clone();
                        menu = menu.item(PopupMenuItem::new(title).on_click(move |_, w, cx| {
                            split.update(cx, |state, cx| {
                                if let Some(size) = state.sizes().get(index) {
                                    state.resize_panel(index, *size + px(delta), w, cx);
                                }
                            });
                        }));
                    }
                    menu
                },
            )
            .separator()
            .item(
                menu_item(
                    owner,
                    tr("Remove from Sidebar", "从侧栏移除"),
                    |this, w, cx| {
                        this.set_project_removed(true, w, cx);
                    },
                )
                .icon(icon_space()),
            )
            .separator()
            .menu_with_icon(
                tr("Help", "帮助"),
                menu_icon(Glyph::CircleQuestionMark),
                Box::new(OpenGuide),
            )
    }
}
