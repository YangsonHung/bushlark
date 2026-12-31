use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        menu::{DropdownMenu, PopupMenuItem},
    },
    *,
};

use super::{Workbench, WorkbenchEvent};
use crate::settings::language;
use crate::ui::{icon, label, theme::palette};
use crate::workspace::Projects;

impl Workbench {
    // Switching views when the popup is built dismisses the menu that anchors it.
    // Switch on command selection, then invoke the action on the original owner.
    pub(super) fn root_menu_item(
        owner: &WeakEntity<Self>,
        title: impl Into<SharedString>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> PopupMenuItem {
        let action = std::rc::Rc::new(action);
        crate::ui::menu_item(owner, title, move |repo, w, cx| {
            if repo.active {
                action(repo, w, cx);
            } else {
                cx.emit(WorkbenchEvent::Activate);
                let action = action.clone();
                cx.defer_in(w, move |repo, w, cx| {
                    if repo.active {
                        action(repo, w, cx);
                    }
                });
            }
        })
    }

    pub(super) fn root_label(&self) -> String {
        let root = self.session.root();
        if root == self.project_root {
            self.name.clone()
        } else {
            root.strip_prefix(&self.project_root)
                .unwrap_or(root)
                .display()
                .to_string()
        }
    }

    pub(super) fn root_color(index: usize, cx: &App) -> Hsla {
        let colors = palette(cx).lanes;
        colors[(index + 2) % colors.len()].opacity(0.80)
    }

    pub(super) fn root_marker(index: usize, cx: &App) -> Div {
        div()
            .size(px(12.))
            .rounded(px(3.))
            .flex_shrink_0()
            .bg(Self::root_color(index, cx))
    }

    pub(super) fn root_switcher(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let roots = Projects::roots(cx);
        if roots.len() < 2 {
            return None;
        }
        let tr = language(cx);
        let current = roots.iter().position(|v| v.entity_id() == cx.entity_id())?;
        let entries = roots
            .iter()
            .map(|v| {
                let repo = if v.entity_id() == cx.entity_id() {
                    self
                } else {
                    v.read(cx)
                };
                (
                    repo.root_label(),
                    repo.branch.clone(),
                    repo.session.root().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let owner = cx.weak_entity();
        let name = self.root_label();
        let caption = if current == 0 {
            tr("Main repository", "主仓库").to_owned()
        } else {
            name.clone()
        };
        Some(
            Button::new("repository-root")
                .small()
                .h(px(30.))
                .ghost()
                .accessibility_label(name.clone())
                .tooltip(self.session.root().display().to_string())
                .child(
                    h_flex()
                        .gap(px(5.))
                        .child(Self::root_marker(current, cx))
                        .child(label(caption).max_w(px(104.)).text_ellipsis_start())
                        .child(icon(Glyph::ChevronDown).size(px(12.))),
                )
                .dropdown_menu(move |mut menu, _, _| {
                    menu = menu.label(tr("Git Repositories", "Git 仓库"));
                    for (i, (name, branch, path)) in entries.iter().enumerate() {
                        let (name, branch, path) = (name.clone(), branch.clone(), path.clone());
                        let owner = owner.clone();
                        menu = menu.item(
                            PopupMenuItem::element(move |_, cx| {
                                h_flex()
                                    .gap_2()
                                    .w_full()
                                    .id(("repository-choice", i))
                                    .test_support()
                                    .child(Self::root_marker(i, cx))
                                    .child(
                                        label(name.clone()).max_w(px(208.)).text_ellipsis_start(),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        icon(Glyph::GitBranch)
                                            .size(px(13.))
                                            .text_color(palette(cx).muted),
                                    )
                                    .child(
                                        label(branch.clone())
                                            .max_w(px(167.))
                                            .text_color(palette(cx).muted),
                                    )
                            })
                            .accessibility_label(path.display().to_string())
                            .checked(i == current)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |_, cx| {
                                    cx.emit(WorkbenchEvent::SelectRoot(path.clone()))
                                });
                            }),
                        );
                    }
                    menu.min_w(px(270.)).max_h(px(380.)).scrollable(true)
                })
                .into_any_element(),
        )
    }
}
