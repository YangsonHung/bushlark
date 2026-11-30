import { invoke } from "@tauri-apps/api/core";
import type { DiffComparisonGroup, DiffDisplay, DiffLayout } from "@/features/workbench/diff/model/types";
import type { WindowAppearance } from "@/shared/lib/window-appearance";

export const diffWindowEvent = {
  ready: "bushlark-diff-window-ready",
  state: "bushlark-diff-window-state",
  action: "bushlark-diff-window-action",
  closed: "bushlark-diff-window-closed",
};

export type DiffAction =
  | { kind: "close" | "move-to-tab" }
  | { kind: "layout"; layout: DiffLayout }
  | { kind: "comparison"; group: DiffComparisonGroup }
  | { kind: "stage"; diffId: string; hunkIndex: number };

export interface DiffWindowSnapshot {
  presentationId: string;
  display: DiffDisplay;
  appearance: WindowAppearance;
  notice: { kind: "success" | "warning" | "error"; message: string } | null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function parseDiffAction(payload: unknown, presentationId: string): DiffAction | null {
  if (!isRecord(payload) || payload.presentationId !== presentationId || !isRecord(payload.action)) return null;
  const action = payload.action;
  switch (action.kind) {
    case "close":
    case "move-to-tab":
      return { kind: action.kind };
    case "layout":
      return action.layout === "split" || action.layout === "unified" ? { kind: action.kind, layout: action.layout } : null;
    case "comparison":
      return action.group === "staged" || action.group === "unstaged" ? { kind: action.kind, group: action.group } : null;
    case "stage":
      return typeof action.diffId === "string" && typeof action.hunkIndex === "number" &&
        Number.isSafeInteger(action.hunkIndex) && action.hunkIndex >= 0
        ? { kind: action.kind, diffId: action.diffId, hunkIndex: action.hunkIndex }
        : null;
    default:
      return null;
  }
}

// The native window outlives an individual Workbench when switching worktrees.
let windowQueue = Promise.resolve();

export function setDiffWindow(presentationId: string | null, isCurrent = () => true) {
  const transition = windowQueue.then(async () => {
    if (isCurrent()) await invoke<void>("set_diff_window", { presentationId });
  });
  windowQueue = transition.catch(() => {});
  return transition;
}
