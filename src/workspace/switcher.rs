use std::path::{Path, PathBuf};

use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
    popover::Popover,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, base::actions::Cancel, prelude::FluentBuilder, *};

use super::{Launch, Projects, Workspace};
use crate::settings::{Settings, language};
use crate::shortcuts::CloseRepo;
use crate::ui::{icon, label, theme::palette, tool};

pub(super) struct Switcher {
    pub(super) open: bool,
    focus: FocusHandle,
    query: Option<Entity<InputState>>,
    selected: usize,
    scroll: ScrollHandle,
}

impl Switcher {
    pub fn new(cx: &mut App) -> Self {
        Self {
            open: false,
            focus: cx.focus_handle(),
            query: None,
            selected: 0,
            scroll: ScrollHandle::new(),
        }
    }

    fn reset(&mut self) {
        self.query = None;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
    }
}

enum Item {
    Command {
        label: &'static str,
        icon: Glyph,
        run: fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
    },
    Project {
        path: PathBuf,
        branch: String,
        window: Option<AnyWindowHandle>,
    },
}

fn short_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(rest) = path.strip_prefix(home)
    {
        return Path::new("~").join(rest).display().to_string();
    }
    path.display().to_string()
}

pub(super) fn badge(name: &str, path: &Path, size: f32, cx: &App) -> Div {
    let hash = path
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0usize, |hash, byte| {
            hash.wrapping_mul(31).wrapping_add(usize::from(*byte))
        });
    let (fill, ink) = palette(cx).project_badge(hash);
    let initial = name
        .chars()
        .next()
        .unwrap_or('B')
        .to_uppercase()
        .take(1)
        .collect::<String>();
    h_flex()
        .justify_center()
        .flex_shrink_0()
        .size(px(size))
        .rounded(px(size * 0.23))
        .bg(fill)
        .text_color(ink)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(size * 0.64))
        .child(initial)
}

impl Workspace {
    pub(super) fn project_menu(&self, window: &Window, cx: &mut Context<Self>) -> Popover {
        let tr = language(cx);
        let p = palette(cx);
        let mut trigger = h_flex().gap(px(6.)).text_size(px(13.)).text_color(p.ink);
        if let Some(repo) = Projects::current(window, cx) {
            let repo = repo.read(cx);
            trigger = trigger
                .child(badge(&repo.name, repo.session.root(), 20., cx))
                .child(
                    label(repo.name.clone())
                        .max_w(px(156.))
                        .font_weight(FontWeight::NORMAL),
                );
        } else {
            trigger = trigger
                .child(icon(Glyph::FolderGit2))
                .child(tr("Projects", "项目"));
        }
        let owner = cx.weak_entity();
        Popover::new("project-popover")
            .offset(px(4.))
            .appearance(false)
            .open(self.switcher.open)
            .track_focus(&self.switcher.focus)
            .trigger(
                Button::new("project-switcher")
                    .ghost()
                    .accessibility_label(tr("Switch Project", "切换项目"))
                    .h(px(29.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .child(
                        trigger.child(icon(Glyph::ChevronDown).size(px(12.)).text_color(p.muted)),
                    ),
            )
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.switcher.open = *open;
                this.switcher.reset();
                cx.notify();
            }))
            .content(move |_, window, cx| {
                owner
                    .update(cx, |this, cx| this.project_list(window, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            })
    }

    fn items(&self, cx: &App) -> Vec<Item> {
        let tr = language(cx);
        let mut items = Vec::new();
        let query = self
            .switcher
            .query
            .as_ref()
            .map(|input| input.read(cx).value().to_lowercase())
            .unwrap_or_default();
        if query.is_empty() {
            items.extend([
                Item::Command {
                    label: tr("New Repository…", "新建仓库…"),
                    icon: Glyph::Plus,
                    run: |this, w, cx| this.create(false, w, cx),
                },
                Item::Command {
                    label: tr("Open…", "打开…"),
                    icon: Glyph::Folder,
                    run: Self::choose,
                },
                Item::Command {
                    label: tr("Clone Repository…", "克隆仓库…"),
                    icon: Glyph::GitBranch,
                    run: |this, w, cx| this.create(true, w, cx),
                },
                Item::Command {
                    label: tr("Recent Repositories…", "最近仓库…"),
                    icon: Glyph::PanelsTopLeft,
                    run: |this, w, cx| this.launcher(w, cx),
                },
            ]);
        }
        let open = &cx.global::<Projects>().open;
        let mut project = |window, path: &Path, branch: &str| {
            if query.is_empty()
                || path.to_string_lossy().to_lowercase().contains(&query)
                || branch.to_lowercase().contains(&query)
            {
                items.push(Item::Project {
                    path: path.to_path_buf(),
                    branch: branch.to_owned(),
                    window,
                });
            }
        };
        for entry in open {
            project(Some(entry.window), &entry.info.path, &entry.info.branch);
        }
        for recent in &cx.global::<Settings>().recent {
            if !open.iter().any(|p| p.info.path == recent.path) {
                project(None, &recent.path, &recent.branch);
            }
        }
        items
    }

    fn focus_content(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = Projects::current(window, cx) {
            view.read(cx).focus.clone().focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn choose_item(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        self.switcher.open = false;
        cx.notify();
        match item {
            Item::Command { run, .. } => {
                self.focus_content(window, cx);
                run(self, window, cx);
            }
            Item::Project {
                window: Some(handle),
                ..
            } => Projects::focus(*handle, cx),
            Item::Project {
                window: None, path, ..
            } => self.open(path.clone(), Launch::Open, window, cx),
        }
    }

    fn filter_projects(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.switcher.reset();
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(text.to_owned(), window, cx);
            input
        });
        cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, w, cx| match event {
                InputEvent::Change => {
                    this.switcher.selected = 0;
                    this.switcher.scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.choose_selected(w, cx),
                _ => {}
            },
        )
        .detach();
        input.focus_handle(cx).focus(window, cx);
        self.switcher.query = Some(input);
        cx.notify();
    }

    fn choose_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.items(cx).get(self.switcher.selected) {
            self.choose_item(item, window, cx);
        }
    }

