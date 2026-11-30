import { useMemo, useRef, useState } from "react";
import { Check, ChevronLeft, ChevronRight, ChevronsDownUp, ChevronsUpDown, Folder, GitBranch, LoaderCircle, Search, Tag } from "lucide-react";
import type { HeadState, HistoryRef } from "@/shared/api/git";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

export type ReferenceState =
  | { kind: "loading" }
  | { kind: "ready"; refs: HistoryRef[] }
  | { kind: "error"; message: string };

export const referenceGroups = [
  { kind: "local", label: "本地" },
  { kind: "remote", label: "远程" },
  { kind: "tag", label: "标签" },
] as const;

type ReferenceNode =
  | { kind: "folder"; path: string; label: string; children: ReferenceNode[] }
  | { kind: "ref"; label: string; ref: HistoryRef };

function buildReferenceTree(refs: HistoryRef[]): ReferenceNode[] {
  const root: ReferenceNode[] = [];
  const folders = new Map<string, ReferenceNode[]>();

  for (const ref of refs) {
    const names = ref.name.split("/");
    const label = names.pop() ?? ref.name;
    let container = root;
    let path = "";
    for (const name of names) {
      path += name + "/";
      let children = folders.get(path);
      if (children === undefined) {
        children = [];
        folders.set(path, children);
        container.push({ kind: "folder", path, label: name, children });
      }
      container = children;
    }
    container.push({ kind: "ref", label, ref });
  }

  return root;
}

interface ReferenceTreeProps {
  nodes: ReferenceNode[];
  depth: number;
  kind: HistoryRef["kind"];
  filtering: boolean;
  currentBranch: string | null;
  scope: HistoryRef | null;
  onSelectScope: (scope: HistoryRef | null) => void;
}

