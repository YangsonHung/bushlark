import { describe, expect, it } from "vitest";
import type { ChangedFile } from "@/shared/api/git";
import { groupChanges } from "@/entities/worktree/model/worktree-files";

describe("worktree change groups", () => {
  it("shows both sides of a mixed file and keeps untracked and conflicted files in their own groups", () => {
    const files: ChangedFile[] = [
      { id: "mixed", path: "mixed.txt", indexStatus: "M", worktreeStatus: "M", unmerged: false },
      { id: "new", path: "new.txt", indexStatus: "?", worktreeStatus: "?", unmerged: false },
      { id: "conflict", path: "conflict.txt", indexStatus: "U", worktreeStatus: "U", unmerged: true },
      { id: "staged", path: "staged.txt", indexStatus: "A", worktreeStatus: ".", unmerged: false },
    ];
    const groups = groupChanges(files);

    expect(groups.unstaged.map((file) => file.id)).toEqual(["mixed", "new"]);
    expect(groups.staged.map((file) => file.id)).toEqual(["mixed", "staged"]);
    expect(groups.conflicts.map((file) => file.id)).toEqual(["conflict"]);
  });
});
