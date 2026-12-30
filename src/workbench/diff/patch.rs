use super::document::{Document, Edit};
use crate::workbench::selection::ChangedLine;
use bushlark_core::{ChangeSelection, DiffDocuments};
use gpui_kit::component::diff::{DiffFile, DiffLinePosition, DiffSide};

pub struct Prepared {
    pub(super) document: Option<Document>,
    pub files: Vec<DiffFile>,
    pub anchors: Vec<DiffLinePosition>,
    changes: Vec<Vec<ChangedLine>>,
    pub error: Option<String>,
}

impl Edit {
    pub(super) fn anchor(&self, file: &DiffFile) -> DiffLinePosition {
        let (side, line) = if self.lines[0].is_empty() {
            (DiffSide::Modified, self.lines[1].start)
        } else {
            (DiffSide::Original, self.lines[0].start)
        };
        DiffLinePosition::new(file.path().clone(), side, line + 1)
    }
}

impl Prepared {
    pub(super) fn change_count(&self) -> usize {
        self.document
            .as_ref()
            .map_or(self.anchors.len(), |doc| doc.edits.len())
    }

    pub fn lines(&self, selections: &[ChangeSelection]) -> Vec<ChangedLine> {
        let mut lines = Vec::new();
        for selection in selections {
            match *selection {
                ChangeSelection::Hunk(index) => lines.extend_from_slice(&self.changes[index]),
                ChangeSelection::Lines { old, start, end } => lines.extend(
                    self.changes
                        .iter()
                        .flatten()
                        .filter(|line| line.old == old && (start..=end).contains(&line.number))
                        .copied(),
                ),
            }
        }
        lines
    }

    pub fn parse(patch: &str, documents: Option<&DiffDocuments>, selectable: bool) -> Self {
        let full = documents.and_then(|text| full_context(patch, text));
        let parsed = match full {
            Some(ref display) => DiffFile::parse(display).or_else(|_| DiffFile::parse(patch)),
            None => DiffFile::parse(patch),
        };
        match parsed {
            Ok(files) => {
                let mut anchors = Vec::new();
                let mut changes: Vec<Vec<ChangedLine>> = Vec::new();
                let edits = if files.len() == 1 && (selectable || documents.is_some()) {
                    edits(patch).unwrap_or_default()
                } else {
                    vec![]
                };
                if selectable {
                    for edit in &edits {
                        if edit.hunk == changes.len() {
                            anchors.push(edit.anchor(&files[0]));
                            changes.push(vec![]);
                        }
                        changes[edit.hunk].extend(edit.changed_lines());
                    }
                }
                let document = match (files.as_slice(), documents) {
                    ([file], Some(docs)) if !file.is_truncated() => {
                        Document::new(edits, docs, &file.language())
                    }
                    _ => None,
                };
                Self {
                    document,
                    files,
                    anchors,
                    changes,
                    error: None,
                }
            }
            Err(error) => Self {
                document: None,
                files: vec![],
                changes: vec![],
                anchors: vec![],
                error: Some(error.to_string()),
            },
        }
    }
}

fn start(span: &str) -> Option<usize> {
    let (line, count) = span[1..].split_once(',').unwrap_or((&span[1..], "1"));
    let line = line.parse::<usize>().ok()?;
    Some(if count == "0" { line + 1 } else { line })
}

fn edits(patch: &str) -> Option<Vec<Edit>> {
    let mut lines = patch
        .lines()
        .skip_while(|s| !s.starts_with("@@ "))
        .peekable();
    let mut edits = Vec::new();
    let mut hunk = 0;
    let mut cursor = [0; 2];
    while let Some(header) = lines.next() {
        let first_edit = edits.len();
        let mut spans = header.split_ascii_whitespace().skip(1);
        let old = start(spans.next()?)?.checked_sub(1)?;
        let new = start(spans.next()?)?.checked_sub(1)?;
        if old.checked_sub(cursor[0])? != new.checked_sub(cursor[1])? {
            return None;
        }
        cursor = [old, new];
        let mut active = None;
        while let Some(line) = lines.next_if(|s| !s.starts_with("@@ ")) {
            let side = match line.as_bytes().first() {
                Some(b'-') => 0,
                Some(b'+') => 1,
                Some(b'\\') => continue,
                Some(b' ') | None => {
                    edits.extend(active.take());
                    cursor[0] += 1;
                    cursor[1] += 1;
                    continue;
                }
                _ => return None,
            };
            let edit = active.get_or_insert_with(|| Edit {
                lines: cursor.map(|start| start..start),
                hunk,
            });
            cursor[side] += 1;
            edit.lines[side].end = cursor[side];
        }
        edits.extend(active);
        if edits.len() == first_edit {
            return None;
        }
        hunk += 1;
    }
    Some(edits)
}

fn full_context(patch: &str, docs: &DiffDocuments) -> Option<String> {
    let first = patch.find("\n@@ ")? + 1;
    let changes = &patch[first..];
    if changes.contains("\ndiff --git ") {
        return None;
    }
    let count = |text: &str| text.split_inclusive('\n').count();
    let before = count(&docs.before);
    let after = count(&docs.after);
    let mut result = patch[..first].to_owned();
    result.push_str(&format!(
        "@@ -{},{before} +{},{after} @@\n",
        usize::from(before != 0),
        usize::from(after != 0)
    ));
    let mut original = docs.before.split_inclusive('\n').enumerate().peekable();
    let context = |out: &mut String, line: &str| {
        out.push(' ');
        out.push_str(line);
        if !line.ends_with('\n') {
            out.push_str("\n\\ No newline at end of file\n");
        }
    };
    for line in changes.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            let target = start(line.split_ascii_whitespace().nth(1)?)?.checked_sub(1)?;
            while original.peek().is_some_and(|(i, _)| *i < target) {
                context(&mut result, original.next()?.1);
            }
        } else {
            if !line.starts_with(['+', '\\']) {
                original.next()?;
            }
            result.push_str(line);
        }
    }
    for (_, line) in original {
        context(&mut result, line);
    }
    Some(result)
}
