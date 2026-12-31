mod menu;

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use bushlark_core::HistoryRefKind;
use gpui_kit::component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
    popover::{Popover, PopoverState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{day_string, parse_day};
use crate::settings::{LogAuthor, Settings, Translate, language, save_settings};
use crate::ui::{icon, key_label, label, theme::palette, tool};
use crate::workbench::Workbench;
use crate::workspace::Projects;
use menu::FilterMenu;

#[derive(Clone, PartialEq)]
enum Filter {
    Project,
    AllBranches,
    Branch(Option<String>),
    User(Option<LogAuthor>),
    Date(Option<i64>, Option<i64>),
    Paths(Option<String>),
}

impl Filter {
    fn is_scope(&self) -> bool {
        matches!(self, Self::Project | Self::AllBranches | Self::Branch(_))
    }
}

impl LogAuthor {
    fn title(&self, tr: Translate) -> &str {
        match self {
            Self::Me => tr("me", "我"),
            Self::Pattern(pattern) => pattern,
        }
    }
}

impl Workbench {
    fn apply_log_filter(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(filter, Filter::Paths(_))
            && self
                .hidden_roots(cx)
                .is_some_and(|hidden| !hidden.is_empty())
        {
            self.set_log_roots(Default::default(), window, cx);
            if matches!(filter, Filter::Paths(None)) {
                return;
            }
        }
        let filters = &mut self.log.filters;
        match filter {
            Filter::Project => return self.set_log_roots(Default::default(), window, cx),
            Filter::AllBranches => return self.select_scope(None, true, window, cx),
            Filter::Branch(scope) => return self.select_scope(scope, false, window, cx),
            Filter::User(author) => {
                if let Some(value) = &author {
                    let recent = &mut cx
                        .global_mut::<Settings>()
                        .repositories
                        .get_mut(&self.project_root)
                        .unwrap()
                        .recent_authors;
                    recent.retain(|entry| entry != value);
                    recent.insert(0, value.clone());
                    recent.truncate(5);
                    save_settings(window, cx);
                }
                filters.current_author = author == Some(LogAuthor::Me);
                filters.author = match author {
                    Some(LogAuthor::Pattern(pattern)) => Some(pattern),
                    _ => None,
                };
            }
            Filter::Date(since, until) => {
                filters.since = since;
                filters.until = until;
            }
            Filter::Paths(path) => {
                if filters.path != path {
                    filters.path = path;
                    filters.lines = None;
                    filters.follow = false;
                }
            }
        }
        self.log.selected = None;
        self.load_log(false, window, cx);
    }

    pub(super) fn log_filters(&self, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let f = &self.log.filters;
        let toggle = |id, text: &'static str, help: &'static str, selected| {
            Button::new(id)
                .ghost()
                .xsmall()
                .w(px(21.))
                .px_0()
                .tooltip(help)
                .accessibility_label(help)
                .selected(selected)
                .child(label(text).text_size(px(12.)))
        };
        let regex = toggle(
            "log-regex",
            ".*",
            tr("Regular expression", "正则表达式"),
            f.regex,
        )
        .on_click(cx.listener(|this, _, w, cx| {
            this.log.filters.regex = !this.log.filters.regex;
            this.update_match_mode(w, cx);
        }));
        let case = toggle(
            "log-case",
            "Cc",
            tr("Match case", "区分大小写"),
            f.match_case,
        )
        .on_click(cx.listener(|this, _, w, cx| {
            this.log.filters.match_case = !this.log.filters.match_case;
            this.update_match_mode(w, cx);
        }));
        let search = Input::new(&self.log.search)
            .id("log-search")
            .small()
            .min_h(px(30.))
            .rounded(px(4.))
            .prefix(icon(Glyph::Search).size(px(14.)))
            .suffix(h_flex().child(regex).child(case))
            .cleanable(true)
            .aria_label(tr("Text or hash", "文本或哈希"));

        let author = if f.current_author {
            Some(LogAuthor::Me)
        } else {
            f.author.clone().map(LogAuthor::Pattern)
        };
        let scope = if self.combined_log(cx).is_some() {
            Filter::Project
        } else if f.all_branches {
            Filter::AllBranches
        } else {
            Filter::Branch(self.log.scope.clone())
        };
        h_flex()
            .w_full()
            .min_h(px(36.))
            .flex_wrap()
            .flex_shrink_0()
            .gap(px(2.))
            .px(px(4.))
            .py(px(3.))
            .child(div().flex_1().min_w(px(152.)).max_w(px(258.)).child(search))
            .child(self.filter_button(scope, cx))
            .child(self.filter_button(Filter::User(author), cx))
            .child(self.filter_button(Filter::Date(f.since, f.until), cx))
            .child(self.filter_button(Filter::Paths(f.path.clone()), cx))
    }

    fn update_match_mode(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let filters = &self.log.filters;
        if !filters.text.is_empty() || filters.author.is_some() || filters.current_author {
            self.load_log(false, w, cx);
        }
        self.log.search.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    fn filter_button(&self, filter: Filter, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let p = palette(cx);
        let (id, clear_id, title, value, clear) = match &filter {
            Filter::Project | Filter::AllBranches | Filter::Branch(_) => (
                "history-scope",
                "clear-scope",
                tr("Branch", "分支"),
                matches!(filter, Filter::Branch(_)).then(|| self.scope_name(cx)),
                Filter::AllBranches,
            ),
            Filter::User(name) => (
                "history-user",
                "clear-user",
                tr("User", "作者"),
                name.as_ref().map(|author| author.title(tr).to_owned()),
                Filter::User(None),
            ),
            Filter::Date(since, until) => {
                let from = day_string(*since);
                let to = day_string(*until);
                let range = match (since, until) {
                    (None, None) => None,
                    (Some(_), None) => Some(format!("≥ {from}")),
                    (None, Some(_)) => Some(format!("≤ {to}")),
                    _ if from == to => Some(from),
                    _ => Some(format!("{from} – {to}")),
                };
                (
                    "history-date",
                    "clear-date",
                    tr("Date", "日期"),
                    range,
                    Filter::Date(None, None),
                )
            }
            Filter::Paths(path) => (
                "history-paths",
                "clear-paths",
                tr("Paths", "路径"),
                path.clone().or_else(|| self.root_filter_label(cx)),
                Filter::Paths(None),
            ),
        };
        let active = value.is_some();
        // Keep the trigger width stable while toggling roots in the open menu.
        let subset = active && matches!(filter, Filter::Paths(None));
        let text = match &value {
            Some(value) => format!("{title}: {value}"),
            None => title.to_owned(),
        };
        let mut caption = h_flex()
            .gap(px(3.))
            .text_color(if active { p.ink } else { p.muted })
            .text_size(px(13.));
        caption = match value {
            Some(_) if subset => caption.child(title).text_color(p.accent),
            Some(value) if matches!(filter, Filter::Paths(_) | Filter::Branch(_)) => caption
                .child(format!("{title}:"))
                .child(label(value).max_w(px(100.)).text_ellipsis_start()),
            Some(_) if matches!(filter, Filter::Date(..)) => caption.child(text.clone()),
            Some(_) => caption.child(label(text.clone()).max_w(px(138.))),
            None => caption
                .child(title)
                .child(icon(Glyph::ChevronDown).size(px(12.))),
        };
        let trigger = Button::new(id)
            .small()
            .ghost()
            .h(px(24.))
            .px(px(2.))
            .rounded(px(4.))
            .accessibility_label(text.clone())
            .when(active, |button| button.tooltip(text.clone()))
            .child(caption);
        let owner = cx.entity();
        let popup = Popover::new((ElementId::from(id), "popup"))
            .offset(px(4.))
            .appearance(false)
            .trigger(trigger)
            .content(move |_, w, cx| {
                let popup = cx.weak_entity();
                if matches!(filter, Filter::User(_) | Filter::Paths(_)) {
                    w.use_keyed_state((ElementId::from(id), "menu"), cx, |w, cx| {
                        FilterMenu::new(filter.clone(), owner.clone(), popup, w, cx)
                    })
                    .into_any_element()
                } else {
                    w.use_keyed_state((ElementId::from(id), "draft"), cx, |w, cx| {
                        FilterPicker::new(filter.clone(), false, owner.clone(), popup, w, cx)
                    })
                    .into_any_element()
                }
            });
        h_flex().flex_shrink_0().child(popup).when(active, |el| {
            el.child(
                tool(
                    clear_id,
                    Glyph::X,
                    format!("{} {title}", tr("Clear", "清除")),
                )
                .xsmall()
                .when(subset, |button| button.w(px(15.)))
                .on_click(
                    cx.listener(move |this, _, w, cx| this.apply_log_filter(clear.clone(), w, cx)),
                ),
            )
        })
    }
}

struct Choice {
    title: String,
    icon: Glyph,
    value: Filter,
}

impl Choice {
    fn paths(files: &[PathBuf], tree: bool) -> Vec<Self> {
        let choice = |name: &str, icon| Self {
            title: name.to_owned(),
            icon,
            value: Filter::Paths(Some(name.to_owned())),
        };
        if tree {
            use crate::workbench::file_tree::{TreeRow, project_tree};
            let names: Vec<_> = files.iter().filter_map(|file| file.to_str()).collect();
            return project_tree(names.iter().copied(), [], false, |_| true)
                .into_iter()
                .map(|row| match row {
                    TreeRow::Folder { path, .. } => choice(&path, Glyph::Folder),
                    TreeRow::File { index, .. } => choice(names[index], Glyph::File),
                })
                .collect();
        }
        let mut folders = BTreeSet::new();
        let mut paths = Vec::with_capacity(files.len());
        for name in files.iter().filter_map(|file| file.to_str()) {
            for (i, _) in name.match_indices('/') {
                folders.insert(&name[..i]);
            }
            paths.push(choice(name, Glyph::File));
        }
        folders
            .into_iter()
            .map(|dir| choice(dir, Glyph::Folder))
            .chain(paths)
            .collect()
    }
}

struct FilterPicker {
    owner: Entity<Workbench>,
    popup: WeakEntity<PopoverState>,
    filter: Filter,
    expanded: Option<BTreeSet<String>>,
    input: Entity<InputState>,
    until: Option<Entity<InputState>>,
    choices: Vec<Choice>,
    visible: Vec<usize>,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    error: Option<&'static str>,
}

impl FilterPicker {
    fn new(
        filter: Filter,
        tree: bool,
        owner: Entity<Workbench>,
        popup: WeakEntity<PopoverState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tr = language(cx);
        let workbench = owner.read(cx);
        let mut choices = Vec::new();
        let (placeholder, initial) = match &filter {
            Filter::Project | Filter::AllBranches | Filter::Branch(_) => {
                if Projects::for_window(window, cx).is_some_and(|p| p.roots.len() > 1) {
                    choices.push(Choice {
                        title: tr("All Repositories", "全部仓库").into(),
                        icon: Glyph::FolderGit2,
                        value: Filter::Project,
                    });
                }
                choices.push(Choice {
                    title: "HEAD".into(),
                    icon: Glyph::GitBranch,
                    value: Filter::Branch(None),
                });
                choices.push(Choice {
                    title: tr("All branches", "全部分支").into(),
                    icon: Glyph::GitBranch,
                    value: Filter::AllBranches,
                });
                choices.extend(workbench.data.references.iter().map(|reference| Choice {
                    title: reference.name.clone(),
                    icon: match reference.kind {
                        HistoryRefKind::Local => Glyph::GitBranch,
                        HistoryRefKind::Remote => Glyph::Cloud,
                        HistoryRefKind::Tag => Glyph::Tag,
                    },
                    value: Filter::Branch(Some(reference.id.clone())),
                }));
                (
                    tr("Search branches and tags", "搜索分支和标签"),
                    String::new(),
                )
            }
            Filter::User(author) => {
                let authors: BTreeSet<_> = if workbench.combined_log(cx).is_some() {
                    Projects::for_window(window, cx)
                        .unwrap()
                        .roots
                        .iter()
                        .flat_map(|view| view.read(cx).log.rows())
                        .map(|row| &row.author_name)
                        .collect()
                } else {
                    workbench
                        .log
                        .rows()
                        .iter()
                        .map(|row| &row.author_name)
                        .collect()
                };
                choices.extend(authors.into_iter().map(|name| Choice {
                    title: name.clone(),
                    icon: Glyph::User,
                    value: Filter::User(Some(LogAuthor::Pattern(name.clone()))),
                }));
                (
                    tr("Author name or email", "作者姓名或邮箱"),
                    match author {
                        Some(LogAuthor::Pattern(name)) => name.clone(),
                        _ => String::new(),
                    },
                )
            }
            Filter::Date(since, _) => ("YYYY-MM-DD", day_string(*since)),
            Filter::Paths(path) => {
                let revision = workbench
                    .log
                    .page
                    .as_ref()
                    .map(|page| page.head_oid.clone());
                let picker = cx.weak_entity();
                owner.update(cx, |workbench, cx| {
                    workbench.query(
                        window,
                        cx,
                        move |session| {
                            let files = session.repository_files(revision.as_deref())?;
                            Ok(Choice::paths(&files, tree))
                        },
                        move |_, paths, _, cx| {
                            let _ = picker.update(cx, |this, cx| {
                                this.choices = paths;
                                if let Some(open) = &mut this.expanded
                                    && let Filter::Paths(Some(path)) = &this.filter
                                {
                                    open.extend(
                                        path.match_indices('/')
                                            .map(|(end, _)| path[..end].to_owned()),
                                    );
                                }
                                this.filter_choices(cx);
                                if this.expanded.is_some()
                                    && this.input.read(cx).value().is_empty()
                                    && let Some(i) = this
                                        .visible
                                        .iter()
                                        .position(|&row| this.choices[row].value == this.filter)
                                {
                                    this.selected = Some(i);
                                    this.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                                }
                            });
                        },
                    );
                });
                (
                    tr("Path relative to repository", "仓库内路径"),
                    if tree {
                        String::new()
                    } else {
                        path.clone().unwrap_or_default()
                    },
                )
            }
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(initial)
        });
        let until = if let Filter::Date(_, end) = filter {
            Some(cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("YYYY-MM-DD")
                    .default_value(day_string(end))
            }))
        } else {
            None
        };
        for field in std::iter::once(&input).chain(until.as_ref()) {
            cx.subscribe_in(
                field,
                window,
                |this, _, event: &InputEvent, w, cx| match event {
                    InputEvent::Change => {
                        this.error = None;
                        this.filter_choices(cx);
                    }
                    InputEvent::PressEnter { .. } => this.submit(w, cx),
                    _ => {}
                },
            )
            .detach();
        }
        let field = input.clone();
        window.defer(cx, move |w, cx| {
            field.focus_handle(cx).focus(w, cx);
            field.update(cx, |input, cx| input.select_all(w, cx));
        });
        let selected = if filter.is_scope() {
            choices.iter().position(|item| item.value == filter)
        } else {
            None
        };
        let scroll = UniformListScrollHandle::new();
        if let Some(index) = selected {
            scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        Self {
            owner,
            popup,
            filter,
            expanded: tree.then(BTreeSet::new),
            input,
            until,
            visible: (0..choices.len()).collect(),
            choices,
            selected,
            scroll,
            error: None,
        }
    }

    fn filter_choices(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().trim().to_lowercase();
        self.visible = self
            .choices
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if !query.is_empty() {
                    return item.title.to_lowercase().contains(&query);
                }
                self.expanded.as_ref().is_none_or(|open| {
                    item.title
                        .rsplit_once('/')
                        .is_none_or(|(parent, _)| open.contains(parent))
                })
            })
            .map(|(i, _)| i)
            .collect();
        self.selected =
            if (self.filter.is_scope() || self.expanded.is_some()) && !self.visible.is_empty() {
                let exact = self
                    .visible
                    .iter()
                    .position(|&i| self.choices[i].title.to_lowercase() == query);
                Some(exact.unwrap_or(0))
            } else {
                None
            };
        self.scroll
            .scroll_to_item(self.selected.unwrap_or(0), ScrollStrategy::Top);
        cx.notify();
    }

    fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.popup.update(cx, |popover, cx| popover.dismiss(w, cx));
    }

    fn apply(&self, filter: Filter, w: &mut Window, cx: &mut Context<Self>) {
        self.close(w, cx);
        self.owner
            .update(cx, |this, cx| this.apply_log_filter(filter, w, cx));
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        if let Some(i) = self.selected {
            let choice = &self.choices[self.visible[i]];
            self.apply(choice.value.clone(), w, cx);
            return;
        }
        if self.filter.is_scope() || self.expanded.is_some() {
            return;
        }
        let first = self.input.read(cx).value();
        let text = first.trim();
        let value = (!text.is_empty()).then(|| text.to_owned());
        let filter = if let Some(end) = &self.until {
            let last = end.read(cx).value();
            let since = parse_day(text, false);
            let until = parse_day(last.trim(), true);
            if (!text.is_empty() && since.is_none())
                || (!last.trim().is_empty() && until.is_none())
                || since.is_some_and(|time| time < 0)
                || until.is_some_and(|time| time < 0)
                || since.zip(until).is_some_and(|(a, b)| a > b)
            {
                self.error = Some(tr("Enter a valid date range.", "请输入有效的日期范围。"));
                cx.notify();
                return;
            }
            Filter::Date(since, until)
        } else if matches!(self.filter, Filter::Paths(_)) {
            let path = Path::new(text);
            if path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
                self.error = Some(tr(
                    "Use a path relative to the repository.",
                    "请输入仓库内的相对路径。",
                ));
                cx.notify();
                return;
            }
            Filter::Paths(value)
        } else {
            Filter::User(value.map(LogAuthor::Pattern))
        };
        self.apply(filter, w, cx);
    }

    fn move_selection(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.visible.len();
        if count == 0 {
            return;
        }
        let index = match (self.selected, down) {
            (Some(i), true) => (i + 1) % count,
            (Some(i), false) => (i + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        self.selected = Some(index);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn date_fields(&self, until: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let mut presets = h_flex().gap_1();
        for (id, title, days) in [
            ("date-today", tr("Today", "今天"), 1),
            ("date-week", tr("Last 7 days", "近 7 天"), 7),
            ("date-month", tr("Last 30 days", "近 30 天"), 30),
        ] {
            presets = presets.child(Button::new(id).ghost().small().label(title).on_click(
                cx.listener(move |this, _, w, cx| {
                    let today = chrono::Local::now().date_naive();
                    let first = today - chrono::Days::new(days - 1);
                    let since = parse_day(&first.to_string(), false);
                    let until = parse_day(&today.to_string(), true);
                    this.apply(Filter::Date(since, until), w, cx);
                }),
            ));
        }
        let field = |id, title: &'static str, input: &Entity<InputState>| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(key_label(title, cx))
                .child(
                    Input::new(input)
                        .id(id)
                        .small()
                        .cleanable(true)
                        .aria_label(title),
                )
        };
        v_flex().gap_2().child(presets).child(
            h_flex()
                .gap_2()
                .child(field("date-since", tr("Since", "开始日期"), &self.input))
                .child(field("date-until", tr("Until", "结束日期"), until)),
        )
    }

    fn toggle_folder(&mut self, row: usize, cx: &mut Context<Self>) {
        let path = &self.choices[self.visible[row]].title;
        let Some(open) = &mut self.expanded else {
            return;
        };
        if open.remove(path) {
            let prefix = format!("{path}/");
            open.retain(|dir| !dir.starts_with(&prefix));
        } else {
            open.insert(path.clone());
        }
        self.filter_choices(cx);
        self.selected = Some(row);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    fn tree_key(&mut self, key: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).value().is_empty() {
            return;
        }
        let (Some(open), Some(row)) = (&self.expanded, self.selected) else {
            return;
        };
        let choice = &self.choices[self.visible[row]];
        let expanded = open.contains(&choice.title);
        match key.keystroke.key.as_str() {
            "right" if matches!(choice.icon, Glyph::Folder) => {
                if expanded {
                    self.move_selection(true, cx);
                } else {
                    self.toggle_folder(row, cx);
                }
            }
            "left" if expanded => self.toggle_folder(row, cx),
            "left" => {
                if let Some((parent, _)) = choice.title.rsplit_once('/')
                    && let Some(i) = self.visible[..row]
                        .iter()
                        .rposition(|&idx| self.choices[idx].title == parent)
                {
                    self.selected = Some(i);
                    self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn choice_row(&self, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let choice = &self.choices[self.visible[i]];
        let name = choice.title.clone();
        let value = choice.value.clone();
        let id = match self.filter {
            Filter::User(_) => "user-item",
            Filter::Paths(_) => "path-item",
            _ => "scope-item",
        };
        let tree = self
            .expanded
            .as_ref()
            .filter(|_| self.input.read(cx).value().is_empty());
        let folder = tree.is_some() && matches!(choice.icon, Glyph::Folder);
        let mut row = h_flex()
            .id((id, i))
            .role(if tree.is_some() {
                Role::TreeItem
            } else {
                Role::MenuItem
            })
            .aria_label(name.clone())
            .aria_selected(self.selected == Some(i))
            .w_full()
            .h(px(26.))
            .gap(px(5.))
            .px_2()
            .cursor_pointer()
            .rounded(px(4.))
            .when_else(
                self.selected == Some(i),
                |el| el.bg(p.menu_selection()).text_color(p.selection_ink()),
                |el| el.hover(|el| el.bg(p.hover)),
            );
        let caption = if let Some(open) = tree {
            let depth = name.matches('/').count();
            row = row.pl(px(5. + (depth as f32 * 16.).min(150.)));
            row = if folder {
                let expanded = open.contains(&name);
                row.aria_expanded(expanded).child(
                    icon(if expanded {
                        Glyph::ChevronDown
                    } else {
                        Glyph::ChevronRight
                    })
                    .size(px(13.)),
                )
            } else {
                row.child(div().w(px(13.)).flex_shrink_0())
            };
            name.rsplit('/').next().unwrap().to_owned()
        } else {
            name.clone()
        };
        row.child(icon(choice.icon).size(px(14.)).text_color(p.muted))
            .child(label(caption).text_ellipsis_start().flex_1())
            .when(self.filter == value, |el| {
                el.child(icon(Glyph::Check).text_color(p.accent))
            })
            .tooltip(move |w, cx| Tooltip::new(name.clone()).build(w, cx))
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if folder && e.click_count() == 1 {
                    this.toggle_folder(i, cx);
                } else {
                    this.apply(value.clone(), w, cx);
                }
            }))
            .test_support()
    }
}

impl Render for FilterPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let tr = language(cx);
        let mut body = v_flex()
            .id("history-filter-menu")
            .w(px(if self.expanded.is_some() { 350. } else { 300. }))
            .when(self.expanded.is_some(), |el| {
                el.capture_key_down(cx.listener(Self::tree_key))
            })
            .gap_2()
            .p_2()
            .rounded(px(9.))
            .bg(p.paper)
            .text_color(p.ink)
            .text_size(px(13.))
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .capture_action(cx.listener(|this, _: &Escape, w, cx| {
                this.close(w, cx);
                cx.stop_propagation();
            }));
        let scope = self.filter.is_scope();
        if let Some(until) = &self.until {
            body = body.child(self.date_fields(until, cx));
        } else {
            let id = match self.filter {
                Filter::User(_) => "user-search",
                Filter::Paths(_) => "path-input",
                _ => "scope-search",
            };
            body = body.child(
                Input::new(&self.input)
                    .id(id)
                    .small()
                    .cleanable(true)
                    .prefix(icon(Glyph::Search).size(px(14.))),
            );
            let count = self.visible.len();
            if count > 0 {
                let owner = cx.entity();
                let list = uniform_list("filter-choices", count, move |rows, _, cx| {
                    owner.update(cx, |this, cx| {
                        rows.map(|i| this.choice_row(i, cx)).collect::<Vec<_>>()
                    })
                })
                .w_full()
                .h(px(26. * count.min(10) as f32).min(window.viewport_size().height - px(260.)))
                .track_scroll(&self.scroll);
                body = body
                    .child(list)
                    .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                        this.move_selection(false, cx);
                        cx.stop_propagation();
                    }))
                    .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                        this.move_selection(true, cx);
                        cx.stop_propagation();
                    }));
            } else if scope || self.expanded.is_some() && !self.input.read(cx).value().is_empty() {
                let message = if scope {
                    tr("No matching branches or tags", "没有匹配的分支或标签")
                } else {
                    tr("No matching files", "没有匹配的文件")
                };
                body = body.child(key_label(message, cx).p_2());
            }
        }
        body.when_some(self.error, |el, error| {
            el.child(
                label(error)
                    .text_color(p.danger)
                    .text_size(px(12.))
                    .id("filter-error")
                    .test_support(),
            )
        })
        .when(!scope, |el| {
            el.child(
                h_flex().justify_end().child(
                    Button::new("apply-filter")
                        .small()
                        .primary()
                        .disabled(self.expanded.is_some() && self.selected.is_none())
                        .label(tr("Apply", "应用"))
                        .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx))),
                ),
            )
        })
        .test_support()
    }
}
