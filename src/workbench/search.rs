use std::{cell::Cell, path::PathBuf, rc::Rc};

use gpui_kit::component::{
    WindowExt,
    command::{Command, CommandItem, CommandState},
    dialog::DialogEntrance,
};
use gpui_kit::{assets::IconName as Glyph, *};

use super::Workbench;
use crate::settings::language;
use crate::shortcuts::{
    BrowseFiles, ShowConsole, ShowLog, ShowShelves, ShowStash, ShowTerminal, ShowWorktrees,
    git_actions,
};
use crate::ui::{icon, short_oid};

enum Target {
    File(PathBuf, Option<String>),
    Reference(String),
    Commit(String),
}

impl Workbench {
    fn search_matches(&self, query: &str, cx: &App) -> Vec<(CommandItem, Target)> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        let tree = self.files.read(cx);
        for path in tree
            .paths()
            .iter()
            .filter(|path| path.to_string_lossy().to_lowercase().contains(&query))
            .take(12)
        {
            found.push((
                CommandItem::new()
                    .icon(icon(Glyph::File))
                    .label(path.to_string_lossy().into_owned()),
                Target::File(path.clone(), tree.revision.clone()),
            ));
        }
        for reference in self
            .data
            .references
            .iter()
            .filter(|item| item.name.to_lowercase().contains(&query))
            .take(12)
        {
            let glyph = match reference.kind {
                bushlark_core::HistoryRefKind::Local => Glyph::GitBranch,
                bushlark_core::HistoryRefKind::Tag => Glyph::Tag,
                bushlark_core::HistoryRefKind::Remote => Glyph::Cloud,
            };
            found.push((
                CommandItem::new()
                    .icon(icon(glyph))
                    .label(reference.name.clone()),
                Target::Reference(reference.id.clone()),
            ));
        }
        for row in self
            .log
            .rows()
            .iter()
            .filter(|row| {
                row.oid.starts_with(&query) || row.summary.to_lowercase().contains(&query)
            })
            .take(12)
        {
            found.push((
                CommandItem::new()
                    .icon(icon(Glyph::GitCommitHorizontal))
                    .label(format!("{}  {}", short_oid(&row.oid), row.summary))
                    .keywords([row.oid.clone()]),
                Target::Commit(row.oid.clone()),
            ));
        }
        found
    }

    pub fn quick_actions(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let commands = git_actions(tr)
            .into_iter()
            .chain([
                MenuItem::action(tr("Log", "提交记录"), ShowLog),
                MenuItem::action(tr("Files", "文件"), BrowseFiles),
                MenuItem::action(tr("Worktrees", "工作树"), ShowWorktrees),
                MenuItem::action(tr("Stashes", "贮藏"), ShowStash),
                MenuItem::action(tr("Shelf", "搁置"), ShowShelves),
                MenuItem::action(tr("Terminal", "终端"), ShowTerminal),
                MenuItem::action(tr("Git Console", "Git 控制台"), ShowConsole),
            ])
            .filter_map(|item| match item {
                MenuItem::Action { name, action, .. } => Some((name, action)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let commands = Rc::new(commands);
        let state = cx.new(|cx| CommandState::new(w, cx));
        let matches = cx.new(|_| Rc::new(Vec::<(CommandItem, Target)>::new()));
        let initial = Cell::new(true);
        let owner = cx.weak_entity();
        w.open_dialog(cx, move |dialog, w, cx| {
            if initial.replace(false) {
                state.focus_handle(cx).focus(w, cx);
            }
            let commands = commands.clone();
            let results = matches.read(cx).clone();
            let matches = matches.clone();
            let search = owner.clone();
            let owner = owner.clone();
            let command = Command::new(&state)
                .bordered(false)
                .max_h(px(340.))
                .searchable(true)
                .highlight_matches(true)
                .placeholder(tr(
                    "Files, branches, commits or actions",
                    "文件、分支、提交或操作",
                ))
                .items(results.iter().map(|(item, _)| item.clone()))
                .items(
                    commands
                        .iter()
                        .map(|(name, _)| CommandItem::new().label(name.clone())),
                )
                .on_query(move |query, w, cx| {
                    if let Ok(items) =
                        search.read_with(cx, |this, cx| this.search_matches(query, cx))
                    {
                        matches.update(cx, |list, _| *list = Rc::new(items));
                        w.refresh();
                    }
                })
                .on_confirm(move |index, w, cx| {
                    w.close_dialog(cx);
                    let _ = owner.update(cx, |this, cx| {
                        this.focus.focus(w, cx);
                        match results.get(index.row) {
                            Some((_, Target::File(path, revision))) => {
                                this.open_path(path.clone(), revision.clone(), w, cx)
                            }
                            Some((_, Target::Reference(id))) => {
                                this.select_scope(Some(id.clone()), false, w, cx)
                            }
                            Some((_, Target::Commit(oid))) => this.navigate_to(oid.clone(), w, cx),
                            None => w.dispatch_action(
                                commands[index.row - results.len()].1.boxed_clone(),
                                cx,
                            ),
                        }
                    });
                });
            dialog
                .title(tr("Search Everywhere", "全局搜索"))
                .w(px(560.))
                .centered()
                .entrance(DialogEntrance::Fade)
                .child(command)
        });
    }
}
