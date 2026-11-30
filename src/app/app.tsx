import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Dialog } from "radix-ui";
import type { DiffPlacement } from "@/shared/lib/diff-placement";
import { translate, type Locale } from "@/shared/lib/i18n";
import { fontRegions } from "@/shared/lib/typography";
import { WindowAppearanceProvider } from "@/shared/lib/window-appearance";
import { commandError, git, newTraceId } from "@/shared/api/git";
import { readRecentWorktrees, rememberWorktree, saveRecentWorktrees, type OpenedWorktree } from "@/entities/worktree";
import { readPreferences, savePreferences, SettingsDialog, type Preferences } from "@/features/settings";
import { RepositoryLauncher } from "@/pages/repositories";
import { WorkbenchPage } from "@/pages/workbench";

type OpenRequest =
  | { kind: "directory" }
  | { kind: "recent"; path: string }
  | { kind: "initialize" }
  | { kind: "clone"; url: string };

type WindowPage = "launcher" | "workbench";

function pickWorktreePath(request: OpenRequest, locale: Locale): Promise<string | null> {
  switch (request.kind) {
    case "recent":
      return Promise.resolve(request.path);
    case "directory":
      return open({ directory: true, multiple: false, title: translate(locale, "打开仓库") });
    case "initialize":
      return save({ title: translate(locale, "新建仓库目录"), defaultPath: "repository" });
    case "clone": {
      const name = request.url.split(/[?#]/, 1)[0].replace(/\/+$/, "").split(/[/:]/).at(-1)?.replace(/\.git$/, "");
      return save({ title: translate(locale, "选择克隆目录"), defaultPath: name || "repository" });
    }
  }
}

export function App() {
  const [committedSettings, setCommittedSettings] = useState(readPreferences);
  const [settingsDraft, setSettingsDraft] = useState<Preferences | null>(null);
  const settingsReturnFocus = useRef<HTMLElement | null>(null);
  const settings = settingsDraft ?? committedSettings;
  const { appearance, editorTheme, fonts, locale } = settings;
  const settingsDirty = appearance.id !== committedSettings.appearance.id ||
    editorTheme !== committedSettings.editorTheme || locale !== committedSettings.locale ||
    settings.diffPlacement !== committedSettings.diffPlacement ||
    fontRegions.some(({ id }) => fonts[id] !== committedSettings.fonts[id]);
  const [recent, setRecent] = useState(readRecentWorktrees);
  const [opened, setOpened] = useState<OpenedWorktree | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pending = useRef(false);
  const windowSizes = useRef<Record<WindowPage, LogicalSize>>({
    launcher: new LogicalSize(800, 650),
    workbench: new LogicalSize(1160, 760),
  });

  useEffect(() => {
    saveRecentWorktrees(recent);
  }, [recent]);

  useEffect(() => {
    function handleSettingsShortcut(event: KeyboardEvent) {
      if (!event.metaKey || event.altKey || event.ctrlKey || event.shiftKey
        || (event.key !== "," && event.code !== "Comma")) return;

      event.preventDefault();
      if (event.repeat || pending.current || document.querySelector(
        '[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]',
      )) return;

      const active = document.activeElement;
      settingsReturnFocus.current = active instanceof HTMLElement && active !== document.body ? active : null;
      setSettingsDraft(committedSettings);
    }

    window.addEventListener("keydown", handleSettingsShortcut, true);
    return () => window.removeEventListener("keydown", handleSettingsShortcut, true);
  }, [committedSettings]);

  function applySettings() {
    if (settingsDraft === null || !settingsDirty) return;
    savePreferences(settingsDraft);
    setCommittedSettings(settingsDraft);
  }

  function changeDiffPlacement(diffPlacement: DiffPlacement) {
    if (committedSettings.diffPlacement === diffPlacement) return;
    const next = { ...committedSettings, diffPlacement };
    savePreferences(next);
    setCommittedSettings(next);
    setSettingsDraft((draft) => draft === null ? null : { ...draft, diffPlacement });
  }

  async function runRepositoryAction(action: () => Promise<void>, fallback: string) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(null);

    try {
      await action();
    } catch (failure) {
      setError(commandError(failure, fallback).message);
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  async function resizeWindow(from: WindowPage, to: WindowPage) {
    if (!isTauri()) return;
    try {
      const window = getCurrentWindow();
      const [size, scale] = await Promise.all([window.innerSize(), window.scaleFactor()]);
      windowSizes.current[from] = size.toLogical(scale);
      await window.setSize(windowSizes.current[to]);
    } catch (failure: unknown) {
      console.warn("无法更新窗口大小。", failure);
    }
  }

  function openRepository(request: OpenRequest) {
    void runRepositoryAction(async () => {
      const path = await pickWorktreePath(request, locale);
      if (path === null) return;
      const selectedAt = performance.now();
      const traceId = newTraceId();
      const parameters = { path, traceId };
      const summary = request.kind === "clone"
        ? await git.cloneWorktree({ ...parameters, url: request.url })
        : request.kind === "initialize"
          ? await git.initWorktree(parameters)
          : await git.openWorktree(parameters);
      await resizeWindow("launcher", "workbench");
      setRecent((current) => rememberWorktree(current, summary));
      setOpened({ summary, traceId, selectedAt });
    }, "无法打开仓库。");
  }

  function closeRepository() {
    if (!opened) return;

    void runRepositoryAction(async () => {
      await git.closeWorktree({ worktreeId: opened.summary.worktreeId, traceId: newTraceId() });
      await resizeWindow("workbench", "launcher");
      setOpened(null);
    }, "无法关闭仓库。");
  }

  return (
    <WindowAppearanceProvider settings={settings}>
      <Dialog.Root
        open={settingsDraft !== null}
        onOpenChange={(open) => setSettingsDraft(open ? committedSettings : null)}
      >
        <div className="app">
          {opened ? (
            <WorkbenchPage
              key={opened.summary.worktreeId}
              opened={opened}
              closing={busy}
              error={error}
              onDismissError={() => setError(null)}
              onCloseWorktree={closeRepository}
              diffPlacement={committedSettings.diffPlacement}
              onDiffPlacementChange={changeDiffPlacement}
              windowAppearance={settings}
            />
          ) : (
            <RepositoryLauncher
              recent={recent}
              busy={busy}
              error={error}
              onDismissError={() => setError(null)}
              onOpenDirectory={() => openRepository({ kind: "directory" })}
              onOpenRecent={(path) => openRepository({ kind: "recent", path })}
              onInitialize={() => openRepository({ kind: "initialize" })}
              onClone={(url) => openRepository({ kind: "clone", url })}
              onForget={(path) => setRecent((current) => current.filter((entry) => entry.rootPath !== path))}
            />
          )}
        </div>
        {settingsDraft !== null && (
          <SettingsDialog
            preferences={settingsDraft}
            dirty={settingsDirty}
            onChange={setSettingsDraft}
            onApply={applySettings}
            onConfirm={() => {
              applySettings();
              setSettingsDraft(null);
            }}
            onCloseAutoFocus={(event) => {
              const origin = settingsReturnFocus.current;
              settingsReturnFocus.current = null;
              if (!origin?.isConnected) return;
              event.preventDefault();
              origin.focus({ preventScroll: true });
            }}
          />
        )}
      </Dialog.Root>
    </WindowAppearanceProvider>
  );
}
