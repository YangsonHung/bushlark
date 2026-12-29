use bushlark_core::BranchHistory;
use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::graph;
use crate::settings::language;
use crate::ui::{icon, key_label, label, short_oid, theme::palette, timestamp};

pub enum BranchEvent {
    Show(String),
    Locate(String),
    Diff(String, String),
}

struct Column {
    name: String,
    history: BranchHistory,
    search: Entity<InputState>,
    visible: Vec<usize>,
    selected: Option<usize>,
}

pub struct BranchComparison {
    columns: [Column; 2],
}

impl EventEmitter<BranchEvent> for BranchComparison {}

impl BranchComparison {
    pub fn new(
        sides: [(String, BranchHistory); 2],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut index = 0;
        let columns = sides.map(|(name, history)| {
            let i = index;
            index += 1;
            let search = cx.new(|cx| InputState::new(w, cx));
            cx.subscribe(&search, move |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let filter = input.read(cx).value().to_lowercase();
                    let col = &mut this.columns[i];
                    col.visible = col
                        .history
                        .rows
                        .iter()
                        .enumerate()
                        .filter(|(_, row)| {
                            row.summary.to_lowercase().contains(&filter)
                                || row.author_name.to_lowercase().contains(&filter)
                                || row.oid.starts_with(&filter)
                        })
                        .map(|(idx, _)| idx)
                        .collect();
                    col.selected = col.visible.first().copied();
                    cx.notify();
                }
            })
            .detach();
            let visible = (0..history.rows.len()).collect::<Vec<_>>();
            Column {
                name,
                history,
                search,
                selected: visible.first().copied(),
                visible,
            }
        });
        Self { columns }
    }

    fn column(&self, i: usize, cx: &Context<Self>) -> AnyElement {
        let col = &self.columns[i];
        let tr = language(cx);
        let p = palette(cx);
        let owner = cx.weak_entity();
        let rows = uniform_list(
            ("unique-commits", i),
            col.visible.len(),
            move |range, _, cx| {
                owner
                    .update(cx, |this, cx| {
                        let col = &this.columns[i];
                        range
                            .filter_map(|row| {
                                let entry = *col.visible.get(row)?;
                                let commit = &col.history.rows[entry];
                                Some(
                                    h_flex()
                                        .id(("unique-row", entry))
                                        .h(px(26.))
                                        .pr_2()
                                        .w_full()
                                        .gap_1()
                                        .when_else(
                                            col.selected == Some(entry),
                                            |el| el.bg(p.accent_light),
                                            |el| el.hover(|el| el.bg(p.hover)),
                                        )
                                        .cursor_pointer()
                                        .child(graph(commit, commit.oid == col.history.oid, cx))
                                        .child(label(commit.summary.clone()).flex_1())
                                        .child(
                                            key_label(commit.author_name.clone(), cx)
                                                .max_w(px(105.)),
                                        )
                                        .on_click(cx.listener(
                                            move |this, event: &ClickEvent, _, cx| {
                                                this.columns[i].selected = Some(entry);
                                                if event.click_count() >= 2 {
                                                    cx.emit(BranchEvent::Show(
                                                        this.columns[i].history.rows[entry]
                                                            .oid
                                                            .clone(),
                                                    ));
                                                }
                                                cx.notify();
                                            },
                                        ))
                                        .test_support(),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            },
        )
        .size_full();
        let selected = col.selected.and_then(|index| col.history.rows.get(index));
        v_flex()
            .size_full()
            .border_1()
            .border_color(p.line)
            .rounded(px(6.))
            .overflow_hidden()
            .child(
                h_flex()
                    .p_2()
                    .gap_2()
                    .child(icon(Glyph::GitBranch))
                    .child(
                        label(col.name.clone())
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(key_label(
                        format!(
                            "{} {}",
                            col.visible.len(),
                            tr("unique commits", "个独有提交")
                        ),
                        cx,
                    )),
            )
            .child(
                div().px_2().pb_2().child(
                    Input::new(&col.search)
                        .id(("compare-search", i))
                        .small()
                        .cleanable(true)
                        .aria_label(tr("Filter commits", "筛选提交"))
                        .prefix(icon(Glyph::Search)),
                ),
            )
            .child(div().flex_1().min_h_0().child(rows))
            .when_some(selected, |el, commit| {
                let show = commit.oid.clone();
                let locate = show.clone();
                el.child(
                    v_flex()
                        .gap_2()
                        .p_2()
                        .border_t_1()
                        .border_color(p.line)
                        .child(label(commit.summary.clone()))
                        .child(key_label(
                            format!(
                                "{}   {}   {}",
                                short_oid(&commit.oid),
                                commit.author_name,
                                timestamp(commit.committed_at)
                            ),
                            cx,
                        ))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new(("compare-commit", i))
                                        .small()
                                        .label(tr("Show Changes", "显示更改"))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(BranchEvent::Show(show.clone()))
                                        })),
                                )
                                .child(
                                    Button::new(("locate-commit", i))
                                        .small()
                                        .ghost()
                                        .label(tr("Show in Log", "在日志中定位"))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(BranchEvent::Locate(locate.clone()))
                                        })),
                                ),
                        ),
                )
            })
            .into_any_element()
    }
}

impl Render for BranchComparison {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let [left, right] = &self.columns;
        let left_tip = left.history.oid.clone();
        let right_tip = right.history.oid.clone();
        let selected = left.selected.zip(right.selected).map(|(a, b)| {
            (
                left.history.rows[a].oid.clone(),
                right.history.rows[b].oid.clone(),
            )
        });
        v_flex()
            .size_full()
            .p_2()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("compare-tips")
                            .small()
                            .primary()
                            .label(tr("Show Branch Diff", "比较分支文件"))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(BranchEvent::Diff(left_tip.clone(), right_tip.clone()))
                            })),
                    )
                    .when_some(selected, |el, (from, to)| {
                        el.child(
                            Button::new("compare-rows")
                                .small()
                                .label(tr("Compare Selected Commits", "比较选中提交"))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(BranchEvent::Diff(from.clone(), to.clone()))
                                })),
                        )
                    }),
            )
            .child(
                div().flex_1().min_h_0().w_full().child(
                    h_resizable("branch-comparison")
                        .child(
                            resizable_panel()
                                .size_range(px(200.)..px(3000.))
                                .child(self.column(0, cx)),
                        )
                        .child(
                            resizable_panel()
                                .size_range(px(200.)..px(3000.))
                                .child(self.column(1, cx)),
                        ),
                ),
            )
    }
}
