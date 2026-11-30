import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ChevronDown, FileDiff, Files, FolderGit2, GitBranch, PanelRight, RefreshCw, Search, TriangleAlert, X } from "lucide-react";
import { Tabs } from "radix-ui";
import { Group, Panel, Separator, usePanelRef } from "react-resizable-panels";
import type { CommitSelection } from "@/entities/commit";
import type { ChangeGroup, OpenedWorktree, WorktreeFileSelection } from "@/entities/worktree";
import {
  DiffPane,
  DiffTabContextMenu,
  useCommitDiff,
  useDiffWindow,
  worktreeComparison,
  type DiffAction,
  type DiffComparisonGroup,
  type DiffDisplay,
  type DiffLayout,
  type DiffSource,
  type DiffWindowSnapshot,
} from "@/features/workbench/diff";
import {
  CommitGraph,
  CommitInspector,
  ReferencesPane,
  useHistory,
  type HistoryPaint,
  type ReferenceState,
} from "@/features/workbench/history";
import { ChangesPane, RebaseBanner, useWorktree } from "@/features/workbench/worktree";
import { commandError, git, newTraceId, type ChangedFile, type CommitFile, type HistoryFilters, type HistoryRef } from "@/shared/api/git";
import type { DiffPlacement } from "@/shared/lib/diff-placement";
import { useI18n } from "@/shared/lib/i18n";
import type { WindowAppearance } from "@/shared/lib/window-appearance";
import { Button } from "@/shared/ui/button";

type SidebarView = "refs" | "changes";

interface WorkbenchProps {
  opened: OpenedWorktree;
  onCloseWorktree?: () => void;
  windowActions?: ReactNode;
  closing?: boolean;
  error?: string | null;
  onDismissError?: () => void;
  diffPlacement: DiffPlacement;
  onDiffPlacementChange: (placement: DiffPlacement) => void;
  windowAppearance: WindowAppearance;
}