function ReferenceTree({ nodes, depth, kind, filtering, currentBranch, scope, onSelectScope }: ReferenceTreeProps) {
  const { t } = useI18n();
  return (
    <ul className="reference-tree">
      {nodes.map((node) => {
        if (node.kind === "folder") {
          const currentHere = kind === "local" && currentBranch?.startsWith(node.path);
          const selectedHere = scope?.kind === kind && scope.name.startsWith(node.path);
          const open = filtering || currentHere || selectedHere || (kind === "remote" && depth === 0);
          return (
            <li key={node.path}>
              <details className="reference-folder" open={open}>
                <summary title={node.label}>
                  <ChevronRight className="reference-chevron" size={13} aria-hidden="true" />
                  <Folder size={14} aria-hidden="true" />
                  <span>{node.label}</span>
                </summary>
                <ReferenceTree
                  nodes={node.children}
                  depth={depth + 1}
                  kind={kind}
                  filtering={filtering}
                  currentBranch={currentBranch}
                  scope={scope}
                  onSelectScope={onSelectScope}
                />
              </details>
            </li>
          );
        }

        const { ref } = node;
        const current = ref.kind === "local" && ref.name === currentBranch;
        const Icon = ref.kind === "tag" ? Tag : GitBranch;
        return (
          <li key={ref.id}>
            <button
              type="button"
              className="reference-row"
              data-kind={ref.kind}
              title={ref.name}
              aria-label={current ? t("{ref}，当前工作树分支", { ref: ref.name }) : ref.name}
              aria-current={current ? "true" : undefined}
              aria-pressed={scope?.id === ref.id}
              onClick={() => onSelectScope(ref)}
            >
              <Icon size={14} aria-hidden="true" />
              <span>{node.label}</span>
              {current && <Check className="reference-current" size={13} aria-hidden="true" />}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

export function ReferencesPane({ state, head, scope, onSelectScope, onRetry, onHide }: {
  state: ReferenceState;
  head: HeadState;
  scope: HistoryRef | null;
  onSelectScope: (scope: HistoryRef | null) => void;
  onRetry: () => void;
  onHide: () => void;
}) {
  const { t } = useI18n();
  const search = useRef<HTMLInputElement>(null);
  const tree = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  const term = query.trim().toLowerCase();
  const currentBranch = head.kind === "detached" ? null : head.branch;
  const groups = useMemo(() => {
    if (state.kind !== "ready") return [];
    const filtered = state.refs.filter((ref) => ref.name.toLowerCase().includes(term));
    return referenceGroups.map((group) => ({
      ...group,
      nodes: buildReferenceTree(filtered.filter((ref) => ref.kind === group.kind)),
    })).filter((group) => group.nodes.length > 0);
  }, [state, term]);
  const headLabels = ["HEAD", currentBranch ?? t("游离 HEAD"), t("当前分支")];
  const showHead = headLabels.some((label) => label.toLowerCase().includes(term));

  function setExpansion(open: boolean) {
    tree.current?.querySelectorAll<HTMLDetailsElement>("details").forEach((node) => {
      node.open = open;
    });
  }

  return (
    <div className="references-board">
      <div className="reference-tools" role="group" aria-label={t("分支工具")}>
        <Button variant="quiet" className="reference-tool" aria-label={t("收起分支栏")} title={t("收起分支栏")} onClick={onHide}>
          <ChevronLeft size={16} aria-hidden="true" />
        </Button>
        <div className="reference-tools-separator" />
        <Button variant="quiet" className="reference-tool" aria-label={t("搜索分支")} title={t("搜索分支")} onClick={() => search.current?.focus()}>
          <Search size={15} aria-hidden="true" />
        </Button>
        <Button variant="quiet" className="reference-tool" aria-label={t("展开全部")} title={t("展开全部")} disabled={groups.length === 0}
          onClick={() => setExpansion(true)}>
          <ChevronsUpDown size={15} aria-hidden="true" />
        </Button>
        <Button variant="quiet" className="reference-tool" aria-label={t("折叠全部")} title={t("折叠全部")} disabled={groups.length === 0}
          onClick={() => setExpansion(false)}>
          <ChevronsDownUp size={15} aria-hidden="true" />
        </Button>
      </div>
      <section className="pane references-pane" aria-label={t("分支和标签")}>
        <div className="references-search">
          <label className="history-search-field">
            <Search size={14} aria-hidden="true" />
            <input
              ref={search}
              type="search"
              aria-label={t("搜索分支或标签")}
              placeholder={t("分支或标签")}
              value={query}
              onChange={({ currentTarget }) => setQuery(currentTarget.value)}
            />
          </label>
        </div>
        <div className="references-scroll" ref={tree}>
          {showHead && (
            <button
              type="button"
              className="reference-row reference-head"
              aria-pressed={scope === null}
              title={currentBranch ?? t("游离 HEAD")}
              onClick={() => onSelectScope(null)}
            >
              <GitBranch size={14} aria-hidden="true" />
              <span>HEAD</span>
              {currentBranch !== null && <small>{t("当前分支")}</small>}
            </button>
          )}
          {state.kind === "loading" && (
            <p className="pane-state" role="status">
              <LoaderCircle className="spin" size={14} aria-hidden="true" />{t("正在读取引用")}
            </p>
          )}
          {state.kind === "error" && (
            <div className="pane-state">
              <p role="alert">{t(state.message)}</p>
              <Button onClick={onRetry}>{t("重试")}</Button>
            </div>
          )}
          {state.kind === "ready" && groups.length === 0 && !showHead && (
            <p className="pane-state">{t("没有匹配的分支或标签")}</p>
          )}
          {groups.map(({ kind, label, nodes }) => (
            <details className="reference-group" key={kind + ":" + term} open>
              <summary>
                <ChevronRight className="reference-chevron" size={13} aria-hidden="true" />
                <span>{t(label)}</span>
              </summary>
              <ReferenceTree
                nodes={nodes}
                depth={0}
                kind={kind}
                filtering={term.length > 0}
                currentBranch={currentBranch}
                scope={scope}
                onSelectScope={onSelectScope}
              />
            </details>
          ))}
        </div>
      </section>
    </div>
  );
}
