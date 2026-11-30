import { describe, expect, it } from "vitest";
import type { HistoryRow } from "@/shared/api/git";
import { HISTORY_ROW_HEIGHT, locateCommit, shouldAppend, visibleRows } from "@/features/workbench/history/model/history";

describe("history viewport", () => {
  it("adds only the available overscan rows at the top and bottom", () => {
    const height = 10 * HISTORY_ROW_HEIGHT;
    expect(visibleRows({ count: 200, height, scrollTop: 0 }))
      .toEqual({ start: 0, end: 30, visibleEnd: 10 });
    expect(visibleRows({ count: 200, height, scrollTop: 190 * HISTORY_ROW_HEIGHT }))
      .toEqual({ start: 170, end: 200, visibleEnd: 200 });
  });

  it("mounts at most forty extra rows around a partly visible row", () => {
    const range = visibleRows({
      count: 200,
      height: 10 * HISTORY_ROW_HEIGHT,
      scrollTop: 80 * HISTORY_ROW_HEIGHT + 1,
    });
    const visibleCount = range.visibleEnd - 80;
    expect(range.end - range.start).toBe(visibleCount + 40);
  });

  it("clamps elastic scrolling to the top of the list", () => {
    expect(visibleRows({ count: 200, height: 10 * HISTORY_ROW_HEIGHT, scrollTop: -30 }))
      .toEqual({ start: 0, end: 30, visibleEnd: 10 });
  });

  it("does not count a partial row when the viewport has no height", () => {
    expect(visibleRows({ count: 200, height: 0, scrollTop: 2 * HISTORY_ROW_HEIGHT + 1 }))
      .toEqual({ start: 0, end: 22, visibleEnd: 2 });
  });

  it("keeps an empty list empty", () => {
    expect(visibleRows({ count: 0, height: 640, scrollTop: 0 }))
      .toEqual({ start: 0, end: 0, visibleEnd: 0 });
  });
});

describe("history pagination", () => {
  it("prefetches near the loaded edge", () => {
    const page = { count: 200, exhausted: false, pending: false };
    expect(shouldAppend({ ...page, visibleEnd: 179 })).toBe(false);
    expect(shouldAppend({ ...page, visibleEnd: 180 })).toBe(true);
  });

  it("stops while appending or when the last batch has loaded", () => {
    const end = { count: 200, visibleEnd: 200 };
    expect(shouldAppend({ ...end, exhausted: true, pending: false })).toBe(false);
    expect(shouldAppend({ ...end, exhausted: false, pending: true })).toBe(false);
  });
});

describe("locating loaded history", () => {
  const rows: HistoryRow[] = [
    { oid: "aaa01", summary: "Merge sidebar", parentOids: [], authorName: "A", committedAt: 0, nodeColumn: 0, segments: [] },
    { oid: "bbb02", summary: "Fix search", parentOids: [], authorName: "B", committedAt: 0, nodeColumn: 1, segments: [] },
    { oid: "ccc03", summary: "Paint the sidebar", parentOids: [], authorName: "C", committedAt: 0, nodeColumn: 0, segments: [] },
  ];

  it("finds a hash prefix and cycles through matching summaries in the loaded order", () => {
    expect(locateCommit(rows, " Bbb ", null)).toBe(1);
    expect(locateCommit(rows, "SIDEbar", "aaa01")).toBe(2);
    expect(locateCommit(rows, "sidebar", "ccc03")).toBe(0);
    expect(rows.map((row) => row.oid)).toEqual(["aaa01", "bbb02", "ccc03"]);
  });

  it("leaves the selection in place for an empty query or a miss", () => {
    expect(locateCommit(rows, "   ", "aaa01")).toBe(-1);
    expect(locateCommit(rows, "unknown", "ccc03")).toBe(-1);
    expect(locateCommit([], "sidebar", null)).toBe(-1);
  });
});
