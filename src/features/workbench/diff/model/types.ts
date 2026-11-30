import type { CommitSelection } from "@/entities/commit";
import type { ChangeGroup, DiffView } from "@/entities/worktree";
import type { CommitDiff, FileDiff } from "@/shared/api/git";

export type DiffSource =
  | { kind: "worktree"; worktreeId: string; fileId: string; path: string; group: ChangeGroup }
  | ({ kind: "commit"; worktreeId: string; fileId: string; path: string } & CommitSelection);

export type DiffLayout = "split" | "unified";

export interface DiffAnchor {
  beforeLine: number;
  afterLine: number;
  side: "before" | "after";
}

export type DiffComparisonGroup = "staged" | "unstaged";

export type CommitDiffView =
  | { kind: "loading" }
  | { kind: "error"; message: string }
  | { kind: "ready"; value: CommitDiff };

export type DiffContent =
  | { kind: "commit"; source: Extract<DiffSource, { kind: "commit" }>; view: CommitDiffView }
  | { kind: "worktree"; source: Extract<DiffSource, { kind: "worktree" }>; view: DiffView };

export interface DiffDisplay {
  content: DiffContent;
  layout: DiffLayout;
  comparisonGroup: DiffComparisonGroup;
  busy: boolean;
}

export function worktreeComparison(diff: FileDiff, selected: DiffComparisonGroup) {
  const hasStaged = diff.stagedText.length > 0 || diff.stagedDocuments !== null;
  const hasUnstaged = diff.unstagedText.length > 0 || diff.unstagedDocuments !== null;
  const showStaged = hasStaged && (selected === "staged" || !hasUnstaged);
  return { hasStaged, hasUnstaged, showStaged };
}
