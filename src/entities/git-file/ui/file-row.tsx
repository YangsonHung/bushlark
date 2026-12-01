import { lazy, Suspense } from "react";
import { FileText, TriangleAlert } from "lucide-react";
import { useI18n } from "@/shared/lib/i18n";

const FileTypeIcon = lazy(() => import("@/entities/git-file/ui/file-type-icon"));

const statusNames: Record<string, string> = {
  A: "新增",
  C: "复制",
  D: "删除",
  M: "修改",
  R: "重命名",
  T: "类型变更",
  U: "有冲突",
  "?": "未跟踪",
};

export function FileRow({
  path,
  oldPath,
  showDirectory,
  status,
  selected,
  onSelect,
  onOpen,
}: {
  path: string;
  oldPath?: string;
  showDirectory?: boolean;
  status: string;
  selected: boolean;
  onSelect: () => void;
  onOpen: (trigger: HTMLButtonElement) => void;
}) {
  const { t } = useI18n();
  const slash = path.lastIndexOf("/");
  const name = path.slice(slash + 1);
  const statusCode = status.charAt(0);
  const statusKey = statusNames[statusCode];
  const statusName = statusKey === undefined ? status : t(statusKey);
  const title = oldPath === undefined ? path : oldPath + " → " + path;

  return (
    <li>
      <button
        className="file-row"
        type="button"
        aria-label={t("{path}，{status}", { path: title, status: statusName })}
        aria-pressed={selected}
        aria-keyshortcuts="Enter Control+D"
        onClick={onSelect}
        onDoubleClick={(event) => onOpen(event.currentTarget)}
        onKeyDown={(event) => {
          const diffShortcut = event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey &&
            event.key.toLowerCase() === "d";
          if (event.key === "Enter" || diffShortcut) {
            event.preventDefault();
            onOpen(event.currentTarget);
          }
        }}
        title={title}
      >
        {statusCode === "U" ? (
          <TriangleAlert size={14} aria-hidden="true" />
        ) : (
          <Suspense fallback={<FileText size={14} aria-hidden="true" />}>
            <FileTypeIcon name={name} />
          </Suspense>
        )}
        <span className="file-row-path">
          <span className="file-name">{name}</span>
          {showDirectory && slash !== -1 && <span className="file-directory">{path.slice(0, slash)}</span>}
        </span>
        <span className="file-status" data-status={statusCode} aria-hidden="true">{statusCode}</span>
      </button>
    </li>
  );
}
