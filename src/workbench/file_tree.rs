use std::collections::BTreeMap;

#[derive(Clone)]
pub enum TreeRow {
    Folder {
        path: String,
        name: String,
        count: usize,
        depth: usize,
    },
    File {
        index: usize,
        depth: usize,
    },
}

#[derive(Default)]
struct Folder {
    children: BTreeMap<String, Folder>,
    files: Vec<usize>,
    total: usize,
}

impl Folder {
    fn flatten(
        self,
        parent: &str,
        depth: usize,
        is_expanded: &impl Fn(&str) -> bool,
        out: &mut Vec<TreeRow>,
    ) {
        for (mut name, mut dir) in self.children {
            while dir.files.is_empty() && dir.children.len() == 1 {
                let (sub, child) = dir.children.pop_first().unwrap();
                name.push('/');
                name.push_str(&sub);
                dir = child;
            }
            let path = if parent.is_empty() {
                name.clone()
            } else {
                format!("{parent}/{name}")
            };
            out.push(TreeRow::Folder {
                path: path.clone(),
                depth,
                count: dir.total,
                name,
            });
            if is_expanded(&path) {
                dir.flatten(&path, depth + 1, is_expanded, out);
            }
        }
        out.extend(
            self.files
                .into_iter()
                .map(|index| TreeRow::File { index, depth }),
        );
    }
}

pub fn file_tree<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    flat: bool,
    is_expanded: impl Fn(&str) -> bool,
) -> Vec<TreeRow> {
    let mut root = Folder::default();
    for (index, path) in paths.into_iter().enumerate() {
        let mut dir = &mut root;
        if !flat && let Some((parent, _)) = path.rsplit_once('/') {
            for part in parent.split('/') {
                dir = dir.children.entry(part.to_owned()).or_default();
                dir.total += 1;
            }
        }
        dir.files.push(index);
    }
    let mut rows = Vec::new();
    root.flatten("", 0, &is_expanded, &mut rows);
    rows
}
