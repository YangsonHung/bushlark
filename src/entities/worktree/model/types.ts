import type { FileDiff, WorktreeSummary } from "@/shared/api/git";

export interface OpenedWorktree {
  summary: WorktreeSummary;
  traceId: string;
  selectedAt: number;
}

export type DiffView =
  | { kind: "none" | "loading" }
  | { kind: "error"; message: string }
  | { kind: "ready"; value: FileDiff };
