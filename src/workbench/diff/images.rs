use std::sync::Arc;

use gpui_kit::component::{
    Selectable, Sizable,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use gpui_kit::*;

use super::{Comparison, Content, Origin};
use crate::settings::language;
use crate::ui::{key_label, theme::palette};

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum PictureMode {
    #[default]
    Split,
    Overlay,
    Before,
    After,
}

pub(super) type Versions = [Option<Arc<Image>>; 3];

impl Content {
    pub fn with_pictures(mut self, format: ImageFormat, bytes: [Option<Vec<u8>>; 3]) -> Self {
        self.pictures =
            Some(bytes.map(|bytes| bytes.map(|data| Arc::new(Image::from_bytes(format, data)))));
        self
    }
}

impl Comparison {
    pub(super) fn image_view(&self, images: &Versions, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let index = tr("Staging Area", "暂存区");
        let (names, a, b) = match &self.content.source {
            Origin::Change { staged: true, .. } => (["HEAD", index], 0, 1),
            Origin::Change { staged: false, .. } => ([index, tr("Working Tree", "工作区")], 1, 2),
            _ => ([tr("Parent", "父提交"), tr("Commit", "当前提交")], 0, 1),
        };
        let before = &images[a];
        let after = &images[b];
        let toolbar = h_flex()
            .px_2()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(p.line)
            .children(
                [
                    (PictureMode::Split, "picture-split", tr("Split", "并排")),
                    (
                        PictureMode::Overlay,
                        "picture-overlay",
                        tr("Overlay", "叠加"),
                    ),
                    (PictureMode::Before, "picture-before", names[0]),
                    (PictureMode::After, "picture-after", names[1]),
                ]
                .into_iter()
                .map(|(mode, id, title)| {
                    Button::new(id)
                        .small()
                        .ghost()
                        .selected(self.picture_mode == mode)
                        .label(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.picture_mode = mode;
                            cx.notify()
                        }))
                }),
            );
        let pane = |caption: &'static str, source: &Option<Arc<Image>>| {
            let mut view = v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .gap_2()
                .p_3()
                .items_center()
                .justify_center();
            if let Some(image) = source {
                view = view
                    .child(key_label(
                        format!("{caption}   {} B", image.bytes.len()),
                        cx,
                    ))
                    .child(
                        div().flex_1().min_h_0().w_full().child(
                            img(image.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                    );
            } else {
                view = view.child(key_label(tr("No file", "无文件"), cx));
            }
            view
        };
        let mut body = h_flex().flex_1().min_h_0().w_full();
        body = match self.picture_mode {
            PictureMode::Split => body
                .child(pane(names[0], before))
                .child(div().h_full().w(px(1.)).bg(p.line))
                .child(pane(names[1], after)),
            PictureMode::Before => body.child(pane(names[0], before)),
            PictureMode::After => body.child(pane(names[1], after)),
            PictureMode::Overlay => {
                body.relative()
                    .children([before, after].into_iter().flatten().enumerate().map(
                        |(i, image)| {
                            div()
                                .absolute()
                                .inset_0()
                                .p_4()
                                .opacity(if i == 0 { 1. } else { 0.5 })
                                .child(
                                    img(image.clone())
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                )
                        },
                    ))
            }
        };
        v_flex()
            .size_full()
            .child(toolbar)
            .child(body)
            .into_any_element()
    }
}
