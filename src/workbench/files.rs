mod browser;
mod toolbar;

pub(super) use browser::{Files, PathAction};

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
use crate::workspace::Projects;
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
    pub(super) fn new_entry(&self, directory: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let title = if directory {
            tr("New Directory…", "新建目录…")
        } else {
            tr("New File…", "新建文件…")
        };
        Form::new(title, tr("Create", "创建"))
            .note(self.session.root().display().to_string())
            .field(tr("Path in repository", "仓库内路径"), "")
            .open(w, cx, move |values, w, cx| {
                let name = values.fields.into_iter().next().unwrap();
                if name.is_empty() {
                    return false;
                }
                let _ = owner.update(cx, |this, cx| {
                    this.write_then(
                        title,
                        w,
                        cx,
                        move |repo| {
                            repo.create_project_entry(&name, directory)?;
                            Ok(PathBuf::from(name))
                        },
                        move |this, path, w, cx| {
                            this.browse_files(None, w, cx);
                            if !directory {
                                this.open_path(path, None, w, cx);
                            }
                        },
                    );
                });
                true
            });
    }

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
        self.set_project_removed(false, w, cx);
        self.show_tool(super::Tool::Project, w, cx);
        self.read_files(w, cx);
        self.files.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn read_files(&self, w: &mut Window, cx: &mut Context<Self>) {
        let revision = self.files.read(cx).revision.clone();
        let current = revision.clone();
        let module_history = revision.is_some() && self.session.root() != self.project_root;
        self.query(
            w,
            cx,
            move |s| {
                let paths = s.repository_files(revision.as_deref())?;
                let directories = if revision.is_none() {
                    s.project_directories()?
                } else {
                    Vec::new()
                };
                let working_files = if module_history {
                    Some(s.repository_files(None)?)
                } else {
                    None
                };
                Ok((paths, directories, working_files))
            },
            move |this, (paths, directories, working_files), _, cx| {
                if this.files.read(cx).revision != current {
                    return;
                }
                let displayed = this
                    .files
                    .update(cx, |view, cx| view.load(paths, directories, cx));
                let root = this.session.root();
                if root == this.project_root {
                    return;
                }
                // The parent always shows the checked-out files, even while the
                // submodule's own browser is inspecting a historical revision.
                let Some(files) = working_files.map(Into::into).or(displayed) else {
                    return;
                };
                for owner in Projects::roots(cx) {
                    if owner.entity_id() == cx.entity_id() {
                        continue;
                    }
                    let parent = owner.read(cx);
                    if let Some(module) = parent
                        .modules
                        .iter()
                        .find(|m| parent.session.root().join(&m.path) == root)
                    {
                        let path = module.path.clone();
                        parent
                            .files
                            .clone()
                            .update(cx, |view, cx| view.set_module_files(path, files, cx));
                        break;
                    }
                }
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
            FileAction::File(action, path) => {
                self.project_file_action(*action, path.clone(), revision, w, cx)
            }
            FileAction::UpdateModule(path) => {
                if let Some(module) = self.modules.iter().find(|m| &m.path == path) {
                    self.update_module(module.clone(), w, cx);
                }
            }
        }
    }

    pub(super) fn project_file_action(
        &mut self,
        action: PathAction,
        path: PathBuf,
        revision: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if revision.is_none()
            && let Some(module) = self
                .modules
                .iter()
                .find(|m| path.starts_with(&m.path) && path != std::path::Path::new(&m.path))
        {
            let root = self.session.root().join(&module.path);
            let relative = path.strip_prefix(&module.path).unwrap().to_owned();
            if let Some(child) = Projects::roots(cx).iter().find(|view| {
                view.entity_id() != cx.entity_id() && view.read(cx).session.root() == root
            }) {
                child.update(cx, |_, cx| {
                    cx.emit(super::WorkbenchEvent::Activate);
                    cx.defer_in(w, move |repo, w, cx| {
                        if repo.active {
                            repo.project_file_action(action, relative, None, w, cx);
                        }
                    });
                });
            }
            return;
        }
        match action {
            PathAction::Open => self.open_path(path, revision, w, cx),
            PathAction::History => {
                self.log.scope = revision.as_ref().map(|oid| format!("revision:{oid}"));
                self.log.filters.all_branches = false;
                self.file_history(path.to_string_lossy().into_owned(), w, cx);
            }
            PathAction::Blame => {
                self.annotate(path.to_string_lossy().into_owned(), revision, w, cx)
            }
            PathAction::Compare => {
                self.compare_file(path.to_string_lossy().into_owned(), revision, w, cx)
            }
            PathAction::Clipboard => {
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
        if revision.is_none()
            && let Some(module) = self.modules.iter().find(|m| m.path == name)
        {
            if module.current_oid.is_some() {
                cx.emit(super::WorkbenchEvent::SelectRoot(
                    self.session.root().join(&path),
                ));
            } else {
                self.update_module(module.clone(), w, cx);
            }
            return;
        }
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
            let tr = language(cx);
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
                        .ok_or_else(|| {
                            CommandError::new(
                                "not_text",
                                tr(
                                    "This revision is not UTF-8 text.",
                                    "此版本不是 UTF-8 文本。",
                                ),
                            )
                        })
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
