import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronsDownUp, ChevronsUpDown, FileDiff, Folder, LoaderCircle } from "lucide-react";
import { Group, Panel, Separator } from "react-resizable-panels";
import { CommitTime, type CommitSelection } from "@/entities/commit";
import { FileRow } from "@/entities/git-file";
import { commandError, git, newTraceId, type CommitDetails, type CommitFile } from "@/shared/api/git";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

type TreeNode =
  | { kind: "file"; file: CommitFile }
  | { kind: "directory"; name: string; children: TreeNode[] };

function fileTree(files: CommitFile[]) {
  const tree: TreeNode[] = [];
  const directories = new Map<string, TreeNode[]>();
  for (const file of files) {
    const parts = file.path.split("/");
    parts.pop();
    let children = tree;
    let prefix = "";
    for (const name of parts) {
      prefix += name + "/";
      let next = directories.get(prefix);
      if (next === undefined) {
        next = [];
        directories.set(prefix, next);
        children.push({ kind: "directory", name, children: next });
      }
      children = next;
    }
    children.push({ kind: "file", file });
  }
  return tree;
}

function FileTree({ nodes, selectedId, onSelect, onOpen }: {
  nodes: TreeNode[];
  selectedId: string | null;
  onSelect: (file: CommitFile) => void;
  onOpen: (file: CommitFile, trigger: HTMLButtonElement) => void;
}) {
  return (
    <ul className="commit-tree">
      {nodes.map((node) => {
        if (node.kind === "file") {
          const { file } = node;
          return (
            <FileRow
              key={"file/" + file.fileId}
              path={file.path}
              oldPath={file.oldPath}
              status={file.status}
              selected={selectedId === file.fileId}
              onSelect={() => onSelect(file)}
              onOpen={(trigger) => onOpen(file, trigger)}
            />
          );
        }
        return (
          <li key={"dir/" + node.name}>
            <details open>
              <summary title={node.name}>
                <Folder size={13} aria-hidden="true" />
                <span>{node.name}</span>
              </summary>
              <FileTree nodes={node.children} selectedId={selectedId} onSelect={onSelect} onOpen={onOpen} />
            </details>
          </li>
        );
      })}
    </ul>
  );
}

type CommitResult = CommitSelection & { worktreeId: string } & (
  | { kind: "error"; message: string }
  | { kind: "ready"; value: CommitDetails }
);

