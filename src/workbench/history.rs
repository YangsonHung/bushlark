mod branches;
mod details;
mod file_rewrite;
mod filters;
mod log;
mod project;

pub(crate) use project::ProjectLog;

pub(super) use branches::{BranchComparison, BranchEvent};

use std::collections::{HashMap, HashSet};

use bushlark_core::{
    CommitDetails, CommitIdentity, HistoryFilters, HistoryPage, HistoryRow, RowEdge,
    SignatureVerification,
};
use gpui_kit::{component::input::InputState, *};

use crate::settings::language;
use crate::ui::theme::palette;

pub struct History {
    pub search: Entity<InputState>,
    pub focus: FocusHandle,
    pub scroll: UniformListScrollHandle,
    pub filters: HistoryFilters,
    pub scope: Option<String>,
    pub page: Option<HistoryPage>,
    last_lane: usize,
    pub selected: Option<usize>,
    pub restore_selection: Option<(usize, String)>,
    pub compare: Option<String>,
    pub details: Option<CommitDetails>,
    pub identity: Option<CommitIdentity>,
    pub signature: Option<SignatureVerification>,
    pub files_scroll: UniformListScrollHandle,
    pub file: Option<usize>,
    pub collapsed: HashSet<String>,
    pub loading: bool,
    pub restart: bool,
    pub error: Option<String>,
    pub badges: HashMap<String, Vec<String>>,
    pub bookmarks_only: bool,
}

impl History {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let tr = language(cx);
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Text or hash", "文本或哈希")));
        Self {
            search,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            filters: HistoryFilters::default(),
            scope: None,
            page: None,
            last_lane: 0,
            selected: None,
            restore_selection: None,
            compare: None,
            details: None,
            identity: None,
            signature: None,
            files_scroll: UniformListScrollHandle::new(),
            file: None,
            collapsed: HashSet::new(),
            loading: false,
            restart: false,
            error: None,
            badges: HashMap::new(),
            bookmarks_only: false,
        }
    }

    pub fn rows(&self) -> &[HistoryRow] {
        self.page
            .as_ref()
            .map(|p| p.rows.as_slice())
            .unwrap_or_default()
    }

    pub fn current(&self) -> Option<&HistoryRow> {
        self.selected.and_then(|i| self.rows().get(i))
    }

    pub fn selected_oid(&self) -> Option<String> {
        self.current().map(|row| row.oid.clone())
    }

    pub fn filter_active(&self) -> bool {
        self.filters.current_author
            || self.filters.author.is_some()
            || self.filters.since.is_some()
            || self.filters.until.is_some()
            || self.filters.path.is_some()
            || !self.filters.text.is_empty()
            || self.bookmarks_only
    }
}

fn last_lane(rows: &[HistoryRow]) -> usize {
    rows.iter()
        .flat_map(|row| {
            std::iter::once(row.node_column)
                .chain(row.segments.iter().map(|segment| segment.to_column))
        })
        .max()
        .unwrap_or(0)
}

fn graph(row: &HistoryRow, head: bool, cx: &App) -> impl IntoElement + use<> {
    draw_graph(
        row,
        head,
        last_lane(std::slice::from_ref(row)),
        158.,
        None,
        cx,
    )
}

fn draw_graph(
    row: &HistoryRow,
    head: bool,
    last_lane: usize,
    lane_width: f32,
    placement: Option<&project::ProjectRow>,
    cx: &App,
) -> impl IntoElement + use<> {
    let colors = palette(cx).lanes;
    let offset = placement.map_or(0, |item| item.offset);
    let node = offset + row.node_column;
    let mut segments = row.segments.clone();
    if let Some(item) = placement {
        for edge in &mut segments {
            edge.from_column += offset;
            edge.to_column += offset;
        }
        segments.extend(
            item.through
                .iter()
                .map(|&column| bushlark_core::GraphSegment {
                    from_column: column,
                    from_edge: RowEdge::Top,
                    to_column: column,
                    to_edge: RowEdge::Bottom,
                }),
        );
    }
    let spacing = (lane_width / last_lane.max(1) as f32).min(17.);
    let width = last_lane as f32 * spacing + 32.;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let x = |col: usize| bounds.left() + px(16.5 + col as f32 * spacing);
            let y = |edge: RowEdge| match edge {
                RowEdge::Top => bounds.top(),
                RowEdge::Center => bounds.center().y,
                RowEdge::Bottom => bounds.bottom(),
            };
            for edge in &segments {
                let mut path = PathBuilder::stroke(px(1.));
                path.move_to(point(x(edge.from_column), y(edge.from_edge)));
                path.line_to(point(x(edge.to_column), y(edge.to_edge)));
                if let Ok(path) = path.build() {
                    window.paint_path(path, colors[edge.to_column % colors.len()]);
                }
            }
            let middle = point(x(node), bounds.center().y);
            let color = colors[node % colors.len()];
            let radius = 4.25;
            let dot =
                |r: f32| Bounds::new(middle - point(px(r), px(r)), size(px(2. * r), px(2. * r)));
            if head {
                window.paint_quad(fill(dot(6.6), color.opacity(0.3)).corner_radii(px(7.)));
            }
            window.paint_quad(fill(dot(radius), color).corner_radii(px(radius)));
        },
    )
    .w(px(width))
    .h_full()
    .flex_shrink_0()
}

pub fn parse_day(value: &str, end: bool) -> Option<i64> {
    let day = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?;
    let time = if end { day.succ_opt()? } else { day }.and_hms_opt(0, 0, 0)?;
    Some(
        time.and_local_timezone(chrono::Local)
            .earliest()?
            .timestamp()
            - i64::from(end),
    )
}

pub fn day_string(value: Option<i64>) -> String {
    value
        .and_then(|time| chrono::DateTime::from_timestamp(time, 0))
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}
