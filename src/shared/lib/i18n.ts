import { createContext, useContext } from "react";
import { englishMessages } from "@/shared/lib/i18n-messages";

export type Locale = "en" | "zh-CN";

type MessageValues = Readonly<Record<string, string | number>>;

export const LocaleContext = createContext<Locale>("en");

const errorPrefixes = [
  ["无法检查仓库目标路径：", "Could not inspect the repository destination: "],
  ["无法运行系统 Git：", "Could not start system Git: "],
  ["与 Git 交换数据失败：", "Could not exchange data with Git: "],
];

const refreshPrompt = "请刷新工作树以核对 Git 操作结果。";

function englishMessage(message: string): string {
  const newline = message.indexOf("\n");
  const heading = newline === -1 ? message : message.slice(0, newline);
  const translated = englishMessages.get(heading);
  if (translated !== undefined) {
    if (newline === -1) return translated;
    // Git appends verbatim stderr. The refresh prompt wraps another Bushlark message.
    const detail = message.slice(newline + 1);
    return translated + "\n" + (heading === refreshPrompt ? englishMessage(detail) : detail);
  }

  for (const [prefix, label] of errorPrefixes) {
    if (message.startsWith(prefix)) return label + message.slice(prefix.length);
  }
  return message;
}

export function translate(locale: Locale, message: string, values?: MessageValues): string {
  const template = locale === "en" ? englishMessage(message) : message;
  if (values === undefined) return template;

  return template.replace(/\{(\w+)\}/g, (placeholder, name: string) => {
    const value = values[name];
    if (value === undefined) return placeholder;
    return typeof value === "number" ? value.toLocaleString(locale) : value;
  });
}

export function useI18n() {
  const locale = useContext(LocaleContext);
  return { locale, t: (message: string, values?: MessageValues) => translate(locale, message, values) };
}
