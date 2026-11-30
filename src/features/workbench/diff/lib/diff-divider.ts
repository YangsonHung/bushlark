interface VerticalSpan {
  top: number;
  bottom: number;
}

export type DiffChangeKind = "added" | "removed" | "modified";

export interface DiffDividerChange {
  kind: DiffChangeKind;
  before: VerticalSpan;
  after: VerticalSpan;
}

export interface DiffDividerFold {
  beforeY: number;
  afterY: number;
}

function curveTo(context: CanvasRenderingContext2D, fromX: number, fromY: number, toX: number, toY: number) {
  const middle = (fromX + toX) / 2;
  context.bezierCurveTo(middle, fromY, middle, toY, toX, toY);
}

export function paintDiffDivider(
  canvas: HTMLCanvasElement,
  background: string,
  changes: readonly DiffDividerChange[],
  folds: readonly DiffDividerFold[],
) {
  const { width, height } = canvas.getBoundingClientRect();
  if (width === 0 || height === 0) return;
  const resolution = canvas.ownerDocument.defaultView?.devicePixelRatio ?? 1;
  const pixelWidth = Math.max(1, Math.round(width * resolution));
  const pixelHeight = Math.max(1, Math.round(height * resolution));
  if (canvas.width !== pixelWidth) canvas.width = pixelWidth;
  if (canvas.height !== pixelHeight) canvas.height = pixelHeight;

  const context = canvas.getContext("2d");
  if (!context) return;
  context.setTransform(pixelWidth / width, 0, 0, pixelHeight / height, 0, 0);
  context.clearRect(0, 0, width, height);
  context.fillStyle = background;
  context.fillRect(0, 0, width, height);

  const style = getComputedStyle(canvas);
  const fills: Record<DiffChangeKind, string> = {
    added: style.getPropertyValue("--diff-added-fill").trim(),
    removed: style.getPropertyValue("--diff-removed-fill").trim(),
    modified: style.getPropertyValue("--diff-modified-inline").trim(),
  };
  for (const { kind, before, after } of changes) {
    if (Math.max(before.bottom, after.bottom) < 0 || Math.min(before.top, after.top) > height) continue;
    context.beginPath();
    context.moveTo(0, before.top);
    curveTo(context, 0, before.top, width, after.top);
    context.lineTo(width, after.bottom);
    curveTo(context, width, after.bottom, 0, before.bottom);
    context.closePath();
    context.fillStyle = fills[kind];
    context.fill();
  }

  context.strokeStyle = style.getPropertyValue("--diff-fold-line").trim();
  context.lineWidth = 1;
  for (const { beforeY, afterY } of folds) {
    if (Math.max(beforeY, afterY) < 0 || Math.min(beforeY, afterY) > height) continue;
    context.beginPath();
    context.moveTo(0, beforeY);
    curveTo(context, 0, beforeY, width, afterY);
    context.stroke();
  }
}
