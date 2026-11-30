import { AlertDialog } from "radix-ui";
import { RefreshCw, TriangleAlert, GitPullRequest } from "lucide-react";
import type { WorktreeSnapshot } from "@/shared/api/git";
import { rebaseActions } from "@/features/workbench/worktree/model/use-worktree";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

export function RebaseBanner({
  snapshot,
  busy,
  refreshing,
  onRefresh,
  onSelectFile,
  onContinue,
  onAbort,
}: {
  snapshot: WorktreeSnapshot;
  busy: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  onSelectFile: (fileId: string, trigger: HTMLButtonElement) => void;
  onContinue: () => void;
  onAbort: () => void;
}) {
  const { t } = useI18n();
  const { rebase } = snapshot;
  const actions = rebaseActions(rebase);
  if (!actions.abort) return null;
  const conflicted = rebase.kind === "conflicted";
  const conflictIds = new Set(conflicted ? rebase.fileIds : []);
  const files = snapshot.files.filter((file) => conflictIds.has(file.id));
  const disabled = busy || refreshing;

  return (
    <section className="rebase-banner" data-conflicted={conflicted} aria-busy={disabled} aria-label={t("rebase 状态")}>
      <div className="rebase-details">
        {conflicted ? <TriangleAlert size={17} aria-hidden="true" /> : <GitPullRequest size={17} aria-hidden="true" />}
        <div className="rebase-text">
          <h2 aria-live="polite">{t(conflicted ? "rebase 遇到冲突" : "rebase 进行中")}</h2>
          {conflicted && (
            <>
              <p>{t("解决并暂存冲突后刷新。")}</p>
              <ul className="conflict-files" aria-label={t("冲突文件")}>
                {files.map((file) => (
                  <li key={file.id}>
                    <button onClick={(event) => onSelectFile(file.id, event.currentTarget)} disabled={busy} title={file.path}>
                      {file.path}
                    </button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
      </div>
      <div className="rebase-actions">
        {actions.refresh && (
          <Button onClick={onRefresh} disabled={disabled}>
            <RefreshCw size={14} aria-hidden="true" className={refreshing ? "spin" : undefined} />
            {t("刷新")}
          </Button>
        )}
        <Button variant="primary" onClick={onContinue} disabled={disabled || !actions.continue}>
          {t("继续 rebase")}
        </Button>
        <AlertDialog.Root>
          <AlertDialog.Trigger asChild>
            <Button variant="danger" disabled={disabled}>{t("中止 rebase")}</Button>
          </AlertDialog.Trigger>
          <AlertDialog.Portal>
            <AlertDialog.Overlay className="dialog-overlay" />
            <AlertDialog.Content className="dialog-content">
              <AlertDialog.Title>{t("中止 rebase？")}</AlertDialog.Title>
              <AlertDialog.Description>
                {t("Git 将恢复到 rebase 开始前的状态，当前冲突的解决改动也会丢失。")}
              </AlertDialog.Description>
              <div className="dialog-actions">
                <AlertDialog.Cancel asChild><Button>{t("取消")}</Button></AlertDialog.Cancel>
                <AlertDialog.Action asChild>
                  <Button variant="danger" onClick={onAbort} disabled={disabled}>{t("确认中止")}</Button>
                </AlertDialog.Action>
              </div>
            </AlertDialog.Content>
          </AlertDialog.Portal>
        </AlertDialog.Root>
      </div>
    </section>
  );
}
