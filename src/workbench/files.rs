mod browser;

pub(super) use browser::Files;

use std::{path::PathBuf, sync::Arc};

use bushlark_core::{CommandError, CompareTarget, FileRevision, Whitespace, WorkingCopy};
use gpui_kit::component::{WindowExt, input::EditorState, notification::Notification};
use gpui_kit::*;

use super::{
    Workbench,
    diff::{Content, Origin},
    tabs::Document,
};
use crate::settings::{language, prefs};
use crate::ui::form::Form;
use browser::FileAction;

pub(super) fn picture_format(path: &std::path::Path) -> Option<ImageFormat> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "gif" => Some(ImageFormat::Gif),
        "webp" => Some(ImageFormat::Webp),
        "bmp" => Some(ImageFormat::Bmp),
        "tiff" | "tif" => Some(ImageFormat::Tiff),
        "ico" => Some(ImageFormat::Ico),
        _ => None,
    }
}

impl Workbench {
    pub(super) fn browse_files(
        &mut self,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.files
            .update(cx, |view, cx| view.set_revision(revision, w, cx));
        self.show_project(w, cx);
    }

    pub(super) fn show_project(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_tool(super::Tool::Project, w, cx);
        self.read_files(w, cx);
        self.files.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn read_files(&self, w: &mut Window, cx: &mut Context<Self>) {
        let revision = self.files.read(cx).revision.clone();
        let current = revision.clone();
        self.query(
            w,
            cx,
            move |s| s.repository_files(revision.as_deref()),
            move |this, paths, _, cx| {
                this.files.update(cx, |view, cx| {
                    if view.revision == current {
                        view.load(paths, cx);
                    }
                });
            },
        );
    }

    pub(super) fn file_event(
        &mut self,
        files: &Entity<Files>,
        event: &FileAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let revision = files.read(cx).revision.clone();
        match event {
            FileAction::Hide => self.hide_tool(super::Tool::Project, w, cx),
            FileAction::Locate => {
                if let Some((path, _)) = self.selected_path(cx)
                    && self
                        .files
                        .update(cx, |files, cx| files.reveal(&path, w, cx))
                {
                    return;
                }
                let tr = language(cx);
                w.push_notification(
                    Notification::info(tr(
                        "No matching file in this tree.",
                        "当前文件树中没有对应文件。",
                    )),
                    cx,
                );
            }
            FileAction::Open(path) => self.open_path(path.clone(), revision, w, cx),
            FileAction::History(path) => {
                self.log.scope = revision.as_ref().map(|oid| format!("revision:{oid}"));
                self.log.filters.all_branches = false;
                self.file_history(path.clone(), w, cx);
            }
            FileAction::Blame(path) => self.annotate(path.clone(), revision, w, cx),
            FileAction::Worktree => self.browse_files(None, w, cx),
            FileAction::Compare(path) => self.compare_file(path.clone(), revision, w, cx),
            FileAction::Clipboard(path) => {
                let tr = language(cx);
                let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
                    w.push_notification(
                        Notification::warning(tr(
                            "Clipboard contains no text.",
                            "剪贴板中没有文本。",
                        )),
                        cx,
                    );
                    return;
                };
                let title = format!("{} ↔ {}", path.display(), tr("Clipboard", "剪贴板"));
                let path = self.session.root().join(path);
                self.query(
                    w,
                    cx,
                    move |s| {
                        Ok(Content::patch(
                            title,
                            s.compare_paths(&path, CompareTarget::Clipboard(&text))?,
                            Origin::ReadOnly,
                        ))
                    },
                    |this, content, w, cx| this.open_diff(content, w, cx),
                );
            }
        }
    }

    pub(super) fn open_path(
        &mut self,
        path: PathBuf,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = path.to_string_lossy().to_string();
        if let Some(format) = picture_format(&path) {
            let source = revision.clone();
            self.query(
                w,
                cx,
                move |s| match source {
                    Some(oid) => s.revision_file(&oid, &path),
                    None => s.working_bytes(&path),
                },
                move |this, bytes, w, cx| {
                    let image = Arc::new(Image::from_bytes(format, bytes));
                    this.open_tab(
                        Document::Picture {
                            path: name,
                            revision,
                            image,
                        },
                        w,
                        cx,
                    );
                },
            );
        } else if let Some(oid) = revision {
            let file = FileRevision {
                path: name,
                oid: oid.clone(),
            };
            self.query(
                w,
                cx,
                move |s| {
                    let bytes = s.revision_file(&oid, &path)?;
                    String::from_utf8(bytes)
                        .ok()
                        .filter(|s| !s.contains('\0'))
                        .ok_or_else(|| CommandError::new("not_text", "此版本不是 UTF-8 文本。"))
                },
                move |this, text, w, cx| {
                    let ext = file.path.rsplit('.').next().unwrap_or("").to_string();
                    let editor = cx.new(|cx| {
                        EditorState::new(w, cx)
                            .language(ext)
                            .searchable(true)
                            .line_number(true)
                            .soft_wrap(prefs(cx).wrap)
                            .default_value(text)
                    });
                    this.open_tab(Document::Snapshot { file, editor }, w, cx);
                },
            );
        } else if let Some(file) = self
            .data
            .status
            .files
            .iter()
            .find(|f| f.path == name && f.unmerged)
        {
            self.resolve_file(file.id.clone(), w, cx);
        } else {
            self.query(w, cx, move |s| s.open_file(&path), Self::show_editor);
        }
    }

