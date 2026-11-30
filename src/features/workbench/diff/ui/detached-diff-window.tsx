import { useEffect, useRef, useState } from "react";
import { emitTo, listen } from "@tauri-apps/api/event";
import { diffWindowEvent, type DiffAction, type DiffWindowSnapshot } from "@/features/workbench/diff/model/diff-window";
import { DiffPane } from "@/features/workbench/diff/ui/diff-pane";
import { translate } from "@/shared/lib/i18n";
import { WindowAppearanceProvider } from "@/shared/lib/window-appearance";

export function DetachedDiffWindow() {
  const [snapshot, setSnapshot] = useState<DiffWindowSnapshot | null>(null);
  const [failed, setFailed] = useState(false);
  const viewer = useRef<HTMLElement>(null);
  const presentationId = snapshot?.presentationId;

  useEffect(() => {
    let active = true;
    const subscription = listen<DiffWindowSnapshot | null>(diffWindowEvent.state, ({ payload }) => {
      if (!active) return;
      setSnapshot(payload);
      setFailed(false);
    }, { target: "diff" });
    void subscription.then(() => {
      if (active) return emitTo("main", diffWindowEvent.ready);
    }).catch(() => {
      if (active) setFailed(true);
    });
    return () => {
      active = false;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (presentationId !== undefined) viewer.current?.focus({ preventScroll: true });
  }, [presentationId]);

  function perform(action: DiffAction) {
    if (presentationId === undefined) return;
    void emitTo("main", diffWindowEvent.action, { presentationId, action }).catch(() => setFailed(true));
  }

  const connectionError = "无法与 Diff 窗口通信。";
  if (snapshot === null) {
    return failed ? <p className="pane-state pane-state--error" role="alert">{translate("en", connectionError)}</p> : null;
  }
  const { display, appearance, notice } = snapshot;
  return (
    <WindowAppearanceProvider settings={appearance}>
      <main
        className="detached-diff-window"
        tabIndex={-1}
        ref={viewer}
        onKeyDown={(event) => {
          if (event.key === "Escape" && !event.defaultPrevented) {
            event.preventDefault();
            perform({ kind: "close" });
          }
        }}
      >
        {failed && <p className="pane-state pane-state--error" role="alert">{translate(appearance.locale, connectionError)}</p>}
        {notice && (
          <div className="workbench-notice" data-kind={notice.kind} role={notice.kind === "error" ? "alert" : "status"}>
            {translate(appearance.locale, notice.message)}
          </div>
        )}
        <DiffPane
          key={presentationId}
          display={display}
          placement="window"
          onLayoutChange={(layout) => perform({ kind: "layout", layout })}
          onComparisonChange={(group) => perform({ kind: "comparison", group })}
          onStage={(diffId, hunkIndex) => perform({ kind: "stage", diffId, hunkIndex })}
          onMove={() => perform({ kind: "move-to-tab" })}
        />
      </main>
    </WindowAppearanceProvider>
  );
}
