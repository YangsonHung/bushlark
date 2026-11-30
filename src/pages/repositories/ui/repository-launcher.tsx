import { GitBranch, LoaderCircle, Search, X } from "lucide-react";
import { Dialog } from "radix-ui";
import { useId, useRef, useState } from "react";
import { appIcon, version } from "@/shared/config/application";
import { SettingsTrigger } from "@/features/settings";
import type { RecentWorktree } from "@/entities/worktree";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";
import "@/pages/repositories/ui/repository-launcher.css";

function CloneDialog({ busy, onClone }: { busy: boolean; onClone: (url: string) => void }) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState("");
  const urlId = useId();

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger asChild>
        <Button className="launcher-action launcher-action--clone" aria-label={t("克隆仓库")} disabled={busy}>{t("克隆")}</Button>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay" />
        <Dialog.Content className="dialog-content launcher-clone-dialog" aria-describedby={undefined}>
          <Dialog.Title>{t("克隆仓库")}</Dialog.Title>
          <form onSubmit={(event) => {
            event.preventDefault();
            const source = url.trim();
            if (busy || source.length === 0) return;
            setOpen(false);
            onClone(source);
          }}>
            <label className="launcher-clone-label" htmlFor={urlId}>{t("仓库地址")}</label>
            <input
              className="launcher-clone-input"
              id={urlId}
              type="text"
              autoCapitalize="none"
              autoComplete="off"
              spellCheck={false}
              value={url}
              onChange={(event) => setUrl(event.currentTarget.value)}
            />
            <div className="dialog-actions">
              <Dialog.Close asChild><Button>{t("取消")}</Button></Dialog.Close>
              <Button type="submit" variant="primary" disabled={busy || url.trim().length === 0}>
                {t("选择位置")}
              </Button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function RecentRow({ worktree, selected, busy, onSelect, onOpen, onForget }: {
  worktree: RecentWorktree;
  selected: boolean;
  busy: boolean;
  onSelect: () => void;
  onOpen: () => void;
  onForget: () => void;
}) {
  const { t } = useI18n();
  const { rootPath, headLabel } = worktree;
  const name = rootPath.slice(rootPath.lastIndexOf("/") + 1) || rootPath;
  const [first, second] = name.split(/[\s._-]+/u).filter(Boolean);
  const initials = first && second
    ? Array.from(first)[0] + Array.from(second)[0]
    : Array.from(name).slice(0, 2).join("");
  let badgeTone = 0;
  for (const character of rootPath) {
    badgeTone = (badgeTone + (character.codePointAt(0) ?? 0)) % 6;
  }

  return (
    <li className="launcher-recent" data-selected={selected}>
      <button
        type="button"
        className="launcher-recent-worktree"
        aria-pressed={selected}
        disabled={busy}
        onClick={onSelect}
        onDoubleClick={onOpen}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            onOpen();
          }
        }}
      >
        <span className="launcher-recent-badge" data-tone={badgeTone} aria-hidden="true">
          {initials.toUpperCase()}
        </span>
        <span className="launcher-recent-details">
          <span className="launcher-recent-name" title={name}>{name}</span>
          <span className="launcher-recent-path" title={rootPath}>{rootPath}</span>
          <span className="launcher-recent-head" title={headLabel}>
            <GitBranch size={13} aria-hidden="true" />
            <span>{headLabel}</span>
          </span>
        </span>
      </button>
      <Button
        variant="quiet"
        className="launcher-forget"
        aria-label={t("从最近仓库移除 {name}", { name })}
        title={t("从最近仓库移除")}
        disabled={busy}
        onClick={onForget}
      >
        <X size={15} aria-hidden="true" />
      </Button>
    </li>
  );
}

export function RepositoryLauncher({
  recent,
  busy,
  error,
  onDismissError,
  onOpenDirectory,
  onOpenRecent,
  onInitialize,
  onClone,
  onForget,
}: {
  recent: readonly RecentWorktree[];
  busy: boolean;
  error: string | null;
  onDismissError: () => void;
  onOpenDirectory: () => void;
  onOpenRecent: (rootPath: string) => void;
  onInitialize: () => void;
  onClone: (url: string) => void;
  onForget: (rootPath: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  const searchTerm = query.trim().toLowerCase();
  const filtered = searchTerm.length === 0 ? recent : recent.filter(({ rootPath, headLabel }) =>
    rootPath.toLowerCase().includes(searchTerm) || headLabel.toLowerCase().includes(searchTerm)
  );

  return (
    <main className="repository-launcher">
      <header className="launcher-titlebar" data-tauri-drag-region>
        <h1 data-tauri-drag-region>{t("欢迎使用 Bushlark")}</h1>
      </header>
      {error !== null && (
        <div className="open-error">
          <p role="alert">{t(error)}</p>
          <Button variant="quiet" className="dismiss-error" aria-label={t("关闭错误提示")} onClick={onDismissError}>
            <X size={16} aria-hidden="true" />
          </Button>
        </div>
      )}
      <div className="launcher-layout">
        <aside className="launcher-sidebar">
          <div className="launcher-brand">
            <img className="launcher-brand-mark" src={appIcon} alt="" />
            <div>
              <p className="launcher-brand-name">Bushlark</p>
              <p className="launcher-version">{version}</p>
            </div>
          </div>
          <SettingsTrigger className="launcher-settings" disabled={busy} />
        </aside>
        <section className="launcher-panel" aria-label={t("仓库")}>
          <div className="launcher-toolbar">
            <form className="launcher-search" role="search" onSubmit={(event) => {
              event.preventDefault();
              const selected = filtered.find((entry) => entry.rootPath === selectedPath) ?? filtered[0];
              if (!busy && selected) onOpenRecent(selected.rootPath);
            }}>
              <Search size={14} aria-hidden="true" />
              <input
                ref={searchInput}
                type="search"
                aria-label={t("搜索仓库")}
                placeholder={t("搜索仓库")}
                value={query}
                onChange={(event) => setQuery(event.currentTarget.value)}
              />
            </form>
            <div className="launcher-actions">
              {busy && (
                <span className="launcher-progress" role="status" aria-label={t("正在准备仓库")}>
                  <LoaderCircle className="spin" size={15} aria-hidden="true" />
                </span>
              )}
              <Button className="launcher-action" aria-label={t("新建仓库")} onClick={onInitialize} disabled={busy}>{t("新建")}</Button>
              <Button className="launcher-action launcher-action--open" aria-label={t("打开仓库")} onClick={onOpenDirectory} disabled={busy}>{t("打开")}</Button>
              <CloneDialog busy={busy} onClone={onClone} />
            </div>
          </div>
          {filtered.length === 0 ? (
            <p className="launcher-empty">{t(searchTerm ? "没有匹配的仓库" : "暂无最近仓库")}</p>
          ) : (
            <ul className="launcher-recents" aria-label={t("最近仓库")}>
              {filtered.map((worktree) => (
                <RecentRow
                  key={worktree.rootPath}
                  worktree={worktree}
                  selected={selectedPath === worktree.rootPath}
                  busy={busy}
                  onSelect={() => setSelectedPath(worktree.rootPath)}
                  onOpen={() => onOpenRecent(worktree.rootPath)}
                  onForget={() => {
                    onForget(worktree.rootPath);
                    searchInput.current?.focus();
                  }}
                />
              ))}
            </ul>
          )}
        </section>
      </div>
    </main>
  );
}
