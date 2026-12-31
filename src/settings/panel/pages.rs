use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    menu::{DropdownMenu, PopupMenuItem},
    radio::Radio,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};
use serde::{Deserialize, Serialize};

use super::{SettingsPanel, colors, draft};
use crate::settings::{
    BlameColor, BlameName, Locale, OpenProject, Preferences, Translate, appearance_prefs, language,
};
use crate::shortcuts::{self, Preset};
use crate::ui::{
    icon, label,
    theme::{FONTS, Palette, apply_appearance, palette},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Page {
    General,
    Appearance,
    Fonts,
    Language,
    Keymap,
    Editor,
    Diff,
    Annotations,
    VersionControl,
    Git,
    Log,
    Tools,
    Help,
    Projects,
}

impl Page {
    const ROOTS: [Self; 5] = [
        Self::General,
        Self::Keymap,
        Self::Editor,
        Self::VersionControl,
        Self::Tools,
    ];

    pub(super) fn children(self) -> &'static [Self] {
        match self {
            Self::General => &[
                Self::Appearance,
                Self::Fonts,
                Self::Language,
                Self::Projects,
            ],
            Self::Editor => &[Self::Diff, Self::Annotations],
            Self::VersionControl => &[Self::Git, Self::Log],
            _ => &[],
        }
    }

    pub(super) fn parent(self) -> Option<Self> {
        Self::ROOTS
            .into_iter()
            .find(|root| root.children().contains(&self))
    }

    pub(super) fn all() -> impl Iterator<Item = Self> {
        Self::ROOTS
            .into_iter()
            .flat_map(|root| std::iter::once(root).chain(root.children().iter().copied()))
    }

    pub(super) fn title(self, tr: Translate) -> &'static str {
        match self {
            Self::General => tr("Appearance & Behavior", "外观与行为"),
            Self::Appearance => tr("Appearance", "外观"),
            Self::Fonts => tr("Fonts", "字体"),
            Self::Language => tr("Language", "语言"),
            Self::Keymap => tr("Keymap", "快捷键"),
            Self::Editor => tr("Editor", "编辑器"),
            Self::Diff => tr("Diff", "差异"),
            Self::Annotations => tr("Annotation options", "注释选项"),
            Self::VersionControl => tr("Version Control", "版本控制"),
            Self::Git => tr("Git", "Git"),
            Self::Log => tr("Log", "提交记录"),
            Self::Tools => tr("Tool Windows", "工具窗口"),
            Self::Help => tr("Help", "帮助"),
            Self::Projects => tr("Open Project", "打开项目"),
        }
    }

    fn toggles(self, s: &Preferences, tr: Translate) -> Vec<Toggle> {
        match self {
            Self::Diff => vec![
                Toggle::new(
                    "detach",
                    tr("Open in a separate window", "在独立窗口打开"),
                    s.detached,
                    |p, v| p.detached = v,
                ),
                Toggle::new(
                    "unified",
                    tr("Unified view", "单列视图"),
                    s.unified,
                    |p, v| p.unified = v,
                ),
                Toggle::new(
                    "wrap",
                    tr("Wrap long lines", "自动换行"),
                    s.wrap,
                    |p, v| p.wrap = v,
                ),
                Toggle::new(
                    "numbers",
                    tr("Show line numbers", "显示行号"),
                    !s.hide_numbers,
                    |p, v| p.hide_numbers = !v,
                ),
                Toggle::new(
                    "expand",
                    tr("Expand unchanged lines", "展开未更改行"),
                    s.expand_context,
                    |p, v| p.expand_context = v,
                ),
            ],
            Self::Git => vec![Toggle::new(
                "staging",
                tr("Use the staging area", "使用暂存区提交"),
                s.staging,
                |p, v| p.staging = v,
            )],
            Self::Log => vec![
                Toggle::new(
                    "author",
                    tr("Show author", "显示作者"),
                    !s.hide_author,
                    |p, v| p.hide_author = !v,
                ),
                Toggle::new(
                    "date",
                    tr("Show date", "显示日期"),
                    !s.hide_date,
                    |p, v| p.hide_date = !v,
                ),
                Toggle::new(
                    "hash",
                    tr("Show hash", "显示提交哈希"),
                    !s.hide_hash,
                    |p, v| p.hide_hash = !v,
                ),
            ],
            Self::Tools => vec![
                Toggle::new(
                    "flat",
                    tr("Flatten file tree", "平铺显示文件"),
                    s.flat_files,
                    |p, v| p.flat_files = v,
                ),
                Toggle::new(
                    "bottom",
                    tr("Show log at the bottom", "在底部显示提交记录"),
                    s.bottom_log,
                    |p, v| p.bottom_log = v,
                ),
            ],
            _ => Vec::new(),
        }
    }
}

