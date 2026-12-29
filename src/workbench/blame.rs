use std::{collections::HashMap, sync::Arc};

use bushlark_core::{Annotation, AnnotationRow, FileRevision, align_annotations};
use gpui_kit::component::{
    h_flex,
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{BlameColor, BlameName, Settings, language, prefs, save_settings};
use crate::ui::{
    copy_text,
    form::Form,
    label, menu_item, short_oid,
    theme::{Region, palette},
    timestamp, tool,
};

pub struct AnnotatedFile {
    pub path: String,
    pub revision: Option<String>,
    pub lines: Vec<Annotation>,
}

impl AnnotatedFile {
    pub fn title(&self, cx: &App) -> String {
        let revision = self
            .revision
            .as_deref()
            .map(short_oid)
            .unwrap_or(language(cx)("Working Tree", "工作区"));
        format!("{}  {revision}", self.path)
    }
}

pub enum BlameEvent {
    Locate(String),
    ShowCommit(String),
    Compare(FileRevision, Arc<AnnotatedFile>),
}

pub struct Blame {
    pub current: Arc<AnnotatedFile>,
    before: Option<Arc<AnnotatedFile>>,
    rows: Vec<AnnotationRow>,
    order: HashMap<String, usize>,
}

impl EventEmitter<BlameEvent> for Blame {}

impl Blame {
    pub fn new(current: Arc<AnnotatedFile>, before: Option<Arc<AnnotatedFile>>) -> Self {
        let rows = before
            .as_ref()
            .map(|a| align_annotations(&a.lines, &current.lines))
            .unwrap_or_default();
        let mut revisions = HashMap::new();
        for line in current
            .lines
            .iter()
            .chain(before.iter().flat_map(|file| &file.lines))
        {
            revisions.entry(line.oid.as_str()).or_insert(line.timestamp);
        }
        let mut commits = revisions.into_iter().collect::<Vec<_>>();
        commits.sort_unstable_by_key(|&(oid, time)| (time, oid));
        let order = commits
            .into_iter()
            .enumerate()
            .map(|(i, (oid, _))| (oid.to_owned(), i))
            .collect();
        Self {
            current,
            before,
            rows,
            order,
        }
    }

    fn options(&self, cx: &App) -> AnyElement {
        let tr = language(cx);
        let color = prefs(cx).blame_color;
        let name = prefs(cx).blame_name;
        tool(
            "blame-options",
            Glyph::Settings2,
            tr("Annotation options", "注释选项"),
        )
        .dropdown_menu(move |mut menu, _, _| {
            for (title, value) in [
                (
                    tr("Color by revision order", "按提交顺序着色"),
                    BlameColor::Revision,
                ),
                (tr("Color by author", "按作者着色"), BlameColor::Author),
                (tr("Hide colors", "隐藏颜色"), BlameColor::Off),
            ] {
                menu = menu.item(PopupMenuItem::new(title).checked(value == color).on_click(
                    move |_, w, cx| {
                        cx.global_mut::<Settings>()
                            .update_preferences(|p| p.blame_color = value);
                        save_settings(w, cx);
                        cx.refresh_windows();
                    },
                ));
            }
            menu = menu.separator();
            for (title, value) in [
                (tr("Full name", "全名"), BlameName::Full),
                (tr("First name", "名"), BlameName::First),
                (tr("Last name", "姓"), BlameName::Last),
                (tr("Initials", "姓名首字母"), BlameName::Initials),
            ] {
                menu = menu.item(PopupMenuItem::new(title).checked(value == name).on_click(
                    move |_, w, cx| {
                        cx.global_mut::<Settings>()
                            .update_preferences(|p| p.blame_name = value);
                        save_settings(w, cx);
                        cx.refresh_windows();
                    },
                ));
            }
            menu
        })
        .into_any_element()
    }

    fn row(
        &self,
        file: &Arc<AnnotatedFile>,
        index: usize,
        left: bool,
        changed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let line = &file.lines[index];
        let committed = line.committed();
        let start = index == 0 || file.lines[index - 1].oid != line.oid;
        let hash = if !start {
            String::new()
        } else if committed {
            short_oid(&line.oid).to_owned()
        } else {
            tr("Local", "本地").to_string()
        };
        let color = match prefs(cx).blame_color {
            BlameColor::Revision => p.lanes[self.order[&line.oid] % p.lanes.len()],
            BlameColor::Author => {
                let key = line.author.bytes().fold(0usize, |value, byte| {
                    value.wrapping_mul(31).wrapping_add(byte as usize)
                });
                p.lanes[key % p.lanes.len()]
            }
            BlameColor::Off => p.muted,
        };
        let mut parts = line.author.split_whitespace();
        let name = if committed && start {
            match prefs(cx).blame_name {
                BlameName::Full => line.author.clone(),
                BlameName::First => parts.next().unwrap_or_default().to_owned(),
                BlameName::Last => parts.next_back().unwrap_or_default().to_owned(),
                BlameName::Initials => parts.filter_map(|word| word.chars().next()).collect(),
            }
        } else {
            String::new()
        };
        let hint = format!(
            "{}  {}\n{}\n{}",
            line.author,
            timestamp(line.timestamp),
            line.summary,
            line.source
        );
        let source = line.source.clone();
        let revision = FileRevision {
            oid: line.oid.clone(),
            path: line.path.clone(),
        };
        let previous = line.previous.clone();
        let origin = file.clone();
        let owner = cx.weak_entity();
        let oid = line.oid.clone();
        let split = self.before.is_some();
        h_flex()
            .id((if left { "prior-row" } else { "annotation-row" }, index))
            .h(px(24.))
            .flex_1()
            .min_w_0()
            .gap_2()
            .px_2()
            .text_size(px(12.))
            .when(prefs(cx).blame_color != BlameColor::Off, |row| {
                row.border_l_2().border_color(color.opacity(0.6))
            })
            .when(left, |row| row.border_r_1().border_color(p.line))
            .when(changed, |row| {
                row.bg(if left { p.patch_remove } else { p.patch_add }.opacity(0.11))
            })
            .hover(|el| el.bg(p.hover))
            .child(label(hash).text_color(color).w(px(64.)).flex_shrink_0())
            .child(label(name).w(px(if split { 81. } else { 118. })))
            .when(!split, |el| {
                el.child(
                    label(if committed && start {
                        timestamp(line.timestamp)
                    } else {
                        String::new()
                    })
                    .text_color(p.muted)
                    .w(px(112.)),
                )
            })
            .child(
                label((index + 1).to_string())
                    .text_color(p.muted)
                    .w(px(32.))
                    .text_right(),
            )
            .child(
                label(source.clone())
                    .font_family(Region::Diff.font(cx))
                    .flex_1()
                    .id((if left { "prior-line" } else { "line" }, index))
                    .test_support(),
            )
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .when(committed, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(BlameEvent::Locate(oid.clone()));
                    }))
            })
            .context_menu(move |mut menu, _, _| {
                if committed {
                    let oid = revision.oid.clone();
                    let copy = oid.clone();
                    let current = revision.clone();
                    let file = origin.clone();
                    menu = menu
                        .item(menu_item(
                            &owner,
                            tr("Show Commit", "查看提交"),
                            move |_, _, cx| {
                                cx.emit(BlameEvent::ShowCommit(oid.clone()));
                            },
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Annotate This Revision", "注释此修订版"),
                            move |_, _, cx| {
                                cx.emit(BlameEvent::Compare(current.clone(), file.clone()));
                            },
                        ))
                        .item(
                            PopupMenuItem::new(tr("Copy Revision", "复制提交哈希"))
                                .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
                        );
                }
                if let Some(previous) = previous.clone() {
                    let file = origin.clone();
                    menu = menu.item(menu_item(
                        &owner,
                        tr("Annotate Previous Revision", "注释上一版本"),
                        move |_, _, cx| {
                            cx.emit(BlameEvent::Compare(previous.clone(), file.clone()));
                        },
                    ));
                }
                let source = source.clone();
                menu.item(
                    PopupMenuItem::new(tr("Copy Line", "复制行"))
                        .on_click(move |_, _, cx| copy_text(source.clone(), cx)),
                )
            })
            .into_any_element()
    }

    fn compare_revision(&self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let tr = language(cx);
        Form::new(
            tr("Annotate Revision", "注释指定版本"),
            tr("Compare", "比较"),
        )
        .field(tr("Revision", "修订版本"), "HEAD")
        .field(
            tr("Path at this revision", "该版本中的路径"),
            self.current.path.clone(),
        )
        .open(w, cx, move |v, _, cx| {
            if v.fields.iter().any(String::is_empty) {
                return false;
            }
            let target = FileRevision {
                oid: v.fields[0].clone(),
                path: v.fields[1].clone(),
            };
            let _ = owner.update(cx, |this, cx| {
                cx.emit(BlameEvent::Compare(target, this.current.clone()))
            });
            true
        });
    }
}

