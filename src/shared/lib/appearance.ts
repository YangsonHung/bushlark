import { createContext } from "react";

export const appearanceOptions = [
  { id: "darcula", label: "Darcula", colorScheme: "dark" },
  { id: "vscode-dark", label: "VS Code 深色", colorScheme: "dark" },
  { id: "vscode-light", label: "VS Code 浅色", colorScheme: "light" },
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
