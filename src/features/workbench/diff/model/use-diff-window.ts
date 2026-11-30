import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { diffWindowEvent, parseDiffAction, setDiffWindow, type DiffAction, type DiffWindowSnapshot } from "@/features/workbench/diff/model/diff-window";

export function useDiffWindow(snapshot: DiffWindowSnapshot | null, onAction: (action: DiffAction) => void) {
  const [listeners, setListeners] = useState<"pending" | "ready" | "failed">("pending");
  const [failedId, setFailedId] = useState<string | null>(null);
  const latest = useRef({ snapshot, onAction });
  useLayoutEffect(() => {
    latest.current = { snapshot, onAction };
  }, [snapshot, onAction]);

  const publishState = useCallback((force = false) => {
    const current = latest.current.snapshot;
    if (!force && current === null) return;
    void emitTo("diff", diffWindowEvent.state, current).catch(() => {
      if (current !== null && latest.current.snapshot?.presentationId === current.presentationId) {
        setFailedId(current.presentationId);
      }
    });
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    const target = { target: "main" };
    const subscriptions = [
      listen(diffWindowEvent.ready, () => { if (active) publishState(true); }, target),
      listen<unknown>(diffWindowEvent.closed, ({ payload }) => {
        const { snapshot: current, onAction: handle } = latest.current;
        if (active && current !== null && payload === current.presentationId) {
          latest.current.snapshot = null;
          handle({ kind: "close" });
        }
      }, target),
      listen<unknown>(diffWindowEvent.action, ({ payload }) => {
        const { snapshot: current, onAction: handle } = latest.current;
        if (!active || current === null) return;
        const action = parseDiffAction(payload, current.presentationId);
        if (action === null) return;
        if (action.kind === "close" || action.kind === "move-to-tab") latest.current.snapshot = null;
        handle(action);
      }, target),
    ];
    void Promise.allSettled(subscriptions).then((results) => {
      if (active) setListeners(results.every((result) => result.status === "fulfilled") ? "ready" : "failed");
    });
    return () => {
      active = false;
      void Promise.allSettled(subscriptions).then((results) => {
        for (const result of results) {
          if (result.status === "fulfilled") result.value();
        }
      });
    };
  }, [publishState]);

  const presentationId = snapshot?.presentationId ?? null;
  const error = presentationId !== null &&
    (!isTauri() || listeners === "failed" || failedId === presentationId)
    ? "无法打开 Diff 窗口。"
    : null;
  const nativeId = error === null ? presentationId : null;
  const shownId = useRef<string | null>(null);
  const requestedId = useRef<string | null>(null);

  const hideWindow = useCallback(() => {
    if (requestedId.current === null) return;
    requestedId.current = null;
    shownId.current = null;
    void setDiffWindow(null).then(() => {
      if (requestedId.current === null) void emitTo("diff", diffWindowEvent.state, null).catch(() => {});
    }).catch(() => {});
  }, []);

  useEffect(() => hideWindow, [hideWindow]);

  useEffect(() => {
    if (nativeId === null) {
      hideWindow();
      return;
    }
    if (listeners !== "ready") return;

    requestedId.current = nativeId;
    let active = true;
    void setDiffWindow(nativeId, () => active).then(() => {
      if (!active) return;
      shownId.current = nativeId;
      publishState();
    }).catch(() => {
      if (active) setFailedId(nativeId);
    });
    return () => { active = false; };
  }, [listeners, nativeId, hideWindow, publishState]);

  useEffect(() => {
    if (snapshot !== null && shownId.current === snapshot.presentationId) publishState();
  }, [snapshot, publishState]);

  return { detached: nativeId !== null, error };
}
