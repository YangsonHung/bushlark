use std::{collections::HashSet, ops::Range};

use bushlark_core::ChangedFile;

use crate::settings::{Preferences, RepositoryPrefs, Translate};
use crate::workbench::file_tree::{TreeRow, file_tree};

#[derive(Copy, Clone, Debug, Hash, PartialEq, Eq)]
pub enum Layer {
    Conflict,
    Checked,
    Staged,
    Unstaged,
    Untracked,
}

impl Layer {
    pub fn shows_index(self, file: &ChangedFile) -> bool {
        self == Self::Staged || self == Self::Checked && has_index(file)
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Key {
    Directory {
        layer: Layer,
        list: Option<String>,
        path: String,
    },
    File {
        layer: Layer,
        id: String,
    },
}

pub struct Row {
    pub key: Key,
    pub parent: Option<usize>,
    pub group: usize,
    pub name: String,
    pub depth: usize,
    range: Range<usize>,
}

impl Row {
    pub fn directory(&self) -> bool {
        matches!(self.key, Key::Directory { .. })
    }
}

pub struct Group {
    pub layer: Layer,
    pub root: usize,
    pub list: Option<String>,
    files: Vec<usize>,
}

#[derive(Default)]
pub struct Tree {
    pub groups: Vec<Group>,
    pub rows: Vec<Row>,
    pub visible: Vec<usize>,
}

impl Tree {
    pub fn new(
        files: &[ChangedFile],
        repo: &RepositoryPrefs,
        prefs: &Preferences,
        staging: bool,
        filter: &str,
        tr: Translate,
        collapsed: &HashSet<Key>,
    ) -> Self {
        let mut tree = Self::default();
        let separate = staging || prefs.group_by_stage || !prefs.mix_untracked;
        let matches =
            |file: &ChangedFile| filter.is_empty() || file.path.to_lowercase().contains(filter);
        let has_changes = files.iter().any(|file| !file.unmerged && matches(file));
        let mut add = |layer: Layer,
                       title: &str,
                       list: Option<&str>,
                       selected: &dyn Fn(&ChangedFile) -> bool| {
            let indices = files
                .iter()
                .enumerate()
                .filter(|(_, file)| selected(file) && matches(file))
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            // An empty list is still a destination, including when a filter
            // matches only incoming files.
            let destination = match layer {
                Layer::Checked => filter.is_empty() || has_changes,
                Layer::Staged | Layer::Unstaged => staging && has_changes,
                _ => false,
            };
            if indices.is_empty() && !destination {
                return;
            }
            let group = tree.groups.len();
            let list = list.map(str::to_owned);
            let directory = |path: String| Key::Directory {
                layer,
                list: list.clone(),
                path,
            };
            let root = tree.rows.len();
            tree.rows.push(Row {
                key: directory(String::new()),
                group,
                name: title.to_owned(),
                depth: 0,
                range: 0..indices.len(),
                parent: None,
            });
            let mut order = Vec::with_capacity(indices.len());
            let mut ancestors = vec![root];
            let nodes = file_tree(
                indices.iter().map(|&i| files[i].path.as_str()),
                prefs.flat_changes,
                |_| true,
            );
            for node in nodes {
                match node {
                    TreeRow::Folder {
                        path,
                        name,
                        depth,
                        count,
                    } => {
                        ancestors.truncate(depth + 1);
                        let row = Row {
                            key: directory(path),
                            group,
                            name,
                            depth: depth + 1,
                            range: order.len()..order.len() + count,
                            parent: ancestors.last().copied(),
                        };
                        ancestors.push(tree.rows.len());
                        tree.rows.push(row);
                    }
                    TreeRow::File { index, depth } => {
                        let i = indices[index];
                        let file = &files[i];
                        let name = file
                            .path
                            .rsplit('/')
                            .next()
                            .unwrap_or(&file.path)
                            .to_owned();
                        tree.rows.push(Row {
                            key: Key::File {
                                layer,
                                id: file.id.clone(),
                            },
                            group,
                            name,
                            depth: depth + 1,
                            range: order.len()..order.len() + 1,
                            parent: Some(ancestors[depth]),
                        });
                        order.push(i);
                    }
                }
            }
            tree.groups.push(Group {
                layer,
                root,
                list,
                files: order,
            });
        };
        add(
            Layer::Conflict,
            tr("Conflicts", "合并冲突"),
            None,
            &|f| f.unmerged,
        );
        if staging || prefs.group_by_stage {
            add(Layer::Staged, tr("Staged", "已暂存"), None, &has_index);
            add(Layer::Unstaged, tr("Unstaged", "未暂存"), None, &|f| {
                has_worktree(f) && f.worktree_status != '?' && (staging || !has_index(f))
            });
        } else {
            add(Layer::Checked, tr("Changes", "更改"), None, &|f| {
                if f.worktree_status == '?' {
                    return !separate;
                }
                !f.unmerged && repo.list_for(&f.path).is_none()
            });
            for (name, paths) in &repo.lists {
                add(Layer::Checked, name, Some(name), &|f| {
                    !f.unmerged && f.worktree_status != '?' && paths.contains(&f.path)
                });
            }
        }
        if separate {
            add(
                Layer::Untracked,
                tr("Unversioned Files", "未跟踪文件"),
                None,
                &|f| f.worktree_status == '?',
            );
        }
        let mut hidden_below = None;
        for (i, row) in tree.rows.iter().enumerate() {
            if hidden_below.is_some_and(|depth| row.depth > depth) {
                continue;
            }
            tree.visible.push(i);
            hidden_below = collapsed.contains(&row.key).then_some(row.depth);
        }
        tree
    }

    pub fn files(&self, row: &Row) -> &[usize] {
        &self.groups[row.group].files[row.range.clone()]
    }

    pub fn layer(&self, row: &Row) -> Layer {
        self.groups[row.group].layer
    }
}

pub fn has_index(file: &ChangedFile) -> bool {
    !file.unmerged && !matches!(file.index_status, '.' | '?')
}

pub fn has_worktree(file: &ChangedFile) -> bool {
    !file.unmerged && file.worktree_status != '.'
}
