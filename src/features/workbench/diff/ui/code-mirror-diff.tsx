import { useContext, useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from "react";
import { uncollapseUnchanged, unifiedMergeView } from "@codemirror/merge";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { editorThemeExtensions } from "@/features/workbench/diff/lib/editor-theme-extensions";
import { createSplitDiffView } from "@/features/workbench/diff/model/split-diff-view";
import type { DiffAnchor, DiffLayout } from "@/features/workbench/diff/model/types";
import type { DiffDocuments } from "@/shared/api/git";
import { AppearanceContext } from "@/shared/lib/appearance";
import { EditorThemeContext, editorThemeOptions } from "@/shared/lib/editor-themes";
import { LocaleContext, translate } from "@/shared/lib/i18n";
import { DiffFontContext } from "@/shared/lib/typography";

type ActiveDiff =
  | { kind: "split"; view: ReturnType<typeof createSplitDiffView> }
  | { kind: "unified"; view: EditorView };

const readOnlyEditor = [EditorState.readOnly.of(true), EditorView.editable.of(false)];

function localizedEditor(label: string, phrases: Extension): Extension {
  return [
    phrases,
    EditorView.contentAttributes.of({ "aria-label": label, "aria-readonly": "true", tabindex: "0" }),
  ];
}

export default function CodeMirrorDiff({
  documents: { before, after },
  layout,
  beforeLabel,
  afterLabel,
  anchor,
}: {
  documents: DiffDocuments;
  layout: DiffLayout;
  beforeLabel: string;
  afterLabel: string;
  anchor: DiffAnchor | null;
}) {
  const container = useRef<HTMLDivElement>(null);
  const editor = useRef<ActiveDiff | null>(null);
  const appearance = useContext(AppearanceContext);
  const preference = useContext(EditorThemeContext);
  const { id, colorScheme } = editorThemeOptions.find((option) => option.id === preference) ?? appearance;
  const theme = editorThemeExtensions[id];
  const locale = useContext(LocaleContext);
  const fontFamily = useContext(DiffFontContext);
  const phrases = useMemo(() => EditorState.phrases.of({
    "$ unchanged lines": translate(locale, "$ 行未修改"),
    "$ more lines": translate(locale, "另有 $ 行"),
    "Expand $ unchanged lines": translate(locale, "展开 $ 行未修改内容"),
  }), [locale]);
  const beforeLocalization = useMemo(() => localizedEditor(beforeLabel, phrases), [beforeLabel, phrases]);
  const afterLocalization = useMemo(() => localizedEditor(afterLabel, phrases), [afterLabel, phrases]);
  const [themeSlot] = useState(() => new Compartment());
  const [localizationSlot] = useState(() => new Compartment());
  const createExtensions = useEffectEvent(() => ({
    before: [readOnlyEditor, themeSlot.of(theme), localizationSlot.of(beforeLocalization)],
    after: [readOnlyEditor, themeSlot.of(theme), localizationSlot.of(afterLocalization)],
  }));

  useEffect(() => {
    const parent = container.current;
    if (!parent) return;
    const extensions = createExtensions();

    if (layout === "split") {
      const view = createSplitDiffView(parent, {
        before: { doc: before, extensions: extensions.before },
        after: { doc: after, extensions: extensions.after },
      });
      editor.current = { kind: "split", view };
      return () => {
        editor.current = null;
        view.destroy();
      };
    }

    const view = new EditorView({
      parent,
      doc: after,
      extensions: [
        extensions.after,
        lineNumbers(),
        unifiedMergeView({ original: before, mergeControls: false, collapseUnchanged: {} }),
      ],
    });
    editor.current = { kind: "unified", view };
    return () => {
      editor.current = null;
      view.destroy();
    };
  }, [after, before, layout]);

  useLayoutEffect(() => {
    const active = editor.current;
    if (!active) return;

    function reconfigure(view: EditorView, localization: Extension) {
      const effects = [];
      if (themeSlot.get(view.state) !== theme) effects.push(themeSlot.reconfigure(theme));
      if (localizationSlot.get(view.state) !== localization) effects.push(localizationSlot.reconfigure(localization));
      if (effects.length === 0) return;

      const scrollPosition = view.scrollSnapshot();
      view.dispatch({ effects });
      // Changing phrases redraws the document before CodeMirror processes scroll effects.
      view.dispatch({ effects: scrollPosition });
    }

    if (active.kind === "split") {
      reconfigure(active.view.before, beforeLocalization);
      reconfigure(active.view.after, afterLocalization);
      active.view.refresh();
    } else {
      reconfigure(active.view, afterLocalization);
    }
  }, [afterLocalization, beforeLocalization, localizationSlot, theme, themeSlot]);

  useEffect(() => {
    function measureFont() {
      const active = editor.current;
      if (!active) return;

      if (active.kind === "split") {
        active.view.before.requestMeasure();
        active.view.after.requestMeasure();
        active.view.refresh();
      } else {
        active.view.requestMeasure();
      }
    }

    measureFont();
    const fonts = container.current?.ownerDocument.fonts;
    fonts?.addEventListener("loadingdone", measureFont);
    return () => fonts?.removeEventListener("loadingdone", measureFont);
  }, [fontFamily]);

  const beforeLine = anchor?.beforeLine;
  const afterLine = anchor?.afterLine;
  const side = anchor?.side;
  useEffect(() => {
    const active = editor.current;
    if (!active || side === undefined || beforeLine === undefined || afterLine === undefined) return;

    if (active.kind === "split") {
      active.view.reveal(side, side === "before" ? beforeLine : afterLine);
      return;
    }

    const view = active.view;
    const line = view.state.doc.line(Math.min(afterLine, view.state.doc.lines));
    view.dispatch({
      effects: [uncollapseUnchanged.of(line.from), EditorView.scrollIntoView(line.from, { y: "center" })],
    });
  }, [after, afterLine, before, beforeLine, layout, side]);

  return <div ref={container} className="diff-editor" data-editor-theme={id} data-editor-color-scheme={colorScheme} />;
}
