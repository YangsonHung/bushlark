import { useEffect, useLayoutEffect, type ReactNode } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AppearanceContext, type Appearance } from "@/shared/lib/appearance";
import { EditorThemeContext, type EditorThemePreference } from "@/shared/lib/editor-themes";
import { LocaleContext, type Locale } from "@/shared/lib/i18n";
import { defaultCodeFontStack, DiffFontContext, fontFamilyOptions, fontRegions, type FontPreferences } from "@/shared/lib/typography";

export interface WindowAppearance {
  appearance: Appearance;
  locale: Locale;
  editorTheme: EditorThemePreference;
  fonts: FontPreferences;
}

export function WindowAppearanceProvider({ settings, children }: { settings: WindowAppearance; children: ReactNode }) {
  const { appearance, editorTheme, fonts, locale } = settings;

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = appearance.id;
    document.documentElement.lang = locale;
  }, [appearance.id, locale]);

  useLayoutEffect(() => {
    const { style } = document.documentElement;
    style.setProperty("--font-code", defaultCodeFontStack);
    const interfaceDefault = locale === "zh-CN" ? "system" : "inter";
    for (const { id } of fontRegions) {
      const family = id === "interface" && fonts[id] === "default" ? interfaceDefault : fonts[id];
      const stack = fontFamilyOptions.find((option) => option.id === family)?.stack;
      if (stack) style.setProperty(`--font-${id}`, stack);
      else style.removeProperty(`--font-${id}`);
    }
  }, [fonts, locale]);

  useEffect(() => {
    if (!isTauri()) return;
    void getCurrentWindow().setTheme(appearance.colorScheme).catch((error: unknown) => {
      console.warn("Could not update the window theme.", error);
    });
  }, [appearance.colorScheme]);

  return (
    <LocaleContext value={locale}>
      <AppearanceContext value={appearance}>
        <EditorThemeContext value={editorTheme}>
          <DiffFontContext value={fonts.diff}>{children}</DiffFontContext>
        </EditorThemeContext>
      </AppearanceContext>
    </LocaleContext>
  );
}
