import { lazy, Suspense, useState, type ReactNode } from "react";
import {
  ArrowDownToLine,
  ChevronDown,
  ChevronUp,
  FileDiff as DiffIcon,
  LoaderCircle,
} from "lucide-react";
import { changeGroups, type ChangeGroup } from "@/entities/worktree";
import { worktreeComparison, type DiffAnchor, type DiffComparisonGroup, type DiffDisplay, type DiffLayout } from "@/features/workbench/diff/model/types";
import { DiffPlacementMenu } from "@/features/workbench/diff/ui/diff-placement-menu";
import type { DiffDocuments, FileDiff, Hunk } from "@/shared/api/git";
import type { DiffPlacement } from "@/shared/lib/diff-placement";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";
import "@/features/workbench/diff/ui/diff-window.css";

interface LayoutPreference {
  layout: DiffLayout;
  onLayoutChange: (layout: DiffLayout) => void;
}

interface Comparison {
  path: string;
  text: string;
  documents: DiffDocuments | null;
  beforeLabel: string;
  afterLabel: string;
}

interface Staging {
  selection: NonNullable<FileDiff["selection"]>;
  busy: boolean;
  onStage: (diffId: string, hunkIndex: number) => void;
}

const CodeMirrorDiff = lazy(() => import("@/features/workbench/diff/ui/code-mirror-diff"));
const diffLayouts: { id: DiffLayout; label: string }[] = [
  { id: "split", label: "左右并排" },
  { id: "unified", label: "单列" },
];

function lineStyle(line: string) {
  if (line.startsWith("diff ") || line.startsWith("+++ ") || line.startsWith("--- ")) return "meta";
  if (line.startsWith("@@")) return "range";
  if (line.startsWith("+")) return "added";
  if (line.startsWith("-")) return "removed";
  return "context";
}

function PatchText({ text }: { text: string }) {
  if (!text) return null;
  const lines = text.split("\n");
  if (text.endsWith("\n")) lines.pop();
  return (
    <pre className="patch-text" tabIndex={0}>
      <code>
        {lines.map((line, index) => (
          <span key={index} className="patch-line" data-kind={lineStyle(line)}>
            {line || " "}
            {index + 1 < lines.length ? "\n" : ""}
          </span>
        ))}
      </code>
    </pre>
  );
}

function HunkStageButton({ index, busy, onStage }: {
  index: number;
  busy: boolean;
  onStage: () => void;
}) {
  const { t } = useI18n();
  return (
    <Button
      className="stage-button"
      aria-label={t("暂存区块 {index}", { index: index + 1 })}
      disabled={busy}
      onClick={onStage}
    >
      <ArrowDownToLine aria-hidden="true" size={13} />
      {t("暂存区块")}
    </Button>
  );
}

function RawPatch({ text, staging }: { text: string; staging: Staging | null }) {
  const { t } = useI18n();
  const selection = staging?.selection;
  if (!text) return <p className="pane-state">{t("没有可显示的 diff")}</p>;
  if (!staging || !selection?.hunks.length) return <PatchText text={text} />;

  const firstHunkAt = text.search(/^@@ /m);
  return (
    <>
      {firstHunkAt > 0 && <PatchText text={text.slice(0, firstHunkAt)} />}
      {selection.hunks.map((hunk) => {
        const separator = hunk.text.indexOf("\n");
        const range = separator === -1 ? hunk.text : hunk.text.slice(0, separator);
        return (
          <div className="patch-hunk" key={hunk.index}>
            <div className="patch-toolbar">
              <code title={range}>{range}</code>
              <HunkStageButton
                index={hunk.index}
                busy={staging.busy}
                onStage={() => staging.onStage(selection.diffId, hunk.index)}
              />
            </div>
            {separator !== -1 && <PatchText text={hunk.text.slice(separator + 1)} />}
          </div>
        );
      })}
    </>
  );
}