struct Toggle {
    id: &'static str,
    title: &'static str,
    checked: bool,
    change: fn(&mut Preferences, bool),
}

impl Toggle {
    fn new(
        id: &'static str,
        title: &'static str,
        checked: bool,
        change: fn(&mut Preferences, bool),
    ) -> Self {
        Self {
            id,
            title,
            checked,
            change,
        }
    }

    fn render(self) -> Div {
        h_flex().h(px(30.)).child(
            Checkbox::new(self.id)
                .label(self.title)
                .checked(self.checked)
                .on_change(move |value, _, cx| {
                    (self.change)(draft(cx), *value);
                    cx.refresh_windows();
                }),
        )
    }
}

fn window_choices(tr: Translate) -> [(OpenProject, &'static str); 3] {
    [
        (OpenProject::Ask, tr("Ask every time", "每次询问")),
        (OpenProject::NewWindow, tr("New Window", "新窗口")),
        (OpenProject::ThisWindow, tr("This Window", "当前窗口")),
    ]
}

fn font_regions(tr: Translate) -> [&'static str; 6] {
    [
        tr("Interface", "界面"),
        tr("Launcher", "启动页"),
        tr("Sidebar", "侧栏"),
        tr("Log", "提交记录"),
        tr("Details", "提交详情"),
        tr("Diff", "差异"),
    ]
}

fn font_row(index: usize, title: &'static str, cx: &App) -> Div {
    let tr = language(cx);
    let current = appearance_prefs(cx).fonts[index].as_str();
    let name = move |family| match family {
        "" => tr("Default", "默认字体"),
        ".SystemUIFont" => tr("System", "系统字体"),
        family => family,
    };
    let selected = FONTS.into_iter().find(|f| *f == current).unwrap_or("");
    let selector = Button::new(("font", index))
        .small()
        .w(px(208.))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .child(name(selected))
                .child(icon(Glyph::ChevronDown)),
        )
        .accessibility_label(title)
        .dropdown_menu(move |mut menu, _, _| {
            for family in FONTS {
                menu = menu.item(
                    PopupMenuItem::new(name(family))
                        .checked(family == selected)
                        .on_click(move |_, _, cx| {
                            draft(cx).fonts[index] = family.to_owned();
                            apply_appearance(cx);
                        }),
                );
            }
            menu
        });
    h_flex()
        .h(px(36.))
        .child(label(title).w(px(152.)))
        .child(selector)
}

fn annotations(cx: &App) -> Div {
    let s = appearance_prefs(cx);
    let tr = language(cx);
    let colors = BlameColor::options(tr);
    let names = BlameName::options(tr);
    v_flex()
        .gap_3()
        .children(colors.into_iter().enumerate().map(|(i, (name, value))| {
            Radio::new(("annotation-color", i))
                .label(name)
                .checked(s.blame_color == value)
                .on_change(move |_, _, cx| {
                    draft(cx).blame_color = value;
                    cx.refresh_windows();
                })
        }))
        .child(div().h_2())
        .children(names.into_iter().enumerate().map(|(i, (name, value))| {
            Radio::new(("annotation-name", i))
                .label(name)
                .checked(s.blame_name == value)
                .on_change(move |_, _, cx| {
                    draft(cx).blame_name = value;
                    cx.refresh_windows();
                })
        }))
}