export function Workbench({
  opened,
  onCloseWorktree,
  windowActions,
  closing = false,
  error,
  onDismissError,
  diffPlacement,
  onDiffPlacementChange,
  windowAppearance,
}: WorkbenchProps) {
  const { t } = useI18n();
  const { summary, traceId, selectedAt } = opened;
  const { worktreeId, rootPath, gitVersion } = summary;
  const worktree = useWorktree({ worktreeId, traceId });
  const { snapshot, refresh, statusLoading, write, notice, clearDiff } = worktree;
  const head = snapshot?.head ?? summary.head;
  const rebaseActive = snapshot !== null && snapshot.rebase.kind !== "idle";
  const busy = write !== null || closing;
  const worktreeName = rootPath.split("/").filter(Boolean).at(-1) ?? rootPath;

  const [scope, setScope] = useState<HistoryRef | null>(null);
  const [filters, setFilters] = useState<HistoryFilters | null>(null);
  const [historyRevision, setHistoryRevision] = useState(0);
  const [referenceRevision, setReferenceRevision] = useState(0);
  const [referenceResult, setReferenceResult] = useState<{
    worktreeId: string;
    revision: number;
    state: Exclude<ReferenceState, { kind: "loading" }>;
  } | null>(null);
  const [sidebarView, setSidebarView] = useState<SidebarView>("refs");
  const [selectedFile, setSelectedFile] = useState<WorktreeFileSelection | null>(null);
  const [commitSelection, setCommitSelection] = useState<CommitSelection | null>(null);
  const [openFileDiff, setOpenFileDiff] = useState<{ source: DiffSource; revision: number } | null>(null);
  const diffSource = openFileDiff?.source ?? null;
  const [diffComparisonGroup, setDiffComparisonGroup] = useState<DiffComparisonGroup>("unstaged");
  const [diffLayout, setDiffLayout] = useState<DiffLayout>("split");
  const [activeTab, setActiveTab] = useState<"history" | "diff">("history");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [inspectorCollapsed, setInspectorCollapsed] = useState(false);

  const sidebarPanel = usePanelRef();
  const inspectorPanel = usePanelRef();
  const branchTool = useRef<HTMLButtonElement>(null);
  const historyList = useRef<HTMLDivElement>(null);
  const historySearch = useRef<HTMLInputElement>(null);
  const diffTab = useRef<HTMLButtonElement>(null);
  const diffOpener = useRef<HTMLButtonElement | null>(null);
  const timingSent = useRef(false);

  const references: ReferenceState = referenceResult?.worktreeId === worktreeId && referenceResult.revision === referenceRevision
    ? referenceResult.state
    : { kind: "loading" };

  useEffect(() => {
    let active = true;
    void git.readHistoryRefs({ worktreeId, traceId: newTraceId() }).then((result) => {
      if (!active) return;
      const state: Exclude<ReferenceState, { kind: "loading" }> = result.worktreeId === worktreeId
        ? { kind: "ready", refs: result.refs }
        : { kind: "error", message: "工作树已切换，请刷新引用。" };
      setReferenceResult({ worktreeId, revision: referenceRevision, state });
    }).catch((failure: unknown) => {
      if (!active) return;
      setReferenceResult({
        worktreeId,
        revision: referenceRevision,
        state: { kind: "error", message: commandError(failure, "无法读取分支和标签。").message },
      });
    });
    return () => { active = false; };
  }, [worktreeId, referenceRevision]);

  const refreshHead = useCallback(() => {
    void refresh().then(() => setReferenceRevision((current) => current + 1));
  }, [refresh]);
  const history = useHistory({
    worktreeId,
    headOid: head.kind === "unborn" ? null : head.oid,
    refId: scope?.id ?? null,
    filters,
    traceId,
    refreshRevision: historyRevision,
    onHeadChange: refreshHead,
  });
  const historyId = history.state.kind === "ready" ? history.state.page.historyId : null;
  const selectedCommit = commitSelection?.historyId === historyId ? commitSelection : null;
  const currentDiff = diffSource !== null && diffSource.worktreeId === worktreeId &&
    (diffSource.kind === "commit" ? diffSource.historyId === historyId : diffSource.fileId === worktree.selectedId)
    ? diffSource
    : null;
  const diffRevision = currentDiff !== null ? openFileDiff?.revision : undefined;
  const presentationId = useMemo(
    () => diffRevision !== undefined && diffPlacement === "window" ? newTraceId() : null,
    [diffRevision, diffPlacement],
  );
  const commitDiff = useCommitDiff(currentDiff);
  const worktreeDiff = worktree.diff;
  const diffDisplay = useMemo<DiffDisplay | null>(() => currentDiff === null ? null : {
    content: currentDiff.kind === "commit"
      ? { kind: "commit", source: currentDiff, view: commitDiff }
      : { kind: "worktree", source: currentDiff, view: worktreeDiff },
    layout: diffLayout,
    comparisonGroup: diffComparisonGroup,
    busy: busy || statusLoading,
  }, [currentDiff, commitDiff, worktreeDiff, diffLayout, diffComparisonGroup, busy, statusLoading]);
  const windowSnapshot = useMemo<DiffWindowSnapshot | null>(() => presentationId === null || diffDisplay === null ? null : {
    presentationId,
    display: diffDisplay,
    appearance: windowAppearance,
    notice: diffDisplay.content.kind === "worktree" ? notice : null,
  }, [presentationId, diffDisplay, windowAppearance, notice]);
  const diffWindow = useDiffWindow(windowSnapshot, handleDiffAction);
  const hasDiffTab = currentDiff !== null && !diffWindow.detached;
  const showDiff = hasDiffTab && activeTab === "diff";
  const logTitle = t("日志 {ref} ({repository})", {
    ref: scope?.name ?? (head.kind === "detached" ? "HEAD" : head.branch),
    repository: worktreeName,
  });
  const commitCount = history.state.kind === "ready" ? history.state.page.rows.length : null;

  const recordFirstPaint = useCallback(async ({ historyId, firstBatchAt, paintedAt }: HistoryPaint) => {
    if (timingSent.current) return;
    timingSent.current = true;
    await git.recordHistoryTiming({
      worktreeId,
      historyId,
      traceId,
      firstScreenMs: paintedAt - selectedAt,
      batchToPaintMs: paintedAt - firstBatchAt,
    });
  }, [selectedAt, traceId, worktreeId]);

  const restoreFocus = useCallback(() => {
    const trigger = diffOpener.current;
    diffOpener.current = null;
    requestAnimationFrame(() => {
      const target = trigger?.isConnected && trigger.getClientRects().length > 0 &&
        !trigger.closest("[inert]") && !trigger.disabled
        ? trigger
        : historyList.current;
      target?.focus({ preventScroll: true });
    });
  }, []);

  useEffect(() => {
    if (diffSource === null || currentDiff !== null) return;
    setOpenFileDiff(null);
    setActiveTab("history");
    if (activeTab === "diff") restoreFocus();
    else diffOpener.current = null;
  }, [activeTab, currentDiff, diffSource, restoreFocus]);

  useEffect(() => {
    if (selectedFile && !snapshot?.files.some((file) => file.id === selectedFile.fileId)) {
      setSelectedFile(null);
    }
  }, [selectedFile, snapshot]);

  useEffect(() => {
    if (!showDiff || diffRevision === undefined) return;
    diffTab.current?.focus({ preventScroll: true });
  }, [showDiff, diffRevision, diffPlacement]);

  async function refreshWorktree() {
    await refresh();
    setReferenceRevision((current) => current + 1);
    setHistoryRevision((current) => current + 1);
  }

  function selectScope(next: HistoryRef | null) {
    setActiveTab("history");
    if (scope?.id === next?.id) return;
    setScope(next);
    setHistoryRevision((current) => current + 1);
  }

  function selectFilters(next: HistoryFilters) {
    if (filters?.author === next.author && filters?.since === next.since &&
      filters?.until === next.until && filters?.path === next.path) return;
    const hasFilters = next.author !== undefined || next.since !== undefined ||
      next.until !== undefined || next.path !== undefined;
    setFilters(hasFilters ? next : null);
    setHistoryRevision((current) => current + 1);
    setActiveTab("history");
  }

  function focusHistorySearch() {
    setActiveTab("history");
    requestAnimationFrame(() => historySearch.current?.focus({ preventScroll: true }));
  }

  function openDiff(source: DiffSource, trigger: HTMLButtonElement) {
    diffOpener.current = trigger;
    const sameSource = diffSource !== null && diffSource.kind === source.kind &&
      diffSource.worktreeId === source.worktreeId && diffSource.fileId === source.fileId &&
      (diffSource.kind === "commit" && source.kind === "commit"
        ? diffSource.historyId === source.historyId && diffSource.oid === source.oid
        : diffSource.kind === "worktree" && source.kind === "worktree" && diffSource.group === source.group);
    if (!sameSource) setDiffComparisonGroup(source.kind === "worktree" && source.group === "staged" ? "staged" : "unstaged");
    setOpenFileDiff((current) => ({ source, revision: (current?.revision ?? 0) + 1 }));
    setActiveTab("diff");
  }

  function openWorktreeDiff(file: ChangedFile, group: ChangeGroup, trigger: HTMLButtonElement) {
    if (busy) return;
    if (group === "conflicts") {
      setSidebarView("changes");
      sidebarPanel.current?.expand();
    }
    setSelectedFile({ fileId: file.id, group });
    worktree.selectFile(file.id);
    openDiff({ kind: "worktree", worktreeId, fileId: file.id, path: file.path, group }, trigger);
  }

  function openCommitDiff(commit: CommitSelection, file: CommitFile, trigger: HTMLButtonElement) {
    if (commit.historyId !== historyId) return;
    if (diffSource?.kind === "worktree") clearDiff();
    openDiff({ ...commit, kind: "commit", worktreeId, fileId: file.fileId, path: file.path }, trigger);
  }

  function closeDiff() {
    if (diffSource?.kind === "worktree") clearDiff();
    setOpenFileDiff(null);
    setActiveTab("history");
    restoreFocus();
  }

  function moveDiff(placement: DiffPlacement) {
    setActiveTab("diff");
    if (placement === diffPlacement) {
      setOpenFileDiff((current) => current === null ? null : { ...current, revision: current.revision + 1 });
    } else {
      onDiffPlacementChange(placement);
    }
  }

  function stageDiff(diffId: string, hunkIndex: number) {
    if (diffDisplay?.busy || currentDiff?.kind !== "worktree" || currentDiff.group === "conflicts" ||
      worktreeDiff.kind !== "ready") return;
    const diff = worktreeDiff.value;
    if (diff.worktreeId !== worktreeId || diff.fileId !== currentDiff.fileId ||
      worktreeComparison(diff, diffComparisonGroup).showStaged || diff.selection?.diffId !== diffId ||
      !diff.selection.hunks.some((hunk) => hunk.index === hunkIndex)) return;
    void worktree.runWrite({ kind: "stage", diffId, hunkIndex });
  }

  function handleDiffAction(action: DiffAction) {
    if (currentDiff === null || !diffWindow.detached) return;
    switch (action.kind) {
      case "close":
        closeDiff();
        break;
      case "move-to-tab":
        moveDiff("tab");
        break;
      case "layout":
        setDiffLayout(action.layout);
        break;
      case "comparison":
        if (currentDiff.kind === "worktree") setDiffComparisonGroup(action.group);
        break;
      case "stage":
        stageDiff(action.diffId, action.hunkIndex);
        break;
    }
  }

  function toggleSidebar(view: SidebarView) {
    const panel = sidebarPanel.current;
    if (sidebarView === view && panel && !panel.isCollapsed()) {
      panel.collapse();
      return;
    }
    setSidebarView(view);
    if (panel?.isCollapsed()) panel.expand();
  }

  async function finishRebase(action: "continue" | "abort") {
    await worktree.runWrite({ kind: action });
    setReferenceRevision((current) => current + 1);
    setHistoryRevision((current) => current + 1);
  }

  return (
    <main
      className="workbench"
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.defaultPrevented && showDiff &&
          !(event.target instanceof Element && event.target.closest('[role="dialog"], [role="menu"]'))) {
          event.preventDefault();
          closeDiff();
        }
      }}
    >
      <header className="worktree-toolbar" data-tauri-drag-region>
        {onCloseWorktree ? (
          <Button
            variant="quiet"
            className="worktree-label brand-action"
            aria-label={t("返回仓库列表")}
            title={t("返回仓库列表")}
            disabled={busy}
            onClick={onCloseWorktree}
          >
            <span className="repository-icon"><FolderGit2 size={15} aria-hidden="true" /></span>
            <span className="worktree-name" title={worktreeName}>{worktreeName}</span>
            <ChevronDown size={13} aria-hidden="true" />
          </Button>
        ) : (
          <div className="worktree-label" data-tauri-drag-region>
            <span className="repository-icon"><FolderGit2 size={15} aria-hidden="true" /></span>
            <h1 className="worktree-name" title={worktreeName} data-tauri-drag-region>{worktreeName}</h1>
          </div>
        )}
        <div className="worktree-head" title={t(head.kind === "detached" ? "游离 HEAD" : "当前工作树分支")}>
          <GitBranch size={15} aria-hidden="true" />
          <span>{head.kind === "detached" ? t("游离 HEAD") : head.branch}</span>
          {head.kind === "detached" && <code title={head.oid}>{head.oid.slice(0, 9)}</code>}
        </div>
        <div className="worktree-drag-area" data-tauri-drag-region />
        <div className="worktree-toolbar-actions" role="group" aria-label={t("工作台操作")}>
          {!rebaseActive && (
            <Button
              variant="quiet"
              className="worktree-action brand-action"
              aria-label={t("刷新工作树")}
              title={t("刷新工作树")}
              onClick={() => void refreshWorktree()}
              disabled={statusLoading || busy}
            >
              <RefreshCw size={15} aria-hidden="true" className={statusLoading ? "spin" : undefined} />
            </Button>
          )}
          {windowActions}
        </div>
      </header>
      {error && (
        <div className="open-error">
          <p role="alert">{t(error)}</p>
          {onDismissError && (
            <Button variant="quiet" className="dismiss-error" aria-label={t("关闭错误提示")} onClick={onDismissError}>
              <X size={16} aria-hidden="true" />
            </Button>
          )}
        </div>
      )}
      {snapshot && rebaseActive && (
        <RebaseBanner
          snapshot={snapshot}
          busy={busy}
          refreshing={statusLoading}
          onRefresh={() => void refreshWorktree()}
          onSelectFile={(id, trigger) => {
            const file = snapshot.files.find((entry) => entry.id === id);
            if (file) openWorktreeDiff(file, "conflicts", trigger);
          }}
          onContinue={() => void finishRebase("continue")}
          onAbort={() => void finishRebase("abort")}
        />
      )}
      {diffWindow.error && (
        <div className="workbench-notice" data-kind="error" role="alert">{t(diffWindow.error)}</div>
      )}
      {notice && (
        <div
          className="workbench-notice"
          data-kind={notice.kind}
          role={notice.kind === "error" ? "alert" : "status"}
        >
          {t(notice.message)}
        </div>
      )}
      <div className="workbench-body">
        <nav className="workbench-rail" aria-label={t("工作台工具")}>
          <Button
            variant="quiet"
            className="workbench-tool"
            ref={branchTool}
            aria-label={t("分支")}
            aria-pressed={sidebarView === "refs" && !sidebarCollapsed}
            aria-controls="sidebar-panel"
            title={t("分支和标签")}
            onClick={() => toggleSidebar("refs")}
          >
            <GitBranch size={17} aria-hidden="true" />
          </Button>
          <Button
            variant="quiet"
            className="workbench-tool"
            aria-label={t("变更")}
            aria-pressed={sidebarView === "changes" && !sidebarCollapsed}
            aria-controls="sidebar-panel"
            title={t(snapshot?.rebase.kind === "conflicted" ? "工作树变更（有冲突）" : "工作树变更")}
            onClick={() => toggleSidebar("changes")}
          >
            {snapshot?.rebase.kind === "conflicted"
              ? <TriangleAlert className="workbench-tool-warning" size={17} aria-hidden="true" />
              : <Files size={17} aria-hidden="true" />}
          </Button>
        </nav>
        <Tabs.Root
          className="workbench-frame"
          value={showDiff ? "diff" : "history"}
          onValueChange={(value) => setActiveTab(value === "diff" ? "diff" : "history")}
        >
          <div className="workspace-tab-bar">
            <Tabs.List className="workspace-tabs" aria-label={t("工作区标签页")}>
              <Tabs.Trigger className="workspace-tab" value="history" title={logTitle}>
                <GitBranch size={15} aria-hidden="true" />
                <span>{logTitle}</span>
              </Tabs.Trigger>
              {hasDiffTab && (
                <DiffTabContextMenu onMove={() => moveDiff("window")}>
                  <Tabs.Trigger
                    className="workspace-tab workspace-tab--diff"
                    ref={diffTab}
                    value="diff"
                    title={currentDiff.path}
                    onKeyDown={(event) => {
                      if (event.key === "Delete") {
                        event.preventDefault();
                        closeDiff();
                      }
                    }}
                  >
                    <FileDiff size={14} aria-hidden="true" />
                    <span>{currentDiff.path.slice(currentDiff.path.lastIndexOf("/") + 1)}</span>
                  </Tabs.Trigger>
                </DiffTabContextMenu>
              )}
            </Tabs.List>
            {hasDiffTab && (
              <Button variant="quiet" className="workspace-tab-close" aria-label={t("关闭 diff 标签页")}
                title={t("关闭 diff 标签页")} data-active={showDiff} onClick={closeDiff}>
                <X size={14} aria-hidden="true" />
              </Button>
            )}
          </div>
          <Group className="workbench-grid" orientation="horizontal">
            <Panel
              id="sidebar-panel"
              panelRef={sidebarPanel}
              className="workbench-panel"
              style={{ overflow: "hidden" }}
              groupResizeBehavior="preserve-pixel-size"
              defaultSize={238}
              minSize={172}
              maxSize={384}
              collapsible
              onResize={({ asPercentage }) => setSidebarCollapsed(asPercentage === 0)}
            >
              <div className="side-pane" inert={sidebarCollapsed}>
                {sidebarView === "refs" ? (
                  <ReferencesPane
                    state={references}
                    head={head}
                    scope={scope}
                    onSelectScope={selectScope}
                    onRetry={() => setReferenceRevision((current) => current + 1)}
                    onHide={() => {
                      sidebarPanel.current?.collapse();
                      branchTool.current?.focus({ preventScroll: true });
                    }}
                  />
                ) : (
                  <ChangesPane
                    files={snapshot?.files ?? null}
                    refreshing={statusLoading}
                    statusError={worktree.statusError}
                    selection={selectedFile}
                    onSelectFile={setSelectedFile}
                    onOpenFile={openWorktreeDiff}
                  />
                )}
              </div>
            </Panel>
            <Separator className="workbench-separator" aria-label={t("调整左侧栏宽度")} />
            <Panel id="log-content-panel" className="workbench-panel" style={{ overflow: "hidden" }} minSize={454}>
              <Group className="log-content-split" orientation="horizontal">
                <Panel id="workspace-panel" className="workbench-panel" style={{ overflow: "hidden" }} minSize={270}>
                  <div className="workspace">
                    <div className="workspace-pages">
                      <Tabs.Content className="workspace-page" value="history" tabIndex={-1} forceMount inert={showDiff}>
                        <CommitGraph
                          references={references}
                          history={history}
                          scope={scope}
                          filters={filters}
                          searchField={historySearch}
                          visible={!showDiff}
                          selection={selectedCommit}
                          scroller={historyList}
                          onSelectScope={selectScope}
                          onChangeFilters={selectFilters}
                          onSelectCommit={setCommitSelection}
                          recordFirstPaint={scope === null && filters === null && historyRevision === 0 ? recordFirstPaint : null}
                        />
                      </Tabs.Content>
                      {hasDiffTab && diffDisplay !== null && (
                        <Tabs.Content className="workspace-page" value="diff" tabIndex={-1} forceMount inert={!showDiff}>
                          <DiffPane
                            key={currentDiff.kind === "commit"
                              ? currentDiff.historyId + ":" + currentDiff.oid + ":" + currentDiff.fileId
                              : currentDiff.group + ":" + currentDiff.fileId}
                            display={diffDisplay}
                            placement="tab"
                            onLayoutChange={setDiffLayout}
                            onComparisonChange={setDiffComparisonGroup}
                            onStage={stageDiff}
                            onMove={() => moveDiff("window")}
                          />
                        </Tabs.Content>
                      )}
                    </div>
                  </div>
                </Panel>
                <Separator className="workbench-separator" aria-label={t("调整提交详情侧栏宽度")} />
                <Panel
                  id="inspector-panel"
                  panelRef={inspectorPanel}
                  className="workbench-panel"
                  style={{ overflow: "hidden" }}
                  defaultSize="29.5%"
                  minSize={182}
                  collapsible
                  onResize={({ asPercentage }) => setInspectorCollapsed(asPercentage === 0)}
                >
                  <div className="side-pane" inert={inspectorCollapsed}>
                    <CommitInspector worktreeId={worktreeId} selection={selectedCommit} onOpenFile={openCommitDiff} />
                  </div>
                </Panel>
              </Group>
            </Panel>
          </Group>
        </Tabs.Root>
        <nav className="workbench-rail" aria-label={t("日志工具")}>
          <Button
            variant="quiet"
            className="workbench-tool"
            aria-label={t("查找提交")}
            title={t("查找提交")}
            onClick={focusHistorySearch}
          >
            <Search size={17} aria-hidden="true" />
          </Button>
          <Button
            variant="quiet"
            className="workbench-tool"
            aria-label={t("提交详情侧栏")}
            aria-controls="inspector-panel"
            aria-pressed={!inspectorCollapsed}
            title={t(inspectorCollapsed ? "显示提交详情侧栏" : "收起提交详情侧栏")}
            onClick={() => {
              const panel = inspectorPanel.current;
              if (panel?.isCollapsed()) panel.expand();
              else panel?.collapse();
            }}
          >
            <PanelRight size={16} aria-hidden="true" />
          </Button>
        </nav>
      </div>
      <footer className="workbench-status">
        <span className="worktree-path" title={rootPath}>{rootPath}</span>
        {commitCount !== null && (
          <span className="workbench-history-count">
            {t(commitCount === 1 ? "1 条提交" : "{count} 条提交", { count: commitCount })}
          </span>
        )}
        <span className="git-version" title={gitVersion}>{gitVersion}</span>
      </footer>
    </main>
  );
}