function gitHunkAnchor({ text }: Hunk): DiffAnchor | null {
  const header = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(text);
  const headerEnd = text.indexOf("\n");
  if (header === null || headerEnd < 0) return null;

  let context = 0;
  let offset = headerEnd + 1;
  while (text[offset] === " ") {
    const end = text.indexOf("\n", offset);
    if (end < 0) break;
    context++;
    offset = end + 1;
  }

  return {
    beforeLine: Math.max(1, Number(header[1]) + context),
    afterLine: Math.max(1, Number(header[2]) + context),
    side: text[offset] === "-" ? "before" : "after",
  };
}

function TextComparison({
  path,
  documents,
  beforeLabel,
  afterLabel,
  layout,
  staging,
}: Omit<Comparison, "documents" | "text"> & { documents: DiffDocuments; layout: DiffLayout; staging: Staging | null }) {
  const { t } = useI18n();
  const [hunkPosition, setHunkPosition] = useState(0);
  const hunk = staging?.selection.hunks[hunkPosition];
  const count = staging?.selection.hunks.length ?? 0;

  return (
    <>
      {staging && hunk && (
        <div className="patch-toolbar diff-hunk-toolbar">
          <div className="diff-hunk-navigation" role="group" aria-label={t("Git 区块")}>
            <Button
              variant="quiet"
              className="diff-hunk-arrow"
              aria-label={t("上一个区块")}
              title={t("上一个区块")}
              disabled={hunkPosition === 0}
              onClick={() => setHunkPosition(hunkPosition - 1)}
            >
              <ChevronUp size={14} aria-hidden="true" />
            </Button>
            <Button
              variant="quiet"
              className="diff-hunk-arrow"
              aria-label={t("下一个区块")}
              title={t("下一个区块")}
              disabled={hunkPosition === count - 1}
              onClick={() => setHunkPosition(hunkPosition + 1)}
            >
              <ChevronDown size={14} aria-hidden="true" />
            </Button>
            <span aria-live="polite">{t("区块 {position} / {count}", { position: hunkPosition + 1, count })}</span>
          </div>
          <HunkStageButton
            index={hunk.index}
            busy={staging.busy}
            onStage={() => staging.onStage(staging.selection.diffId, hunk.index)}
          />
        </div>
      )}
      {layout === "split" && (
        <div className="diff-document-labels" aria-hidden="true">
          <span>{beforeLabel}</span>
          <span>{afterLabel}</span>
        </div>
      )}
      <CodeMirrorDiff
        path={path}
        documents={documents}
        layout={layout}
        beforeLabel={beforeLabel}
        afterLabel={afterLabel}
        anchor={hunk ? gitHunkAnchor(hunk) : null}
        fallback={<LoadingDiff />}
      />
    </>
  );
}

function DiffComparison({
  comparison: { path, text, documents, beforeLabel, afterLabel },
  layout,
  onLayoutChange,
  staging,
  children,
}: LayoutPreference & { comparison: Comparison; staging: Staging | null; children?: ReactNode }) {
  const { t } = useI18n();
  const lineEndingOnly = documents !== null && documents.before !== documents.after &&
    documents.before.replace(/\r\n?/g, "\n") === documents.after.replace(/\r\n?/g, "\n");
  const editorDocuments = lineEndingOnly ? null : documents;
  return (
    <>
      {(children || editorDocuments) && (
        <div className="diff-tools">
          {children}
          {editorDocuments && (
            <div className="diff-options diff-layout-options" role="group" aria-label={t("Diff 布局")}>
              {diffLayouts.map(({ id, label }) => (
                <Button key={id} variant="quiet" aria-pressed={layout === id} onClick={() => onLayoutChange(id)}>
                  {t(label)}
                </Button>
              ))}
            </div>
          )}
        </div>
      )}
      {editorDocuments ? (
        <Suspense fallback={<LoadingDiff />}>
          <TextComparison
            key={staging?.selection.diffId}
            path={path}
            documents={editorDocuments}
            beforeLabel={t(beforeLabel)}
            afterLabel={t(afterLabel)}
            layout={layout}
            staging={staging}
          />
        </Suspense>
      ) : (
        <div className="diff-patch-scroll">
          <RawPatch text={text} staging={staging} />
        </div>
      )}
    </>
  );
}

