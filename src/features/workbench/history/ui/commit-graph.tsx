import { useEffect, useLayoutEffect, useMemo, useState, type CSSProperties, type RefObject } from "react";
import { ArrowDown, GitBranch, LoaderCircle, Search, Tag } from "lucide-react";
import { CommitTime, type CommitSelection } from "@/entities/commit";
import { commandError, type GraphEdge, type HistoryFilters, type HistoryRef, type HistoryRow } from "@/shared/api/git";
import { HISTORY_ROW_HEIGHT, locateCommit, shouldAppend, visibleRows, type HistoryState } from "@/features/workbench/history/model/history";
import { HistoryFilterBar } from "@/features/workbench/history/ui/history-filter-bar";
import { HistoryScopeMenu } from "@/features/workbench/history/ui/history-scope-menu";
import type { ReferenceState } from "@/features/workbench/history/ui/references-pane";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

const LANE_STEP = 14;
const LANE_START = 13;
const laneColors = [
  "var(--lane-green)",
  "var(--lane-rust)",
  "var(--lane-blue)",
  "var(--lane-amber)",
  "var(--lane-violet)",
  "var(--lane-rose)",
];
const edgeY: Record<GraphEdge, number> = {
  top: 0,
  center: HISTORY_ROW_HEIGHT / 2,
  bottom: HISTORY_ROW_HEIGHT,
};

function laneX(column: number) {
  return LANE_START + column * LANE_STEP;
}

function widthForHistory(rows: HistoryRow[]) {
  let lastColumn = 0;
  for (const row of rows) {
    lastColumn = Math.max(lastColumn, row.nodeColumn);
    for (const segment of row.segments) {
      lastColumn = Math.max(lastColumn, segment.fromColumn, segment.toColumn);
    }
  }
  return laneX(lastColumn) + LANE_START;
}

function GraphGlyph({ row, width }: { row: HistoryRow; width: number }) {
  return (
    <svg
      aria-hidden="true"
      className="graph-glyph"
      width={width}
      height={HISTORY_ROW_HEIGHT}
      fill="none"
    >
      {row.segments.map((segment) => {
        const x1 = laneX(segment.fromColumn);
        const y1 = edgeY[segment.fromEdge];
        const x2 = laneX(segment.toColumn);
        const y2 = edgeY[segment.toEdge];
        const colorColumn = segment.toEdge === "center" ? segment.fromColumn : segment.toColumn;
        return (
          <path
            key={[segment.fromColumn, segment.fromEdge, segment.toColumn, segment.toEdge].join("-")}
            d={`M ${x1} ${y1} L ${x2} ${y2}`}
            stroke={laneColors[colorColumn % laneColors.length]}
            strokeWidth={1.55}
          />
        );
      })}
      <circle
        cx={laneX(row.nodeColumn)}
        cy={edgeY.center}
        r={row.parentOids.length > 1 ? 4.4 : 3.3}
        fill={row.parentOids.length > 1 ? "var(--surface)" : laneColors[row.nodeColumn % laneColors.length]}
        stroke={laneColors[row.nodeColumn % laneColors.length]}
        strokeWidth={1.6}
      />
    </svg>
  );
}

