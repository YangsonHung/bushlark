mod document;
mod images;
mod index_editor;
mod patch;
mod split;

pub(super) use index_editor::{IndexEditor, SaveIndex};

use std::sync::Arc;

use bushlark_core::{ChangeAction, ChangeSelection, CommitDiff, FileDiff};
use gpui_kit::component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    diff::{
        Diff, DiffChangeIndicator, DiffEvent, DiffGutterMarker, DiffHoverHighlight,
        DiffHunkSeparator, DiffInlineUnit, DiffLinePosition, DiffMode, DiffSide, DiffSpanHighlight,
        DiffState,
    },
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::selection::{CommitSelection, commit_checkbox};
use crate::settings::{Settings, appearance_prefs, language, prefs, save_settings};
use crate::shortcuts::{
    CloseTab, NextChange, NextFile, PreviousChange, PreviousFile, SearchHistory, ToggleWrap,
};
use crate::ui::{
    copy_text, icon, key_label, label, menu_item, short_oid,
    theme::{Region, palette},
    tool,
};
use patch::Prepared;

#[derive(Clone)]
pub enum Origin {
    Change { diff: Arc<FileDiff>, staged: bool },
    Clean { file_id: String, staged: bool },
    Commit { oid: String, path: String },
    Combined,
    ReadOnly,
}

impl Origin {
    pub fn local_file(&self) -> Option<(&str, bool)> {
        match self {
            Self::Change { diff, staged } => Some((&diff.file_id, *staged)),
            Self::Clean { file_id, staged } => Some((file_id, *staged)),
            _ => None,
        }
    }
}

pub struct Content {
    pub title: String,
    pub source: Origin,
    patch: String,
    prepared: Prepared,
    pictures: Option<images::Versions>,
}

impl Content {
    pub fn same_target(&self, other: &Self) -> bool {
        if let (Some((a, _)), Some((b, _))) = (self.source.local_file(), other.source.local_file())
        {
            return a == b;
        }
        match (&self.source, &other.source) {
            (
                Origin::Commit { oid: left, path: a },
                Origin::Commit {
                    oid: right,
                    path: b,
                },
            ) => left == right && a == b,
            (Origin::Combined, Origin::Combined) => true,
            (Origin::ReadOnly, Origin::ReadOnly) => self.title == other.title,
            _ => false,
        }
    }
    pub fn change(path: String, diff: Arc<FileDiff>, staged: bool) -> Self {
        let staged = if diff.staged_text.is_empty() {
            false
        } else {
            staged || diff.unstaged_text.is_empty()
        };
        let (text, docs) = if staged {
            (&diff.staged_text, diff.staged_documents.as_ref())
        } else {
            (&diff.unstaged_text, diff.unstaged_documents.as_ref())
        };
        let prepared = Prepared::parse(text, docs, !diff.hunks(staged).is_empty());
        Self {
            title: path,
            patch: text.clone(),
            source: Origin::Change { diff, staged },
            prepared,
            pictures: None,
        }
    }

    pub fn commit(path: String, diff: CommitDiff) -> Self {
        let prepared = Prepared::parse(&diff.text, diff.documents.as_ref(), false);
        Self {
            title: format!("{}  {}", path, short_oid(&diff.oid)),
            source: Origin::Commit {
                oid: diff.oid,
                path,
            },
            patch: diff.text,
            prepared,
            pictures: None,
        }
    }

    pub fn patch(title: String, patch: String, source: Origin) -> Self {
        let prepared = Prepared::parse(&patch, None, false);
        Self {
            title,
            patch,
            source,
            prepared,
            pictures: None,
        }
    }
}

#[derive(Clone)]
pub enum CompareEvent {
    Apply(ChangeAction, Vec<ChangeSelection>),
    Whole(ChangeAction),
    Edit,
    EditIndex,
    Move,
    Close,
    File(bool),
    Blame,
    History,
    Export,
}

pub(super) struct Navigation {
    pub index: usize,
    pub count: usize,
    pub base: Option<String>,
}