function WorktreeComparison({ path, diff, group, busy, comparisonGroup, onComparisonChange, onStage, ...layoutProps }: LayoutPreference & {
  path: string;
  diff: FileDiff;
  group: ChangeGroup;
  busy: boolean;
  comparisonGroup: DiffComparisonGroup;
  onComparisonChange: (group: DiffComparisonGroup) => void;
  onStage: Staging["onStage"];
}) {
  const { t } = useI18n();
  const { hasStaged, hasUnstaged, showStaged } = worktreeComparison(diff, comparisonGroup);
  const comparison = showStaged
    ? { text: diff.stagedText, documents: diff.stagedDocuments, beforeLabel: "HEAD", afterLabel: "暂存区" }
    : { text: diff.unstagedText, documents: diff.unstagedDocuments, beforeLabel: "暂存区", afterLabel: "工作区" };
  const staging = !showStaged && group !== "conflicts" && diff.selection !== null
    ? { selection: diff.selection, busy, onStage }
    : null;

  return (
    <DiffComparison comparison={{ path, ...comparison }} staging={staging} {...layoutProps}>
      {hasStaged && hasUnstaged ? (
        <div className="diff-options" role="group" aria-label={t("比较范围")}>
          <Button variant="quiet" aria-pressed={!showStaged} onClick={() => onComparisonChange("unstaged")}>
            {t(group === "conflicts" ? changeGroups.conflicts : changeGroups.unstaged)}
          </Button>
          <Button variant="quiet" aria-pressed={showStaged} onClick={() => onComparisonChange("staged")}>
            {t(changeGroups.staged)}
          </Button>
        </div>
      ) : (
        <span className="diff-tools-label">{t(changeGroups[showStaged ? "staged" : group === "conflicts" ? "conflicts" : "unstaged"])}</span>
      )}
    </DiffComparison>
  );
}

function LoadingDiff() {
  const { t } = useI18n();
  return <p className="pane-state" role="status"><LoaderCircle className="spin" size={15} aria-hidden="true" />{t("正在读取 diff")}</p>;
}

export function DiffPane({
  display: { content, layout, comparisonGroup, busy },
  placement,
  onLayoutChange,
  onComparisonChange,
  onStage,
  onMove,
}: {
  display: DiffDisplay;
  placement: DiffPlacement;
  onLayoutChange: LayoutPreference["onLayoutChange"];
  onComparisonChange: (group: DiffComparisonGroup) => void;
  onStage: Staging["onStage"];
  onMove: () => void;
}) {
  const { t } = useI18n();
  const { source, view } = content;

  return (
    <section className="pane diff-pane" aria-label={t("文件 diff")}>
      <header className="diff-heading">
        <DiffIcon size={15} aria-hidden="true" />
        <h2 title={source.path}>{source.path}</h2>
        {source.kind === "commit" && <code title={source.oid}>{source.oid.slice(0, 9)}</code>}
        <DiffPlacementMenu placement={placement} onMove={onMove} />
      </header>
      <div className="diff-view">
        {(view.kind === "loading" || view.kind === "none") && <LoadingDiff />}
        {view.kind === "error" && <p className="pane-state pane-state--error" role="alert">{t(view.message)}</p>}
        {content.kind === "commit" && content.view.kind === "ready" && (
          <DiffComparison
            comparison={{
              path: source.path,
              text: content.view.value.text,
              documents: content.view.value.documents,
              beforeLabel: "修改前",
              afterLabel: "修改后",
            }}
            staging={null}
            layout={layout}
            onLayoutChange={onLayoutChange}
          />
        )}
        {content.kind === "worktree" && content.view.kind === "ready" && (
          <WorktreeComparison
            path={source.path}
            diff={content.view.value}
            group={content.source.group}
            busy={busy}
            comparisonGroup={comparisonGroup}
            onComparisonChange={onComparisonChange}
            onStage={onStage}
            layout={layout}
            onLayoutChange={onLayoutChange}
          />
        )}
      </div>
    </section>
  );
}
