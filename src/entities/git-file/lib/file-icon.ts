import manifest from "@vscode-icons/vscode-icons-api/manifests/v1/vsicons-icon-api.json" with { type: "json" };
import type { Appearance } from "@/shared/lib/appearance";

type FileIconTable = typeof manifest.files | typeof manifest.light.files;

function indexFileIcons(files: FileIconTable) {
  return {
    names: new Map(Object.entries(files.filenames)),
    suffixes: new Map(Object.entries(files.extensions).map(([suffix, path]) => [suffix.toLocaleLowerCase(), path])),
    fallback: files._default || manifest.files._default,
  };
}

const icons = {
  dark: indexFileIcons(manifest.files),
  light: indexFileIcons(manifest.light.files),
};

export function fileIconPath(name: string, theme: Appearance["colorScheme"]): string | undefined {
  if (name.trim() === "") return undefined;

  const { names, suffixes, fallback } = icons[theme];
  const normalized = name.toLocaleLowerCase();
  const exact = names.get(name) ?? names.get(normalized);
  if (exact !== undefined) return exact;

  for (let dot = normalized.indexOf("."); dot !== -1; dot = normalized.indexOf(".", dot + 1)) {
    const match = suffixes.get(normalized.slice(dot + 1));
    if (match !== undefined) return match;
  }
  return fallback;
}