pub struct Comparison {
    pub content: Content,
    pub detached: bool,
    checked: Entity<CommitSelection>,
    state: Entity<DiffState>,
    focus: FocusHandle,
    change: usize,
    split: split::Split,
    width: Pixels,
    pub(super) navigation: Option<Navigation>,
    find: Option<Entity<InputState>>,
    matches: Vec<DiffSpanHighlight>,
    match_index: usize,
    raw: bool,
    picture_mode: images::PictureMode,
}

impl EventEmitter<CompareEvent> for Comparison {}

fn mode(cx: &App) -> DiffMode {
    if prefs(cx).unified {
        DiffMode::Unified
    } else {
        DiffMode::Split
    }
}

impl Comparison {
    pub fn new(
        content: Content,
        navigation: Option<Navigation>,
        detached: bool,
        checked: Entity<CommitSelection>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&checked, |_, _, cx| cx.notify()).detach();
        let state = cx.new(|cx| {
            DiffState::new(content.prepared.files.clone(), cx)
                .with_mode(mode(cx))
                .with_context_lines(if prefs(cx).expand_context {
                    None
                } else {
                    Some(3)
                })
        });
        cx.subscribe(&state, |_, _, event: &DiffEvent, cx| {
            if matches!(
                event,
                DiffEvent::SelectionChanged(_) | DiffEvent::SelectionEnded(_)
            ) {
                cx.notify();
            }
        })
        .detach();
        Self {
            content,
            detached,
            checked,
            state,
            focus: cx.focus_handle(),
            change: 0,
            split: split::Split::default(),
            width: px(0.),
            navigation,
            find: None,
            matches: vec![],
            match_index: 0,
            raw: false,
            picture_mode: images::PictureMode::Split,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub fn patch(&self) -> &str {
        &self.content.patch
    }

    pub fn replace(&mut self, content: Content, cx: &mut Context<Self>) {
        if self.content.title == content.title
            && self.content.patch == content.patch
            && self.content.prepared.error == content.prepared.error
            && self.content.prepared.change_count() == content.prepared.change_count()
        {
            self.content = content;
            cx.notify();
            return;
        }
        self.split = split::Split::default();
        self.change = if self.content.same_target(&content) {
            self.change
                .min(content.prepared.change_count().saturating_sub(1))
        } else {
            0
        };
        self.state.update(cx, |state, cx| {
            state.set_files(content.prepared.files.clone(), cx)
        });
        self.content = content;
        self.find = None;
        self.raw = false;
        self.matches.clear();
        cx.notify();
    }

    fn go_to(&mut self, index: usize, cx: &mut Context<Self>) {
        let prepared = &self.content.prepared;
        let position = match &prepared.document {
            Some(doc) => doc.edits[index].anchor(&prepared.files[0]),
            None => prepared.anchors[index].clone(),
        };
        self.change = index;
        self.state
            .update(cx, |state, cx| state.set_selected_lines(None, cx));
        self.reveal(position, cx);
        cx.notify();
    }

    fn reveal(&mut self, position: DiffLinePosition, cx: &mut Context<Self>) {
        if !prefs(cx).unified
            && let Some(doc) = &self.content.prepared.document
        {
            self.split.reveal(&position, doc, cx);
        } else {
            self.state
                .update(cx, |state, cx| state.scroll_to_line(position, cx));
        }
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.content.prepared.change_count();
        if count > 0 {
            let next = if forward {
                (self.change + 1) % count
            } else {
                (self.change + count - 1) % count
            };
            self.go_to(next, cx);
        } else {
            self.state.update(cx, |state, cx| {
                if forward {
                    state.next_change(cx)
                } else {
                    state.previous_change(cx)
                }
            });
        }
    }

    fn selection(&self, cx: &App) -> Option<Vec<ChangeSelection>> {
        let range = self.state.read(cx).selected_lines()?;
        if range.side() == range.end_side() {
            return Some(vec![ChangeSelection::Lines {
                old: range.side() == DiffSide::Original,
                start: range.start().min(range.end()),
                end: range.start().max(range.end()),
            }]);
        }
        let file = self.content.prepared.files.first()?;
        let mut active = false;
        let mut sides = [None::<(usize, usize)>; 2];
        for (pos, _) in file.source_lines() {
            let endpoint = pos.side() == range.side() && pos.line() == range.start()
                || pos.side() == range.end_side() && pos.line() == range.end();
            if active || endpoint {
                let index = usize::from(pos.side() == DiffSide::Modified);
                sides[index].get_or_insert((pos.line(), pos.line())).1 = pos.line();
            }
            if active && endpoint {
                break;
            }
            active |= endpoint;
        }
        Some(
            sides
                .into_iter()
                .enumerate()
                .filter_map(|(i, values)| {
                    values.map(|(start, end)| ChangeSelection::Lines {
                        old: i == 0,
                        start,
                        end,
                    })
                })
                .collect(),
        )
    }

    fn change_controls(
        &self,
        staged: bool,
        diff: &Arc<FileDiff>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let tr = language(cx);
        let count = self.content.prepared.anchors.len();
        let action = if staged {
            ChangeAction::Unstage
        } else {
            ChangeAction::Stage
        };
        let (file_label, line_label, hunk_label) = if staged {
            (
                tr("Unstage File", "取消暂存文件"),
                tr("Unstage Lines", "取消暂存所选行"),
                tr("Unstage Hunk", "取消暂存区块"),
            )
        } else {
            (
                tr("Stage File", "暂存文件"),
                tr("Stage Lines", "暂存所选行"),
                tr("Stage Hunk", "暂存区块"),
            )
        };
        let mut controls = h_flex().flex_wrap().min_w_0().gap_1();
        if !diff.staged_text.is_empty() && !diff.unstaged_text.is_empty() {
            for (side, text) in [
                (false, tr("Unstaged", "未暂存")),
                (true, tr("Staged", "已暂存")),
            ] {
                controls = controls.child(
                    Button::new(if side { "show-staged" } else { "show-unstaged" })
                        .ghost()
                        .small()
                        .label(text)
                        .selected(side == staged)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Origin::Change { diff, staged } = &this.content.source
                                && *staged != side
                            {
                                this.change = 0;
                                let mut next =
                                    Content::change(this.content.title.clone(), diff.clone(), side);
                                next.pictures = this.content.pictures.clone();
                                this.replace(next, cx);
                            }
                        })),
                );
            }
        }
        controls = controls.child(
            Button::new("whole-file")
                .ghost()
                .small()
                .label(file_label)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(CompareEvent::Whole(action)))),
        );
        if count > 0 && !self.raw && self.content.prepared.error.is_none() {
            let hunk = self
                .content
                .prepared
                .document
                .as_ref()
                .map_or(self.change, |doc| doc.edits[self.change].hunk);
            let (selection, caption) = match self.selection(cx) {
                Some(lines) => (lines, line_label.to_owned()),
                None => (
                    vec![ChangeSelection::Hunk(hunk)],
                    format!("{hunk_label} {}/{}", hunk + 1, count),
                ),
            };
            if !self.checked.read(cx).uses_index(cx) {
                let picks = self.content.prepared.lines(&selection);
                let part = self.checked.read(cx).part(&diff.file_id);
                let included = part.is_some_and(|v| {
                    v.staged == staged && picks.iter().all(|s| v.lines.contains(s))
                });
                let opposite = part.is_some_and(|v| v.staged != staged);
                let tip = if opposite {
                    tr(
                        "Clear the other side's selection first",
                        "请先取消另一侧的部分选择",
                    )
                } else if included {
                    tr("Exclude from commit", "从提交中排除")
                } else {
                    tr(
                        "Include only selected changes from this file",
                        "此文件仅提交所选更改",
                    )
                };
                let snapshot = diff.clone();
                controls = controls.child(
                    tool(
                        "include-part",
                        if included {
                            Glyph::SquareCheck
                        } else {
                            Glyph::ListChecks
                        },
                        tip,
                    )
                    .selected(included)
                    .disabled(opposite || picks.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.checked.update(cx, |checked, cx| {
                            checked.toggle_part(snapshot.clone(), staged, &picks);
                            cx.notify();
                        });
                    })),
                );
            }
            let selected = selection.clone();
            controls = controls.child(
                Button::new("hunk-action")
                    .small()
                    .ghost()
                    .label(caption)
                    .disabled(selected.is_empty())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(CompareEvent::Apply(action, selected.clone()))
                    })),
            );
            if !staged {
                controls = controls.child(
                    tool(
                        "discard-hunk",
                        Glyph::Undo2,
                        tr("Discard selection", "还原所选改动"),
                    )
                    .disabled(selection.is_empty())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(CompareEvent::Apply(
                            ChangeAction::Discard,
                            selection.clone(),
                        ))
                    })),
                );
            }
        }
        controls.into_any_element()
    }

    fn summary(&self, doc: &document::Document, cx: &App) -> impl IntoElement + use<> {
        let tr = language(cx);
        let count = doc.edits.len();
        let mut text = format!(
            "{count} {}",
            if count == 1 {
                tr("difference", "处差异")
            } else {
                tr("differences", "处差异")
            }
        );
        if !self.content.prepared.anchors.is_empty() && !self.checked.read(cx).uses_index(cx) {
            let included = doc.edits.iter().filter(|e| self.included(e, cx)).count();
            text.push_str(
                &tr(", {included} included", "，已选 {included} 处")
                    .replace("{included}", &included.to_string()),
            );
        }
        label(text).mr_2().text_color(palette(cx).muted)
    }

    fn version_header(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let tr = language(cx);
        let index = tr("Index", "暂存区");
        let base = self.navigation.as_ref().and_then(|nav| nav.base.as_deref());
        let (before, after, path) = match &self.content.source {
            Origin::Change { staged, diff } => {
                let before = if !*staged && !diff.staged_text.is_empty() {
                    index
                } else {
                    base.unwrap_or("HEAD")
                };
                let after = if *staged {
                    index
                } else {
                    tr("Working Tree", "工作区")
                };
                (before, after, self.content.title.as_str())
            }
            Origin::Commit { oid, path } => (
                base.unwrap_or(tr("Parent", "父提交")),
                short_oid(oid),
                path.as_str(),
            ),
            _ => unreachable!(),
        };
        let mut right = h_flex().gap_2().min_w_0();
        if let Origin::Change { diff, .. } = &self.content.source
            && (diff.staged_text.is_empty() || diff.unstaged_text.is_empty())
            && !self.checked.read(cx).uses_index(cx)
        {
            let checked = self.checked.read(cx);
            let id = diff.file_id.clone();
            let partial = checked.part(&id).is_some();
            let all = !partial && checked.includes(&id);
            let title = if all {
                tr("Exclude file from commit", "从提交中排除此文件")
            } else {
                tr("Include file in commit", "在提交中包含此文件")
            };
            right = right.child(
                commit_checkbox(
                    "include-file",
                    title,
                    all,
                    partial,
                    cx,
                    cx.listener(move |this, value, _, cx| {
                        this.checked.update(cx, |checked, cx| {
                            checked.set(&id, *value);
                            cx.notify();
                        });
                    }),
                )
                .tooltip(move |w, cx| Tooltip::new(title).build(w, cx)),
            );
        }
        right = right
            .child(label(after.to_owned()).flex_shrink_0())
            .child(div().flex_1());
        if let Origin::Change { staged, diff } = &self.content.source {
            right = right.child(self.change_controls(*staged, diff, cx));
        }
        h_flex()
            .w_full()
            .min_h(px(31.))
            .flex_wrap()
            .flex_shrink_0()
            .px_2()
            .py(px(3.))
            .gap_x_2()
            .gap_y_1()
            .border_b_1()
            .border_color(p.line)
            .text_size(px(12.))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(98.))
                    .gap_1()
                    .child(icon(Glyph::Lock).size(px(12.)))
                    .child(label(before.to_owned()).flex_shrink_0())
                    .child(
                        label(path.to_owned())
                            .ml_1()
                            .text_color(p.muted)
                            .text_ellipsis_start(),
                    ),
            )
            .child(right.min_w(relative(0.48)).max_w_full().flex_shrink_0())
    }

    fn toggle_wrap(w: &mut Window, cx: &mut App) {
        let value = !prefs(cx).wrap;
        cx.global_mut::<Settings>()
            .update_preferences(|p| p.wrap = value);
        save_settings(w, cx);
        cx.refresh_windows();
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &self.find {
            input.focus_handle(cx).focus(window, cx);
            return;
        }
        let input = cx.new(|cx| {
            let mut locale = appearance_prefs(cx).locale;
            cx.observe_global_in::<Settings>(window, move |field: &mut InputState, window, cx| {
                if locale != appearance_prefs(cx).locale {
                    locale = appearance_prefs(cx).locale;
                    field.set_placeholder(language(cx)("Find in diff", "在差异中查找"), window, cx);
                }
            })
            .detach();
            InputState::new(window, cx).placeholder(language(cx)("Find in diff", "在差异中查找"))
        });
        cx.subscribe(&input, |this, field, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => {
                    let text = field.read(cx).value();
                    this.matches.clear();
                    this.match_index = 0;
                    if !text.is_empty() {
                        for file in &this.content.prepared.files {
                            for (position, line) in file.source_lines() {
                                for (start, _) in line.match_indices(text.as_str()) {
                                    this.matches.push(DiffSpanHighlight::new(
                                        position.clone(),
                                        start..start + text.len(),
                                    ));
                                }
                            }
                        }
                    }
                }
                InputEvent::PressEnter { shift, .. } if !this.matches.is_empty() => {
                    let n = this.matches.len();
                    this.match_index = (this.match_index + if *shift { n - 1 } else { 1 }) % n;
                }
                _ => return,
            }
            if let Some(item) = this.matches.get(this.match_index) {
                this.reveal(item.position().clone(), cx);
            }
            cx.notify();
        })
        .detach();
        input.focus_handle(cx).focus(window, cx);
        self.find = Some(input);
        cx.notify();
    }

    fn hide_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.matches.clear();
        self.find = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn more(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let change = matches!(self.content.source, Origin::Change { .. });
        let has_index =
            matches!(&self.content.source,Origin::Change{diff,..} if diff.text_layers().is_some());
        let file = change || matches!(self.content.source, Origin::Commit { .. });
        let patch = self.content.patch.clone();
        let raw = self.raw;
        let image = self.content.pictures.is_some();
        let detached = self.detached;
        let inline = self.state.read(cx).inline_unit();
        let hide = prefs(cx).hide_numbers;
        tool(
            "diff-options",
            Glyph::Ellipsis,
            tr("Diff options", "差异选项"),
        )
        .dropdown_menu(move |mut menu, _, _| {
            let patch = patch.clone();
            if file {
                menu = menu
                    .item(menu_item(
                        &owner,
                        tr("Previous File", "上一个文件"),
                        |_, _, cx| cx.emit(CompareEvent::File(false)),
                    ))
                    .item(menu_item(
                        &owner,
                        tr("Next File", "下一个文件"),
                        |_, _, cx| cx.emit(CompareEvent::File(true)),
                    ));
            }
            if change && !image {
                if has_index {
                    menu = menu.item(menu_item(
                        &owner,
                        tr("Edit Index in Three Panes", "三栏编辑暂存区"),
                        |_, _, cx| cx.emit(CompareEvent::EditIndex),
                    ));
                }
                menu = menu.item(menu_item(
                    &owner,
                    tr("Edit Working Copy", "编辑工作区文件"),
                    |_, _, cx| cx.emit(CompareEvent::Edit),
                ));
            }
            if file && !image {
                menu = menu
                    .item(menu_item(
                        &owner,
                        tr("File History", "文件历史"),
                        |_, _, cx| cx.emit(CompareEvent::History),
                    ))
                    .item(menu_item(
                        &owner,
                        tr("Annotate", "逐行注释"),
                        |_, _, cx| cx.emit(CompareEvent::Blame),
                    ))
                    .separator();
            }
            if !image {
                for (name, unit) in [
                    (
                        tr("Word highlights", "按词高亮"),
                        Some(DiffInlineUnit::Word),
                    ),
                    (
                        tr("Character highlights", "按字符高亮"),
                        Some(DiffInlineUnit::Character),
                    ),
                    (tr("Line highlights", "按行高亮"), None),
                ] {
                    menu = menu.item(
                        menu_item(&owner, name, move |this, _, cx| {
                            this.state
                                .update(cx, |state, cx| state.set_inline_unit(unit, cx));
                            cx.notify();
                        })
                        .checked(unit == inline),
                    );
                }
                menu = menu.item(
                    PopupMenuItem::new(tr("Line numbers", "行号"))
                        .checked(!hide)
                        .on_click(move |_, w, cx| {
                            cx.global_mut::<Settings>()
                                .update_preferences(|p| p.hide_numbers = !hide);
                            save_settings(w, cx);
                            cx.refresh_windows();
                        }),
                );
            }
            menu.item(
                menu_item(&owner, tr("Raw Patch", "原始补丁"), |this, _, cx| {
                    this.raw = !this.raw;
                    cx.notify();
                })
                .checked(raw),
            )
            .separator()
            .item(
                PopupMenuItem::new(tr("Copy Patch", "复制补丁"))
                    .on_click(move |_, _, cx| copy_text(patch.clone(), cx)),
            )
            .item(menu_item(
                &owner,
                tr("Save Patch…", "保存补丁…"),
                |_, _, cx| cx.emit(CompareEvent::Export),
            ))
            .item(menu_item(
                &owner,
                if detached {
                    tr("Move to Tab", "移回标签页")
                } else {
                    tr("Move to Window", "移至独立窗口")
                },
                |_, _, cx| cx.emit(CompareEvent::Move),
            ))
        })
        .into_any_element()
    }

    fn viewer(&mut self, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        if self.content.patch.is_empty() {
            return v_flex()
                .size_full()
                .justify_center()
                .items_center()
                .text_color(p.muted)
                .child(tr("No differences", "没有差异"))
                .into_any_element();
        }
        if !self.raw
            && let Some(pictures) = &self.content.pictures
        {
            return self.image_view(pictures, cx);
        }
        if self.raw || self.content.prepared.error.is_some() {
            return div()
                .id("raw-patch")
                .size_full()
                .overflow_scroll()
                .p_3()
                .font_family(Region::Diff.font(cx))
                .text_size(px(13.))
                .text_color(p.ink)
                .bg(p.paper)
                .child(self.content.patch.clone())
                .into_any_element();
        }
        if !prefs(cx).unified && self.content.prepared.document.is_some() {
            return self.split_view(cx);
        }
        let staged = matches!(self.content.source, Origin::Change { staged: true, .. });
        let positions = self.content.prepared.anchors.clone();
        let action = if staged {
            ChangeAction::Unstage
        } else {
            ChangeAction::Stage
        };
        let text = if staged {
            tr("Unstage hunk", "取消暂存区块")
        } else {
            tr("Stage hunk", "暂存区块")
        };
        let markers = positions
            .iter()
            .enumerate()
            .map(|(i, pos)| DiffGutterMarker::new(("hunk", i), pos.clone()).with_label(text));
        let owner = cx.weak_entity();
        Diff::new(&self.state)
            .size_full()
            .bg(p.editor.background)
            .text_color(p.editor.ink)
            .font_family(Region::Diff.font(cx))
            .text_size(px(13.))
            .header_visible(self.content.prepared.document.is_none())
            .line_number(!prefs(cx).hide_numbers)
            .soft_wrap(prefs(cx).wrap)
            .hunk_separator(DiffHunkSeparator::Simple)
            .change_indicator(DiffChangeIndicator::Signs)
            .hover_highlight(DiffHoverHighlight::LineNumber)
            .span_highlights(self.matches.iter().cloned().map(|item| {
                item.with_background(p.search_background())
                    .with_foreground(p.editor.ink)
            }))
            .gutter_markers(markers)
            .render_gutter_marker(move |marker, _, _| {
                let owner = owner.clone();
                let index = positions
                    .iter()
                    .position(|p| p == marker.position())
                    .expect("marker has a hunk");
                tool(
                    ("stage-marker", index),
                    if staged { Glyph::Minus } else { Glyph::Plus },
                    text,
                )
                .xsmall()
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.change = this
                            .content
                            .prepared
                            .document
                            .as_ref()
                            .map_or(index, |doc| {
                                doc.edits.partition_point(|edit| edit.hunk < index)
                            });
                        cx.emit(CompareEvent::Apply(
                            action,
                            vec![ChangeSelection::Hunk(index)],
                        ));
                    });
                })
            })
            .into_any_element()
    }
}