impl SettingsPanel {
    pub(super) fn visible_pages(&self, query: &str, cx: &App) -> Vec<Page> {
        let tr = language(cx);
        let matches = |text: &str| text.to_lowercase().contains(query);
        Page::all()
            .filter(|page| {
                if query.is_empty() {
                    return page
                        .parent()
                        .is_none_or(|parent| self.expanded.contains(&parent));
                }
                matches(page.title(tr))
                    || match page {
                        Page::Appearance => colors::keywords(tr).into_iter().any(matches),
                        Page::Projects => window_choices(tr).iter().any(|(_, name)| matches(name)),
                        Page::Fonts => {
                            font_regions(tr).into_iter().chain(FONTS).any(matches)
                                || matches(tr("Default", "默认字体"))
                                || matches(tr("System", "系统字体"))
                        }
                        Page::Keymap => {
                            matches("Keymap") || Preset::ALL.iter().any(|(_, name)| matches(name))
                        }
                        Page::Language => {
                            matches("Language") || Locale::ALL.iter().any(|(_, name)| matches(name))
                        }
                        Page::Annotations => {
                            BlameColor::options(tr)
                                .iter()
                                .any(|(title, _)| matches(title))
                                || BlameName::options(tr)
                                    .iter()
                                    .any(|(title, _)| matches(title))
                        }
                        _ => page
                            .toggles(appearance_prefs(cx), tr)
                            .iter()
                            .any(|row| matches(row.title)),
                    }
            })
            .collect()
    }

