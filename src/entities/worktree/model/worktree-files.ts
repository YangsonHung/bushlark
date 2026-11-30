import type { ChangedFile } from "@/shared/api/git";

export const changeGroups = {
  conflicts: "冲突",
  unstaged: "未暂存",
  staged: "已暂存",
};

export type ChangeGroup = keyof typeof changeGroups;

export interface WorktreeFileSelection {
  fileId: string;
  group: ChangeGroup;
}

export function groupChanges(files: ChangedFile[]): Record<ChangeGroup, ChangedFile[]> {
  const groups: Record<ChangeGroup, ChangedFile[]> = { conflicts: [], unstaged: [], staged: [] };
  for (const file of files) {
    if (file.unmerged) {
      groups.conflicts.push(file);
      continue;
    }
    if (file.worktreeStatus !== "." && file.worktreeStatus !== " ") groups.unstaged.push(file);
    if (file.indexStatus !== "." && file.indexStatus !== " " && file.indexStatus !== "?") groups.staged.push(file);
  }
  return groups;
}
