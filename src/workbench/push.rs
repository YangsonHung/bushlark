use std::sync::Arc;

use bushlark_core::{CommandError, CommitFile, PushPreview, WorktreeSession};
use gpui_kit::{component::h_flex, prelude::FluentBuilder, *};

use crate::settings::language;
use crate::ui::{icons::file_icon, key_label, label, short_oid, theme::palette};

pub struct PushReview {
    preview: Arc<PushPreview>,
    session: Arc<WorktreeSession>,
    selected: usize,
    files: Option<Result<Vec<CommitFile>, CommandError>>,
}

impl PushReview {
    pub fn new(
        preview: Arc<PushPreview>,
        session: Arc<WorktreeSession>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut review = Self {
            preview,
            session,
            selected: 0,
            files: None,
        };
        if !review.preview.commits.is_empty() {
            review.select(0, cx);
        }
        review
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        self.files = None;
        let session = self.session.clone();
        let oid = self.preview.commits[index].oid.clone();
        let job = cx
            .background_executor()
            .spawn(async move { session.outgoing_commit_files(&oid) });
        cx.spawn(async move |view, cx| {
            let files = job.await;
            let _ = view.update(cx, |this, cx| {
                if this.selected == index {
                    this.files = Some(files);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn files(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let count = match &self.files {
            None => {
                return key_label(tr("Loading…", "正在读取…"), cx)
                    .p_2()
                    .into_any_element();
            }
            Some(Err(error)) => {
                return div()
                    .p_2()
                    .text_color(palette(cx).danger)
                    .child(error.message.clone())
                    .into_any_element();
            }
            Some(Ok(files)) if files.is_empty() => {
                return key_label(tr("No files changed", "没有文件变更"), cx)
                    .p_2()
                    .into_any_element();
            }
            Some(Ok(files)) => files.len(),
        };
        let view = cx.weak_entity();
        uniform_list(
            ("outgoing-files", self.selected),
            count,
            move |range, _, cx| {
                view.read_with(cx, |this, cx| {
                    let Some(Ok(files)) = &this.files else {
                        return Vec::new();
                    };
                    range
                        .filter_map(|i| {
                            let file = files.get(i)?;
                            let color = match file.status {
                                'A' => palette(cx).patch_add,
                                'D' => palette(cx).patch_remove,
                                _ => palette(cx).accent,
                            };
                            Some(
                                h_flex()
                                    .w_full()
                                    .h(px(26.))
                                    .px_2()
                                    .gap_2()
                                    .child(file_icon(&file.path, cx))
                                    .child(
                                        label(file.path.clone())
                                            .text_ellipsis_start()
                                            .flex_1()
                                            .id(("push-file", i))
                                            .test_support(),
                                    )
                                    .child(label(file.status.to_string()).text_color(color)),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            },
        )
        .size_full()
        .into_any_element()
    }
}

impl Render for PushReview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        if self.preview.commits.is_empty() {
            return key_label(tr("No outgoing commits", "没有待推送提交"), cx).into_any_element();
        }
        let view = cx.weak_entity();
        let p = palette(cx);
        let commits = uniform_list(
            "outgoing-commits",
            self.preview.commits.len(),
            move |range, _, cx| {
                view.update(cx, |this, cx| {
                    range
                        .map(|i| {
                            let commit = &this.preview.commits[i];
                            h_flex()
                                .h(px(26.))
                                .px_2()
                                .gap_2()
                                .cursor_pointer()
                                .id(("push-row", i))
                                .when_else(
                                    this.selected == i,
                                    |v| v.bg(p.accent_light),
                                    |v| v.hover(|s| s.bg(p.hover)),
                                )
                                .child(key_label(short_oid(&commit.oid).to_owned(), cx).w(px(70.)))
                                .child(
                                    label(commit.summary.clone())
                                        .flex_1()
                                        .id(("push-commit", i))
                                        .test_support(),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.select(i, cx)))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            },
        );
        h_flex()
            .h(px(210.))
            .w_full()
            .flex_shrink_0()
            .border_1()
            .border_color(p.line)
            .rounded(px(6.))
            .overflow_hidden()
            .child(div().w(relative(0.54)).h_full().child(commits.size_full()))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .border_l_1()
                    .border_color(p.line)
                    .child(self.files(cx)),
            )
            .into_any_element()
    }
}
