import { Files, LoaderCircle } from "lucide-react";
import { FileRow } from "@/entities/git-file";
import { changeGroups, groupChanges, type ChangeGroup, type WorktreeFileSelection } from "@/entities/worktree";
import type { ChangedFile } from "@/shared/api/git";
import { useI18n } from "@/shared/lib/i18n";

const groupOrder: ChangeGroup[] = ["conflicts", "unstaged", "staged"];

export function ChangesPane({
  files,
  refreshing,
  statusError,
  selection,
  onSelectFile,
  onOpenFile,
}: {
  files: ChangedFile[] | null;
  refreshing: boolean;
  statusError: string | null;
  selection: WorktreeFileSelection | null;
  onSelectFile: (selection: WorktreeFileSelection) => void;
  onOpenFile: (file: ChangedFile, group: ChangeGroup, trigger: HTMLButtonElement) => void;
}) {
  const { locale, t } = useI18n();
  const groups = files === null ? null : groupChanges(files);
  return (
    <section className="pane changes-pane" aria-labelledby="changes-title">
      <div className="pane-heading">
        <Files size={15} aria-hidden="true" />
        <h2 id="changes-title">{t("变更")}</h2>
        {files !== null && (
          <span className="pane-count" aria-label={t(files.length === 1 ? "1 个变更文件" : "{count} 个变更文件", { count: files.length })}>
            {files.length.toLocaleString(locale)}
          </span>
        )}
      </div>
      {statusError && <p className="pane-state pane-state--error" role="alert">{t(statusError)}</p>}
      {files === null && refreshing && (
        <p role="status" className="pane-state"><LoaderCircle className="spin" size={15} aria-hidden="true" />{t("正在读取变更")}</p>
      )}
      {files?.length === 0 && !statusError && <p className="pane-state">{t("工作树干净")}</p>}
      {groups && (
        <div className="changes-scroll" aria-busy={refreshing}>
          {groupOrder.map((group) => {
            const changes = groups[group];
            if (changes.length === 0) return null;
            const titleId = "changes-" + group;
            return (
              <section key={group} className="file-group" aria-labelledby={titleId}>
                <div className="file-group-title" data-conflict={group === "conflicts"}>
                  <h3 id={titleId}>{t(changeGroups[group])}</h3>
                  <span className="pane-count" aria-label={t(changes.length === 1 ? "1 个文件" : "{count} 个文件", { count: changes.length })}>
                    {changes.length.toLocaleString(locale)}
                  </span>
                </div>
                <ul>
                  {changes.map((file) => (
                    <FileRow
                      key={file.id}
                      path={file.path}
                      showDirectory
                      status={group === "conflicts" ? "U" : group === "staged" ? file.indexStatus : file.worktreeStatus}
                      selected={selection?.fileId === file.id && selection.group === group}
                      onSelect={() => onSelectFile({ fileId: file.id, group })}
                      onOpen={(trigger) => onOpenFile(file, group, trigger)}
                    />
                  ))}
                </ul>
              </section>
            );
          })}
        </div>
      )}
    </section>
  );
}
