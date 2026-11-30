import type { WorktreeSummary } from "@/shared/api/git";

export interface RecentWorktree {
  rootPath: string;
  headLabel: string;
}

const preferenceKey = "bushlark.recentWorktrees";

function isRecentWorktree(value: unknown): value is RecentWorktree {
  return typeof value === "object" && value !== null &&
    "rootPath" in value && typeof value.rootPath === "string" && value.rootPath.length > 0 &&
    "headLabel" in value && typeof value.headLabel === "string" && value.headLabel.length > 0;
}

export function readRecentWorktrees(): RecentWorktree[] {
  try {
    const saved = localStorage.getItem(preferenceKey);
    if (saved === null) return [];
    const recent: unknown = JSON.parse(saved);
    return Array.isArray(recent) ? recent.filter(isRecentWorktree) : [];
  } catch {
    return [];
  }
}

export function rememberWorktree(recent: readonly RecentWorktree[], summary: WorktreeSummary): RecentWorktree[] {
  const { rootPath, head } = summary;
  const headLabel = head.kind === "detached" ? "HEAD " + head.oid.slice(0, 8) : head.branch;
  return [{ rootPath, headLabel }, ...recent.filter((entry) => entry.rootPath !== rootPath)];
}

export function saveRecentWorktrees(recent: readonly RecentWorktree[]): void {
  try {
    localStorage.setItem(preferenceKey, JSON.stringify(recent));
  } catch (error) {
    console.warn("无法保存最近仓库。", error);
  }
}
