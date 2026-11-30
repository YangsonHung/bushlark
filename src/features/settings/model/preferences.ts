import { appearanceOptions, readAppearance } from "@/shared/lib/appearance";
import type { DiffPlacement } from "@/shared/lib/diff-placement";
import { editorThemeOptions } from "@/shared/lib/editor-themes";
import { defaultFonts, fontFamilyOptions, fontRegions, type FontPreferences } from "@/shared/lib/typography";
import type { WindowAppearance } from "@/shared/lib/window-appearance";

export interface Preferences extends WindowAppearance {
  diffPlacement: DiffPlacement;
}

const preferenceKey = "bushlark.settings";

function readFonts(value: unknown): FontPreferences {
  const fonts = { ...defaultFonts };
  if (typeof value !== "object" || value === null) return fonts;

  for (const { id } of fontRegions) {
    const saved: unknown = Reflect.get(value, id);
    fonts[id] = fontFamilyOptions.find((family) => family.id === saved)?.id ?? defaultFonts[id];
  }
  return fonts;
}

export function readPreferences(): Preferences {
  const defaults: Preferences = {
    appearance: readAppearance(),
    locale: "en",
    editorTheme: "follow-appearance",
    fonts: { ...defaultFonts },
    diffPlacement: "tab",
  };
  try {
    const value: unknown = JSON.parse(localStorage.getItem(preferenceKey) ?? "null");
    if (typeof value !== "object" || value === null) return defaults;
    const appearanceId = "appearance" in value ? value.appearance : undefined;
    const themeId = "editorTheme" in value ? value.editorTheme : undefined;
    return {
      appearance: appearanceOptions.find(({ id }) => id === appearanceId) ?? defaults.appearance,
      locale: "locale" in value && value.locale === "zh-CN" ? "zh-CN" : "en",
      editorTheme: editorThemeOptions.find(({ id }) => id === themeId)?.id ?? defaults.editorTheme,
      fonts: "fonts" in value ? readFonts(value.fonts) : defaults.fonts,
      diffPlacement: "diffPlacement" in value && value.diffPlacement === "window" ? "window" : "tab",
    };
  } catch {
    return defaults;
  }
}

export function savePreferences({ appearance, locale, editorTheme, fonts, diffPlacement }: Preferences) {
  try {
    localStorage.setItem(preferenceKey, JSON.stringify({ appearance: appearance.id, locale, editorTheme, fonts, diffPlacement }));
  } catch (error) {
    console.warn("Could not save preferences.", error);
  }
}
