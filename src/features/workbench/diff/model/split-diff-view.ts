import { Chunk } from "@codemirror/merge";
import { Compartment, RangeSet, Text, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, WidgetType, gutter, gutterLineClass, gutterWidgetClass, lineNumbers } from "@codemirror/view";
import { paintDiffDivider, type DiffChangeKind } from "@/features/workbench/diff/lib/diff-divider";

type Side = "before" | "after";

interface Lines {
  start: number;
  end: number;
}

type LinePair = Record<Side, Lines>;

interface DisplayChange extends LinePair {
  kind: DiffChangeKind;
  chunk: Chunk;
}

const CONTEXT_LINES = 3;
const MIN_FOLDED_LINES = 4;
const FOLD_HEIGHT = 16;

function chunkLines(doc: Text, from: number, to: number): Lines {
  const start = from > doc.length ? doc.lines + 1 : doc.lineAt(from).number;
  const end = from === to || doc.length === 0 ? start : doc.lineAt(Math.min(to - 1, doc.length)).number + 1;
  return { start, end };
}

function unchangedRuns(before: Text, after: Text, changes: readonly DisplayChange[]) {
  const runs: LinePair[] = [];
  let beforeStart = 1;
  let afterStart = 1;

  function add(beforeEnd: number, afterEnd: number) {
    const count = Math.min(beforeEnd - beforeStart, afterEnd - afterStart);
    if (count >= MIN_FOLDED_LINES) {
      runs.push({
        before: { start: beforeStart, end: beforeStart + count },
        after: { start: afterStart, end: afterStart + count },
      });
    }
  }

  for (const change of changes) {
    add(change.before.start - CONTEXT_LINES, change.after.start - CONTEXT_LINES);
    beforeStart = change.before.end + CONTEXT_LINES;
    afterStart = change.after.end + CONTEXT_LINES;
  }
  add(before.lines + 1, after.lines + 1);
  return runs;
}

class LineNumber extends GutterMarker {
  constructor(readonly label: string) {
    super();
  }

  eq(other: GutterMarker) {
    return other instanceof LineNumber && other.label === this.label;
  }

  toDOM(view: EditorView) {
    return view.dom.ownerDocument.createTextNode(this.label);
  }
}

const trailingLineNumbers = gutter({
  class: "cm-lineNumbers",
  side: "after",
  lineMarker: (view, line) => new LineNumber(String(view.state.doc.lineAt(line.from).number)),
  initialSpacer: (view) => new LineNumber("9".repeat(String(view.state.doc.lines).length)),
});

class GutterStyle extends GutterMarker {
  constructor(readonly elementClass: string) {
    super();
  }
}

const changeGutters = {
  added: new GutterStyle("diff-gutter-added"),
  removed: new GutterStyle("diff-gutter-removed"),
  modified: new GutterStyle("diff-gutter-modified"),
};

const foldGutter = new GutterStyle("diff-gutter-fold");

function markChanges(doc: Text, side: Side, changes: readonly DisplayChange[]) {
  const decorations: Range<Decoration>[] = [];
  const gutters: Range<GutterMarker>[] = [];
  const inline = Decoration.mark({ class: "diff-inline-modified" });

  for (const { kind, chunk, [side]: lines } of changes) {
    if (lines.start === lines.end) {
      const atEnd = lines.start > doc.lines;
      const line = doc.line(Math.min(lines.start, doc.lines));
      const boundary = Decoration.line({
        attributes: { "data-diff-boundary": kind, "data-diff-edge": atEnd ? "bottom" : "top" },
      });
      decorations.push(boundary.range(line.from));
      continue;
    }

    const row = Decoration.line({ attributes: { "data-diff-kind": kind } });
    for (let number = lines.start; number < lines.end; number++) {
      const { from } = doc.line(number);
      decorations.push(row.range(from));
      gutters.push(changeGutters[kind].range(from));
    }

    if (kind !== "modified") continue;
    const base = side === "before" ? chunk.fromA : chunk.fromB;
    for (const change of chunk.changes) {
      const from = base + (side === "before" ? change.fromA : change.fromB);
      const to = Math.min(doc.length, base + (side === "before" ? change.toA : change.toB));
      if (from < to) decorations.push(inline.range(from, to));
    }
  }

  return [
    EditorView.decorations.of(Decoration.set(decorations, true)),
    gutterLineClass.of(RangeSet.of(gutters)),
  ];
}

