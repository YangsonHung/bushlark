use std::ops::Range;

use crate::CommandError;
use crate::diff::hunk_ranges;
use crate::record::ChangeSelection;

fn invalid_selection() -> CommandError {
    CommandError::new("invalid_request", "请选择当前差异中的新增行或删除行。")
}

// A zero-length Git span points just before the insertion. Otherwise line numbers start at one.
fn span_range(span: &str) -> Option<Range<usize>> {
    let (start, count) = span.split_once(',').unwrap_or((span, "1"));
    let count = count.parse::<usize>().ok()?;
    let start = start
        .parse::<usize>()
        .ok()?
        .checked_sub(usize::from(count != 0))?;
    Some(start..start.checked_add(count)?)
}

fn hunk_spans(header: &[u8]) -> Result<(Range<usize>, Range<usize>), CommandError> {
    let mut spans = std::str::from_utf8(header)
        .ok()
        .and_then(|header| header.strip_prefix("@@ -"))
        .ok_or_else(invalid_selection)?
        .split(' ');
    let old = spans
        .next()
        .and_then(span_range)
        .ok_or_else(invalid_selection)?;
    let new = spans
        .next()
        .and_then(|span| span.strip_prefix('+'))
        .and_then(span_range)
        .ok_or_else(invalid_selection)?;
    Ok((old, new))
}

// git apply can relocate a patch to other matching context. Only translate an
// index range when the same source lines are known to exist in HEAD.
fn head_position(staged: &[u8], source: Range<usize>) -> Result<usize, CommandError> {
    let mut position = source.start;
    for range in hunk_ranges(staged) {
        let (head, index) = hunk_spans(&staged[range])?;
        if !source.is_empty() && source.end <= index.start {
            break;
        }
        if source.is_empty() || source.start < index.end {
            return Err(CommandError::new(
                "dependent_selection",
                "所选区块与已暂存的改动重叠，请先分开处理。",
            ));
        }
        position = head.end + (source.start - index.end);
    }
    Ok(position)
}

pub(crate) fn selected_patch(
    patch: &[u8],
    selections: &[ChangeSelection],
    reverse: bool,
    staged: &[u8],
) -> Result<Vec<u8>, CommandError> {
    let ranges = hunk_ranges(patch);
    let header = ranges.first().ok_or_else(invalid_selection)?.start;
    let mut result = patch[..header].to_vec();
    let mut delta = 0_isize;
    let mut matched = vec![false; selections.len()];
    for (index, range) in ranges.into_iter().enumerate() {
        let mut lines = patch[range]
            .split_inclusive(|byte| *byte == b'\n')
            .peekable();
        let header = lines.next().ok_or_else(invalid_selection)?;
        let (old, new) = hunk_spans(header)?;
        let (mut old_line, mut new_line) = (old.start, new.start);
        let (mut old_count, mut new_count) = (0_usize, 0_usize);
        let mut body = Vec::new();
        let mut changed = false;
        while let Some(line) = lines.next() {
            let marker = line[0];
            if marker != b'+' {
                old_line += 1;
            }
            if marker != b'-' {
                new_line += 1;
            }
            let no_newline = lines.next_if(|next| next.starts_with(b"\\ "));
            let mut output = marker;
            if matches!(marker, b'-' | b'+') {
                let mut selected = false;
                for (i, selection) in selections.iter().enumerate() {
                    let contains = match *selection {
                        ChangeSelection::Hunk(hunk) => hunk == index,
                        ChangeSelection::Lines { old, start, end } => {
                            let number = if old { old_line } else { new_line };
                            start > 0 && old == (marker == b'-') && (start..=end).contains(&number)
                        }
                    };
                    if contains {
                        matched[i] = true;
                        selected = true;
                    }
                }
                if selected {
                    changed = true;
                } else if marker == (if reverse { b'-' } else { b'+' }) {
                    continue;
                } else {
                    output = b' ';
                }
            }
            old_count += usize::from(output != b'+');
            new_count += usize::from(output != b'-');
            body.push(output);
            body.extend_from_slice(&line[1..]);
            if let Some(note) = no_newline {
                body.extend_from_slice(note);
            }
        }
        if !changed {
            continue;
        }
        let source = if reverse {
            new.start
        } else {
            head_position(staged, old)?
        };
        let target = source
            .checked_add_signed(delta)
            .ok_or_else(invalid_selection)?;
        let (before, after) = if reverse {
            (target, source)
        } else {
            (source, target)
        };
        let old_start = before + usize::from(old_count != 0);
        let new_start = after + usize::from(new_count != 0);
        result.extend_from_slice(
            format!("@@ -{old_start},{old_count} +{new_start},{new_count} @@\n").as_bytes(),
        );
        result.extend_from_slice(&body);
        let change = new_count as isize - old_count as isize;
        delta += if reverse { -change } else { change };
    }
    if result.len() == header || matched.contains(&false) {
        return Err(invalid_selection());
    }
    Ok(result)
}
