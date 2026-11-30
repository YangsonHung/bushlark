import { useCallback, useEffect, useRef, useState } from "react";
import type { DiffView } from "@/entities/worktree";
import {
  commandError,
  git,
  newTraceId,
  type FileDiff,
  type RebaseAction,
  type RebaseState,
  type WorktreeSnapshot,
} from "@/shared/api/git";

type WriteAction =
  | { kind: "stage"; diffId: string; hunkIndex: number }
  | { kind: RebaseAction };

type Notice = { kind: "success" | "warning" | "error"; message: string };

export function rebaseActions(state: RebaseState) {
  return {
    refresh: state.kind !== "idle",
    continue: state.kind === "can_continue",
    abort: state.kind !== "idle",
  };
}

export function useWorktree({ worktreeId, traceId }: { worktreeId: string; traceId: string }) {
  const [snapshot, setSnapshot] = useState<WorktreeSnapshot | null>(null);
  const [statusLoading, setStatusLoading] = useState(true);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [diff, setDiff] = useState<DiffView>({ kind: "none" });
  const [write, setWrite] = useState<WriteAction["kind"] | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);

  const currentSelection = useRef<string | null>(null);
  const readRevision = useRef({ status: 0, diff: 0 });
  const diffQueue = useRef<Promise<void>>(Promise.resolve());
  const writePending = useRef(false);
  const mounted = useRef(false);

  const readDiff = useCallback((fileId: string) => {
    const revision = ++readRevision.current.diff;
    setDiff({ kind: "loading" });

    // Each read replaces the active diff snapshot, so issue one at a time.
    diffQueue.current = diffQueue.current.then(async () => {
      if (revision !== readRevision.current.diff) return;
      try {
        const result = await git.readDiff({ worktreeId, fileId, traceId: newTraceId() });
        if (
          revision === readRevision.current.diff &&
          result.worktreeId === worktreeId &&
          result.fileId === currentSelection.current
        ) {
          setDiff({ kind: "ready", value: result });
        }
      } catch (error) {
        if (revision === readRevision.current.diff) {
          setDiff({ kind: "error", message: commandError(error, "无法读取文件 diff。").message });
        }
      }
    });
  }, [worktreeId]);

  const clearDiff = useCallback(() => {
    ++readRevision.current.diff;
    currentSelection.current = null;
    setSelectedId(null);
    setDiff({ kind: "none" });
  }, []);

  const applySnapshot = useCallback((next: WorktreeSnapshot, replacement?: FileDiff | null) => {
    setSnapshot(next);
    const selected = currentSelection.current;
    if (selected === null) return;
    if (!next.files.some((file) => file.id === selected)) {
      clearDiff();
    } else if (replacement?.worktreeId === worktreeId && replacement.fileId === selected) {
      setDiff({ kind: "ready", value: replacement });
    } else {
      void readDiff(selected);
    }
  }, [clearDiff, readDiff, worktreeId]);

  const refresh = useCallback(async (requestTrace = newTraceId()) => {
    if (writePending.current) return;
    const revision = ++readRevision.current.status;
    setStatusLoading(true);
    setStatusError(null);
    try {
      const next = await git.readStatus({ worktreeId, traceId: requestTrace });
      if (revision === readRevision.current.status && next.worktreeId === worktreeId) {
        applySnapshot(next);
      }
    } catch (error) {
      if (revision === readRevision.current.status) {
        setStatusError(commandError(error, "无法读取工作树状态。").message);
      }
    } finally {
      if (revision === readRevision.current.status) setStatusLoading(false);
    }
  }, [applySnapshot, worktreeId]);

  useEffect(() => {
    mounted.current = true;
    void refresh(traceId);
    const revisions = readRevision.current;
    return () => {
      mounted.current = false;
      ++revisions.status;
      ++revisions.diff;
    };
  }, [refresh, traceId]);

  function selectFile(fileId: string) {
    if (writePending.current) return;
    if (currentSelection.current === fileId && diff.kind !== "error") return;
    currentSelection.current = fileId;
    setSelectedId(fileId);
    setNotice(null);
    void readDiff(fileId);
  }

  async function runWrite(action: WriteAction) {
    if (writePending.current) return;
    writePending.current = true;
    ++readRevision.current.status;
    ++readRevision.current.diff;
    setStatusLoading(false);
    setStatusError(null);
    setWrite(action.kind);
    setNotice(null);
    const request = { worktreeId, traceId: newTraceId() };

    try {
      const result = action.kind === "stage"
        ? await git.stageHunk({ ...request, diffId: action.diffId, hunkIndex: action.hunkIndex })
        : await git.rebaseAction({ ...request, action: action.kind });
      if (!mounted.current || result.snapshot.worktreeId !== worktreeId) return;
      applySnapshot(result.snapshot, "diff" in result ? result.diff : undefined);
      switch (result.outcome) {
        case "stale_diff":
          setNotice({ kind: "warning", message: "改动已变化，请重新选择区块" });
          break;
        case "staged":
          setNotice({ kind: "success", message: "已暂存区块" });
          break;
        case "completed": {
          const continueMessage = result.snapshot.rebase.kind === "idle" ? "rebase 已完成" : "rebase 已继续";
          setNotice({
            kind: "success",
            message: action.kind === "abort" ? "rebase 已中止" : continueMessage,
          });
          break;
        }
        case "conflicted":
          break;
        case "failed":
          setNotice({ kind: "error", message: result.error.message });
          break;
      }
    } catch (error) {
      if (!mounted.current) return;
      setNotice({ kind: "error", message: commandError(error, "Git 操作失败。").message });
      setDiff({ kind: "error", message: "刷新工作树以确认文件状态。" });
    } finally {
      if (mounted.current) {
        writePending.current = false;
        setWrite(null);
      }
    }
  }

  return {
    snapshot,
    statusLoading,
    statusError,
    refresh,
    selectFile,
    clearDiff,
    selectedId,
    diff,
    write,
    notice,
    runWrite,
  };
}