class FoldWidget extends WidgetType {
  constructor(
    readonly pair: LinePair,
    private readonly expand: (pair: LinePair) => void,
  ) {
    super();
  }

  eq(other: WidgetType) {
    return other instanceof FoldWidget && other.pair === this.pair;
  }

  get estimatedHeight() {
    return FOLD_HEIGHT;
  }

  toDOM(view: EditorView) {
    const button = view.dom.ownerDocument.createElement("button");
    const count = this.pair.before.end - this.pair.before.start;
    const label = view.state.phrase("Expand $ unchanged lines", count);
    button.type = "button";
    button.className = "diff-fold";
    button.setAttribute("data-diff-fold", "");
    button.setAttribute("aria-label", label);
    button.title = label;
    button.addEventListener("click", () => {
      const restoreFocus = view.dom.ownerDocument.activeElement === button;
      this.expand(this.pair);
      if (restoreFocus) view.focus();
    });
    return button;
  }
}

function lineBlock(view: EditorView, line: number) {
  const doc = view.state.doc;
  return view.lineBlockAt(doc.line(Math.min(line, doc.lines)).from);
}

function verticalSpan(view: EditorView, lines: Lines, origin: number) {
  const first = lineBlock(view, lines.start);
  const top = origin + (lines.start > view.state.doc.lines ? first.bottom : first.top);
  const bottom = lines.start === lines.end ? top : origin + lineBlock(view, lines.end - 1).bottom;
  return { top, bottom };
}

function matchingLine(line: number, changes: readonly DisplayChange[], from: Side, to: Side) {
  let offset = 0;
  for (const change of changes) {
    const source = change[from];
    const target = change[to];
    if (line < source.start) break;
    if (line < source.end) {
      const progress = (line - source.start) / (source.end - source.start);
      return target.start + progress * (target.end - target.start);
    }
    offset = target.end - source.end;
  }
  return line + offset;
}

