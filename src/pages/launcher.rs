use super::*;
use crate::entities::app_icon;
use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::Input,
};

impl Workspace {
    fn matching<'a>(&self, cx: &'a App) -> Vec<&'a Recent> {
        let pattern = self.search.read(cx).value().to_lowercase();
        cx.global::<Settings>()
            .recent
            .iter()
            .filter(|repo| {
                repo.path
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&pattern)
            })
            .collect()
    }

    pub(super) fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(repo) = self.matching(cx).get(self.recent_selection) {
            self.open(repo.path.clone(), Launch::Open, window, cx);
        }
    }

    pub(super) fn launcher_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(w) || w.has_active_dialog(cx) {
            return;
        }
        let last = self.matching(cx).len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "up" => self.recent_selection = self.recent_selection.saturating_sub(1),
            "down" => self.recent_selection = (self.recent_selection + 1).min(last),
            "home" => self.recent_selection = 0,
            "end" => self.recent_selection = last,
            "enter" => self.open_selected(w, cx),
            _ => return,
        }
        self.recent_scroll.scroll_to_item(self.recent_selection);
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_launcher(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let selection = self.recent_selection;
        let matches = self.matching(cx);
        let count = matches.len();
        let actions = v_flex()
            .w(px(224.))
            .h_full()
            .flex_shrink_0()
            .justify_center()
            .px_4()
            .gap_2()
            .bg(p.paper)
            .border_r_1()
            .border_color(p.line)
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .mb_6()
                    .child(app_icon())
                    .child(
                        label("Bushlark")
                            .text_size(px(26.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(key_label(format!("v{}", env!("CARGO_PKG_VERSION")), cx)),
            )
            .child(
                Button::new("open")
                    .primary()
                    .icon(icon(Glyph::FolderOpen))
                    .label(tr("Open Repository…", "打开仓库…"))
                    .on_click(cx.listener(|this, _, w, cx| this.choose(w, cx))),
            )
            .child(
                Button::new("clone")
                    .icon(icon(Glyph::Download))
                    .label(tr("Clone Repository…", "克隆仓库…"))
                    .on_click(cx.listener(|this, _, w, cx| this.create(true, w, cx))),
            )
            .child(
                Button::new("init")
                    .icon(icon(Glyph::FolderPlus))
                    .label(tr("New Repository…", "新建仓库…"))
                    .on_click(cx.listener(|this, _, w, cx| this.create(false, w, cx))),
            );
        let list = v_flex()
            .id("recent-list")
            .track_scroll(&self.recent_scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .gap_1()
            .children(matches.into_iter().enumerate().map(|(i, repo)| {
                let path = repo.path.clone();
                let selected_path = path.clone();
                let info = path.to_string_lossy().to_string();
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let badge = name.chars().take(2).collect::<String>().to_uppercase();
                let color = p.lanes[info.bytes().map(usize::from).sum::<usize>() % p.lanes.len()];
                h_flex()
                    .id(("recent", i))
                    .h(px(68.))
                    .flex_shrink_0()
                    .w_full()
                    .gap_3()
                    .px_3()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(i == selection, |el| el.bg(p.accent_light))
                    .when(i != selection, |el| el.hover(|el| el.bg(p.hover)))
                    .child(
                        h_flex()
                            .justify_center()
                            .flex_shrink_0()
                            .size(px(39.))
                            .rounded(px(9.))
                            .bg(color.opacity(0.18))
                            .text_color(color)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(badge),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(label(name).font_weight(FontWeight::SEMIBOLD))
                            .child(key_label(info, cx).text_ellipsis_start()),
                    )
                    .child(
                        h_flex()
                            .max_w(px(140.))
                            .gap_1()
                            .text_color(p.muted)
                            .child(icon(Glyph::GitBranch))
                            .child(label(repo.branch.clone())),
                    )
                    .child(
                        tool(
                            ("forget", i),
                            Glyph::X,
                            tr("Remove from Recents", "从最近仓库移除"),
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            cx.global_mut::<Settings>()
                                .recent
                                .retain(|r| r.path != path);
                            this.recent_selection =
                                this.recent_selection.min(count.saturating_sub(2));
                            save_settings(w, cx);
                            cx.notify();
                        })),
                    )
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        this.recent_selection = i;
                        this.focus.focus(w, cx);
                        if e.click_count() >= 2 {
                            this.open(selected_path.clone(), Launch::Open, w, cx);
                        }
                        cx.notify();
                    }))
                    .test_support()
            }));
        let body = v_flex()
            .size_full()
            .min_w_0()
            .px_6()
            .py_6()
            .gap_4()
            .child(
                h_flex()
                    .gap_4()
                    .justify_between()
                    .child(
                        label(tr("Recent Repositories", "最近仓库"))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(18.)),
                    )
                    .child(
                        div().w(px(233.)).child(
                            Input::new(&self.search)
                                .prefix(icon(Glyph::Search))
                                .small()
                                .cleanable(true)
                                .aria_label(tr("Search or paste a path", "搜索或粘贴路径")),
                        ),
                    ),
            )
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
                            .child(icon(Glyph::FolderGit2).size(px(40.)))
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
            .font_family(prefs(cx).font(Region::Launcher))
            .child(actions)
            .child(body)
            .into_any_element()
    }
}