impl Render for Comparison {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let tr = language(cx);
        let current = mode(cx);
        let context = if prefs(cx).expand_context {
            None
        } else {
            Some(3)
        };
        if self.state.read(cx).mode() != current || self.state.read(cx).context_lines() != context {
            self.state.update(cx, |state, cx| {
                state.set_mode(current, cx);
                state.set_context_lines(context, cx);
            });
        }
        let unified = prefs(cx).unified;
        let image = self.content.pictures.is_some();
        let document = self
            .content
            .prepared
            .document
            .as_ref()
            .filter(|_| !image && !self.raw);
        let mut toolbar = h_flex()
            .h(px(38.))
            .flex_shrink_0()
            .mx(px(5.))
            .mt(px(4.))
            .gap_1()
            .px_2()
            .rounded(px(6.))
            .bg(p.paper)
            .border_1()
            .border_color(p.line);
        if !image {
            toolbar = toolbar
                .child(
                    tool(
                        "prev-change",
                        Glyph::ArrowUp,
                        crate::shortcuts::hint(
                            tr("Previous Change", "上一处更改"),
                            &PreviousChange,
                            cx,
                        ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
                )
                .child(
                    tool(
                        "next-change",
                        Glyph::ArrowDown,
                        crate::shortcuts::hint(tr("Next Change", "下一处更改"), &NextChange, cx),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
                );
        }
        let separator = || div().w(px(1.)).h(px(18.)).bg(p.line).mx_1();
        if document.is_some()
            && matches!(self.content.source, Origin::Change { .. })
            && self.width > px(595.)
        {
            toolbar = toolbar.child(separator()).child(
                tool(
                    "edit-diff",
                    Glyph::Pencil,
                    tr("Edit Working Copy", "编辑工作区文件"),
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(CompareEvent::Edit))),
            );
        }
        if let Some(nav) = &self.navigation
            && !self.content.patch.is_empty()
            && self.width > px(470.)
        {
            let unit = if nav.count == 1 {
                tr("file", "个文件")
            } else {
                tr("files", "个文件")
            };
            let files = format!("{}/{} {unit}", nav.index + 1, nav.count);
            toolbar = toolbar
                .child(separator())
                .child(
                    tool(
                        "prev-file",
                        Glyph::ArrowLeft,
                        tr("Previous File", "上一个文件"),
                    )
                    .disabled(nav.count < 2)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CompareEvent::File(false)))),
                )
                .child(label(files).text_color(p.accent))
                .child(
                    tool(
                        "next-file",
                        Glyph::ArrowRight,
                        tr("Next File", "下一个文件"),
                    )
                    .disabled(nav.count < 2)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CompareEvent::File(true)))),
                );
        }
        if !image {
            let expanded = prefs(cx).expand_context;
            toolbar = toolbar.child(separator()).child(
                tool(
                    "expand-context",
                    if expanded {
                        Glyph::FoldVertical
                    } else {
                        Glyph::UnfoldVertical
                    },
                    if expanded {
                        tr("Collapse unchanged lines", "折叠未更改行")
                    } else {
                        tr("Expand unchanged lines", "展开未更改行")
                    },
                )
                .selected(expanded)
                .on_click(move |_, w, cx| {
                    cx.global_mut::<Settings>()
                        .update_preferences(|p| p.expand_context = !expanded);
                    save_settings(w, cx);
                    cx.refresh_windows();
                }),
            );
        }
        toolbar = toolbar.child(div().flex_1());
        if let Some(doc) = document
            && self.width > px(590.)
        {
            toolbar = toolbar.child(self.summary(doc, cx));
        }
        if !image {
            toolbar = toolbar
                .child(
                    tool("find-diff", Glyph::Search, tr("Find", "查找"))
                        .on_click(cx.listener(|this, _, w, cx| this.toggle_search(w, cx))),
                )
                .child(
                    tool("wrap-diff", Glyph::TextWrap, tr("Wrap lines", "自动换行"))
                        .selected(prefs(cx).wrap)
                        .on_click(|_, w, cx| Self::toggle_wrap(w, cx)),
                )
                .child(
                    h_flex()
                        .border_1()
                        .border_color(p.line)
                        .rounded(px(5.))
                        .p(px(1.))
                        .children(
                            [
                                (false, Glyph::Columns2, tr("Split", "双栏")),
                                (true, Glyph::Square, tr("Unified", "单列")),
                            ]
                            .into_iter()
                            .map(|(single, glyph, title)| {
                                let active = single == unified;
                                tool(
                                    if active { "active-diff" } else { "switch-diff" },
                                    glyph,
                                    title,
                                )
                                .w(px(36.))
                                .selected(active)
                                .on_click(move |_, w, cx| {
                                    if !active {
                                        cx.global_mut::<Settings>()
                                            .update_preferences(|p| p.unified = single);
                                        save_settings(w, cx);
                                        cx.refresh_windows();
                                    }
                                })
                            }),
                        ),
                );
        }
        if window.viewport_size().width > px(870.) {
            let (glyph, title) = if self.detached {
                (Glyph::PanelTopOpen, tr("Move to Tab", "移回标签页"))
            } else {
                (Glyph::ExternalLink, tr("Move to Window", "移至独立窗口"))
            };
            toolbar = toolbar.child(
                tool("move-diff", glyph, title)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CompareEvent::Move))),
            );
        }
        toolbar = toolbar.child(self.more(cx));
        let mut body = v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.surface)
            .text_color(p.ink)
            .key_context("Comparison")
            .on_action(|_: &ToggleWrap, w, cx| Self::toggle_wrap(w, cx))
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NextChange, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &PreviousChange, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|_, _: &NextFile, _, cx| cx.emit(CompareEvent::File(true))))
            .on_action(cx.listener(|_, _: &PreviousFile, _, cx| cx.emit(CompareEvent::File(false))))
            .on_action(cx.listener(|this, _: &SearchHistory, w, cx| this.toggle_search(w, cx)))
            .on_action(cx.listener(|_, _: &CloseTab, _, cx| cx.emit(CompareEvent::Close)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key == "escape" && this.find.is_some() {
                    this.hide_search(w, cx);
                } else if this.focus.is_focused(w)
                    && !prefs(cx).unified
                    && !this.raw
                    && this.content.prepared.document.is_some()
                {
                    this.split_key(event, cx);
                }
            }))
            .child(toolbar);
        if document.is_some() || matches!(self.content.source, Origin::Change { .. }) {
            body = body.child(self.version_header(cx));
        }
        if let Some(input) = &self.find {
            body = body.child(
                h_flex()
                    .gap_2()
                    .p_1()
                    .child(Input::new(input).small())
                    .child(key_label(
                        format!(
                            "{}/{}",
                            if self.matches.is_empty() {
                                0
                            } else {
                                self.match_index + 1
                            },
                            self.matches.len()
                        ),
                        cx,
                    ))
                    .child(
                        tool("close-find", Glyph::X, tr("Close", "关闭"))
                            .on_click(cx.listener(|this, _, w, cx| this.hide_search(w, cx))),
                    ),
            );
        }
        let owner = cx.weak_entity();
        let width = self.width;
        body.child(
            div()
                .on_children_prepainted(move |children, w, _| {
                    let actual = children[0].size.width;
                    if actual != width {
                        let owner = owner.clone();
                        w.on_next_frame(move |_, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.width = actual;
                                cx.notify();
                            });
                        });
                    }
                })
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(self.viewer(cx)),
        )
    }
}