export function CommitInspector({ worktreeId, selection, onOpenFile }: {
  worktreeId: string;
  selection: CommitSelection | null;
  onOpenFile: (selection: CommitSelection, file: CommitFile, trigger: HTMLButtonElement) => void;
}) {
  const { t } = useI18n();
  const [result, setResult] = useState<CommitResult | null>(null);
  const [fileSelection, setFileSelection] = useState<(CommitSelection & { fileId: string }) | null>(null);
  const fileTreeScroll = useRef<HTMLDivElement>(null);
  const historyId = selection?.historyId;
  const oid = selection?.oid;
  const details = result?.worktreeId === worktreeId && result.historyId === historyId && result.oid === oid
    ? result : null;
  const value = details?.kind === "ready" ? details.value : null;
  const tree = useMemo(() => value ? fileTree(value.files) : [], [value]);
  const fileId = fileSelection?.historyId === historyId && fileSelection?.oid === oid
    ? fileSelection?.fileId ?? null : null;
  const selectedFile = value?.files.find((file) => file.fileId === fileId);
  const hasFolders = tree.some((node) => node.kind === "directory");

  useEffect(() => {
    if (historyId === undefined || oid === undefined) return;

    let active = true;
    const request = { worktreeId, historyId, oid };
    void git.readCommitDetails({ ...request, traceId: newTraceId() }).then((response) => {
      if (!active) return;
      if (response.worktreeId === worktreeId && response.historyId === historyId && response.oid === oid) {
        setResult({ ...request, kind: "ready", value: response });
      } else {
        setResult({ ...request, kind: "error", message: "提交选择已失效，请重新选择。" });
      }
    }).catch((failure: unknown) => {
      if (active) setResult({ ...request, kind: "error", message: commandError(failure, "无法读取提交详情。").message });
    });
    return () => { active = false; };
  }, [worktreeId, historyId, oid]);

  function selectFile(file: CommitFile) {
    if (selection !== null) setFileSelection({ ...selection, fileId: file.fileId });
  }

  function openFile(file: CommitFile, trigger: HTMLButtonElement) {
    if (selection === null) return;
    selectFile(file);
    onOpenFile(selection, file, trigger);
  }

  function setFileTreeExpanded(open: boolean) {
    fileTreeScroll.current?.querySelectorAll<HTMLDetailsElement>("details").forEach((folder) => {
      folder.open = open;
    });
  }

  return (
    <aside className="pane inspector-pane" aria-label={t("提交详情")}>
      <Group className="inspector-split" orientation="vertical">
        <Panel id="commit-files-panel" defaultSize="55.8%" minSize={100}>
          <section className="commit-files" aria-label={t("变更文件")}>
            <div className="inspector-toolbar" role="group" aria-label={t("提交文件工具")}>
              <Button
                variant="quiet"
                className="inspector-tool"
                aria-label={t("查看所选文件的差异")}
                title={t("查看所选文件的差异")}
                disabled={!selectedFile}
                onClick={(event) => { if (selectedFile) openFile(selectedFile, event.currentTarget); }}
              >
                <FileDiff size={15} aria-hidden="true" />
              </Button>
              <div className="inspector-tree-actions">
                <Button
                  variant="quiet"
                  className="inspector-tool"
                  aria-label={t("展开文件夹")}
                  title={t("展开文件夹")}
                  disabled={!hasFolders}
                  onClick={() => setFileTreeExpanded(true)}
                >
                  <ChevronsUpDown size={15} aria-hidden="true" />
                </Button>
                <Button
                  variant="quiet"
                  className="inspector-tool"
                  aria-label={t("折叠文件夹")}
                  title={t("折叠文件夹")}
                  disabled={!hasFolders}
                  onClick={() => setFileTreeExpanded(false)}
                >
                  <ChevronsDownUp size={15} aria-hidden="true" />
                </Button>
              </div>
            </div>
            {selection === null ? (
              <p className="inspector-placeholder">{t("选择提交以查看文件变更")}</p>
            ) : details === null ? (
              <p className="pane-state" role="status">
                <LoaderCircle size={15} className="spin" aria-hidden="true" />{t("正在读取提交详情")}
              </p>
            ) : details.kind === "error" ? (
              <p className="pane-state pane-state--error" role="alert">{t(details.message)}</p>
            ) : tree.length === 0 ? (
              <p className="inspector-placeholder">{t("此提交没有文件改动")}</p>
            ) : (
              <div className="commit-files-scroll" ref={fileTreeScroll}>
                <FileTree nodes={tree} selectedId={fileId} onSelect={selectFile} onOpen={openFile} />
              </div>
            )}
          </section>
        </Panel>
        <Separator className="workbench-separator inspector-separator" aria-label={t("调整文件和提交详情分栏")} />
        <Panel id="commit-details-panel" minSize={80}>
          <section className="commit-details commit-metadata" aria-label={t("提交详情内容")}>
            {value === null ? (
              <p className="inspector-placeholder">{t("提交详情")}</p>
            ) : (
              <div className="commit-metadata-scroll">
                <p className="commit-message">{value.message.trimEnd() || t("无提交信息")}</p>
                <dl className="commit-facts">
                  <dt>{t("提交")}</dt><dd><code title={value.oid}>{value.oid}</code></dd>
                  <dt>{t("作者")}</dt><dd>{value.authorName || t("未知")}</dd>
                  <dt>{t("时间")}</dt><dd><CommitTime timestamp={value.committedAt} /></dd>
                  {value.baseOid !== null && (
                    <><dt>{t("基准")}</dt><dd><code title={value.baseOid}>{value.baseOid}</code></dd></>
                  )}
                </dl>
              </div>
            )}
          </section>
        </Panel>
      </Group>
    </aside>
  );
}
