use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::component::{
    Sizable, h_flex,
    input::{Escape, Input, InputEvent, InputState},
    menu::{ContextMenuExt, PopupMenuItem},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{Settings, language, prefs};
use crate::ui::{
    copy_text, icon, icons::file_icon, key_label, label, menu_item, short_oid, theme::palette,
};
use crate::workbench::file_tree::{TreeRow, project_tree};

pub enum FileAction {
    File(PathAction, PathBuf),
    UpdateModule(String),
}

#[derive(Clone, Copy)]
pub enum PathAction {
    Open,
    Blame,
    History,
    Compare,
    Clipboard,
}

pub struct Files {
    pub revision: Option<String>,
    root: PathBuf,
    root_open: bool,
    searching: bool,
    search: Entity<InputState>,
    files: Rc<[PathBuf]>,
    module_files: BTreeMap<String, Rc<[PathBuf]>>,
    nested: Vec<PathBuf>,
    directories: Vec<String>,
    modules: Vec<bushlark_core::SubmoduleInfo>,
    matches: Vec<usize>,
    rows: Vec<TreeRow>,
    selected: Option<usize>,
    expand_all: bool,
    expanded: BTreeMap<String, bool>,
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
        let mut layout = (prefs(cx).flat_files, prefs(cx).sort_project_by_type);
        cx.observe_global::<Settings>(move |this, cx| {
            let next = (prefs(cx).flat_files, prefs(cx).sort_project_by_type);
            if layout != next {
                layout = next;
                this.selected = None;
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
            files: Rc::default(),
            module_files: BTreeMap::new(),
            nested: Vec::new(),
            directories: Vec::new(),
            modules: vec![],
            matches: vec![],
            rows: vec![],
            selected: None,
            expand_all: false,
            expanded: BTreeMap::new(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn set_modules(
        &mut self,
        modules: &[bushlark_core::SubmoduleInfo],
        cx: &mut Context<Self>,
    ) {
        self.modules = modules.to_vec();
        self.module_files.retain(|path, _| {
            modules
                .iter()
                .any(|m| &m.path == path && m.current_oid.is_some())
        });
        self.layout(cx);
    }

    pub fn set_module_files(&mut self, path: String, files: Rc<[PathBuf]>, cx: &mut Context<Self>) {
        let visible = self.is_expanded(&path) || !self.search.read(cx).value().is_empty();
        self.module_files.insert(path, files);
        if visible {
            self.layout(cx);
        }
    }

    pub fn set_revision(
        &mut self,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if revision != self.revision {
            self.files = Rc::default();
            self.directories.clear();
            self.rows.clear();
            self.expand_all = false;
            self.expanded.clear();
            self.root_open = true;
            self.selected = None;
            self.revision = revision;
            self.search
                .update(cx, |input, cx| input.set_value("", w, cx));
        }
        cx.notify();
    }

    pub fn load(
        &mut self,
        files: Vec<PathBuf>,
        directories: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Option<Rc<[PathBuf]>> {
        if *self.files == files && self.directories == directories {
            return None;
        }
        self.files = files.into();
        self.directories = directories;
        self.layout(cx);
        Some(self.files.clone())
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
            self.expanded.insert(path[..end].to_owned(), true);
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

    fn is_expanded(&self, path: &str) -> bool {
        self.expanded.get(path).copied().unwrap_or(self.expand_all)
    }

    pub(super) fn expand_folders(&mut self, expand: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.search(false, w, cx);
        self.root_open = true;
        self.expand_all = expand;
        self.expanded.clear();
        self.selected = None;
        self.layout(cx);
    }

    fn layout(&mut self, cx: &mut Context<Self>) {
        let filter = self.search.read(cx).value().to_lowercase();
        let flat = prefs(cx).flat_files || !filter.is_empty();
        let modules = if self.revision.is_none() {
            self.modules.as_slice()
        } else {
            &[]
        };
        let folders = modules
            .iter()
            .map(|m| m.path.as_str())
            .collect::<HashSet<_>>();
        // Only materialize paths below expanded gitlinks. The source lists
        // are shared with the module's own working tree.
        self.nested.clear();
        if self.revision.is_none() {
            for (root, files) in &self.module_files {
                if !filter.is_empty() || (!flat && self.is_expanded(root)) {
                    self.nested
                        .extend(files.iter().map(|path| Path::new(root).join(path)));
                }
            }
        }
        let mut matches = std::mem::take(&mut self.matches);
        matches.clear();
        for (index, file) in self.files.iter().chain(&self.nested).enumerate() {
            let path = file.to_string_lossy();
            if !flat && folders.contains(path.as_ref()) {
                continue;
            }
            if filter.is_empty() || path.to_lowercase().contains(&filter) {
                matches.push(index);
            }
        }
        if prefs(cx).sort_project_by_type {
            matches.sort_by_cached_key(|&index| {
                self.path_at(index)
                    .extension()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
            });
        }
        self.matches = matches;
        let paths = self
            .matches
            .iter()
            .map(|&index| self.path_at(index).to_string_lossy())
            .collect::<Vec<_>>();
        self.rows = project_tree(
            paths.iter().map(|p| p.as_ref()),
            self.directories.iter().map(String::as_str).chain(folders),
            flat,
            |path| self.is_expanded(path),
        );
        self.selected = self.selected.filter(|&index| index < self.rows.len());
        self.scroll
            .scroll_to_item(self.selected.unwrap_or(0), ScrollStrategy::Nearest);
        cx.notify();
    }

    fn path_at(&self, file: usize) -> &Path {
        self.files
            .get(file)
            .unwrap_or_else(|| &self.nested[file - self.files.len()])
    }

    fn matched_path(&self, index: usize) -> &Path {
        self.path_at(self.matches[index])
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.files
    }

    pub fn selected_file(&self) -> Option<&std::path::Path> {
        if !self.root_open {
            return None;
        }
        match self.rows.get(self.selected?)? {
            TreeRow::File { index, .. } => Some(self.matched_path(*index)),
            _ => None,
        }
    }

    fn activate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w, cx);
        match self.selected.and_then(|i| self.rows.get(i)) {
            Some(TreeRow::Folder { path, .. }) => {
                if self.revision.is_none()
                    && self
                        .modules
                        .iter()
                        .any(|m| &m.path == path && m.current_oid.is_none())
                {
                    cx.emit(FileAction::UpdateModule(path.clone()));
                    return;
                }
                self.expanded.insert(path.clone(), !self.is_expanded(path));
                self.layout(cx);
            }
            Some(TreeRow::File { index, .. }) => cx.emit(FileAction::File(
                PathAction::Open,
                self.matched_path(*index).to_owned(),
            )),
            None => {}
        }
    }

    fn row(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let (path, depth) = match &self.rows[index] {
            TreeRow::Folder { path, depth, .. } => (Path::new(path), *depth),
            TreeRow::File { index, depth } => (self.matched_path(*index), *depth),
        };
        let module = self
            .modules
            .iter()
            .find(|m| self.revision.is_none() && Path::new(&m.path) == path);
        let expandable = matches!(&self.rows[index], TreeRow::Folder { .. })
            && module.is_none_or(|m| m.current_oid.is_some());
        let clicks_to_activate =
            if expandable || (module.is_none() && prefs(cx).open_files_on_single_click) {
                1
            } else {
                2
            };
        let module_path = module.map(|m| PathBuf::from(&m.path));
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
                if e.click_count() == 2
                    && let Some(path) = &module_path
                {
                    cx.emit(FileAction::File(PathAction::Open, path.clone()));
                } else if e.click_count() == clicks_to_activate {
                    this.activate(w, cx);
                }
                cx.notify();
            }));
        if let Some(module) = module {
            let can_open = module.current_oid.is_some();
            let expanded = self.is_expanded(&module.path);
            let name = match &self.rows[index] {
                TreeRow::Folder { name, .. } => name,
                TreeRow::File { .. } => &module.path,
            };
            let badge = if module.conflicted {
                Some(tr("Conflicted", "有冲突"))
            } else if let Some(oid) = &module.current_oid {
                (oid != &module.expected_oid).then(|| short_oid(oid))
            } else {
                Some(tr("Not initialized", "未初始化"))
            };
            let owner = cx.weak_entity();
            let open = path.to_owned();
            let update = module.path.clone();
            let update_label = if can_open {
                tr("Update Submodule", "更新子模块")
            } else {
                tr("Initialize Submodule", "初始化子模块")
            };
            return base
                .aria_label(module.path.clone())
                .pl(px(if expandable { 26. } else { 43. }) + px(depth as f32 * 18.))
                .when(expandable, |row| {
                    row.aria_expanded(expanded).child(
                        icon(if expanded {
                            Glyph::ChevronDown
                        } else {
                            Glyph::ChevronRight
                        })
                        .size(px(13.)),
                    )
                })
                .child(icon(Glyph::FolderGit2).text_color(p.accent))
                .child(
                    label(name.clone())
                        .id(("project-module", index))
                        .test_support(),
                )
                .when_some(badge, |row, text| {
                    row.child(key_label(format!("[{text}]"), cx))
                })
                .context_menu(move |menu, _, _| {
                    let open = open.clone();
                    let update = update.clone();
                    menu.item(
                        menu_item(
                            &owner,
                            tr("Open Submodule", "打开子模块"),
                            move |_, _, cx| {
                                cx.emit(FileAction::File(PathAction::Open, open.clone()))
                            },
                        )
                        .disabled(!can_open),
                    )
                    .item(menu_item(&owner, update_label, move |_, _, cx| {
                        cx.emit(FileAction::UpdateModule(update.clone()))
                    }))
                })
                .into_any_element();
        }
        match &self.rows[index] {
            TreeRow::Folder {
                path, name, depth, ..
            } => base
                .aria_label(path.clone())
                .aria_expanded(self.is_expanded(path))
                .pl(px(26. + *depth as f32 * 18.))
                .child(
                    icon(if self.is_expanded(path) {
                        Glyph::ChevronDown
                    } else {
                        Glyph::ChevronRight
                    })
                    .size(px(13.)),
                )
                .child(icon(Glyph::Folder).text_color(p.muted))
                .child(label(name.clone()))
                .into_any_element(),
            TreeRow::File { index: file, depth } => {
                let path = self.matched_path(*file).to_owned();
                let name = if prefs(cx).flat_files || !self.search.read(cx).value().is_empty() {
                    path.to_string_lossy()
                } else {
                    path.file_name().unwrap_or_default().to_string_lossy()
                };
                let working = self.revision.is_none();
                let owner = cx.weak_entity();
                base.aria_label(path.to_string_lossy().into_owned())
                    .pl(px(43. + *depth as f32 * 18.))
                    .when(!prefs(cx).hide_project_file_icons, |el| {
                        el.child(file_icon(&name, cx))
                    })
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
                        let history = path.clone();
                        let blame = path.clone();
                        let compare = path.clone();
                        let mut menu = menu
                            .item(menu_item(
                                &owner,
                                tr("Open File", "打开文件"),
                                move |_, _, cx| {
                                    cx.emit(FileAction::File(PathAction::Open, open.clone()))
                                },
                            ))
                            .item(menu_item(
                                &owner,
                                tr("File History", "文件历史"),
                                move |_, _, cx| {
                                    cx.emit(FileAction::File(PathAction::History, history.clone()))
                                },
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Annotate", "逐行注释"),
                                move |_, _, cx| {
                                    cx.emit(FileAction::File(PathAction::Blame, blame.clone()))
                                },
                            ))
                            .item(menu_item(
                                &owner,
                                tr("Compare with Revision…", "与修订版本比较…"),
                                move |_, _, cx| {
                                    cx.emit(FileAction::File(PathAction::Compare, compare.clone()))
                                },
                            ));
                        if working {
                            menu = menu.item(menu_item(
                                &owner,
                                tr("Compare with Clipboard", "与剪贴板比较"),
                                move |_, _, cx| {
                                    cx.emit(FileAction::File(PathAction::Clipboard, path.clone()))
                                },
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
        let directory = std::env::var_os("HOME")
            .and_then(|home| self.root.strip_prefix(home).ok())
            .map(|relative| Path::new("~").join(relative))
            .unwrap_or_else(|| self.root.clone())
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
                if !this.focus.is_focused(w) {
                    return;
                }
                let key = &e.keystroke;
                let text = key.key_char.as_deref().unwrap_or(&key.key);
                if !key.modifiers.platform
                    && !key.modifiers.control
                    && !key.modifiers.alt
                    && text.chars().count() == 1
                    && !text.chars().any(char::is_control)
                {
                    this.search(true, w, cx);
                    this.search
                        .update(cx, |input, cx| input.set_value(text.to_owned(), w, cx));
                    this.selected = Some(0);
                    this.layout(cx);
                    cx.stop_propagation();
                    return;
                }
                if !this.root_open {
                    return;
                }
                let next = match key.key.as_str() {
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
                                .when(p.glass, |field| field.bg(p.paper))
                                .small()
                                .id("find-project-file")
                                .cleanable(true)
                                .aria_label(tr("Find File", "查找文件"))
                                .prefix(icon(Glyph::Search)),
                        ),
                )
            })
            .child(
                div().px(px(11.)).flex_shrink_0().child(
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
                        .hover(|row| row.bg(p.hover))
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
                                .when(!prefs(cx).hide_project_root_path, |el| {
                                    el.max_w(relative(0.45))
                                })
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .when(!prefs(cx).hide_project_root_path, |row| {
                            row.child(
                                label(directory)
                                    .text_color(p.muted)
                                    .ml(px(3.))
                                    .flex_1()
                                    .text_ellipsis_start(),
                            )
                        })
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
                el.child(div().flex_1().min_h_0().px(px(11.)).child(list))
            })
    }
}
