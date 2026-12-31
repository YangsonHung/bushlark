use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use bushlark_core::{ChangeSelection, ChangedFile, CommitSource, FileDiff, FilePart};
use gpui_kit::{
    assets::IconName as Glyph,
    base::{Checkbox, CheckboxIndicator, CheckboxState},
    prelude::FluentBuilder,
    *,
};

use crate::settings::{RepositoryPrefs, prefs};
use crate::ui::{icon, theme::palette};

// Keep the 16 pt indicator independent of the interface font's rem size.
// The 22 pt target fits in both a change row and the diff gutter.
pub(super) fn commit_checkbox(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    checked: bool,
    partial: bool,
    cx: &App,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Checkbox {
    let p = palette(cx);
    let state = if partial {
        CheckboxState::Indeterminate
    } else if checked {
        CheckboxState::Checked
    } else {
        CheckboxState::Unchecked
    };
    let indicator = CheckboxIndicator::new()
        .state(state)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(16.))
        .rounded(px(3.))
        .border_1()
        .border_color(p.input_border)
        .bg(p.paper.blend(p.ink.opacity(0.06)))
        .when(checked || partial, |el| {
            let glyph = if partial { Glyph::Minus } else { Glyph::Check };
            el.bg(p.primary)
                .border_color(p.primary)
                .child(icon(glyph).size(px(14.)).text_color(p.primary_ink))
        });
    Checkbox::new(id)
        .state(state)
        .accessibility_label(title)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(22.))
        .px(px(1.))
        .gap(px(6.))
        .rounded(px(4.))
        .cursor_pointer()
        .focus_visible(move |el| el.bg(p.focus.opacity(0.4)))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .on_change(move |state, _, w, cx| change(&(state == CheckboxState::Checked), w, cx))
        .child(indicator)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChangedLine {
    pub old: bool,
    pub number: usize,
}

pub struct SelectedLines {
    pub diff: Arc<FileDiff>,
    pub staged: bool,
    pub lines: BTreeSet<ChangedLine>,
}

impl SelectedLines {
    fn part(&self) -> FilePart {
        let mut selections = Vec::new();
        for &ChangedLine { old, number } in &self.lines {
            if let Some(ChangeSelection::Lines { old: side, end, .. }) = selections.last_mut()
                && *side == old
                && *end + 1 == number
            {
                *end = number;
            } else {
                selections.push(ChangeSelection::Lines {
                    old,
                    start: number,
                    end: number,
                });
            }
        }
        FilePart {
            diff: self.diff.clone(),
            staged: self.staged,
            selections,
        }
    }
}

enum Inclusion {
    File,
    Partial(SelectedLines),
}

#[derive(Default)]
pub struct CommitSelection {
    files: BTreeMap<String, Inclusion>,
    operation: bool,
}

impl CommitSelection {
    pub fn uses_index(&self, cx: &App) -> bool {
        self.operation || prefs(cx).staging
    }

    // A status refresh can retire a choice, but cannot opt another file in.
    pub fn update_files(&mut self, files: &[ChangedFile], operation: bool) {
        self.operation = operation;
        if self.files.is_empty() {
            return;
        }
        let visible: HashSet<_> = files
            .iter()
            .filter(|file| !file.unmerged)
            .map(|file| &file.id)
            .collect();
        self.files.retain(|id, _| visible.contains(id));
    }

    pub fn select_list(
        &mut self,
        files: &[ChangedFile],
        repo: &RepositoryPrefs,
        name: Option<&str>,
    ) {
        for file in files {
            let include =
                !file.unmerged && file.worktree_status != '?' && repo.list_for(&file.path) == name;
            if include != self.includes(&file.id) {
                self.set(&file.id, include);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
    pub fn clear(&mut self) {
        self.files.clear();
    }
    pub fn includes(&self, id: &str) -> bool {
        self.files.contains_key(id)
    }

    pub fn set(&mut self, id: &str, include: bool) {
        if include {
            self.files.insert(id.to_owned(), Inclusion::File);
        } else {
            self.files.remove(id);
        }
    }

    pub fn selected_staged(&self, diff: &FileDiff) -> Option<bool> {
        match self.files.get(&diff.file_id)? {
            Inclusion::File => Some(!diff.staged_text.is_empty()),
            Inclusion::Partial(part) => Some(part.staged),
        }
    }

    pub fn part(&self, id: &str) -> Option<&SelectedLines> {
        match self.files.get(id) {
            Some(Inclusion::Partial(part)) => Some(part),
            _ => None,
        }
    }

    pub fn invalidate(&mut self, diff: &FileDiff) -> bool {
        let stale = self.part(&diff.file_id).is_some_and(|part| {
            part.diff.staged_text != diff.staged_text
                || part.diff.unstaged_text != diff.unstaged_text
        });
        if stale {
            self.files.remove(&diff.file_id);
        }
        stale
    }

    pub fn toggle_part(&mut self, diff: Arc<FileDiff>, staged: bool, lines: &[ChangedLine]) {
        let id = diff.file_id.clone();
        let mut part = match self.files.remove(&id) {
            Some(Inclusion::Partial(part)) if part.staged == staged => part,
            _ => SelectedLines {
                diff,
                staged,
                lines: BTreeSet::new(),
            },
        };
        if lines.iter().all(|line| part.lines.contains(line)) {
            for line in lines {
                part.lines.remove(line);
            }
        } else {
            part.lines.extend(lines);
        }
        if !part.lines.is_empty() {
            self.files.insert(id, Inclusion::Partial(part));
        }
    }

    pub fn source(&self, amend: bool) -> CommitSource {
        if self.is_empty() && amend {
            return CommitSource::MessageOnly;
        }
        let mut files = Vec::new();
        let mut parts = Vec::new();
        for (id, selection) in &self.files {
            match selection {
                Inclusion::File => files.push(id.clone()),
                Inclusion::Partial(part) => parts.push(part.part()),
            }
        }
        if parts.is_empty() {
            CommitSource::Selected(files)
        } else {
            CommitSource::Partial { files, parts }
        }
    }
}
