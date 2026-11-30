import { invoke } from "@tauri-apps/api/core";

export type HeadState =
  | { kind: "attached"; branch: string; oid: string }
  | { kind: "detached"; oid: string }
  | { kind: "unborn"; branch: string };

export interface WorktreeSummary {
  worktreeId: string;
  rootPath: string;
  gitVersion: string;
  head: HeadState;
}

export interface ChangedFile {
  id: string;
  path: string;
  indexStatus: string;
  worktreeStatus: string;
  unmerged: boolean;
}

export type RebaseState =
  | { kind: "idle" }
  | { kind: "conflicted"; fileIds: string[] }
  | { kind: "can_continue" };

export interface WorktreeSnapshot {
  worktreeId: string;
  head: HeadState;
  files: ChangedFile[];
  rebase: RebaseState;
}

export type GraphEdge = "top" | "center" | "bottom";

interface GraphSegment {
  fromColumn: number;
  fromEdge: GraphEdge;
  toColumn: number;
  toEdge: GraphEdge;
}

export interface HistoryRow {
  oid: string;
  parentOids: string[];
  summary: string;
  authorName: string;
  committedAt: number;
  nodeColumn: number;
  segments: GraphSegment[];
}

export interface HistoryPage {
  worktreeId: string;
  historyId: string;
  headOid: string;
  rows: HistoryRow[];
  exhausted: boolean;
}

export interface HistoryRef {
  id: string;
  name: string;
  oid: string;
  kind: "local" | "remote" | "tag";
}

export interface HistoryFilters {
  author?: string;
  since?: number;
  until?: number;
  path?: string;
}

interface HistoryRefs {
  worktreeId: string;
  refs: HistoryRef[];
}

export interface CommitFile {
  fileId: string;
  path: string;
  status: string;
  oldPath?: string;
}

interface CommitRequest extends WorktreeRequest {
  historyId: string;
  oid: string;
}

type CommitIdentity = Pick<CommitRequest, "worktreeId" | "historyId" | "oid">;

export interface CommitDetails extends CommitIdentity {
  parentOids: string[];
  baseOid: string | null;
  authorName: string;
  committedAt: number;
  message: string;
  files: CommitFile[];
}

export interface DiffDocuments {
  before: string;
  after: string;
}

export interface CommitDiff extends CommitIdentity {
  fileId: string;
  text: string;
  documents: DiffDocuments | null;
}

export interface Hunk {
  index: number;
  text: string;
}

export interface FileDiff {
  worktreeId: string;
  fileId: string;
  stagedText: string;
  unstagedText: string;
  stagedDocuments: DiffDocuments | null;
  unstagedDocuments: DiffDocuments | null;
  selection: { diffId: string; hunks: Hunk[] } | null;
}

export type StageHunkResult = {
  snapshot: WorktreeSnapshot;
  diff: FileDiff | null;
} & (
  | { outcome: "staged" | "stale_diff" }
  | { outcome: "failed"; error: CommandError }
);

export type RebaseAction = "continue" | "abort";

export type RebaseActionResult = { snapshot: WorktreeSnapshot } & (
  | { outcome: "completed" | "conflicted" }
  | { outcome: "failed"; error: CommandError }
);

export interface CommandError {
  code: string;
  message: string;
  gitExitCode?: number | null;
}

