import { createContext } from "react";

export const fontRegions = [
  { id: "interface", label: "界面" },
  { id: "launcher", label: "仓库启动器" },
  { id: "sidebar", label: "分支和变更侧栏" },
  { id: "history", label: "提交记录" },
  { id: "details", label: "提交详情" },
  { id: "diff", label: "差异" },
] as const;

export type FontRegion = (typeof fontRegions)[number]["id"];

const cjkFallback = '"PingFang SC", "Hiragino Sans", "Apple SD Gothic Neo", "Microsoft YaHei"';
const systemStack = `-apple-system, BlinkMacSystemFont, system-ui, ${cjkFallback}, sans-serif`;
const menloStack = `Menlo, "SFMono-Regular", ${cjkFallback}, monospace`;

export const defaultCodeFontStack = `"JetBrains Mono", ${menloStack}`;

export const fontFamilyOptions = [
  { id: "default", label: "默认字体", stack: null },
  { id: "inter", label: "Inter", stack: `"Inter", ${systemStack}` },
  { id: "jetbrains-mono", label: "JetBrains Mono", stack: defaultCodeFontStack },
  { id: "system", label: "系统字体", stack: systemStack },
  { id: "menlo", label: "Menlo", stack: menloStack },
  { id: "avenir-next", label: "Avenir Next", stack: `"Avenir Next", ${systemStack}` },
] as const;

export type FontFamily = (typeof fontFamilyOptions)[number]["id"];
export type FontPreferences = Record<FontRegion, FontFamily>;

export const defaultFonts: Readonly<FontPreferences> = {
  interface: "default",
  launcher: "default",
  sidebar: "default",
  history: "default",
  details: "default",
  diff: "default",
};

export const DiffFontContext = createContext<FontFamily>("default");
