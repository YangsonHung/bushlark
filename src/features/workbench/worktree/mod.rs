use std::collections::HashSet;

use bushlark_core::ChangedFile;
use gpui_kit::{component::h_flex, *};

use crate::shared::{RepositoryPrefs, Translate, label, palette};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Layer {
    Conflict,
    Checked,
    Staged,
    Unstaged,
    Untracked,
}

pub struct Group {
    pub title: String,
    pub layer: Layer,
    pub files: Vec<usize>,
}

impl Layer {
    pub fn shows_index(self, file: &ChangedFile) -> bool {
        self == Self::Staged || self == Self::Checked && has_index(file)
    }
}

impl Group {
    pub fn key(&self) -> String {
        format!("change-group-{:?}-{}", self.layer, self.title)
    }
}

#[derive(Clone, Copy)]
pub enum ChangeRow {
    Header(usize),
    File { index: usize, layer: Layer },
}

pub fn change_rows(groups: &[Group], collapsed: &HashSet<String>) -> Vec<ChangeRow> {
    let mut rows = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        rows.push(ChangeRow::Header(index));
        if !collapsed.contains(&group.key()) {
            rows.extend(group.files.iter().map(|&index| ChangeRow::File {
                index,
                layer: group.layer,
            }));
        }
    }
    rows
}

pub fn has_index(file: &ChangedFile) -> bool {
    !file.unmerged && !matches!(file.index_status, '.' | '?')
}

pub fn has_worktree(file: &ChangedFile) -> bool {
    !file.unmerged && file.worktree_status != '.'
}

pub fn groups(
    files: &[ChangedFile],
    repo: &RepositoryPrefs,
    staging: bool,
    filter: &str,
    tr: Translate,
) -> Vec<Group> {
    let mut groups = Vec::new();
    let matching = |i: &usize| filter.is_empty() || files[*i].path.to_lowercase().contains(filter);
    let mut add = |layer: Layer, title: &str, selected: &dyn Fn(&ChangedFile) -> bool| {
        let indices = (0..files.len())
            .filter(matching)
            .filter(|&i| selected(&files[i]))
            .collect::<Vec<_>>();
        if !indices.is_empty() || layer == Layer::Checked && filter.is_empty() {
            groups.push(Group {
                title: title.into(),
                layer,
                files: indices,
            });
        }
    };
    add(Layer::Conflict, tr("Conflicts", "合并冲突"), &|f| {
        f.unmerged
    });
    if staging {
        add(Layer::Staged, tr("Staged", "已暂存"), &has_index);
        add(Layer::Unstaged, tr("Unstaged", "未暂存"), &|f| {
            has_worktree(f) && f.worktree_status != '?'
        });
    } else {
        add(Layer::Checked, tr("Changes", "更改"), &|f| {
            !f.unmerged && f.worktree_status != '?' && repo.list_for(&f.path).is_none()
        });
        for (name, paths) in &repo.lists {
            add(Layer::Checked, name, &|f| {
                !f.unmerged && f.worktree_status != '?' && paths.contains(&f.path)
            });
        }
    }
    add(
        Layer::Untracked,
        tr("Untracked Files", "未跟踪文件"),
        &|f| f.worktree_status == '?',
    );
    groups
}

#[derive(Clone)]
pub struct DraggedFile {
    pub session: String,
    pub path: String,
}

impl Render for DraggedFile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        h_flex()
            .bg(p.paper)
            .text_color(p.ink)
            .rounded(px(5.))
            .border_1()
            .border_color(p.accent)
            .px_3()
            .py_1()
            .child(label(self.path.clone()).max_w(px(300.)))
    }
}
