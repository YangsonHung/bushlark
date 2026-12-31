use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    component::{
        WindowExt,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        dialog::{DialogEntrance, DialogFooter},
        h_flex, v_flex,
    },
    *,
};

use super::{Opened, Projects, Workspace};
use crate::settings::{OpenProject, language};
use crate::ui::{label, theme::palette};

pub(super) enum Closing {
    Window,
    Project,
    Replace(Box<Opened>),
}

impl Workspace {
    // An external checkout can change the index while a prompt is open.
    pub(super) fn recheck_project(
        &mut self,
        mut opened: Opened,
        w: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Opened, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.sequence += 1;
        let request = (w.window_handle(), self.sequence);
        cx.global_mut::<Projects>().pending.insert(request);
        let check = cx.background_executor().spawn(async move {
            opened.settings_check = opened.session.check_project_settings();
            opened
        });
        cx.spawn_in(w, async move |owner, cx| {
            let opened = check.await;
            let _ = owner.update_in(cx, |this, w, cx| {
                cx.global_mut::<Projects>().pending.remove(&request);
                done(this, opened, w, cx);
            });
        })
        .detach();
    }

    pub(super) fn finish_close(
        &mut self,
        action: Closing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Closing::Window => window.remove_window(),
            Closing::Project => self.close_project(window, cx),
            Closing::Replace(opened) => {
                // A second window can finish opening the same path during a discard prompt.
                let projects = cx.global::<Projects>();
                let path = opened.session.root();
                if let Some(other) = projects.open.iter().find(|p| p.info.path == path) {
                    Projects::focus(other.window, cx);
                    return;
                }
                if projects.opening.contains(path) {
                    return;
                }
                cx.global_mut::<Projects>()
                    .open
                    .retain(|p| p.window != window.window_handle());
                self.attach(*opened, true, window, cx);
            }
        }
    }

    pub(super) fn ask_open_project(
        &self,
        opened: Opened,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let target = opened.session.root().display().to_string();
        let owner = cx.weak_entity();
        let pending = Cell::new(Some(opened));
        let remember = Rc::new(Cell::new(false));
        let choice = remember.clone();
        let choose = Rc::new(move |policy: OpenProject, w: &mut Window, cx: &mut App| {
            let Some(mut opened) = pending.take() else {
                return;
            };
            opened.remember = choice.get().then_some(policy);
            let _ = owner.update(cx, |this, cx| {
                this.recheck_project(opened, w, cx, move |this, opened, w, cx| {
                    this.add(opened, policy, true, w, cx);
                });
            });
        });

        let initial = cx.focus_handle();
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                initial.focus(window, cx);
            }
            let p = palette(cx);
            let flag = remember.clone();
            let new_window = choose.clone();
            let this_window = choose.clone();
            let enter = choose.clone();
            let title = tr("Open Project", "打开项目");
            let description = tr(
                "Open this project in a new window or replace the project in this window?",
                "在新窗口打开，还是替换当前窗口中的项目？",
            );
            dialog
                .w(px(456.).min(window.viewport_size().width - px(32.)))
                .centered()
                .entrance(DialogEntrance::Fade)
                .close_button(false)
                .overlay_closable(false)
                .bg(p.paper)
                .child(
                    h_flex()
                        .items_start()
                        .gap(px(14.))
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .size(px(25.))
                                .rounded_full()
                                .bg(p.primary)
                                .text_size(px(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.primary_ink)
                                .child("?"),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(12.))
                                .text_size(px(13.))
                                .child(
                                    label(title)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(14.)),
                                )
                                .child(
                                    label(target.clone())
                                        .text_ellipsis_start()
                                        .text_color(p.muted),
                                )
                                .child(div().line_height(px(19.)).child(description))
                                .child(
                                    Checkbox::new("remember-project-window")
                                        .label(tr("Don't ask again", "不再询问"))
                                        .checked(remember.get())
                                        .on_change(move |value, w, _| {
                                            flag.set(*value);
                                            w.refresh();
                                        }),
                                ),
                        ),
                )
                .on_ok(move |_, w, cx| {
                    enter(OpenProject::NewWindow, w, cx);
                    true
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .min_w(px(76.))
                                .label(tr("Cancel", "取消"))
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("open-new-window")
                                .track_focus(&initial)
                                .min_w(px(104.))
                                .label(tr("New Window", "新窗口"))
                                .on_click(move |_, w, cx| {
                                    new_window(OpenProject::NewWindow, w, cx);
                                    w.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("open-this-window")
                                .min_w(px(104.))
                                .primary()
                                .label(tr("This Window", "当前窗口"))
                                .on_click(move |_, w, cx| {
                                    this_window(OpenProject::ThisWindow, w, cx);
                                    w.close_dialog(cx);
                                }),
                        ),
                )
        });
    }
}