    pub(super) fn show_editor(
        &mut self,
        file: WorkingCopy,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| matches!(t,Document::Edit{file:open,..} if open.path==file.path))
        {
            self.select_tab(i, w, cx);
            return;
        }
        let ext = file.path.rsplit('.').next().unwrap_or("").to_string();
        let editor = cx.new(|cx| {
            EditorState::new(w, cx)
                .language(ext)
                .line_number(true)
                .searchable(true)
                .soft_wrap(prefs(cx).wrap)
                .default_value(file.text.clone())
        });
        self.open_tab(Document::Edit { file, editor }, w, cx);
    }

    pub(super) fn compare_file(
        &self,
        path: String,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        Form::new(tr("Compare File", "比较文件"), tr("Compare", "比较"))
            .note(path.clone())
            .field(tr("Base revision", "基准版本"), "HEAD")
            .field(
                tr(
                    "Target (empty for working tree)",
                    "目标版本（留空为工作树）",
                ),
                revision.unwrap_or_default(),
            )
            .choice(
                tr("Whitespace", "空白处理"),
                [
                    tr("Compare all", "全部比较"),
                    tr("Ignore changes", "忽略空白变化"),
                    tr("Ignore all", "忽略所有空白"),
                    tr("Ignore trailing", "忽略行尾空白"),
                ],
                0,
            )
            .open(w, cx, move |v, w, cx| {
                let path = path.clone();
                let from = v.fields[0].clone();
                let to = Some(v.fields[1].clone()).filter(|v| !v.is_empty());
                let ws = [
                    Whitespace::Exact,
                    Whitespace::IgnoreAmount,
                    Whitespace::IgnoreAll,
                    Whitespace::IgnoreEol,
                ][v.choices[0]];
                let title = format!(
                    "{path}  {from} ↔ {}",
                    to.as_deref().unwrap_or(tr("Working Tree", "工作树"))
                );
                let _ = owner.update(cx, |this, cx| {
                    this.query(
                        w,
                        cx,
                        move |s| {
                            Ok(Content::patch(
                                title,
                                s.compare(&from, to.as_deref(), Some(&path), ws)?,
                                Origin::ReadOnly,
                            ))
                        },
                        |this, content, w, cx| this.open_diff(content, w, cx),
                    )
                });
                true
            });
    }

    pub(super) fn compare_paths(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some(tr("Compare", "比较").into()),
        });
        cx.spawn_in(w, async move |owner, cx| {
            let Ok(result) = picker.await else {
                return;
            };
            let _ = owner.update_in(cx, |this, w, cx| {
                let paths = match result {
                    Ok(Some(paths)) => paths,
                    Ok(None) => return,
                    Err(error) => {
                        w.push_notification(Notification::error(error.to_string()), cx);
                        return;
                    }
                };
                let Ok([left, right]) = <[PathBuf; 2]>::try_from(paths) else {
                    w.push_notification(
                        Notification::warning(tr(
                            "Choose two files or two directories.",
                            "请选择两个文件或两个目录。",
                        )),
                        cx,
                    );
                    return;
                };
                let title = format!(
                    "{} ↔ {}",
                    left.file_name().unwrap_or_default().to_string_lossy(),
                    right.file_name().unwrap_or_default().to_string_lossy()
                );
                this.query(
                    w,
                    cx,
                    move |s| {
                        Ok(Content::patch(
                            title,
                            s.compare_paths(&left, CompareTarget::Path(&right))?,
                            Origin::ReadOnly,
                        ))
                    },
                    |this, content, w, cx| this.open_diff(content, w, cx),
                );
            });
        })
        .detach();
    }

    pub(super) fn selection_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Document::Edit { file, editor }) = self.active_tab.and_then(|i| self.tabs.get(i))
        else {
            return;
        };
        let text = editor.read(cx).value();
        let selection = editor.read(cx).selected_range();
        let path = file.path.clone();
        self.query(
            w,
            cx,
            move |s| {
                let oid = s.resolve_commit("HEAD")?;
                let lines = s.selected_history_lines(&oid, &path, text.as_str(), selection)?;
                Ok((oid, path, lines))
            },
            |this, (oid, path, lines), w, cx| {
                let Some(lines) = lines else {
                    w.push_notification(
                        Notification::new().message(language(cx)(
                            "No committed lines in this selection.",
                            "选区中没有已提交的行。",
                        )),
                        cx,
                    );
                    return;
                };
                this.log.scope = Some(format!("revision:{oid}"));
                this.log.filters = bushlark_core::HistoryFilters {
                    path: Some(path),
                    lines: Some(lines),
                    ..Default::default()
                };
                this.log
                    .search
                    .update(cx, |input, cx| input.set_value("", w, cx));
                this.log.selected = None;
                this.show_log(w, cx);
                this.load_log(false, w, cx);
            },
        );
    }
}
