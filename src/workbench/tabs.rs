use std::sync::Arc;

use bushlark_core::{
    ChangeAction, CommandError, ConflictFile, FileRevision, HistoryFilters, HistoryRef, Whitespace,
    WorkingCopy, WorktreeSession,
};
use gpui_kit::component::{
    Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Editor, EditorState},
    notification::Notification,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    Workbench, WorkbenchEvent,
    blame::{AnnotatedFile, Blame, BlameEvent},
    diff::{CompareEvent, Comparison, Content, IndexEditor, Navigation, Origin, SaveIndex},
    history::{BranchComparison, BranchEvent},
    merge::MergeEditor,
    rebase::RebaseEditor,
};
use crate::settings::{Settings, language, prefs, save_settings};
use crate::shortcuts::CloseTab;
use crate::ui::{
    form::Form,
    icon, label, short_oid,
    theme::{Region, palette},
    tool,
};

#[derive(Default)]
pub(super) struct LogTab {
    project_log: bool,
    filters: HistoryFilters,
    scope: Option<String>,
    bookmarks_only: bool,
    query: SharedString,
    selected: Option<(usize, String)>,
}

pub(super) enum Document {
    Index {
        title: String,
        editor: Entity<IndexEditor>,
    },
    Branches {
        title: String,
        comparison: Entity<BranchComparison>,
    },
    Diff(Entity<Comparison>),
    Snapshot {
        file: FileRevision,
        editor: Entity<EditorState>,
    },
    Picture {
        path: String,
        revision: Option<String>,
        image: Arc<Image>,
    },
    Blame(Entity<Blame>),
    Edit {
        file: WorkingCopy,
        editor: Entity<EditorState>,
    },
    Merge {
        file: Arc<ConflictFile>,
        editor: Entity<MergeEditor>,
    },
    Rebase(Entity<RebaseEditor>),
}

impl Document {
    fn editor_id(&self) -> Option<EntityId> {
        match self {
            Self::Edit { editor, .. } => Some(editor.entity_id()),
            Self::Index { editor, .. } => Some(editor.entity_id()),
            Self::Merge { editor, .. } => Some(editor.entity_id()),
            Self::Rebase(editor) => Some(editor.entity_id()),
            _ => None,
        }
    }

    pub(super) fn title(&self, cx: &App) -> String {
        let tr = language(cx);
        match self {
            Self::Branches { title, .. } => title.clone(),
            Self::Diff(view) => view.read(cx).content.title.clone(),
            Self::Index { title, .. } => format!("{}  {title}", tr("Index", "暂存区")),
            Self::Snapshot { file, .. } => format!("{}  {}", file.path, short_oid(&file.oid)),
            Self::Picture { path, revision, .. } => match revision {
                Some(oid) => format!("{path}  {}", short_oid(oid)),
                None => path.clone(),
            },
            Self::Blame(view) => format!("{}  {}", tr("Blame", "注释"), view.read(cx).current.path),
            Self::Edit { file, .. } => format!("{}  {}", tr("Edit", "编辑"), file.path),
            Self::Merge { file, .. } => format!("{}  {}", tr("Merge", "合并"), file.path),
            Self::Rebase(_) => tr("Interactive Rebase", "交互式变基").into(),
        }
    }
    pub(super) fn needs_confirmation(&self, cx: &App) -> bool {
        match self {
            Self::Edit { file, editor } => editor.read(cx).value().as_str() != file.text,
            Self::Index { editor, .. } => editor.read(cx).dirty(cx),
            Self::Merge { .. } | Self::Rebase(_) => true,
            _ => false,
        }
    }

    pub(super) fn wide(&self) -> bool {
        matches!(
            self,
            Self::Merge { .. } | Self::Rebase(_) | Self::Branches { .. } | Self::Index { .. }
        )
    }
}

pub(super) struct Detached {
    pub handle: Option<AnyWindowHandle>,
    pub view: Entity<Comparison>,
}

impl Render for Detached {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .text_size(px(13.))
            .font_family(Region::Interface.font(cx))
            .on_action(|_: &CloseTab, w, _| w.remove_window())
            .child(self.view.clone())
    }
}

