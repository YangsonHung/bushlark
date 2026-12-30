use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui_kit::component::{
    Selectable, Sizable, h_flex,
    input::{Escape, Input, InputEvent, InputState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{Settings, language, prefs, save_settings};
use crate::ui::{
    copy_text, icon, icons::file_icon, key_label, label, menu_item, short_oid, theme::palette, tool,
};
use crate::workbench::file_tree::{TreeRow, file_tree};

pub enum FileAction {
    Hide,
    Locate,
    Open(PathBuf),
    Blame(String),
    History(String),
    Compare(String),
    Clipboard(PathBuf),
    Worktree,
}

pub struct Files {
    pub revision: Option<String>,
    root: PathBuf,
    root_open: bool,
    searching: bool,
    search: Entity<InputState>,
    files: Vec<PathBuf>,
    matches: Vec<usize>,
    rows: Vec<TreeRow>,
    selected: Option<usize>,
    expanded: HashSet<String>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<FileAction> for Files {}

impl Focusable for Files {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Files {
    pub fn new(root: &Path, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe_in(
            &search,
            w,
            |this, _, event: &InputEvent, w, cx| match event {
                InputEvent::Change if this.searching => {
                    this.selected = Some(0);
                    this.root_open = true;
                    this.layout(cx);
                }
                InputEvent::PressEnter { .. } => this.activate(w, cx),
                _ => {}
            },
        )
        .detach();
        let mut flat = prefs(cx).flat_files;
        cx.observe_global::<Settings>(move |this, cx| {
            if flat != prefs(cx).flat_files {
                flat = !flat;
                this.layout(cx);
            }
        })
        .detach();
        Self {
            revision: None,
            root: root.to_owned(),
            root_open: true,
            searching: false,
            search,
            files: vec![],
            matches: vec![],
            rows: vec![],
            selected: None,
            expanded: HashSet::new(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn set_revision(
        &mut self,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if revision != self.revision {
            self.files.clear();
            self.rows.clear();
            self.expanded.clear();
            self.root_open = true;
            self.selected = None;
            self.revision = revision;
            self.search
                .update(cx, |input, cx| input.set_value("", w, cx));
        }
        cx.notify();
    }

    pub fn load(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.files == files {
            return;
        }
        self.files = files;
        self.layout(cx);
    }

    pub fn search(&mut self, show: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.searching = show;
        if show {
            self.root_open = true;
            self.search.focus_handle(cx).focus(w, cx);
            self.search.update(cx, |input, cx| input.select_all(w, cx));
        } else {
            if !self.search.read(cx).value().is_empty() {
                self.search
                    .update(cx, |input, cx| input.set_value("", w, cx));
                self.selected = None;
                self.layout(cx);
            }
            self.focus.focus(w, cx);
        }
        cx.notify();
    }

    pub fn reveal(&mut self, path: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.files.iter().position(|file| file == Path::new(path)) else {
            return false;
        };
        self.search(false, w, cx);
        self.root_open = true;
        for (end, _) in path.match_indices('/') {
            self.expanded.insert(path[..end].to_owned());
        }
        self.layout(cx);
        if let Some(row) = self.rows.iter().position(
            |row| matches!(row, TreeRow::File { index, .. } if self.matches[*index] == target),
        ) {
            self.selected = Some(row);
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        true
    }

    fn layout(&mut self, cx: &mut Context<Self>) {
        let filter = self.search.read(cx).value().to_lowercase();
        self.matches = self
            .files
            .iter()
            .enumerate()
            .filter_map(|(index, file)| {
                if filter.is_empty() || file.to_string_lossy().to_lowercase().contains(&filter) {
                    Some(index)
                } else {
                    None
                }
            })
            .collect();
        let paths = self
            .matches
            .iter()
            .map(|&i| self.files[i].to_string_lossy())
            .collect::<Vec<_>>();
        self.rows = file_tree(
            paths.iter().map(|p| p.as_ref()),
            prefs(cx).flat_files || !filter.is_empty(),
            |path| self.expanded.contains(path),
        );
        self.selected = self.selected.filter(|&index| index < self.rows.len());
        self.scroll
            .scroll_to_item(self.selected.unwrap_or(0), ScrollStrategy::Nearest);
        cx.notify();
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.files
    }

    pub fn selected_file(&self) -> Option<&std::path::Path> {
        if !self.root_open {
            return None;
        }
        match self.rows.get(self.selected?)? {
            TreeRow::File { index, .. } => Some(&self.files[self.matches[*index]]),
            _ => None,
        }
    }

    fn activate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w, cx);
        match self.selected.and_then(|i| self.rows.get(i)) {
            Some(TreeRow::Folder { path, .. }) => {
                if !self.expanded.remove(path) {
                    self.expanded.insert(path.clone());
                }
                self.layout(cx);
            }
            Some(TreeRow::File { index, .. }) => {
                cx.emit(FileAction::Open(self.files[self.matches[*index]].clone()))
            }
            None => {}
        }
    }

    fn row(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let base = h_flex()
            .id(("project-path", index))
            .role(Role::TreeItem)
            .aria_selected(self.selected == Some(index))
            .test_support()
            .h(px(24.))
            .w_full()
            .gap_1()
            .pr_1()
            .rounded(px(4.))
            .cursor_pointer()
            .when_else(
                self.selected == Some(index),
                |el| el.bg(p.accent_light),
                |el| el.hover(|el| el.bg(p.hover)),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                this.selected = Some(index);
                this.focus.focus(w, cx);
                if matches!(this.rows.get(index), Some(TreeRow::Folder { .. }))
                    || e.click_count() >= 2
                {
                    this.activate(w, cx);
                }
                cx.notify();
            }));
        match &self.rows[index] {
            TreeRow::Folder {
                path,
                name,
                count,
                depth,
            } => base
                .aria_label(path.clone())
                .aria_expanded(self.expanded.contains(path))
                .pl(px(26. + *depth as f32 * 18.))
                .child(
                    icon(if self.expanded.contains(path) {
                        Glyph::ChevronDown
                    } else {
                        Glyph::ChevronRight
                    })
                    .size(px(13.)),
                )
                .child(icon(Glyph::Folder).text_color(p.muted))
                .child(label(name.clone()))
                .child(key_label(count.to_string(), cx))
                .into_any_element(),
            TreeRow::File { index: file, depth } => {
                let path = self.files[self.matches[*file]].clone();
                let name = if prefs(cx).flat_files || !self.search.read(cx).value().is_empty() {
                    path.to_string_lossy()
                } else {
                    path.file_name().unwrap_or_default().to_string_lossy()
                };
                let working = self.revision.is_none();
                let owner = cx.weak_entity();
                base.aria_label(path.to_string_lossy().into_owned())
                    .pl(px(43. + *depth as f32 * 18.))
                    .child(file_icon(&name, cx))
                    .child(
                        label(name.into_owned())
                            .flex_1()
                            .text_ellipsis_start()
                            .id(("project-file", index))
                            .test_support(),
                    )
                    .context_menu(move |menu, _, _| {
                        let path = path.clone();
                        let display = path.to_string_lossy().to_string();
                        let open = path.clone();
                        let history = display.clone();
                        let blame = display.clone();
                        let compare = display.clone();
                        let mut menu = menu
                            .item(menu_item(
                                &owner,
                                tr("Open File", "打开文件"),
                                move |_, _, cx| cx.emit(FileAction::Open(open.clone())),
                            ))
                            .item(menu_item(
                                &owner,
                                tr("File History", "文件历史"),
                                move |_, _, cx| cx.emit(FileAction::History(history.clone())),
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Annotate", "逐行注释"),
                                move |_, _, cx| cx.emit(FileAction::Blame(blame.clone())),
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Compare with Revision…", "与修订版本比较…"),
                                move |_, _, cx| cx.emit(FileAction::Compare(compare.clone())),
                            ));
                        if working {
                            menu = menu.item(menu_item(
                                &owner,
                                tr("Compare with Clipboard", "与剪贴板比较"),
                                move |_, _, cx| cx.emit(FileAction::Clipboard(path.clone())),
                            ));
                        }
                        menu.separator().item(
                            PopupMenuItem::new(tr("Copy Path", "复制路径"))
                                .on_click(move |_, _, cx| copy_text(display.clone(), cx)),
                        )
                    })
                    .into_any_element()
            }
        }
    }
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let p = palette(cx);
        let name = self
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let project_root = self.root.clone();
        let directory = std::env::var_os("HOME")
            .and_then(|home| self.root.strip_prefix(home).ok())
            .map(|relative| Path::new("~").join(relative))
            .unwrap_or_else(|| project_root.clone())
            .display()
            .to_string();
        let owner = cx.weak_entity();
        let list = uniform_list("project-files", self.rows.len(), move |range, _, cx| {
            owner
                .update(cx, |this, cx| {
                    range
                        .filter(|&i| i < this.rows.len())
                        .map(|i| this.row(i, cx))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .track_scroll(&self.scroll)
        .size_full();
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if !this.focus.is_focused(w) || !this.root_open {
                    return;
                }
                let next = match e.keystroke.key.as_str() {
                    "up" => this.selected.unwrap_or(0).saturating_sub(1),
                    "down" => this.selected.map_or(0, |i| i + 1),
                    "enter" => {
                        this.activate(w, cx);
                        return;
                    }
                    _ => return,
                };
                if next >= this.rows.len() {
                    return;
                }
                this.selected = Some(next);
                this.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                cx.notify();
            }))
            .child(
                h_flex()
                    .h(px(40.))
                    .w_full()
                    .px(px(10.))
                    .gap(px(3.))
                    .flex_shrink_0()
                    .child(label(tr("Project", "项目")).font_weight(FontWeight::SEMIBOLD))
                    .when_some(self.revision.as_deref(), |el, oid| {
                        el.child(key_label(short_oid(oid).to_owned(), cx)).child(
                            tool("reset-tree", Glyph::X, tr("Working Tree", "工作树"))
                                .with_size(px(20.))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(FileAction::Worktree))),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        tool(
                            "search-project",
                            Glyph::Search,
                            tr("Find File  ⌘F", "查找文件  ⌘F"),
                        )
                        .with_size(px(20.))
                        .selected(self.searching)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.search(!this.searching, w, cx)),
                        ),
                    )
                    .child(
                        tool(
                            "locate-project",
                            Glyph::Crosshair,
                            tr("Select Opened File", "定位当前文件"),
                        )
                        .with_size(px(20.))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(FileAction::Locate))),
                    )
                    .child(
                        tool(
                            "collapse-project",
                            Glyph::ChevronsDownUp,
                            tr("Collapse All", "全部折叠"),
                        )
                        .with_size(px(20.))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.expanded.clear();
                            this.selected = None;
                            this.root_open = true;
                            this.search(false, w, cx);
                            this.layout(cx);
                        })),
                    )
                    .child(
                        tool(
                            "project-options",
                            Glyph::EllipsisVertical,
                            tr("View Options", "视图选项"),
                        )
                        .with_size(px(20.))
                        .dropdown_menu(move |menu, _, cx| {
                            let flat = prefs(cx).flat_files;
                            let root = project_root.clone();
                            menu.item(
                                PopupMenuItem::new(tr("Group by Directory", "按目录分组"))
                                    .checked(!flat)
                                    .on_click(move |_, w, cx| {
                                        cx.global_mut::<Settings>()
                                            .update_preferences(|prefs| prefs.flat_files = !flat);
                                        save_settings(w, cx);
                                        cx.refresh_windows();
                                    }),
                            )
                            .item(
                                PopupMenuItem::new(tr("Reveal in Finder", "在访达中显示"))
                                    .on_click(move |_, _, cx| cx.reveal_path(&root)),
                            )
                        }),
                    )
                    .child(
                        tool("hide-project", Glyph::Minus, tr("Hide Project", "隐藏项目"))
                            .with_size(px(20.))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(FileAction::Hide))),
                    ),
            )
            .when(self.searching, |el| {
                el.child(
                    div()
                        .px_2()
                        .pb_1()
                        .capture_action(cx.listener(|this, _: &Escape, w, cx| {
                            if this.search.read(cx).is_composing() {
                                cx.propagate();
                                return;
                            }
                            this.search(false, w, cx);
                            cx.stop_propagation();
                        }))
                        .child(
                            Input::new(&self.search)
                                .small()
                                .id("find-project-file")
                                .cleanable(true)
                                .aria_label(tr("Find File", "查找文件"))
                                .prefix(icon(Glyph::Search)),
                        ),
                )
            })
            .child(
                div().px(px(10.)).flex_shrink_0().child(
                    h_flex()
                        .id("project-root")
                        .role(Role::TreeItem)
                        .aria_label(name.clone())
                        .aria_expanded(self.root_open)
                        .w_full()
                        .h(px(24.))
                        .gap_1()
                        .px(px(3.))
                        .rounded(px(4.))
                        .bg(p.hover)
                        .cursor_pointer()
                        .child(
                            icon(if self.root_open {
                                Glyph::ChevronDown
                            } else {
                                Glyph::ChevronRight
                            })
                            .size(px(13.))
                            .text_color(p.muted),
                        )
                        .child(icon(Glyph::Folder).size(px(15.)).text_color(p.muted))
                        .child(
                            label(name)
                                .max_w(relative(0.45))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(key_label(directory, cx).flex_1().text_ellipsis_start())
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.root_open = !this.root_open;
                            this.selected = None;
                            this.focus.focus(w, cx);
                            cx.notify();
                        }))
                        .test_support(),
                ),
            )
            .when(self.root_open, |el| {
                el.child(div().flex_1().min_h_0().px(px(10.)).child(list))
            })
    }
}