    fn step_project(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.items(cx).len();
        if count == 0 {
            return;
        }
        let state = &mut self.switcher;
        state.selected = if forward {
            (state.selected + 1) % count
        } else {
            state.selected.checked_sub(1).unwrap_or(count - 1)
        };
        state.scroll.scroll_to_item(state.selected);
        cx.notify();
    }

    fn dismiss_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher.query.is_some() {
            self.switcher.reset();
            self.switcher.focus.focus(window, cx);
        } else {
            self.switcher.open = false;
        }
        cx.notify();
    }

    fn menu_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher.query.is_some() {
            return;
        }
        let key = &event.keystroke;
        match key.key.as_str() {
            "up" => self.step_project(false, cx),
            "down" => self.step_project(true, cx),
            "home" | "end" => {
                let index = if key.key == "home" {
                    0
                } else {
                    self.items(cx).len().saturating_sub(1)
                };
                self.switcher.selected = index;
                self.switcher.scroll.scroll_to_item(index);
                cx.notify();
            }
            "enter" => self.choose_selected(window, cx),
            "f" if key.modifiers.platform => self.filter_projects("", window, cx),
            _ if !key.modifiers.platform && !key.modifiers.control && !key.modifiers.alt => {
                let text = key.key_char.as_deref().unwrap_or(&key.key);
                if text.chars().count() != 1 || text.chars().any(char::is_control) {
                    return;
                }
                self.filter_projects(text, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn project_row(
        &self,
        path: &Path,
        branch: &str,
        handle: Option<AnyWindowHandle>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = palette(cx);
        let tr = language(cx);
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let mut heading = h_flex().h(px(19.)).w_full().gap_1().child(
            label(name.to_string())
                .font_weight(FontWeight::MEDIUM)
                .flex_1(),
        );
        if let Some(handle) = handle {
            if window.window_handle() == handle {
                heading = heading.child(icon(Glyph::Check).size(px(14.)).text_color(p.accent));
            }
            let close = tool(
                ("close-project", handle.window_id().as_u64() as usize),
                Glyph::X,
                tr("Close Repository", "关闭仓库"),
            )
            .xsmall()
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.switcher.open = false;
                cx.notify();
                if window.window_handle() == handle {
                    this.focus_content(window, cx);
                    this.close_repository(window, cx);
                    return;
                }
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, w, cx| {
                        Projects::activate(w, cx);
                        w.dispatch_action(Box::new(CloseRepo), cx);
                    });
                });
            }));
            heading = heading.child(
                div()
                    .invisible()
                    .group_hover("project-entry", |el| el.visible())
                    .child(close),
            );
        }
        h_flex()
            .items_start()
            .w_full()
            .gap_2()
            .child(badge(&name, path, 20., cx))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap(px(1.))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .child(heading.text_size(px(13.)).line_height(px(19.)))
                    .child(
                        label(short_path(path))
                            .text_ellipsis_start()
                            .text_color(p.muted),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .text_color(p.muted)
                            .child(icon(Glyph::GitBranch).size(px(12.)))
                            .child(label(branch.to_owned()).flex_1()),
                    ),
            )
    }

    fn project_list(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let items = self.items(cx);
        self.switcher.selected = self.switcher.selected.min(items.len().saturating_sub(1));
        let mut list = v_flex()
            .id("project-items")
            .overflow_y_scroll()
            .track_scroll(&self.switcher.scroll)
            .w_full()
            .min_h_0()
            .max_h((window.viewport_size().height - px(112.)).min(px(514.)));
        if items.is_empty() {
            list = list.child(
                label(tr("No matching projects", "没有匹配的项目"))
                    .p_3()
                    .text_color(p.muted),
            );
        }
        let mut seen_open = false;
        let mut seen_recent = false;
        for (i, item) in items.into_iter().enumerate() {
            let section = match &item {
                Item::Project {
                    window: Some(_), ..
                } if !seen_open => {
                    seen_open = true;
                    Some(tr("Open Projects", "已打开的项目"))
                }
                Item::Project { window: None, .. } if !seen_recent => {
                    seen_recent = true;
                    Some(tr("Recent Projects", "最近项目"))
                }
                _ => None,
            };
            let id = match &item {
                Item::Project {
                    window: Some(handle),
                    ..
                } => ("project-window", handle.window_id().as_u64() as usize),
                Item::Project { .. } => ("project-recent", i),
                Item::Command { .. } => ("project-command", i),
            };
            let row = h_flex()
                .id(id)
                .role(Role::MenuItem)
                .group("project-entry")
                .gap_2()
                .w_full()
                .flex_shrink_0()
                .px_2()
                .rounded(px(5.))
                .cursor_pointer()
                .when(self.switcher.selected == i, |el| el.bg(p.accent_light))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.switcher.selected != i {
                        this.switcher.selected = i;
                        cx.notify();
                    }
                }));
            let row = match &item {
                Item::Project {
                    path,
                    branch,
                    window: handle,
                } => {
                    let detail = format!("{}\n{}", short_path(path), branch);
                    let name = path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .to_string();
                    row.h(px(64.))
                        .aria_label(name)
                        .aria_description(detail.clone())
                        .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
                        .child(self.project_row(path, branch, *handle, window, cx))
                }
                Item::Command {
                    label: title,
                    icon: glyph,
                    ..
                } => row
                    .h(px(25.))
                    .aria_label(*title)
                    .child(icon(*glyph).size(px(16.)))
                    .child(label(*title)),
            };
            let row = row
                .on_click(cx.listener(move |this, _, w, cx| this.choose_item(&item, w, cx)))
                .test_support();
            list = list.child(
                v_flex()
                    .flex_shrink_0()
                    .w_full()
                    .when_some(section, |el, title| {
                        el.child(
                            label(title)
                                .mx_2()
                                .mt(px(10.))
                                .mb(px(5.))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.muted),
                        )
                    })
                    .child(row),
            );
        }
        v_flex()
            .id("projects-menu")
            .role(Role::Menu)
            .font_weight(FontWeight::NORMAL)
            .aria_label(tr("Projects", "项目"))
            .w(px(352.))
            .p(px(6.))
            .rounded(px(11.))
            .bg(p.paper)
            .text_color(p.ink)
            .text_size(px(13.))
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .occlude()
            .track_focus(&self.switcher.focus)
            .on_key_down(cx.listener(Self::menu_key))
            .on_action(cx.listener(|this, _: &Cancel, w, cx| this.dismiss_filter(w, cx)))
            .capture_action(cx.listener(|this, _: &Escape, w, cx| {
                this.dismiss_filter(w, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step_project(false, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step_project(true, cx);
                cx.stop_propagation();
            }))
            .when_some(self.switcher.query.as_ref(), |el, input| {
                el.child(
                    div().mb_1().child(
                        Input::new(input)
                            .small()
                            .prefix(icon(Glyph::Search))
                            .cleanable(true)
                            .aria_label(tr("Filter projects", "筛选项目")),
                    ),
                )
            })
            .child(list)
            .test_support()
            .into_any_element()
    }
}
