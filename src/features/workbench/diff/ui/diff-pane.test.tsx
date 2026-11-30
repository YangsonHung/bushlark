import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { DiffPane } from "@/features/workbench/diff/ui/diff-pane";

it("shows the Git hunk when the editor would normalize away line-ending changes", () => {
  const patch = "@@ -1 +1 @@\n-line\r\n+line\n";
  const markup = renderToStaticMarkup(
    <DiffPane
      display={{
        content: {
          kind: "worktree",
          source: { kind: "worktree", worktreeId: "repo", fileId: "file", path: "example.txt", group: "unstaged" },
          view: {
            kind: "ready",
            value: {
              worktreeId: "repo",
              fileId: "file",
              stagedText: "",
              unstagedText: patch,
              stagedDocuments: null,
              unstagedDocuments: { before: "line\r\n", after: "line\n" },
              selection: { diffId: "diff", hunks: [{ index: 0, text: patch }] },
            },
          },
        },
        layout: "split",
        comparisonGroup: "unstaged",
        busy: false,
      }}
      placement="tab"
      onMove={vi.fn()}
      onLayoutChange={vi.fn()}
      onComparisonChange={vi.fn()}
      onStage={vi.fn()}
    />,
  );
  expect(markup).toContain('class="patch-text"');
  expect(markup).toContain('data-kind="removed"');
  expect(markup).toContain('data-kind="added"');
  expect(markup).toContain("Stage hunk 1");
});
