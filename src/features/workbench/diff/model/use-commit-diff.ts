import { useEffect, useState } from "react";
import type { CommitDiffView, DiffSource } from "@/features/workbench/diff/model/types";
import { commandError, git, newTraceId } from "@/shared/api/git";

type CommitDiffIdentity = Pick<Extract<DiffSource, { kind: "commit" }>, "worktreeId" | "historyId" | "oid" | "fileId">;
const loading: CommitDiffView = { kind: "loading" };

export function useCommitDiff(source: DiffSource | null): CommitDiffView {
  const commit = source?.kind === "commit" ? source : null;
  const { worktreeId, historyId, oid, fileId } = commit ?? {};
  const [result, setResult] = useState<(CommitDiffIdentity & { view: CommitDiffView }) | null>(null);

  useEffect(() => {
    if (worktreeId === undefined || historyId === undefined || oid === undefined || fileId === undefined) return;
    const request = { worktreeId, historyId, oid, fileId };
    let active = true;
    void git.readCommitDiff({ ...request, traceId: newTraceId() }).then((value) => {
      if (!active) return;
      const view: CommitDiffView = value.worktreeId === worktreeId && value.historyId === historyId &&
        value.oid === oid && value.fileId === fileId
        ? { kind: "ready", value }
        : { kind: "error", message: "文件选择已失效，请重新选择。" };
      setResult({ ...request, view });
    }).catch((failure: unknown) => {
      if (active) setResult({ ...request, view: { kind: "error", message: commandError(failure, "无法读取历史 diff。").message } });
    });
    return () => { active = false; };
  }, [worktreeId, historyId, oid, fileId]);

  return result?.worktreeId === worktreeId && result?.historyId === historyId &&
    result?.oid === oid && result?.fileId === fileId
    ? result?.view ?? loading
    : loading;
}