interface WorktreeRequest {
  worktreeId: string;
  traceId: string;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isString(value: unknown): value is string {
  return typeof value === "string";
}

function isIndex(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

function isCommitTimestamp(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && Math.abs(value) <= 8_640_000_000_000;
}

function isArrayOf<T>(
  value: unknown,
  check: (entry: unknown) => entry is T,
): value is T[] {
  return Array.isArray(value) && value.every(check);
}

function isHeadState(value: unknown): value is HeadState {
  if (!isObject(value)) return false;
  switch (value.kind) {
    case "attached":
      return isString(value.branch) && isString(value.oid);
    case "detached":
      return isString(value.oid);
    case "unborn":
      return isString(value.branch);
    default:
      return false;
  }
}

function isWorktreeSummary(value: unknown): value is WorktreeSummary {
  return (
    isObject(value) &&
    isString(value.worktreeId) &&
    isString(value.rootPath) &&
    isString(value.gitVersion) &&
    isHeadState(value.head)
  );
}

function isChangedFile(value: unknown): value is ChangedFile {
  return (
    isObject(value) &&
    isString(value.id) &&
    isString(value.path) &&
    isString(value.indexStatus) &&
    isString(value.worktreeStatus) &&
    typeof value.unmerged === "boolean"
  );
}

function isRebaseState(value: unknown): value is RebaseState {
  return (
    isObject(value) &&
    (value.kind === "idle" ||
      value.kind === "can_continue" ||
      (value.kind === "conflicted" && isArrayOf(value.fileIds, isString)))
  );
}

function isWorktreeSnapshot(value: unknown): value is WorktreeSnapshot {
  return (
    isObject(value) &&
    isString(value.worktreeId) &&
    isHeadState(value.head) &&
    isArrayOf(value.files, isChangedFile) &&
    isRebaseState(value.rebase)
  );
}

function isGraphEdge(value: unknown): value is GraphEdge {
  return value === "top" || value === "center" || value === "bottom";
}

function isGraphSegment(value: unknown): value is GraphSegment {
  return (
    isObject(value) &&
    isIndex(value.fromColumn) &&
    isGraphEdge(value.fromEdge) &&
    isIndex(value.toColumn) &&
    isGraphEdge(value.toEdge)
  );
}

function isHistoryRow(value: unknown): value is HistoryRow {
  return (
    isObject(value) &&
    isString(value.oid) &&
    isArrayOf(value.parentOids, isString) &&
    isString(value.summary) &&
    isString(value.authorName) &&
    isCommitTimestamp(value.committedAt) &&
    isIndex(value.nodeColumn) &&
    isArrayOf(value.segments, isGraphSegment)
  );
}

function isHistoryPage(value: unknown): value is HistoryPage {
  return (
    isObject(value) &&
    isString(value.worktreeId) &&
    isString(value.historyId) &&
    isString(value.headOid) &&
    isArrayOf(value.rows, isHistoryRow) &&
    typeof value.exhausted === "boolean"
  );
}

function isHistoryRef(value: unknown): value is HistoryRef {
  return isObject(value) &&
    isString(value.id) && isString(value.name) && isString(value.oid) &&
    (value.kind === "local" || value.kind === "remote" || value.kind === "tag");
}

function isHistoryRefs(value: unknown): value is HistoryRefs {
  return isObject(value) && isString(value.worktreeId) && isArrayOf(value.refs, isHistoryRef);
}

function isCommitFile(value: unknown): value is CommitFile {
  return (
    isObject(value) &&
    isString(value.fileId) &&
    isString(value.path) &&
    isString(value.status) &&
    (value.oldPath === undefined || isString(value.oldPath))
  );
}

function isCommitIdentity(value: Record<string, unknown>): value is Record<string, unknown> & CommitIdentity {
  return isString(value.worktreeId) && isString(value.historyId) && isString(value.oid);
}

function isCommitDetails(value: unknown): value is CommitDetails {
  return (
    isObject(value) &&
    isCommitIdentity(value) &&
    isArrayOf(value.parentOids, isString) &&
    (value.baseOid === null || isString(value.baseOid)) &&
    isString(value.authorName) &&
    isCommitTimestamp(value.committedAt) &&
    isString(value.message) &&
    isArrayOf(value.files, isCommitFile)
  );
}

function isDiffDocuments(value: unknown): value is DiffDocuments {
  return isObject(value) && isString(value.before) && isString(value.after);
}

function isCommitDiff(value: unknown): value is CommitDiff {
  return (
    isObject(value) &&
    isCommitIdentity(value) &&
    isString(value.fileId) &&
    isString(value.text) &&
    (value.documents === null || isDiffDocuments(value.documents))
  );
}

function isHunk(value: unknown): value is Hunk {
  return isObject(value) && isIndex(value.index) && isString(value.text);
}

function isFileDiff(value: unknown): value is FileDiff {
  return (
    isObject(value) &&
    isString(value.worktreeId) &&
    isString(value.fileId) &&
    isString(value.stagedText) &&
    isString(value.unstagedText) &&
    (value.stagedDocuments === null || isDiffDocuments(value.stagedDocuments)) &&
    (value.unstagedDocuments === null || isDiffDocuments(value.unstagedDocuments)) &&
    (value.selection === null ||
      (isObject(value.selection) &&
        isString(value.selection.diffId) &&
        isArrayOf(value.selection.hunks, isHunk)))
  );
}

function isCommandError(value: unknown): value is CommandError {
  return (
    isObject(value) &&
    isString(value.code) &&
    isString(value.message) &&
    (value.gitExitCode === undefined ||
      value.gitExitCode === null ||
      (typeof value.gitExitCode === "number" && Number.isInteger(value.gitExitCode)))
  );
}

function isStageHunkResult(value: unknown): value is StageHunkResult {
  return (
    isObject(value) &&
    isWorktreeSnapshot(value.snapshot) &&
    (value.diff === null || isFileDiff(value.diff)) &&
    (value.outcome === "staged" ||
      value.outcome === "stale_diff" ||
      (value.outcome === "failed" && isCommandError(value.error)))
  );
}

function isRebaseActionResult(value: unknown): value is RebaseActionResult {
  return (
    isObject(value) &&
    isWorktreeSnapshot(value.snapshot) &&
    (value.outcome === "completed" ||
      value.outcome === "conflicted" ||
      (value.outcome === "failed" && isCommandError(value.error)))
  );
}

async function call<T>(
  command: string,
  request: object,
  check: (response: unknown) => response is T,
): Promise<T> {
  const response = await invoke<unknown>(command, { request });
  if (check(response)) return response;
  throw {
    code: "invalid_response",
    message: "Git 返回的数据格式不正确。",
  } satisfies CommandError;
}

export function commandError(error: unknown, fallback: string): CommandError {
  if (isCommandError(error)) return error;
  if (typeof error === "string" && error.length > 0) {
    return { code: "command_failed", message: error };
  }
  return { code: "command_failed", message: fallback };
}

export function newTraceId(): string {
  const random = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(random, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export const git = {
  openWorktree: (request: { path: string; traceId: string }) =>
    call("open_worktree", request, isWorktreeSummary),
  initWorktree: (request: { path: string; traceId: string }) =>
    call("init_worktree", request, isWorktreeSummary),
  cloneWorktree: (request: { path: string; url: string; traceId: string }) =>
    call("clone_worktree", request, isWorktreeSummary),
  closeWorktree: (request: WorktreeRequest) => invoke<void>("close_worktree", { request }),
  readHistoryPage: (request: WorktreeRequest & (
    { historyId?: never; refId?: string; filters?: HistoryFilters } |
    { historyId: string; refId?: never; filters?: never }
  )) => call("read_history_page", request, isHistoryPage),
  readHistoryRefs: (request: WorktreeRequest) =>
    call("read_history_refs", request, isHistoryRefs),
  readCommitDetails: (request: CommitRequest) =>
    call("read_commit_details", request, isCommitDetails),
  readCommitDiff: (request: CommitRequest & { fileId: string }) =>
    call("read_commit_diff", request, isCommitDiff),
  readStatus: (request: WorktreeRequest) =>
    call("read_status", request, isWorktreeSnapshot),
  readDiff: (request: WorktreeRequest & { fileId: string }) =>
    call("read_diff", request, isFileDiff),
  stageHunk: (request: WorktreeRequest & { diffId: string; hunkIndex: number }) =>
    call("stage_hunk", request, isStageHunkResult),
  rebaseAction: (request: WorktreeRequest & { action: RebaseAction }) =>
    call("rebase_action", request, isRebaseActionResult),
  recordHistoryTiming: (
    request: WorktreeRequest & {
      historyId: string;
      firstScreenMs: number;
      batchToPaintMs: number;
    },
  ) => invoke<void>("record_history_timing", { request }),
};
