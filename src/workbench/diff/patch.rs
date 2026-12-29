use crate::workbench::selection::ChangedLine;
use bushlark_core::{ChangeSelection, DiffDocuments, DiffHunk};
use gpui_kit::component::diff::{DiffFile, DiffLinePosition, DiffSide};

pub struct Prepared {
    pub files: Vec<DiffFile>,
    pub anchors: Vec<DiffLinePosition>,
    changes: Vec<Vec<ChangedLine>>,
    pub error: Option<String>,
}

impl Prepared {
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

    pub fn parse(patch: &str, documents: Option<&DiffDocuments>, hunks: Vec<DiffHunk>) -> Self {
        let full = documents.and_then(|text| full_context(patch, text));
        let parsed = match full {
            Some(ref display) => DiffFile::parse(display).or_else(|_| DiffFile::parse(patch)),
            None => DiffFile::parse(patch),
        };
        match parsed {
            Ok(files) => {
                let mut anchors = Vec::new();
                let mut changes = Vec::new();
                if let Some(file) = files.first() {
                    for hunk in hunks {
                        let lines = changed_lines(&hunk.text);
                        let Some(line) = lines.first() else {
                            break;
                        };
                        let side = if line.old {
                            DiffSide::Original
                        } else {
                            DiffSide::Modified
                        };
                        anchors.push(DiffLinePosition::new(
                            file.path().clone(),
                            side,
                            line.number,
                        ));
                        changes.push(lines);
                    }
                }
                Self {
                    files,
                    anchors,
                    changes,
                    error: None,
                }
            }
            Err(error) => Self {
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

fn changed_lines(hunk: &str) -> Vec<ChangedLine> {
    let mut lines = hunk.lines();
    let mut header = lines.next().unwrap_or("").split_ascii_whitespace().skip(1);
    let (Some(mut old), Some(mut new)) =
        (header.next().and_then(start), header.next().and_then(start))
    else {
        return vec![];
    };
    let mut changed = Vec::new();
    for line in lines {
        match line.as_bytes().first() {
            Some(b'-') => {
                changed.push(ChangedLine {
                    old: true,
                    number: old,
                });
                old += 1;
            }
            Some(b'+') => {
                changed.push(ChangedLine {
                    old: false,
                    number: new,
                });
                new += 1;
            }
            Some(b'\\') => {}
            _ => {
                old += 1;
                new += 1;
            }
        }
    }
    changed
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
