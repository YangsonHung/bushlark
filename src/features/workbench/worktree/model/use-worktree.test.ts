import { describe, expect, it } from "vitest";
import { rebaseActions } from "@/features/workbench/worktree/model/use-worktree";

describe("rebase recovery controls", () => {
  it("hides rebase controls for an idle worktree", () => {
    expect(rebaseActions({ kind: "idle" })).toEqual({
      refresh: false, continue: false, abort: false,
    });
  });

  it("allows refresh and abort while conflicts remain", () => {
    expect(rebaseActions({ kind: "conflicted", fileIds: ["one"] })).toEqual({
      refresh: true, continue: false, abort: true,
    });
  });

  it("allows continue once Git reports the conflict can be continued", () => {
    expect(rebaseActions({ kind: "can_continue" })).toEqual({
      refresh: true, continue: true, abort: true,
    });
  });
});