    fn links(&self, pages: &[Page], style: Palette, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        v_flex()
            .pl(px(25.))
            .items_start()
            .children(pages.iter().map(|&page| {
                let title = page.title(tr);
                Button::new(("settings-link", page as usize))
                    .ghost()
                    .h(px(21.))
                    .px_0()
                    .accessibility_label(title)
                    .child(
                        label(title)
                            .text_size(px(13.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(style.accent)
                            .hover(|el| el.underline()),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.navigate(page, window, cx)),
                    )
            }))
    }

    pub(super) fn selector<T: Copy + Eq + 'static>(
        &self,
        id: &'static str,
        options: &'static [(T, &'static str)],
        current: T,
        width: f32,
        cx: &Context<Self>,
        select: fn(&mut Self, T, &mut Window, &mut Context<Self>),
    ) -> AnyElement {
        let style = palette(cx);
        let title = options
            .iter()
            .find(|(value, _)| *value == current)
            .expect("selected option")
            .1;
        let owner = cx.weak_entity();
        let keymap = self.page == Page::Keymap;
        let weight = if keymap {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        Button::new(id)
            .ghost()
            .w(px(width))
            .h(px(28.))
            .px(px(8.))
            .rounded(px(4.))
            .bg(style.surface.blend(style.ink.opacity(0.13)))
            .border_1()
            .border_color(style.input_border)
            .accessibility_label(title)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .child(
                        label(title)
                            .text_size(px(13.))
                            .font_weight(weight)
                            .text_color(style.ink),
                    )
                    .child(icon(Glyph::ChevronDown).size(px(14.)).text_color(style.ink)),
            )
            .dropdown_menu(move |mut menu, _, _| {
                for &(value, name) in options {
                    let owner = owner.clone();
                    let selected = current == value;
                    let item = PopupMenuItem::element(move |_, _| {
                        h_flex()
                            .h(px(23.))
                            .w_full()
                            .px_1()
                            .rounded(px(4.))
                            .when(selected, |row| row.bg(style.accent_light))
                            .child(label(name).font_weight(weight).text_size(px(13.)))
                    })
                    .accessibility_label(name)
                    .checked(selected)
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            select(this, value, window, cx);
                            cx.notify();
                        });
                    });
                    menu = menu.item(item);
                }
                menu.min_w(px(width + 12.)).max_h(px(280.)).scrollable(true)
            })
            .into_any_element()
    }

    pub(super) fn content(&self, query: &str, style: Palette, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let s = appearance_prefs(cx);
        let body = v_flex().w_full().line_height(px(17.)).pb_3();
        let matches = |text: &str| text.to_lowercase().contains(query);
        match self.page {
            Page::General => {
                let intro = tr(
                    "Customize how Bushlark looks and behaves. Change the theme, fonts and language, adjust tool windows, or review shortcuts and Git settings.",
                    "调整 Bushlark 的主题、字体和界面语言，设置工具窗口的布局，查看快捷键，或更改差异和版本控制选项。",
                );
                let links = [
                    Page::Appearance,
                    Page::Fonts,
                    Page::Language,
                    Page::Projects,
                    Page::Tools,
                    Page::Keymap,
                    Page::Diff,
                    Page::Annotations,
                    Page::Git,
                    Page::Log,
                ];
                body.gap(px(10.))
                    .child(intro)
                    .child(self.links(&links, style, cx))
            }
            Page::VersionControl | Page::Editor => {
                body.child(self.links(self.page.children(), style, cx))
            }
            Page::Appearance => body.child(self.colors.clone()),
            Page::Projects => {
                body.gap_3()
                    .children(window_choices(tr).into_iter().enumerate().map(
                        |(i, (choice, name))| {
                            Radio::new(("open-project-mode", i))
                                .label(name)
                                .checked(s.open_project == choice)
                                .on_change(move |_, _, cx| {
                                    draft(cx).open_project = choice;
                                    cx.refresh_windows();
                                })
                        },
                    ))
            }
            Page::Keymap => self.keymap(style, cx),
            Page::Annotations => body.child(annotations(cx)),
            Page::Fonts => {
                let regions = font_regions(tr);
                let show_all = matches(self.page.title(tr))
                    || FONTS.into_iter().any(matches)
                    || !regions.into_iter().any(matches);
                let rows = regions
                    .into_iter()
                    .enumerate()
                    .filter(|(_, title)| show_all || matches(title))
                    .map(|(index, title)| font_row(index, title, cx));
                body.children(rows)
            }
            Page::Language => {
                let selector = self.selector(
                    "language-select",
                    &Locale::ALL,
                    s.locale,
                    226.,
                    cx,
                    |this, locale, window, cx| {
                        draft(cx).locale = locale;
                        this.reveal(Page::Language, window, cx);
                        apply_appearance(cx);
                        shortcuts::menus(cx);
                    },
                );
                body.child(
                    h_flex()
                        .h(px(30.))
                        .gap_2()
                        .child(label(tr("Language", "语言")))
                        .child(selector),
                )
            }
            Page::Diff | Page::Git | Page::Tools | Page::Log => {
                let rows = self
                    .page
                    .toggles(s, tr)
                    .into_iter()
                    .filter(|row| matches(self.page.title(tr)) || matches(row.title))
                    .map(Toggle::render);
                body.children(rows)
            }
            Page::Help => {
                let search = tr(
                    "Search by setting or language. Use ↑ and ↓ to choose a result and Enter to open the page.",
                    "输入设置项或语言名称，用上下键选择结果，按回车打开页面。",
                );
                let save = tr(
                    "Apply saves without closing. OK saves and closes. Cancel discards changes since the last save.",
                    "应用会保存并保留窗口。确定会保存并关闭。取消只放弃上次保存后的更改。",
                );
                body.gap_3().child(search).child(save).child(self.links(
                    &[Page::General, Page::Keymap, Page::Language],
                    style,
                    cx,
                ))
            }
        }
    }
}
