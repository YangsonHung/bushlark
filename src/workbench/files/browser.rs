use std::{collections::HashSet, path::PathBuf};

use gpui_kit::component::{
    Sizable, h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt, PopupMenuItem},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{Settings, language, prefs};
use crate::ui::{
    copy_text, icon, icons::file_icon, key_label, label, menu_item, short_oid, theme::palette, tool,
};
use crate::workbench::file_tree::{TreeRow, file_tree};

pub enum FileAction {
    Open(PathBuf),
    Blame(String),
    History(String),
    Compare(String),
    Clipboard(PathBuf),
    Worktree,
}

pub struct Files {
    pub revision: Option<String>,
    search: Entity<InputState>,
    files: Vec<PathBuf>,
    matches: Vec<usize>,
    rows: Vec<TreeRow>,
    selected: usize,
    collapsed: HashSet<String>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<FileAction> for Files {}

impl Focusable for Files {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

impl Files {
    pub fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe_in(
            &search,
            w,
            |this, _, event: &InputEvent, w, cx| match event {
                InputEvent::Change => {
                    this.selected = 0;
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
            search,
            files: vec![],
            matches: vec![],
            rows: vec![],
            selected: 0,
            collapsed: HashSet::new(),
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
            self.collapsed.clear();
            self.selected = 0;
            self.revision = revision;
            self.search
                .update(cx, |input, cx| input.set_value("", w, cx));
        }
        cx.notify();
    }

    pub fn load(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.files = files;
        self.layout(cx);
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
            &self.collapsed,
        );
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub fn selected_file(&self) -> Option<&std::path::Path> {
        match self.rows.get(self.selected)? {
            TreeRow::File { index, .. } => Some(&self.files[self.matches[*index]]),
            _ => None,
        }
    }

    fn activate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w, cx);
        match self.rows.get(self.selected) {
            Some(TreeRow::Folder { path, .. }) => {
                if !self.collapsed.remove(path) {
                    self.collapsed.insert(path.clone());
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
            .h(px(24.))
            .w_full()
            .gap_1()
            .pr_1()
            .rounded(px(4.))
            .cursor_pointer()
            .when_else(
                self.selected == index,
                |el| el.bg(p.accent_light),
                |el| el.hover(|el| el.bg(p.hover)),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                this.selected = index;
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
                .pl(px(6. + *depth as f32 * 14.))
                .child(
                    icon(if self.collapsed.contains(path) {
                        Glyph::ChevronRight
                    } else {
                        Glyph::ChevronDown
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
                base.pl(px(22. + *depth as f32 * 14.))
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
        let title = self
            .revision
            .as_deref()
            .map(short_oid)
            .unwrap_or(tr("Working Tree", "工作树"));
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
                if !this.focus.is_focused(w) {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "up" => this.selected = this.selected.saturating_sub(1),
                    "down" => {
                        this.selected = (this.selected + 1).min(this.rows.len().saturating_sub(1))
                    }
                    "enter" => {
                        this.activate(w, cx);
                        return;
                    }
                    _ => return,
                }
                this.scroll
                    .scroll_to_item(this.selected, ScrollStrategy::Nearest);
                cx.notify();
            }))
            .child(
                h_flex()
                    .gap_2()
                    .px_2()
                    .pt_1()
                    .child(label(title.to_owned()).flex_1())
                    .child(key_label(self.matches.len().to_string(), cx))
                    .when(self.revision.is_some(), |el| {
                        el.child(
                            tool("reset-tree", Glyph::X, tr("Working Tree", "工作树"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(FileAction::Worktree))),
                        )
                    }),
            )
            .child(
                div().p_2().child(
                    Input::new(&self.search)
                        .small()
                        .id("find-project-file")
                        .cleanable(true)
                        .aria_label(tr("Find File", "查找文件"))
                        .prefix(icon(Glyph::Search)),
                ),
            )
            .child(div().flex_1().min_h_0().px_1().child(list))
    }
}
