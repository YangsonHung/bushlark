use super::relative_file;
use crate::{CommandError, WorktreeSession};
use similar::{DiffTag, TextDiff};

#[derive(Clone, Debug)]
pub struct FileRevision {
    pub path: String,
    pub oid: String,
}

#[derive(Clone, Debug)]
pub struct Annotation {
    pub oid: String,
    pub path: String,
    pub previous: Option<FileRevision>,
    pub author: String,
    pub timestamp: i64,
    pub summary: String,
    pub source: String,
}

impl Annotation {
    pub fn committed(&self) -> bool {
        self.oid.bytes().any(|byte| byte != b'0')
    }
}

pub struct AnnotationRow {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub changed: bool,
}

pub fn align_annotations(left: &[Annotation], right: &[Annotation]) -> Vec<AnnotationRow> {
    let old = left
        .iter()
        .map(|line| line.source.as_str())
        .collect::<Vec<_>>();
    let new = right
        .iter()
        .map(|line| line.source.as_str())
        .collect::<Vec<_>>();
    let differences = TextDiff::from_slices(&old, &new);
    let mut rows = Vec::new();
    for op in differences.ops() {
        let (kind, a, b) = op.as_tag_tuple();
        for i in 0..a.len().max(b.len()) {
            rows.push(AnnotationRow {
                left: (i < a.len()).then_some(a.start + i),
                right: (i < b.len()).then_some(b.start + i),
                changed: kind != DiffTag::Equal,
            });
        }
    }
    rows
}

fn malformed() -> CommandError {
    CommandError::new("git_failed", "Git 返回的逐行注释不完整。")
}

fn blame_path(raw: &str) -> Result<String, CommandError> {
    if !raw.starts_with('"') {
        return Ok(raw.to_owned());
    }
    let encoded = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(malformed)?;
    let mut bytes = encoded.bytes();
    let mut result = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            result.push(byte);
            continue;
        }
        let escaped = match bytes.next().ok_or_else(malformed)? {
            b'"' => b'"',
            b'\\' => b'\\',
            b't' => b'\t',
            b'n' => b'\n',
            b'r' => b'\r',
            b'a' => 7,
            b'b' => 8,
            b'v' => 11,
            b'f' => 12,
            first @ b'0'..=b'3' => {
                let mut value = first - b'0';
                for _ in 0..2 {
                    let digit = bytes
                        .next()
                        .filter(|b| (b'0'..=b'7').contains(b))
                        .ok_or_else(malformed)?;
                    value = value * 8 + (digit - b'0');
                }
                value
            }
            _ => return Err(malformed()),
        };
        result.push(escaped);
    }
    String::from_utf8(result).map_err(|_| malformed())
}

impl WorktreeSession {
    pub fn blame(
        &self,
        revision: Option<&str>,
        path: &str,
    ) -> Result<Vec<Annotation>, CommandError> {
        relative_file(path)?;
        let oid = revision.map(|name| self.resolve_commit(name)).transpose()?;
        let mut args = vec![
            "-c",
            "core.quotePath=false",
            "--literal-pathspecs",
            "blame",
            "--line-porcelain",
        ];
        args.extend(oid.as_deref());
        args.extend(["--", path]);
        let output = self.inspect(&args)?;
        let mut lines = output.lines();
        let mut result = Vec::new();
        while let Some(header) = lines.next() {
            let oid = header
                .split_ascii_whitespace()
                .next()
                .ok_or_else(malformed)?;
            let mut row = Annotation {
                oid: oid.into(),
                path: path.to_owned(),
                previous: None,
                author: String::new(),
                timestamp: 0,
                summary: String::new(),
                source: String::new(),
            };
            loop {
                let line = lines.next().ok_or_else(malformed)?;
                if let Some(text) = line.strip_prefix('\t') {
                    row.source = text.into();
                    break;
                }
                if let Some((key, value)) = line.split_once(' ') {
                    match key {
                        "author" => row.author = value.into(),
                        "author-time" => row.timestamp = value.parse().map_err(|_| malformed())?,
                        "summary" => row.summary = value.into(),
                        "filename" => row.path = blame_path(value)?,
                        "previous" => {
                            let (oid, path) = value.split_once(' ').ok_or_else(malformed)?;
                            row.previous = Some(FileRevision {
                                oid: oid.into(),
                                path: blame_path(path)?,
                            });
                        }
                        _ => {}
                    }
                }
            }
            result.push(row);
        }
        Ok(result)
    }
}