impl Render for Blame {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let tr = language(cx);
        let p = palette(cx);
        let count = if self.before.is_some() {
            self.rows.len()
        } else {
            self.current.lines.len()
        };
        let rows = uniform_list("blame", count, move |range, _, cx| {
            owner
                .update(cx, |this, cx| {
                    range
                        .map(|i| {
                            if let Some(before) = &this.before {
                                let row = &this.rows[i];
                                let gap =
                                    || div().h(px(24.)).flex_1().bg(p.paper).into_any_element();
                                h_flex()
                                    .w_full()
                                    .child(
                                        row.left
                                            .map(|idx| this.row(before, idx, true, row.changed, cx))
                                            .unwrap_or_else(gap),
                                    )
                                    .child(
                                        row.right
                                            .map(|idx| {
                                                this.row(&this.current, idx, false, row.changed, cx)
                                            })
                                            .unwrap_or_else(gap),
                                    )
                                    .into_any_element()
                            } else {
                                h_flex()
                                    .w_full()
                                    .child(this.row(&this.current, i, false, false, cx))
                                    .into_any_element()
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .h(px(35.))
                    .gap_2()
                    .px_2()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(p.line)
                    .when_some(self.before.as_ref(), |el, file| {
                        el.child(label(file.title(cx)).w(relative(0.5)).text_ellipsis_start())
                    })
                    .child(label(self.current.title(cx)).flex_1().text_ellipsis_start())
                    .child(
                        tool(
                            "blame-compare",
                            Glyph::GitCompare,
                            tr("Annotate Revision…", "注释指定版本…"),
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.compare_revision(w, cx))),
                    )
                    .child(self.options(cx)),
            )
            .child(div().flex_1().min_h_0().child(rows.size_full()))
    }
}
