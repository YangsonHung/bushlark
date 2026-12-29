use std::sync::Arc;

use bushlark_core::{FileRewriteAction, FileRewritePlan};
use gpui_kit::component::{WindowExt, notification::Notification};
use gpui_kit::*;

use crate::settings::{language, prefs};
use crate::ui::{form::Form, short_oid};
use crate::workbench::Workbench;

impl Workbench {
    pub(super) fn file_rewrite_dialog(
        &self,
        oid: String,
        initial: String,
        remove: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expected = self.data.status.head.clone();
        let target = short_oid(&oid).to_owned();
        self.query(
            w,
            cx,
            move |s| s.prepare_file_rewrite(&expected, &oid),
            move |this, plan, w, cx| {
                if this.active && !w.has_active_dialog(cx) {
                    this.review_files(plan, target, initial, remove, w, cx);
                }
            },
        );
    }

    fn review_files(
        &self,
        plan: FileRewritePlan,
        target: String,
        initial: String,
        remove: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = language(cx);
        let count = plan.count();
        let note = if prefs(cx).chinese {
            format!(
                "将在 {} 上从 {target} 起重写 {count} 个提交。生成新提交时不运行提交钩子。",
                self.branch
            )
        } else {
            let noun = if count == 1 { "commit" } else { "commits" };
            format!(
                "Rewrite {count} {noun} from {target} on {}. New commits skip commit hooks.",
                self.branch
            )
        };
        let mut form = if remove {
            Form::new(
                tr("Remove Changes from Commit", "从提交中移除更改"),
                tr("Remove and Replay", "移除并重放"),
            )
        } else {
            Form::new(
                tr("Extract Changes", "提取更改到新提交"),
                tr("Split Commit", "拆分提交"),
            )
            .field(tr("New commit message", "新提交说明"), "")
        };
        form = form.note(note).danger().choice(
            tr("Signing", "签名"),
            [
                tr("Git default", "Git 默认设置"),
                tr("Sign rewritten commits", "重新签名"),
            ],
            0,
        );
        for path in plan.paths() {
            form = form.check(path.to_owned(), path == initial);
        }
        let owner = cx.weak_entity();
        let plan = Arc::new(plan);
        form.open(w, cx, move |values, w, cx| {
            let selected = values.checks;
            let message = values.fields.into_iter().next().unwrap_or_default();
            if !selected.contains(&true) || !selected.contains(&false) {
                w.push_notification(
                    Notification::warning(tr(
                        "Select some files and keep at least one in the original commit.",
                        "请选择文件，并给原提交保留至少一个文件。",
                    )),
                    cx,
                );
                return false;
            }
            if !remove && message.is_empty() {
                w.push_notification(
                    Notification::warning(tr("Enter a commit message.", "请输入提交说明。")),
                    cx,
                );
                return false;
            }
            let sign = values.choices[0] == 1;
            let plan = plan.clone();
            let _ = owner.update(cx, |this, cx| {
                if !this.active {
                    return;
                }
                this.write_then(
                    if remove {
                        "git rebase --onto"
                    } else {
                        "git commit-tree"
                    },
                    w,
                    cx,
                    move |s| {
                        let edit = if remove {
                            FileRewriteAction::Remove
                        } else {
                            FileRewriteAction::Extract(&message)
                        };
                        s.rewrite_commit_files(&plan, &selected, edit, sign)
                    },
                    move |this, result, w, cx| {
                        let notice = match result.extracted_oid() {
                            Some(oid) => format!(
                                "{}  {}",
                                tr("Extracted commit", "已提取提交"),
                                short_oid(oid)
                            ),
                            None => tr("Removed selected changes", "已移除所选更改").into(),
                        };
                        w.push_notification(Notification::success(notice), cx);
                        this.file_rewrite = Some(result);
                        cx.notify();
                    },
                );
            });
            true
        });
    }

    pub(super) fn undo_file_rewrite(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.file_rewrite.clone() else {
            return;
        };
        let tr = language(cx);
        let owner = cx.weak_entity();
        let (title, command) = if edit.extracted_oid().is_some() {
            (tr("Undo Commit Split?", "撤销拆分提交？"), "git update-ref")
        } else {
            (
                tr("Restore Removed Changes?", "恢复移除的更改？"),
                "git reset --keep",
            )
        };
        Form::new(title, tr("Undo", "撤销"))
            .note(format!("{}  {}", self.branch, short_oid(edit.new_head())))
            .danger()
            .open(w, cx, move |_, w, cx| {
                let edit = edit.clone();
                let _ = owner.update(cx, |this, cx| {
                    if this.active {
                        this.write_then(
                            command,
                            w,
                            cx,
                            move |s| s.undo_file_rewrite(&edit),
                            |this, (), _, cx| {
                                this.file_rewrite = None;
                                cx.notify();
                            },
                        )
                    }
                });
                true
            });
    }
}