export function createSplitDiffView(
  parent: HTMLElement,
  options: Record<Side, { doc: string; extensions: Extension }>,
) {
  const beforeDoc = Text.of(options.before.doc.split(/\r\n?|\n/));
  const afterDoc = Text.of(options.after.doc.split(/\r\n?|\n/));
  const changes = Chunk.build(beforeDoc, afterDoc, { scanLimit: 500 }).map((chunk): DisplayChange => {
    const before = chunkLines(beforeDoc, chunk.fromA, chunk.toA);
    const after = chunkLines(afterDoc, chunk.fromB, chunk.toB);
    const kind = before.start === before.end ? "added" : after.start === after.end ? "removed" : "modified";
    return { kind, chunk, before, after };
  });
  const collapsed = new Set(unchangedRuns(beforeDoc, afterDoc, changes));
  const folds = { before: new Compartment(), after: new Compartment() };

  const frame = parent.ownerDocument.createElement("div");
  frame.className = "split-diff";
  const canvas = parent.ownerDocument.createElement("canvas");
  canvas.className = "diff-divider";
  canvas.setAttribute("aria-hidden", "true");
  parent.append(frame);
  let paintFrame: number | undefined;

  function foldDecorations(doc: Text, side: Side) {
    const decorations = Array.from(collapsed, (pair) => {
      const { start, end } = pair[side];
      const fold = Decoration.replace({ block: true, widget: new FoldWidget(pair, expand) });
      return fold.range(doc.line(start).from, doc.line(end - 1).to);
    });
    return EditorView.decorations.of(Decoration.set(decorations));
  }

  function makeEditor(side: Side, doc: Text, numbers: Extension) {
    return new EditorView({
      doc,
      parent: frame,
      extensions: [
        options[side].extensions,
        numbers,
        markChanges(doc, side, changes),
        folds[side].of(foldDecorations(doc, side)),
        gutterWidgetClass.of((_view, widget) => widget instanceof FoldWidget ? foldGutter : null),
        EditorView.updateListener.of((update) => {
          if (update.geometryChanged || update.viewportChanged) refresh();
        }),
      ],
    });
  }

  const before = makeEditor("before", beforeDoc, trailingLineNumbers);
  frame.append(canvas);
  const after = makeEditor("after", afterDoc, lineNumbers());
  const views = { before, after };

  function expand(pair: LinePair) {
    if (!collapsed.delete(pair)) return;
    before.dispatch({ effects: folds.before.reconfigure(foldDecorations(beforeDoc, "before")) });
    after.dispatch({ effects: folds.after.reconfigure(foldDecorations(afterDoc, "after")) });
    refresh();
  }

  function refresh() {
    if (paintFrame !== undefined) return;
    paintFrame = requestAnimationFrame(() => {
      paintFrame = undefined;
      const top = canvas.getBoundingClientRect().top;
      const beforeOrigin = before.documentTop - top;
      const afterOrigin = after.documentTop - top;
      paintDiffDivider(
        canvas,
        getComputedStyle(before.dom).backgroundColor,
        changes.map((change) => ({
          kind: change.kind,
          before: verticalSpan(before, change.before, beforeOrigin),
          after: verticalSpan(after, change.after, afterOrigin),
        })),
        Array.from(collapsed, (pair) => {
          const left = lineBlock(before, pair.before.start);
          const right = lineBlock(after, pair.after.start);
          return {
            beforeY: beforeOrigin + left.top + left.height / 2,
            afterY: afterOrigin + right.top + right.height / 2,
          };
        }),
      );
    });
  }

  const programmaticScroll = new Map<EditorView, number>();

  function listenToScroll(side: Side) {
    const other: Side = side === "before" ? "after" : "before";
    const source = views[side];
    const target = views[other];
    let previousTop = source.scrollDOM.scrollTop;

    function onScroll() {
      refresh();
      const top = source.scrollDOM.scrollTop;
      if (top === previousTop) return;
      previousTop = top;
      const expected = programmaticScroll.get(source);
      programmaticScroll.delete(source);
      if (expected === top) return;

      let nextTop = 0;
      if (top > 0) {
        const height = Math.max(0, source.scrollDOM.getBoundingClientRect().top - source.documentTop);
        const block = source.lineBlockAtHeight(height);
        const line = source.state.doc.lineAt(block.from).number;
        const progress = block.height > 0 ? Math.min(1, (height - block.top) / block.height) : 0;
        const matching = matchingLine(line + progress, changes, side, other);
        const targetLine = lineBlock(target, Math.floor(matching));
        const offset = targetLine.top + (matching % 1) * targetLine.height;
        nextTop = target.scrollDOM.scrollTop + target.documentTop + offset - target.scrollDOM.getBoundingClientRect().top;
      }

      const currentTop = target.scrollDOM.scrollTop;
      target.scrollDOM.scrollTop = nextTop;
      if (target.scrollDOM.scrollTop !== currentTop) {
        programmaticScroll.set(target, target.scrollDOM.scrollTop);
      }
    }

    source.scrollDOM.addEventListener("scroll", onScroll, { passive: true });
    return () => source.scrollDOM.removeEventListener("scroll", onScroll);
  }

  const stopBeforeScroll = listenToScroll("before");
  const stopAfterScroll = listenToScroll("after");
  const resize = new ResizeObserver(refresh);
  resize.observe(frame);
  refresh();

  return {
    before,
    after,
    refresh,
    reveal(side: Side, lineNumber: number) {
      const view = views[side];
      const line = view.state.doc.line(Math.min(lineNumber, view.state.doc.lines));
      for (const pair of collapsed) {
        const { start, end } = pair[side];
        if (line.number >= start && line.number < end) {
          expand(pair);
          break;
        }
      }
      view.dispatch({ effects: EditorView.scrollIntoView(line.from, { y: "center" }) });
    },
    destroy() {
      stopBeforeScroll();
      stopAfterScroll();
      resize.disconnect();
      before.destroy();
      after.destroy();
      if (paintFrame !== undefined) cancelAnimationFrame(paintFrame);
      frame.remove();
    },
  };
}
