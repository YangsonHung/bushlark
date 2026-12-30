use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use bushlark_core::{ChangeSelection, ChangedFile, CommitSource, FileDiff, FilePart};
use gpui_kit::App;

use crate::settings::{RepositoryPrefs, prefs};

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
    explicit: bool,
}

impl CommitSelection {
    pub fn uses_index(&self, cx: &App) -> bool {
        self.operation || prefs(cx).staging
    }

    pub fn update_files(
        &mut self,
        before: &[ChangedFile],
        after: &[ChangedFile],
        operation: bool,
        repo: &RepositoryPrefs,
    ) {
        self.operation = operation;
        let visible: HashSet<_> = after
            .iter()
            .filter(|f| !f.unmerged)
            .map(|f| &f.id)
            .collect();
        self.files.retain(|id, _| visible.contains(id));
        if self.explicit {
            return;
        }
        let known: HashSet<_> = before.iter().map(|f| &f.id).collect();
        for file in after {
            if !file.unmerged
                && file.worktree_status != '?'
                && !known.contains(&file.id)
                && repo.list_for(&file.path) == repo.active_list.as_deref()
            {
                self.files.insert(file.id.clone(), Inclusion::File);
            }
        }
    }

    pub fn select_list(
        &mut self,
        files: &[ChangedFile],
        repo: &RepositoryPrefs,
        name: Option<&str>,
        follow_new_files: bool,
    ) {
        for file in files {
            let include =
                !file.unmerged && file.worktree_status != '?' && repo.list_for(&file.path) == name;
            if include != self.includes(&file.id) {
                self.set(&file.id, include);
            }
        }
        self.explicit = !follow_new_files;
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
    pub fn clear(&mut self) {
        self.files.clear();
        self.explicit = false;
    }
    pub fn includes(&self, id: &str) -> bool {
        self.files.contains_key(id)
    }

    pub fn set(&mut self, id: &str, include: bool) {
        self.explicit = true;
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
        self.explicit = true;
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
