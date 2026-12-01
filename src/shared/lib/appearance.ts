import { createContext } from "react";

export const appearanceOptions = [
  { id: "darcula", label: "Darcula", colorScheme: "dark" },
  { id: "vscode-dark", label: "VS Code 深色", colorScheme: "dark" },
  { id: "vscode-light", label: "VS Code 浅色", colorScheme: "light" },
  { id: "intellij-light", label: "IntelliJ Light", colorScheme: "light" },
  { id: "intellij-dark", label: "IntelliJ Dark", colorScheme: "dark" },
  { id: "github-light", label: "GitHub Primer Light", colorScheme: "light" },
  { id: "github-dark", label: "GitHub Primer Dark", colorScheme: "dark" },
  { id: "catppuccin-latte", label: "Catppuccin Latte", colorScheme: "light" },
  { id: "catppuccin-mocha", label: "Catppuccin Mocha", colorScheme: "dark" },
  { id: "rose-pine-dawn", label: "Rosé Pine Dawn", colorScheme: "light" },
  { id: "solarized-light", label: "Solarized Light", colorScheme: "light" },
  { id: "solarized-dark", label: "Solarized Dark", colorScheme: "dark" },
] as const;

export type Appearance = (typeof appearanceOptions)[number];
const defaultAppearance = appearanceOptions[0];
const preferenceKey = "bushlark.theme";

export const AppearanceContext = createContext<Appearance>(defaultAppearance);

export function readAppearance(): Appearance {
  try {
    const stored = localStorage.getItem(preferenceKey);
    return appearanceOptions.find((option) => option.id === stored) ?? defaultAppearance;
  } catch {
    return defaultAppearance;
  }
}
