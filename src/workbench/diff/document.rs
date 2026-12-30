use std::{ops::Range, sync::LazyLock};

use bushlark_core::DiffDocuments;
use gpui_kit::{SharedString, component::diff::DiffInlineUnit};
use similar::{Algorithm, ChangeTag, utils};
use syntect::{
    easy::ScopeRangeIterator,
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
};

use crate::workbench::selection::ChangedLine;

pub(super) struct Document {
    pub source: [SharedString; 2],
    pub lines: [Vec<Line>; 2],
    pub edits: Vec<Edit>,
}

pub(super) struct Line {
    pub start: usize,
    pub text: SharedString,
    pub syntax: Vec<(Range<usize>, &'static str)>,
}

pub(super) struct Edit {
    pub lines: [Range<usize>; 2],
    pub hunk: usize,
}

impl Edit {
    pub(super) fn changed_lines(&self) -> impl Iterator<Item = ChangedLine> {
        self.lines.iter().enumerate().flat_map(|(side, lines)| {
            lines.clone().map(move |line| ChangedLine {
                old: side == 0,
                number: line + 1,
            })
        })
    }
}

impl Document {
    pub(super) fn new(edits: Vec<Edit>, docs: &DiffDocuments, language: &str) -> Option<Self> {
        let last = edits.last()?;
        let lines = [
            source(&docs.before, language)?,
            source(&docs.after, language)?,
        ];
        if lines[0].len().checked_sub(last.lines[0].end)?
            != lines[1].len().checked_sub(last.lines[1].end)?
        {
            return None;
        }
        Some(Self {
            source: [docs.before.clone().into(), docs.after.clone().into()],
            lines,
            edits,
        })
    }
}

fn token(scopes: &ScopeStack) -> Option<&'static str> {
    static TOKENS: LazyLock<Vec<(Scope, &str)>> = LazyLock::new(|| {
        [
            ("comment", "comment"),
            ("string", "string"),
            ("keyword.operator", "operator"),
            ("keyword", "keyword"),
            ("storage", "keyword"),
            ("constant.numeric", "number"),
            ("constant", "constant"),
            ("entity.name.function", "function"),
            ("support.function", "function"),
            ("variable.function", "function"),
            ("entity.name.tag", "tag"),
            ("entity.other.attribute-name", "attribute"),
            ("entity.name.type", "type"),
            ("support.type", "type"),
            ("support.class", "type"),
            ("variable.language", "variable.special"),
        ]
        .into_iter()
        .map(|(prefix, name)| (Scope::new(prefix).unwrap(), name))
        .collect()
    });
    scopes.as_slice().iter().rev().find_map(|scope| {
        TOKENS
            .iter()
            .find(|(prefix, _)| prefix.is_prefix_of(*scope))
            .map(|(_, name)| *name)
    })
}

fn source(text: &str, language: &str) -> Option<Vec<Line>> {
    static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
    let language = match language {
        "csharp" => "cs",
        "make" => "Makefile",
        "embedded_template" => "erb",
        other => other,
    };
    let mut parser = SYNTAXES.find_syntax_by_token(language).map(ParseState::new);
    let mut scopes = ScopeStack::new();
    let mut lines = Vec::new();
    let mut start = 0;
    for raw in text.split_inclusive('\n') {
        let mut text = raw.replace('\t', "    ");
        let content_len = text.lines().next()?.len();
        let mut syntax = Vec::new();
        if let Some(parser) = &mut parser
            && text.len() <= 10_000
        {
            let operations = parser.parse_line(&text, &SYNTAXES).ok()?;
            for (mut range, op) in ScopeRangeIterator::new(&operations, &text) {
                scopes.apply(op).ok()?;
                range.end = range.end.min(content_len);
                if !range.is_empty()
                    && let Some(name) = token(&scopes)
                {
                    syntax.push((range, name));
                }
            }
        }
        text.truncate(content_len);
        lines.push(Line {
            start,
            text: text.into(),
            syntax,
        });
        start += raw.len();
    }
    Some(lines)
}

pub(super) fn inline(before: &str, after: &str, unit: DiffInlineUnit) -> [Vec<Range<usize>>; 2] {
    let mut spans = [Vec::new(), Vec::new()];
    if before == after || before.len().max(after.len()) > 2_000 {
        return spans;
    }
    let changes = match unit {
        DiffInlineUnit::Character => utils::diff_graphemes(Algorithm::Myers, before, after),
        _ => utils::diff_unicode_words(Algorithm::Myers, before, after),
    };
    let mut offsets = [0; 2];
    for (tag, text) in changes {
        let side = match tag {
            ChangeTag::Delete => 0,
            ChangeTag::Insert => 1,
            ChangeTag::Equal => {
                offsets[0] += text.len();
                offsets[1] += text.len();
                continue;
            }
        };
        let start = offsets[side];
        offsets[side] += text.len();
        spans[side].push(start..offsets[side]);
    }
    spans
}