function HistorySearch({ available, inputRef, onLocate }: {
  available: boolean;
  inputRef: RefObject<HTMLInputElement | null>;
  onLocate: (query: string) => boolean;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [missed, setMissed] = useState(false);
  return (
    <form
      role="search"
      className="history-search"
      onSubmit={(event) => {
        event.preventDefault();
        if (query.trim() && available) setMissed(!onLocate(query));
      }}
    >
      <label className="history-search-field">
        <Search size={14} aria-hidden="true" />
        <input
          ref={inputRef}
          type="search"
          aria-label={t("定位已加载的提交")}
          placeholder={t("摘要或哈希")}
          value={query}
          onChange={({ currentTarget }) => {
            setQuery(currentTarget.value);
            setMissed(false);
          }}
        />
      </label>
      <Button type="submit" variant="quiet" className="history-search-next" title={t("定位下一条匹配")}
        aria-label={t("定位下一条匹配")} disabled={!available || !query.trim()}>
        <ArrowDown size={14} aria-hidden="true" />
      </Button>
      {missed && <span className="history-search-miss" role="status">{t("已加载的提交中没有匹配项")}</span>}
    </form>
  );
}

export interface HistoryPaint {
  historyId: string;
  firstBatchAt: number;
  paintedAt: number;
}

export function CommitGraph({
  references,
  history,
  scope,
  filters,
  searchField,
  visible,
  selection,
  scroller,
  onSelectScope,
  onChangeFilters,
  onSelectCommit,
  recordFirstPaint,
}: {
  references: ReferenceState;
  history: { state: HistoryState; loadFirst: () => void; loadNext: () => void };
  scope: HistoryRef | null;
  filters: HistoryFilters | null;
  searchField: RefObject<HTMLInputElement | null>;
  visible: boolean;
  selection: CommitSelection | null;
  scroller: RefObject<HTMLDivElement | null>;
  onSelectScope: (scope: HistoryRef | null) => void;
  onChangeFilters: (filters: HistoryFilters) => void;
  onSelectCommit: (selection: CommitSelection) => void;
  recordFirstPaint: ((sample: HistoryPaint) => Promise<void>) | null;
}) {
  const { t } = useI18n();
  const { state, loadFirst, loadNext } = history;
  const [viewport, setViewport] = useState({ scrollTop: 0, height: 0 });
  const [timingError, setTimingError] = useState<string | null>(null);
  const page = state.kind === "ready" ? state.page : null;
  const historyId = page?.historyId ?? null;
  const count = page?.rows.length ?? 0;
  const graphWidth = useMemo(() => page ? widthForHistory(page.rows) : 0, [page]);
  const refsByOid = useMemo(() => {
    const indexed = new Map<string, HistoryRef[]>();
    if (references.kind === "ready") {
      for (const ref of references.refs) {
        const refs = indexed.get(ref.oid);
        if (refs) refs.push(ref);
        else indexed.set(ref.oid, [ref]);
      }
    }
    return indexed;
  }, [references]);
  const columnsStyle: CSSProperties & { "--graph-width": string } = {
    "--graph-width": graphWidth + "px",
    minWidth: graphWidth + 225,
  };
  const listHeight = viewport.height;
  const range = visibleRows({ count, scrollTop: viewport.scrollTop, height: listHeight });
  const selectedOid = selection?.historyId === historyId ? selection.oid : null;
  const selectedIndex = page?.rows.findIndex((row) => row.oid === selectedOid) ?? -1;
  const activeOption = selectedIndex >= range.start && selectedIndex < range.end ? "commit-" + selectedOid : undefined;

  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const update = () => setViewport({ scrollTop: element.scrollTop, height: element.clientHeight });
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, [scroller]);

  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    element.scrollTop = 0;
    element.scrollLeft = 0;
    setViewport({ scrollTop: 0, height: element.clientHeight });
  }, [historyId, scroller]);

  const firstBatchAt = state.kind === "ready" && count > 0 ? state.firstBatchAt : null;
  const canPaint = visible && listHeight > 0;
  useLayoutEffect(() => {
    if (!canPaint || historyId === null || firstBatchAt === null || recordFirstPaint === null) return;
    let active = true;
    let afterPaint = 0;
    const beforePaint = requestAnimationFrame(() => {
      afterPaint = requestAnimationFrame(() => {
        void recordFirstPaint({ historyId, firstBatchAt, paintedAt: performance.now() }).catch((error) => {
          if (active) setTimingError(commandError(error, "无法记录提交图首屏耗时。").message);
        });
      });
    });
    return () => {
      active = false;
      cancelAnimationFrame(beforePaint);
      cancelAnimationFrame(afterPaint);
    };
  }, [canPaint, historyId, firstBatchAt, recordFirstPaint]);

  useEffect(() => {
    if (state.kind !== "ready" || !canPaint || state.append.kind !== "idle") return;
    if (shouldAppend({ count, visibleEnd: range.visibleEnd, exhausted: state.page.exhausted, pending: false })) loadNext();
  }, [state, count, range.visibleEnd, canPaint, loadNext]);

  function selectRow(index: number, scroll: boolean) {
    const row = page?.rows[index];
    if (!row || !page) return;
    onSelectCommit({ historyId: page.historyId, oid: row.oid });
    const element = scroller.current;
    if (!scroll || !element) return;
    const top = index * HISTORY_ROW_HEIGHT;
    const bottom = top + HISTORY_ROW_HEIGHT;
    if (top < element.scrollTop) element.scrollTop = top;
    else if (bottom > element.scrollTop + listHeight) element.scrollTop = bottom - listHeight;
  }

  return (
    <section className="pane history-pane" aria-label={t("提交记录")}>
      <div className="history-toolbar">
        <HistorySearch key={historyId} inputRef={searchField} available={count > 0} onLocate={(query) => {
          const index = page === null ? -1 : locateCommit(page.rows, query, selectedOid);
          if (index < 0) return false;
          selectRow(index, true);
          return true;
        }} />
        <HistoryScopeMenu references={references} scope={scope} onSelect={onSelectScope} />
        <HistoryFilterBar filters={filters} onChange={onChangeFilters} />
      </div>
      <div
        className="history-scroll"
        tabIndex={0}
        ref={scroller}
        role={count > 0 ? "listbox" : "region"}
        aria-label={t("已加载的提交")}
        aria-activedescendant={activeOption}
        aria-busy={state.kind === "loading"}
        onScroll={({ currentTarget }) => setViewport({
          scrollTop: currentTarget.scrollTop,
          height: currentTarget.clientHeight,
        })}
        onKeyDown={(event) => {
          if (count === 0 || event.altKey || event.metaKey || event.ctrlKey) return;
          let next: number;
          switch (event.key) {
            case "ArrowUp": next = selectedIndex < 0 ? 0 : selectedIndex - 1; break;
            case "ArrowDown": next = selectedIndex + 1; break;
            case "Home": next = 0; break;
            case "End": next = count - 1; break;
            default: return;
          }
          event.preventDefault();
          selectRow(Math.min(count - 1, Math.max(0, next)), true);
        }}
      >
        {state.kind === "loading" && (
          <p className="pane-state" role="status"><LoaderCircle className="spin" size={15} aria-hidden="true" />{t("正在读取提交")}</p>
        )}
        {state.kind === "empty" && <p className="pane-state">{t("当前分支还没有提交")}</p>}
        {state.kind === "error" && (
          <div className="pane-state">
            <p role="alert">{t(state.message)}</p>
            <Button onClick={loadFirst}>{t("重试")}</Button>
          </div>
        )}
        {page && (count === 0 ? <p className="pane-state">{t(filters === null ? "没有可显示的提交" : "没有匹配的提交")}</p> : (
          <div className="history-sheet" style={columnsStyle}>
            <div className="history-list" style={{ height: count * HISTORY_ROW_HEIGHT }}>
              {page.rows.slice(range.start, range.end).map((row, offset) => {
                const index = range.start + offset;
                const refs = refsByOid.get(row.oid);
                const ref = refs?.find((entry) => entry.id === scope?.id) ?? refs?.[0];
                const RefIcon = ref?.kind === "tag" ? Tag : GitBranch;
                return (
                  <div
                    key={row.oid}
                    id={"commit-" + row.oid}
                    className="history-columns history-row"
                    role="option"
                    aria-selected={selectedOid === row.oid}
                    aria-posinset={index + 1}
                    aria-setsize={count}
                    style={{ top: index * HISTORY_ROW_HEIGHT, height: HISTORY_ROW_HEIGHT }}
                    title={row.summary + "\n" + row.authorName + "\n" + row.oid}
                    onClick={() => {
                      selectRow(index, false);
                      scroller.current?.focus({ preventScroll: true });
                    }}
                  >
                    <GraphGlyph row={row} width={graphWidth} />
                    <div className="commit-description">
                      <span className="commit-summary">{row.summary || t("无提交摘要")}</span>
                      {ref && (
                        <span className="commit-reference" data-kind={ref.kind} title={refs?.map((entry) => entry.name).join("\n")}>
                          <RefIcon size={12} aria-hidden="true" />
                          <span>{ref.name}</span>
                        </span>
                      )}
                    </div>
                    <CommitTime timestamp={row.committedAt} compact />
                    <span className="commit-author">{row.authorName}</span>
                    <code className="commit-id history-id-column" aria-label={row.oid}>{row.oid.slice(0, 8)}</code>
                  </div>
                );
              })}
            </div>
          </div>
        ))}
      </div>
      {state.kind === "ready" && count > 0 && (timingError !== null || state.append.kind !== "idle") && (
        <div className="history-footer">
          {timingError && <p role="alert">{t(timingError)}</p>}
          {state.append.kind === "loading" && (
            <p role="status"><LoaderCircle className="spin" size={13} aria-hidden="true" />{t("正在读取更多提交")}</p>
          )}
          {state.append.kind === "error" && (
            <>
              <p role="alert">{t(state.append.message)}</p>
              <Button variant="quiet" onClick={loadNext}>{t("重试")}</Button>
            </>
          )}
        </div>
      )}
    </section>
  );
}
