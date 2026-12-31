use gpui_kit::component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, MoveDown, MoveUp},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    Launch, Workspace,
    switcher::{badge, project_colors, short_path},
};
use crate::settings::{Page, Recent, Settings, language, save_settings};
use crate::ui::{
    icon,
    icons::app_icon,
    label,
    theme::{Region, palette},
    tool,
};

impl Workspace {
    fn matching<'a>(&self, cx: &'a App) -> Vec<&'a Recent> {
        let pattern = self.search.read(cx).value().to_lowercase();
        cx.global::<Settings>()
            .recent
            .iter()
            .filter(|repo| {
                pattern.is_empty()
                    || repo
                        .path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&pattern)
                    || repo.branch.to_lowercase().contains(&pattern)
            })
            .collect()
    }

    pub(super) fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(repo) = self.matching(cx).get(self.recent_selection.unwrap_or(0)) {
            self.open(repo.path.clone(), Launch::Open, window, cx);
        }
    }

    fn select_recent(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(last) = self.matching(cx).len().checked_sub(1) else {
            return;
        };
        let current = self.recent_selection;
        let index = match key {
            "up" => current.unwrap_or(0).saturating_sub(1),
            "down" => current.map_or(0, |i| i + 1).min(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.recent_selection = Some(index);
        self.recent_scroll.scroll_to_item(index);
        cx.notify();
    }

    pub(super) fn launcher_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(w) || w.has_active_dialog(cx) || self.switcher.open {
            return;
        }
        match event.keystroke.key.as_str() {
            key @ ("up" | "down" | "home" | "end") => self.select_recent(key, cx),
            "enter" => self.open_selected(w, cx),
            "f" if event.keystroke.modifiers.platform => self.search.focus_handle(cx).focus(w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn launcher_sidebar(&self, window: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx).launcher();
        let tr = language(cx);
        let nav = |id: &'static str, title: &'static str| {
            Button::new(id)
                .ghost()
                .w_full()
                .h(px(33.))
                .rounded(px(4.))
                .pl(px(23.))
                .text_color(p.ink)
                .accessibility_label(title)
                .child(
                    label(title)
                        .w_full()
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(13.)),
                )
        };
        let projects = nav("project-switcher", tr("Projects", "项目"))
            .bg(p.accent_light)
            .text_color(p.selection_ink());
        v_flex()
            // Make room for the search prompt and translated action labels.
            .w((window.viewport_size().width - px(575.)).clamp(px(185.), px(225.)))
            .h_full()
            .flex_shrink_0()
            .px(px(12.))
            .pt(px(25.))
            .pb(px(12.))
            .border_r_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .h(px(36.))
                    .mb(px(23.))
                    .gap(px(7.))
                    .child(app_icon(35.))
                    .child(
                        v_flex()
                            .child(label("Bushlark").line_height(px(17.)))
                            .child(
                                label(env!("CARGO_PKG_VERSION"))
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .text_color(p.muted),
                            ),
                    ),
            )
            .child(self.project_menu(projects, cx))
            .child(
                nav("customize", tr("Customize", "自定义")).on_click(|_, w, cx| {
                    Self::show_settings(Some(Page::Appearance), w, cx);
                }),
            )
            .child(
                nav("launcher-keymap", tr("Keymap", "快捷键")).on_click(|_, w, cx| {
                    Self::show_settings(Some(Page::Keymap), w, cx);
                }),
            )
            .child(div().flex_1())
            .child(
                tool("settings", Glyph::Settings, tr("Settings  ⌘,", "设置  ⌘,"))
                    .with_size(px(22.))
                    .size(px(34.))
                    .on_click(|_, w, cx| Self::show_settings(None, w, cx)),
            )
    }

    fn launcher_toolbar(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx).launcher();
        let tr = language(cx);
        let action = |id: &'static str, title: &'static str, width: f32| {
            Button::new(id)
                .ghost()
                .flex_shrink_0()
                .min_w(px(width))
                .px(px(12.))
                .h(px(28.))
                .rounded(px(4.))
                .bg(p.paper)
                .border_1()
                .border_color(p.ink.opacity(0.16))
                .accessibility_label(title)
                .child(
                    label(title)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(13.))
                        .text_color(p.launcher_button_ink()),
                )
        };
        h_flex()
            .h(px(69.))
            .w_full()
            .flex_shrink_0()
            .pr(px(10.))
            .pt(px(2.))
            .gap(px(6.))
            .border_b_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .on_action(cx.listener(|this, _: &MoveUp, _, cx| this.select_recent("up", cx)))
                    .on_action(
                        cx.listener(|this, _: &MoveDown, _, cx| this.select_recent("down", cx)),
                    )
                    .child(
                        Input::new(&self.search)
                            .id("project-search")
                            .appearance(false)
                            .prefix(icon(Glyph::Search).size(px(15.)))
                            .text_size(px(13.))
                            .cleanable(true)
                            .aria_label(tr("Search or paste a path", "搜索或粘贴路径")),
                    ),
            )
            .child(
                action("init", tr("New Project", "新建项目"), 103.)
                    .on_click(cx.listener(|this, _, w, cx| this.create(false, w, cx))),
            )
            .child(
                action("open", tr("Open", "打开"), 72.)
                    .on_click(cx.listener(|this, _, w, cx| this.choose(w, cx))),
            )
            .child(
                action("clone", tr("Clone Repository", "克隆仓库"), 133.)
                    .on_click(cx.listener(|this, _, w, cx| this.create(true, w, cx))),
            )
    }

    pub(super) fn render_launcher(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = palette(cx).launcher();
        let tr = language(cx);
        let matches = self.matching(cx);
        let count = matches.len();
        let list = v_flex()
            .id("recent-list")
            .aria_label(tr("Recent Repositories", "最近仓库"))
            .track_scroll(&self.recent_scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .children(matches.into_iter().enumerate().map(|(i, repo)| {
                let path = repo.path.clone();
                let selected_path = path.clone();
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let selected = Some(i) == self.recent_selection;
                let secondary = if selected { p.selection_ink() } else { p.muted };
                h_flex()
                    .id(("recent", i))
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .aria_selected(selected)
                    .group("recent-project")
                    .h(px(72.))
                    .flex_shrink_0()
                    .w_full()
                    .items_start()
                    .gap(px(12.))
                    .pl(px(22.))
                    .pt(px(11.))
                    .pr(px(6.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when_else(
                        selected,
                        |el| el.bg(p.accent_light).text_color(secondary),
                        |el| el.hover(|el| el.bg(p.hover)),
                    )
                    .child(badge(&name, project_colors(&path)).mt(px(1.)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .line_height(px(14.))
                            .gap(px(6.))
                            .child(label(name))
                            .child(
                                label(short_path(&path))
                                    .text_size(px(12.))
                                    .text_ellipsis_start()
                                    .text_color(secondary),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .text_size(px(12.))
                                    .text_color(secondary)
                                    .child(icon(Glyph::GitBranch).size(px(14.)))
                                    .child(
                                        label(repo.branch.clone()).flex_1().text_ellipsis_start(),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .invisible()
                            .group_hover("recent-project", |el| el.visible())
                            .child(
                                tool(
                                    ("forget", i),
                                    Glyph::X,
                                    tr("Remove from Recents", "从最近仓库移除"),
                                )
                                .xsmall()
                                .on_click(cx.listener(
                                    move |this, _, w, cx| {
                                        cx.stop_propagation();
                                        cx.global_mut::<Settings>()
                                            .recent
                                            .retain(|r| r.path != path);
                                        this.recent_selection = match this.recent_selection {
                                            Some(index) if index > i => Some(index - 1),
                                            Some(index) if index == i => None,
                                            previous => previous,
                                        };
                                        save_settings(w, cx);
                                        crate::shortcuts::menus(cx);
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        this.recent_selection = Some(i);
                        this.focus.focus(w, cx);
                        if e.click_count() == 1 {
                            this.open(selected_path.clone(), Launch::Open, w, cx);
                        }
                        cx.notify();
                    }))
                    .test_support()
            }));
        let body = v_flex()
            .h_full()
            .flex_1()
            .min_w_0()
            .px(px(12.))
            .pb(px(12.))
            .gap(px(12.))
            .child(self.launcher_toolbar(cx))
            .when_else(
                count == 0,
                |el| {
                    el.child(
                        v_flex()
                            .flex_1()
                            .justify_center()
                            .items_center()
                            .gap_3()
                            .text_color(p.muted)
                            .child(icon(Glyph::FolderGit2).size(px(36.)))
                            .child(if self.search.read(cx).value().is_empty() {
                                tr("Drop a repository folder here", "将仓库目录拖到此处")
                            } else {
                                tr("No matching repositories", "没有匹配的仓库")
                            }),
                    )
                },
                |el| el.child(list),
            );
        h_flex()
            .size_full()
            .bg(p.surface)
            .text_color(p.ink)
            .font_family(Region::Launcher.font(cx))
            .child(self.launcher_sidebar(window, cx))
            .child(body)
            .into_any_element()
    }
}
