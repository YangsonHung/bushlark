import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { commandError, git, newTraceId, type HistoryFilters, type HistoryPage, type HistoryRow } from "@/shared/api/git";

export const HISTORY_ROW_HEIGHT = 26;
const OVERSCAN_ROWS = 20;

export function visibleRows({ count, scrollTop, height }: {
  count: number;
  scrollTop: number;
  height: number;
}) {
  const top = Math.max(0, scrollTop);
  const first = Math.min(count, Math.floor(top / HISTORY_ROW_HEIGHT));
  const visibleEnd = height > 0
    ? Math.min(count, Math.ceil((top + height) / HISTORY_ROW_HEIGHT))
    : first;
  return {
    start: Math.max(0, first - OVERSCAN_ROWS),
    end: Math.min(count, visibleEnd + OVERSCAN_ROWS),
    visibleEnd,
  };
}

export function shouldAppend({ count, visibleEnd, exhausted, pending }: {
  count: number;
  visibleEnd: number;
  exhausted: boolean;
  pending: boolean;
}) {
  return !exhausted && !pending && count - visibleEnd <= OVERSCAN_ROWS;
}

export function locateCommit(rows: HistoryRow[], query: string, selectedOid: string | null) {
  const term = query.trim().toLowerCase();
  if (!term) return -1;
  const selected = rows.findIndex((row) => row.oid === selectedOid);
  for (let step = 1; step <= rows.length; step++) {
    const index = (selected + step) % rows.length;
    const row = rows[index];
    if (row.oid.toLowerCase().startsWith(term) || row.summary.toLowerCase().includes(term)) return index;
  }
  return -1;
}

type AppendState =
  | { kind: "idle" | "loading" }
  | { kind: "error"; message: string };

export type HistoryState =
  | { kind: "loading" | "empty" }
  | { kind: "error"; message: string }
  | {
      kind: "ready";
      page: HistoryPage;
      generation: number;
      firstBatchAt: number;
      append: AppendState;
    };

export function useHistory({ worktreeId, headOid, refId, filters, traceId, refreshRevision, onHeadChange }: {
  worktreeId: string;
  headOid: string | null;
  refId: string | null;
  filters: HistoryFilters | null;
  traceId: string;
  refreshRevision: number;
  onHeadChange: () => void;
}) {
  const expectedHead = refId === null ? headOid : null;
  const query = useMemo(
    () => ({ worktreeId, refId, filters, expectedHead, refreshRevision }),
    [worktreeId, refId, filters, expectedHead, refreshRevision],
  );
  const [result, setResult] = useState<{ query: typeof query; state: HistoryState } | null>(null);
  const empty = query.refId === null && query.expectedHead === null;
  const state: HistoryState = result?.query === query ? result.state : { kind: empty ? "empty" : "loading" };
  const revision = useRef(0);
  const appendPending = useRef<number | null>(null);
  const queue = useRef<Promise<void>>(Promise.resolve());

  const loadFirst = useCallback(() => {
    if (empty) return;
    const requestRevision = ++revision.current;
    setResult({ query, state: { kind: "loading" } });

    // First-page requests replace the backend's active history session.
    queue.current = queue.current.then(async () => {
      if (revision.current !== requestRevision) return;
      try {
        const page = await git.readHistoryPage({
          worktreeId: query.worktreeId,
          traceId: query.refreshRevision === 0 ? traceId : newTraceId(),
          ...(query.refId === null ? {} : { refId: query.refId }),
          ...(query.filters === null ? {} : { filters: query.filters }),
        });
        const firstBatchAt = performance.now();
        if (revision.current !== requestRevision) return;
        if (page.worktreeId !== query.worktreeId) {
          setResult({ query, state: { kind: "error", message: "提交记录已失效，请刷新工作树。" } });
        } else if (query.expectedHead !== null && page.headOid !== query.expectedHead) {
          setResult({ query, state: { kind: "error", message: "HEAD 已变化，正在刷新工作树。" } });
          onHeadChange();
        } else {
          setResult({ query, state: { kind: "ready", page, generation: requestRevision, firstBatchAt, append: { kind: "idle" } } });
        }
      } catch (error) {
        if (revision.current === requestRevision) {
          setResult({ query, state: { kind: "error", message: commandError(error, "无法读取提交记录。").message } });
        }
      }
    });
  }, [query, empty, traceId, onHeadChange]);

  useEffect(() => {
    loadFirst();
    return () => { ++revision.current; };
  }, [loadFirst]);

  function loadNext() {
    const requestRevision = revision.current;
    if (state.kind !== "ready" || state.generation !== requestRevision ||
      state.page.exhausted || appendPending.current === requestRevision) return;
    appendPending.current = requestRevision;
    setResult({ query, state: { ...state, append: { kind: "loading" } } });
    const { historyId, headOid, rows } = state.page;

    queue.current = queue.current.then(async () => {
      try {
        if (revision.current !== requestRevision) return;
        const next = await git.readHistoryPage({ worktreeId, historyId, traceId: newTraceId() });
        if (revision.current !== requestRevision) return;
        if (next.worktreeId !== worktreeId || next.historyId !== historyId || next.headOid !== headOid) {
          loadFirst();
        } else {
          setResult({
            query,
            state: {
              ...state,
              page: { ...next, rows: [...rows, ...next.rows] },
              append: { kind: "idle" },
            },
          });
        }
      } catch (error) {
        if (revision.current !== requestRevision) return;
        const failure = commandError(error, "无法读取下一批提交。");
        if (failure.code === "stale_history") {
          loadFirst();
        } else {
          setResult({ query, state: { ...state, append: { kind: "error", message: failure.message } } });
        }
      } finally {
        if (appendPending.current === requestRevision) appendPending.current = null;
      }
    });
  }

  return { state, loadFirst, loadNext };
}