impl Workbench {
    pub(super) fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        self.active_tab = Some(index);
        self.compact_pane = super::CompactPane::Tools;
        match tab {
            Document::Diff(view) => view.update(cx, |v, cx| v.focus(window, cx)),
            Document::Edit { editor, .. } => editor.focus_handle(cx).focus(window, cx),
            Document::Index { editor, .. } if Some(editor.entity_id()) != self.saving_editor => {
                editor.focus_handle(cx).focus(window, cx)
            }
            _ => self.focus.focus(window, cx),
        }
        cx.notify();
    }

    pub(super) fn open_tab(&mut self, tab: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.push(tab);
        self.select_tab(self.tabs.len() - 1, window, cx);
    }

    pub(super) fn show_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active_tab = None;
        self.log.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn new_log_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.log_tabs.push(LogTab::default());
        self.activate_log(self.log_tabs.len() - 1, w, cx);
        self.show_log(w, cx);
    }

    pub(super) fn activate_log(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.active_log == index {
            return;
        }
        self.log_tabs[self.active_log] = LogTab {
            project_log: self.project_log,
            filters: std::mem::take(&mut self.log.filters),
            scope: self.log.scope.take(),
            bookmarks_only: self.log.bookmarks_only,
            query: self.log.search.read(cx).value(),
            selected: self
                .log
                .restore_selection
                .take()
                .or_else(|| self.log.selected.zip(self.log.selected_oid())),
        };
        self.active_log = index;
        let next = std::mem::take(&mut self.log_tabs[index]);
        self.project_log = next.project_log;
        self.log.filters = next.filters;
        self.log.scope = next.scope.filter(|id| {
            id.starts_with("revision:") || self.data.references.iter().any(|r| r.id == *id)
        });
        self.log.bookmarks_only = next.bookmarks_only;
        self.log
            .search
            .update(cx, |input, cx| input.set_value(next.query, w, cx));
        self.log.page = None;
        self.log.details = None;
        self.log.identity = None;
        self.log.file = None;
        self.log.selected = None;
        self.log.compare = None;
        self.log.restore_selection = next.selected;
        self.log.scroll = UniformListScrollHandle::new();
        self.load_log(false, w, cx);
    }

    pub(super) fn close_log_tab(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.active_log == index {
            self.activate_log(index - 1, w, cx);
        } else if index < self.active_log {
            self.active_log -= 1;
        }
        self.log_tabs.remove(index);
        cx.notify();
    }

    pub(super) fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if let Some(editor_id) = tab.editor_id()
            && tab.needs_confirmation(cx)
        {
            if Some(editor_id) == self.saving_editor {
                return;
            }
            let tr = language(cx);
            let owner = cx.weak_entity();
            Form::new(tr("Discard edits?", "放弃编辑？"), tr("Discard", "放弃"))
                .danger()
                .note(tab.title(cx))
                .open(window, cx, move |_, w, cx| {
                    let _ = owner.update(cx, |this, cx| this.close_editor(editor_id, w, cx));
                    true
                });
        } else {
            self.remove_tab(index, window, cx);
        }
    }

    fn close_editor(&mut self, editor: EntityId, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.editor_id() == Some(editor))
        {
            self.remove_tab(index, w, cx);
        }
    }

    pub(super) fn save_and_close(
        &mut self,
        editor: EntityId,
        label: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&WorktreeSession) -> Result<(), CommandError> + Send + 'static,
    ) {
        if self.busy.is_some() || !self.tabs.iter().any(|tab| tab.editor_id() == Some(editor)) {
            return;
        }
        self.saving_editor = Some(editor);
        self.focus.focus(w, cx);
        self.write_then(label, w, cx, work, move |this, (), w, cx| {
            this.close_editor(editor, w, cx);
        });
    }

    pub(super) fn remove_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if self.preview_tab() == Some(index) {
            self.change_tree.preview = None;
        }
        self.tabs.remove(index);
        match self.active_tab {
            Some(active) if active == index && !self.tabs.is_empty() => {
                self.select_tab(index.min(self.tabs.len() - 1), window, cx)
            }
            Some(active) if active == index => self.show_log(window, cx),
            Some(active) if active > index => self.active_tab = Some(active - 1),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn tab_bar(&self, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        h_flex()
            .id("tab-bar")
            .overflow_x_scroll()
            .w_full()
            .h(px(39.))
            .px(px(6.))
            .flex_shrink_0()
            .gap_1()
            .children(self.log_tabs.iter().enumerate().map(|(index, tab)| {
                let current = self.active_log == index;
                let active = current && self.active_tab.is_none();
                let scope = if current {
                    self.scope_name(cx)
                } else if tab.project_log
                    && tab.filters.path.is_none()
                    && crate::workspace::Projects::roots(cx).len() > 1
                {
                    tr("All Repositories", "全部仓库").to_owned()
                } else {
                    self.log_title(tab.scope.as_deref(), tab.filters.all_branches, cx)
                };
                let title = format!("{}: {scope}", tr("Log", "提交记录"));
                let id = if index == 0 {
                    ElementId::from("tab-log")
                } else {
                    ("tab-log", index).into()
                };
                h_flex()
                    .id(id)
                    .role(Role::Tab)
                    .aria_label(title.clone())
                    .aria_selected(active)
                    .h(px(28.))
                    .flex_shrink_0()
                    .px(px(7.))
                    .gap(px(6.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if active { p.line } else { transparent_black() })
                    .cursor_pointer()
                    .when_else(
                        active,
                        |el| el.bg(p.hover),
                        |el| el.hover(|el| el.bg(p.hover)),
                    )
                    .child(icon(Glyph::GitBranch).size(px(14.)).text_color(p.muted))
                    .child(label(title).max_w(px(190.)).text_size(px(13.)))
                    .when(index > 0, |el| {
                        el.child(
                            tool(
                                ("close-log", index),
                                Glyph::X,
                                tr("Close Log Tab", "关闭日志标签页"),
                            )
                            .xsmall()
                            .on_click(cx.listener(
                                move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.close_log_tab(index, w, cx);
                                },
                            )),
                        )
                    })
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.activate_log(index, w, cx);
                        this.show_log(w, cx);
                    }))
                    .test_support()
            }))
            .children(self.tabs.iter().enumerate().map(|(i, tab)| {
                let active = self.active_tab == Some(i);
                let glyph = match tab {
                    Document::Branches { .. } => Glyph::GitCompareArrows,
                    Document::Diff(view) if self.change_tree.preview == Some(view.entity_id()) => {
                        Glyph::Eye
                    }
                    Document::Diff(_) => Glyph::FileDiff,
                    Document::Index { .. } => Glyph::Columns3,
                    Document::Snapshot { .. } => Glyph::FileText,
                    Document::Picture { .. } => Glyph::FileImage,
                    Document::Blame(_) => Glyph::FileClock,
                    Document::Edit { .. } => Glyph::FilePen,
                    Document::Merge { .. } => Glyph::GitMerge,
                    Document::Rebase(_) => Glyph::ListOrdered,
                };
                h_flex()
                    .id(("tab", i))
                    .h(px(26.))
                    .flex_shrink_0()
                    .pl_2()
                    .pr_1()
                    .gap_1()
                    .rounded(px(5.))
                    .when_else(
                        active,
                        |el| el.bg(p.accent_light).text_color(p.accent),
                        |el| el.hover(|el| el.bg(p.hover)),
                    )
                    .cursor_pointer()
                    .child(icon(glyph))
                    .child(label(tab.title(cx)).max_w(px(194.)).text_ellipsis_start())
                    .child(
                        tool(("close-tab", i), Glyph::X, tr("Close  ⌘W", "关闭  ⌘W"))
                            .xsmall()
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.close_tab(i, w, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.select_tab(i, w, cx)))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, w, cx| this.close_tab(i, w, cx)),
                    )
            }))
            .into_any_element()
    }

    pub(super) fn active_document(&self, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(active) = self.active_tab else {
            return self.log_workspace(w, cx);
        };
        if let Some(saving) = self.saving_editor
            && self.tabs[active].editor_id() == Some(saving)
        {
            return v_flex()
                .id("saving-editor")
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new())
                .child(self.busy.clone().unwrap_or_default())
                .into_any_element();
        }
        match &self.tabs[active] {
            Document::Branches { comparison, .. } => comparison.clone().into_any_element(),
            Document::Snapshot { editor, .. } => Editor::new(editor)
                .readonly(true)
                .size_full()
                .appearance(false)
                .bordered(false)
                .into_any_element(),
            Document::Picture { image, .. } => div()
                .size_full()
                .p_4()
                .child(
                    img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
            Document::Diff(view) => view.clone().into_any_element(),
            Document::Index { editor, .. } => editor.clone().into_any_element(),
            Document::Merge { editor, .. } => editor.clone().into_any_element(),
            Document::Rebase(editor) => editor.clone().into_any_element(),
            Document::Edit { file, editor } => {
                let tr = language(cx);
                let path = file.path.clone();
                let blame = file.path.clone();
                v_flex()
                    .size_full()
                    .child(
                        h_flex()
                            .px_3()
                            .h(px(36.))
                            .gap_2()
                            .child(label(file.path.clone()).flex_1())
                            .child(
                                tool(
                                    "edit-history",
                                    Glyph::FileClock,
                                    tr("History of Selected Lines in HEAD", "查看 HEAD 对应行历史"),
                                )
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.selection_history(w, cx)),
                                ),
                            )
                            .child(
                                tool("edit-blame", Glyph::UserRound, tr("Annotate", "逐行注释"))
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.annotate(blame.clone(), None, w, cx)
                                    })),
                            )
                            .child(
                                tool(
                                    "edit-compare",
                                    Glyph::GitCompare,
                                    tr("Compare with Revision", "与修订版本比较"),
                                )
                                .on_click(cx.listener(
                                    move |this, _, w, cx| {
                                        this.compare_file(path.clone(), None, w, cx)
                                    },
                                )),
                            )
                            .child(
                                Button::new("save-file")
                                    .small()
                                    .primary()
                                    .label(tr("Save", "保存"))
                                    .disabled(self.busy.is_some())
                                    .on_click(cx.listener(|this, _, w, cx| this.save_file(w, cx))),
                            ),
                    )
                    .child(
                        div().min_h_0().flex_1().child(
                            Editor::new(editor)
                                .size_full()
                                .appearance(false)
                                .bordered(false),
                        ),
                    )
                    .into_any_element()
            }
            Document::Blame(view) => view.clone().into_any_element(),
        }
    }

    pub(super) fn open_diff(&mut self, content: Content, w: &mut Window, cx: &mut Context<Self>) {
        self.show_comparison(content, false, w, cx);
    }

    fn diff_navigation(&self, source: &Origin) -> Option<Navigation> {
        if let Some((id, _)) = source.local_file() {
            let status = &self.data.status;
            return Some(Navigation {
                index: status.files.iter().position(|f| f.id == id)?,
                count: status.files.len(),
                base: status.head.oid().map(|oid| short_oid(oid).to_owned()),
            });
        }
        let Origin::Commit { oid, path } = source else {
            return None;
        };
        let details = self.log.details.as_ref().filter(|d| d.oid == *oid)?;
        Some(Navigation {
            index: details.files.iter().position(|f| f.path == *path)?,
            count: details.files.len(),
            base: details
                .base_oid
                .as_deref()
                .map(|oid| short_oid(oid).to_owned()),
        })
    }

    fn show_comparison(
        &mut self,
        content: Content,
        preview: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.check_selection(&content, w, cx);
        let navigation = self.diff_navigation(&content.source);
        let detached = !preview && prefs(cx).detached;
        if !detached {
            let existing = self.tabs.iter().position(|tab| match tab {
                Document::Diff(view) => view.read(cx).content.same_target(&content),
                _ => false,
            });
            let target = if preview {
                existing.or_else(|| self.preview_tab())
            } else {
                existing
            };
            if let Some(index) = target {
                if let Document::Diff(view) = &self.tabs[index] {
                    view.update(cx, |view, cx| {
                        view.navigation = navigation;
                        view.replace(content, cx);
                    });
                }
                if preview {
                    self.active_tab = Some(index);
                } else {
                    if self.preview_tab() == Some(index) {
                        self.change_tree.preview = None;
                    }
                    self.select_tab(index, w, cx);
                }
                return;
            }
        }
        let view =
            cx.new(|cx| Comparison::new(content, navigation, detached, self.checked.clone(), cx));
        cx.subscribe_in(&view, w, Self::diff_event).detach();
        if detached {
            self.detach_view(view, cx);
        } else if preview {
            self.change_tree.preview = Some(view.entity_id());
            self.active_tab = Some(self.tabs.len());
            self.tabs.push(Document::Diff(view));
        } else {
            self.open_tab(Document::Diff(view), w, cx);
        }
    }

    fn detach_view(&mut self, view: Entity<Comparison>, cx: &mut Context<Self>) {
        view.update(cx, |v, cx| {
            v.detached = true;
            cx.notify()
        });
        let title = format!(
            "{} — {}",
            view.read(cx).content.title,
            self.session.root().display()
        );
        if let Some(host) = &self.detached {
            host.update(cx, |slot, cx| {
                slot.view = view.clone();
                cx.notify();
            });
            let Some(handle) = host.read(cx).handle else {
                return;
            };
            let replaced = handle.update(cx, |_, window, cx| {
                window.set_window_title(&title);
                view.update(cx, |v, cx| v.focus(window, cx));
                if !crate::driver_mode() {
                    window.activate_window();
                }
            });
            if replaced.is_ok() {
                return;
            }
        }
        let host = cx.new(|_| Detached { view, handle: None });
        self.detached = Some(host.clone());
        let mut options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1090.), px(730.)),
                cx,
            ))),
            window_min_size: Some(size(px(540.), px(380.))),
            ..Default::default()
        };
        if crate::driver_mode() {
            options.show = false;
            options.focus = false;
        }
        let id = host.entity_id();
        let owner = cx.weak_entity();
        let root = self.session.root().display().to_string();
        let create = gpui_kit::open_window(options, cx, move |window, cx| {
            host.update(cx, |slot, cx| {
                slot.handle = Some(window.window_handle());
                window.set_window_title(&format!("{} — {root}", slot.view.read(cx).content.title));
                slot.view.update(cx, |view, cx| view.focus(window, cx));
            });
            window.on_window_should_close(cx, move |_, cx| {
                let _ = owner.update(cx, |this, _| {
                    if this.detached.as_ref().is_some_and(|v| v.entity_id() == id) {
                        this.detached = None;
                    }
                });
                true
            });
            host
        });
        cx.spawn(async move |this, cx| match create.await {
            Ok((handle, host)) => {
                if !this
                    .read_with(cx, |repo, _| repo.detached.as_ref() == Some(&host))
                    .unwrap_or(false)
                {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
            }
            Err(e) => {
                let _ = this.update(cx, |repo, cx| {
                    if repo.detached.as_ref().is_some_and(|v| v.entity_id() == id) {
                        repo.detached = None;
                    }
                    repo.console.push(e.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn diff_event(
        &mut self,
        view: &Entity<Comparison>,
        event: &CompareEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = view.clone();
        let origin = view.read(cx).content.source.clone();
        let title = view.read(cx).content.title.clone();
        let detached = view.read(cx).detached;
        if detached && !self.active && !matches!(event, CompareEvent::Close) {
            let event = event.clone();
            cx.emit(WorkbenchEvent::Activate);
            cx.defer_in(w, move |this, w, cx| {
                if this.active && !w.has_active_dialog(cx) {
                    this.diff_event(&view, &event, w, cx);
                }
            });
            return;
        }
        match event {
            CompareEvent::Close | CompareEvent::Move => {
                let moving = matches!(event, CompareEvent::Move);
                if detached {
                    if let Some(handle) = self.detached.take().and_then(|host| host.read(cx).handle)
                    {
                        let _ = handle.update(cx, |_, w, _| w.remove_window());
                    }
                    if moving {
                        view.update(cx, |v, cx| {
                            v.detached = false;
                            cx.notify()
                        });
                        self.open_tab(Document::Diff(view), w, cx);
                    }
                } else if let Some(index) = self
                    .tabs
                    .iter()
                    .position(|tab| matches!(tab,Document::Diff(v) if *v==view))
                {
                    self.remove_tab(index, w, cx);
                    if moving {
                        self.detach_view(view, cx);
                    }
                }
                if moving {
                    cx.global_mut::<Settings>()
                        .update_preferences(|p| p.detached = !detached);
                    save_settings(w, cx);
                }
            }
            CompareEvent::Export => self.export_patch(view.read(cx).patch().to_owned(), w, cx),
            CompareEvent::History => {
                let path = match origin {
                    Origin::Commit { path, .. } => path,
                    _ => title,
                };
                self.file_history(path, w, cx);
            }
            CompareEvent::Blame => match origin {
                Origin::Commit { oid, path } => self.annotate(path, Some(oid), w, cx),
                _ => self.annotate(title, None, w, cx),
            },
            CompareEvent::File(forward) => self.step_file(Some(&origin), *forward, w, cx),
            CompareEvent::EditIndex => {
                if let Origin::Change { diff, .. } = origin {
                    if let Some(index) = self.tabs.iter().position(|tab| {
                        matches!(tab, Document::Index { editor, .. }
                            if editor.read(cx).file.file_id == diff.file_id)
                    }) {
                        self.select_tab(index, w, cx);
                        return;
                    }
                    let editor = cx.new(|cx| IndexEditor::new(&title, diff, w, cx));
                    cx.subscribe_in(&editor, w, |this, editor, SaveIndex(text), w, cx| {
                        let file = editor.read(cx).file.clone();
                        let text = text.clone();
                        this.save_and_close(
                            editor.entity_id(),
                            "git update-index",
                            w,
                            cx,
                            move |s| s.save_index_text(&file, &text),
                        );
                    })
                    .detach();
                    self.open_tab(Document::Index { title, editor }, w, cx);
                }
            }
            CompareEvent::Edit => {
                if let Origin::Change { diff, .. } = origin {
                    self.edit_file(diff.file_id.clone(), w, cx);
                }
            }
            CompareEvent::Apply(action, selection) => {
                if let Origin::Change { diff, .. } = origin {
                    if *action == ChangeAction::Discard {
                        let owner = cx.weak_entity();
                        let selected = selection.clone();
                        let tr = language(cx);
                        Form::new(
                            tr("Discard selected changes?", "还原所选更改？"),
                            tr("Discard", "还原"),
                        )
                        .note(self.session.root().join(title).display().to_string())
                        .danger()
                        .open(w, cx, move |_, w, cx| {
                            let diff = diff.clone();
                            let selected = selected.clone();
                            let _ = owner.update(cx, |this, cx| {
                                if !this.active {
                                    return;
                                }
                                this.write("git apply --reverse", w, cx, move |session| {
                                    session.apply_selections(
                                        ChangeAction::Discard,
                                        &diff,
                                        &selected,
                                    )
                                })
                            });
                            true
                        });
                    } else {
                        let action = *action;
                        let selection = selection.clone();
                        self.write("git apply --cached", w, cx, move |s| {
                            s.apply_selections(action, &diff, &selection)
                        });
                    }
                }
            }
            CompareEvent::Whole(action) => {
                if let Origin::Change { diff, .. } = origin {
                    self.file_action(*action, diff.file_id.clone(), w, cx);
                }
            }
        }
    }

    fn check_selection(&self, content: &Content, w: &mut Window, cx: &mut Context<Self>) {
        if let Origin::Change { diff, .. } = &content.source
            && self.checked.update(cx, |selection, cx| {
                let stale = selection.invalidate(diff);
                if stale {
                    cx.notify();
                }
                stale
            })
        {
            let tr = language(cx);
            w.push_notification(
                Notification::warning(format!(
                    "{}  {}",
                    content.title,
                    tr(
                        "File changed. Select changes again.",
                        "文件已变化，请重新选择改动。"
                    )
                )),
                cx,
            );
        }
    }

    pub(super) fn refresh_comparisons(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut views = self
            .tabs
            .iter()
            .filter_map(|tab| match tab {
                Document::Diff(v) => Some(v.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if let Some(host) = &self.detached {
            views.push(host.read(cx).view.clone());
        }
        for view in views {
            let content = &view.read(cx).content;
            let path = content.title.clone();
            let snapshot_id = self.snapshot_id;
            if let Some((file_id, staged)) = content.source.local_file() {
                let files = &self.data.status.files;
                let file = files.iter().find(|f| f.id == file_id).or_else(|| {
                    let mut matching = files.iter().filter(|f| f.path == path);
                    let first = matching.next()?;
                    matching.next().is_none().then_some(first)
                });
                let original = file_id.to_owned();
                let Some(file) = file else {
                    if !matches!(content.source, Origin::Clean { .. }) {
                        let clean = Origin::Clean {
                            file_id: original,
                            staged,
                        };
                        view.update(cx, |v, cx| {
                            v.replace(Content::patch(path, String::new(), clean), cx)
                        });
                    }
                    continue;
                };
                let id = file.id.clone();
                self.query(
                    w,
                    cx,
                    move |s| Self::change_content(s, path, &id, staged),
                    move |this, data, w, cx| {
                        let current = view.read(cx).content.source.local_file();
                        if this.snapshot_id != snapshot_id
                            || current != Some((original.as_str(), staged))
                        {
                            return;
                        }
                        this.check_selection(&data, w, cx);
                        let navigation = this.diff_navigation(&data.source);
                        view.update(cx, |v, cx| {
                            v.navigation = navigation;
                            v.replace(data, cx);
                        });
                    },
                );
            } else if matches!(content.source, Origin::Combined) {
                self.query(
                    w,
                    cx,
                    move |s| {
                        Ok(Content::patch(
                            path,
                            s.combined_changes()?,
                            Origin::Combined,
                        ))
                    },
                    move |this, data, _, cx| {
                        if this.snapshot_id == snapshot_id {
                            view.update(cx, |v, cx| v.replace(data, cx));
                        }
                    },
                );
            }
        }
    }

    fn change_content(
        s: &WorktreeSession,
        path: String,
        id: &str,
        staged: bool,
    ) -> Result<Content, CommandError> {
        let diff = Arc::new(s.read_diff(id)?);
        let format = super::files::picture_format(std::path::Path::new(&path));
        let content = Content::change(path, diff.clone(), staged);
        if let Some(format) = format {
            return Ok(content.with_pictures(format, s.change_bytes(&diff)?));
        }
        Ok(content)
    }

    pub(super) fn preview_tab(&self) -> Option<usize> {
        let id = self.change_tree.preview?;
        self.tabs
            .iter()
            .position(|tab| matches!(tab, Document::Diff(view) if view.entity_id() == id))
    }

    pub(super) fn open_change(
        &mut self,
        id: String,
        staged: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_file = Some(id);
        self.selected_staged = staged;
        self.load_change(false, w, cx);
    }

    pub(super) fn load_change(&mut self, preview: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_file.clone() else {
            return;
        };
        let Some(file) = self.data.status.files.iter().find(|f| f.id == id) else {
            return;
        };
        if file.unmerged {
            if !preview {
                self.resolve_file(id, w, cx);
            }
            return;
        }
        let path = file.path.clone();
        let staged = self.selected_staged;
        self.query(
            w,
            cx,
            move |s| Self::change_content(s, path, &id, staged),
            move |this, content, w, cx| {
                let Some((id, side)) = content.source.local_file() else {
                    return;
                };
                if this.selected_file.as_deref() != Some(id) || this.selected_staged != staged {
                    return;
                }
                if preview
                    && (!prefs(cx).preview_diff
                        || !this.changes_focus.is_focused(w)
                        || !this.active)
                {
                    return;
                }
                this.selected_staged = side;
                this.show_comparison(content, preview, w, cx);
            },
        );
    }

    pub(super) fn open_commit_file(
        &mut self,
        index: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(details) = &self.log.details else {
            return;
        };
        let Some(file) = details.files.get(index) else {
            return;
        };
        self.log.file = Some(index);
        let (history, oid, id, path) = (
            details.history_id.clone(),
            details.oid.clone(),
            file.file_id.clone(),
            file.path.clone(),
        );
        let base = details.base_oid.clone();
        let original = file.old_path.clone().unwrap_or_else(|| path.clone());
        let status = file.status;
        self.query(
            w,
            cx,
            move |s| {
                let content =
                    Content::commit(path.clone(), s.read_commit_diff(&history, &oid, &id)?);
                if let Some(format) = super::files::picture_format(std::path::Path::new(&path)) {
                    let before = base
                        .filter(|_| status != 'A')
                        .map(|base| s.revision_file(&base, std::path::Path::new(&original)))
                        .transpose()?;
                    let after = (status != 'D')
                        .then(|| s.revision_file(&oid, std::path::Path::new(&path)))
                        .transpose()?;
                    return Ok(content.with_pictures(format, [before, after, None]));
                }
                Ok(content)
            },
            |this, content, w, cx| this.open_diff(content, w, cx),
        );
    }

    pub(super) fn open_selected_diff(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.changes_focus.is_focused(w)
            && let Some(id) = self.selected_file.clone()
        {
            self.open_change(id, self.selected_staged, w, cx);
        } else if let Some(index) = self.log.file {
            self.open_commit_file(index, w, cx);
        } else if let Some(oid) = self.log.selected_oid() {
            self.open_commit_patch(oid, w, cx);
        }
    }

    pub(super) fn step_file(
        &mut self,
        origin: Option<&Origin>,
        forward: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = |index: usize, n: usize| {
            if forward {
                (index + 1) % n
            } else {
                (index + n - 1) % n
            }
        };
        let local = origin.and_then(Origin::local_file).or_else(|| {
            self.changes_focus
                .is_focused(w)
                .then_some((self.selected_file.as_deref()?, self.selected_staged))
        });
        if let Some((id, staged)) = local {
            let files = &self.data.status.files;
            let Some(i) = files.iter().position(|file| file.id == id) else {
                return;
            };
            let next = &files[step(i, files.len())];
            self.open_change(next.id.clone(), staged, w, cx);
        } else if let Some(details) = &self.log.details
            && !details.files.is_empty()
        {
            let index = match origin {
                Some(Origin::Commit { oid, path }) if *oid == details.oid => {
                    details.files.iter().position(|file| &file.path == path)
                }
                None => self.log.file,
                _ => return,
            };
            self.open_commit_file(step(index.unwrap_or(0), details.files.len()), w, cx);
        }
    }

    pub(super) fn open_commit_patch(&self, oid: String, w: &mut Window, cx: &mut Context<Self>) {
        self.query(
            w,
            cx,
            move |s| {
                Ok(Content::patch(
                    short_oid(&oid).to_owned(),
                    s.commit_patch(&oid)?,
                    Origin::ReadOnly,
                ))
            },
            |this, content, w, cx| this.open_diff(content, w, cx),
        );
    }

    pub(super) fn compare(
        &self,
        from: String,
        to: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let label = format!(
            "{} ↔ {}",
            short_oid(&from),
            to.as_deref()
                .map(short_oid)
                .unwrap_or(tr("Working Tree", "工作树"))
        );
        self.query(
            w,
            cx,
            move |s| {
                Ok(Content::patch(
                    label,
                    s.compare(&from, to.as_deref(), None, Whitespace::Exact)?,
                    Origin::ReadOnly,
                ))
            },
            |this, content, w, cx| this.open_diff(content, w, cx),
        );
    }

    pub(super) fn combined(&self, w: &mut Window, cx: &mut Context<Self>) {
        let title = language(cx)("All Changes", "所有变更");
        self.query(
            w,
            cx,
            move |s| {
                Ok(Content::patch(
                    title.into(),
                    s.combined_changes()?,
                    Origin::Combined,
                ))
            },
            |this, content, w, cx| this.open_diff(content, w, cx),
        );
    }

    pub(super) fn compare_branches(
        &self,
        reference: HistoryRef,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let local = self.branch.clone();
        let other = reference.name;
        let title = format!("{local} ↔ {other}");
        self.query(
            w,
            cx,
            move |s| s.branch_comparison("HEAD", &reference.oid),
            move |this, [left, right], w, cx| {
                let comparison =
                    cx.new(|cx| BranchComparison::new([(local, left), (other, right)], w, cx));
                cx.subscribe_in(&comparison, w, |this, _, event, w, cx| match event {
                    BranchEvent::Show(oid) => this.open_commit_patch(oid.clone(), w, cx),
                    BranchEvent::Locate(oid) => this.navigate_to(oid.clone(), w, cx),
                    BranchEvent::Diff(a, b) => this.compare(a.clone(), Some(b.clone()), w, cx),
                })
                .detach();
                this.open_tab(Document::Branches { title, comparison }, w, cx);
            },
        );
    }

    pub(super) fn file_history(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        self.log.filters.path = Some(path);
        self.log.filters.lines = None;
        self.log.filters.follow = true;
        self.log.selected = None;
        self.show_log(w, cx);
        self.load_log(false, w, cx);
    }

    pub(super) fn annotate(
        &self,
        path: String,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.query(
            w,
            cx,
            move |s| {
                let lines = s.blame(revision.as_deref(), &path)?;
                Ok(Blame::new(
                    Arc::new(AnnotatedFile {
                        path,
                        revision,
                        lines,
                    }),
                    None,
                ))
            },
            Self::show_blame,
        );
    }

    fn show_blame(&mut self, data: Blame, w: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|_| data);
        cx.subscribe_in(&view, w, |this, _, event: &BlameEvent, w, cx| match event {
            BlameEvent::Locate(oid) => this.navigate_to(oid.clone(), w, cx),
            BlameEvent::ShowCommit(oid) => this.open_commit_patch(oid.clone(), w, cx),
            BlameEvent::Compare(target, current) => {
                let FileRevision { oid, path } = target.clone();
                let current = current.clone();
                this.query(
                    w,
                    cx,
                    move |s| {
                        let oid = s.resolve_commit(&oid)?;
                        let lines = s.blame(Some(&oid), &path)?;
                        let before = Arc::new(AnnotatedFile {
                            path,
                            revision: Some(oid),
                            lines,
                        });
                        Ok(Blame::new(current, Some(before)))
                    },
                    Self::show_blame,
                );
            }
        })
        .detach();
        self.open_tab(Document::Blame(view), w, cx);
    }

    pub(super) fn edit_file(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        self.query(w, cx, move |s| s.working_copy(&id), Self::show_editor);
    }

    pub(super) fn save_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Document::Edit { editor, .. }) = self.active_tab.map(|i| &self.tabs[i]) {
            self.save_editors(vec![editor.entity_id()], w, cx);
        }
    }

    pub(super) fn save_all(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let editors = self
            .tabs
            .iter()
            .filter_map(|tab| match tab {
                Document::Edit { editor, .. } if tab.needs_confirmation(cx) => {
                    Some(editor.entity_id())
                }
                _ => None,
            })
            .collect();
        self.save_editors(editors, w, cx);
    }

    fn save_editors(&mut self, mut editors: Vec<EntityId>, w: &mut Window, cx: &mut Context<Self>) {
        let Some((file, editor)) = std::iter::from_fn(|| editors.pop()).find_map(|id| {
            self.tabs.iter().find_map(|tab| match tab {
                Document::Edit { file, editor } if editor.entity_id() == id => Some((file, editor)),
                _ => None,
            })
        }) else {
            return;
        };
        let mut text = editor.read(cx).value().to_string();
        if file.text.contains("\r\n") && !file.text.replace("\r\n", "").contains('\n') {
            text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        let input = editor.clone();
        let file = file.clone();
        self.write_then(
            format!("Save {}", file.path),
            w,
            cx,
            move |s| {
                s.save_working_copy(&file, &text)?;
                Ok(text)
            },
            move |this, text, w, cx| {
                if let Some(Document::Edit { file, .. }) = this
                    .tabs
                    .iter_mut()
                    .find(|tab| matches!(tab,Document::Edit{editor,..} if *editor==input))
                {
                    file.text = text;
                }
                this.save_editors(editors, w, cx);
                cx.notify();
            },
        );
    }

    pub(super) fn export_patch(&self, patch: String, w: &mut Window, cx: &mut Context<Self>) {
        let select = cx.prompt_for_new_path(self.session.root(), Some("changes.patch"));
        cx.spawn_in(w, async move |_, cx| {
            let Ok(result) = select.await else { return };
            let error = match result {
                Ok(Some(path)) => {
                    cx.background_executor()
                        .spawn(
                            async move { std::fs::write(path, patch).err().map(|e| e.to_string()) },
                        )
                        .await
                }
                Ok(None) => None,
                Err(e) => Some(e.to_string()),
            };
            if let Some(error) = error {
                let _ = cx.update(|w, cx| w.push_notification(Notification::error(error), cx));
            }
        })
        .detach();
    }
}
