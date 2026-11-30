import { FileDiff, Languages, Palette, Search, Type } from "lucide-react";
import { Dialog } from "radix-ui";
import { useId, useState } from "react";
import type { Preferences } from "@/features/settings/model/preferences";
import { appearanceOptions } from "@/shared/lib/appearance";
import { editorThemeOptions } from "@/shared/lib/editor-themes";
import { translate, useI18n, type Locale } from "@/shared/lib/i18n";
import { fontFamilyOptions, fontRegions } from "@/shared/lib/typography";
import { Button } from "@/shared/ui/button";
import "@/features/settings/ui/settings-dialog.css";

const settingsSections = [
  { id: "appearance", label: "外观", icon: Palette, terms: ["Appearance", "Theme", "界面主题", "Diff 主题"] },
  { id: "diff", label: "差异", icon: FileDiff, terms: ["Open Diff as Editor Tab", "Separate window", "独立窗口", "编辑器标签页"] },
  { id: "fonts", label: "字体", icon: Type, terms: [] },
  { id: "language", label: "语言", icon: Languages, terms: ["Language", "English", "简体中文", "中文"] },
] as const;

const languages = [
  { id: "en", label: "English" },
  { id: "zh-CN", label: "简体中文" },
] as const satisfies readonly { id: Locale; label: string }[];

type SectionId = (typeof settingsSections)[number]["id"];

export function SettingsDialog({
  preferences,
  dirty,
  onChange,
  onApply,
  onConfirm,
  onCloseAutoFocus,
}: {
  preferences: Preferences;
  dirty: boolean;
  onChange: (preferences: Preferences) => void;
  onApply: () => void;
  onConfirm: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const [query, setQuery] = useState("");
  const [selectedSection, setSelectedSection] = useState<SectionId>("appearance");
  const { t } = useI18n();
  const headingId = useId();
  const themeId = useId();
  const editorThemeId = useId();
  const languageId = useId();
  const fontId = useId();
  const searchTerm = query.trim().toLowerCase();
  const matchingSections = settingsSections.filter(({ id, label, terms }) => {
    const names = [label, t(label), ...terms];
    if (id === "appearance") {
      names.push(...appearanceOptions.map(({ label }) => label), ...editorThemeOptions.map(({ label }) => label));
    }
    if (id === "fonts") {
      names.push(translate("en", label));
      for (const option of [...fontRegions, ...fontFamilyOptions]) {
        names.push(option.label, translate("en", option.label));
      }
    }
    return names.some((name) => name.toLowerCase().includes(searchTerm));
  });
  const active = matchingSections.find(({ id }) => id === selectedSection) ?? matchingSections[0];

  return (
    <Dialog.Portal>
      <Dialog.Overlay className="dialog-overlay" />
      <Dialog.Content
        className="settings-dialog"
        aria-describedby={undefined}
        onInteractOutside={(event) => event.preventDefault()}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <header className="settings-header">
          <Dialog.Title>{t("设置")}</Dialog.Title>
        </header>
        <div className="settings-body">
          <aside className="settings-sidebar">
            <label className="settings-search">
              <Search size={14} aria-hidden="true" />
              <input
                type="search"
                aria-label={t("搜索设置")}
                placeholder={t("搜索设置")}
                value={query}
                onChange={(event) => setQuery(event.currentTarget.value)}
              />
            </label>
            <nav aria-label={t("设置分类")}>
              {matchingSections.map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  type="button"
                  className="settings-section"
                  aria-current={id === active?.id ? "page" : undefined}
                  onClick={() => setSelectedSection(id)}
                >
                  <Icon size={16} aria-hidden="true" />
                  {t(label)}
                </button>
              ))}
            </nav>
          </aside>
          {active?.id === "appearance" && (
            <section className="settings-pane" aria-labelledby={headingId}>
              <h3 id={headingId}>{t("外观")}</h3>
              <div className="settings-field">
                <label htmlFor={themeId}>{t("界面主题")}</label>
                <select
                  id={themeId}
                  value={preferences.appearance.id}
                  onChange={(event) => {
                    const option = appearanceOptions.find(({ id }) => id === event.currentTarget.value);
                    if (option) onChange({ ...preferences, appearance: option });
                  }}
                >
                  {appearanceOptions.map(({ id, label }) => <option key={id} value={id}>{t(label)}</option>)}
                </select>
              </div>
              <div className="settings-field">
                <label htmlFor={editorThemeId}>{t("Diff 主题")}</label>
                <select
                  id={editorThemeId}
                  value={preferences.editorTheme}
                  onChange={(event) => {
                    const id = event.currentTarget.value;
                    const option = editorThemeOptions.find((entry) => entry.id === id);
                    if (id === "follow-appearance" || option) {
                      onChange({ ...preferences, editorTheme: option?.id ?? "follow-appearance" });
                    }
                  }}
                >
                  <option value="follow-appearance">{t("跟随界面主题")}</option>
                  {(["dark", "light"] as const).map((scheme) => (
                    <optgroup key={scheme} label={t(scheme === "dark" ? "深色" : "浅色")}>
                      {editorThemeOptions.filter(({ colorScheme }) => colorScheme === scheme)
                        .map(({ id, label }) => <option key={id} value={id}>{label}</option>)}
                    </optgroup>
                  ))}
                </select>
              </div>
            </section>
          )}
          {active?.id === "diff" && (
            <section className="settings-pane" aria-labelledby={headingId}>
              <h3 id={headingId}>{t("差异")}</h3>
              <div className="settings-field">
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={preferences.diffPlacement === "tab"}
                    onChange={(event) => onChange({
                      ...preferences,
                      diffPlacement: event.currentTarget.checked ? "tab" : "window",
                    })}
                  />
                  {t("在编辑器标签页中打开 Diff")}
                </label>
              </div>
            </section>
          )}
          {active?.id === "fonts" && (
            <section className="settings-pane" aria-labelledby={headingId}>
              <h3 id={headingId}>{t("字体")}</h3>
              <div className="settings-fonts">
                {fontRegions.map(({ id, label }) => (
                  <div key={id} className="settings-field">
                    <label htmlFor={`${fontId}-${id}`}>{t(label)}</label>
                    <select
                      id={`${fontId}-${id}`}
                      name={`font-${id}`}
                      value={preferences.fonts[id]}
                      onChange={(event) => {
                        const family = fontFamilyOptions.find((option) => option.id === event.currentTarget.value);
                        if (family) onChange({ ...preferences, fonts: { ...preferences.fonts, [id]: family.id } });
                      }}
                    >
                      {fontFamilyOptions.map((family) => (
                        <option key={family.id} value={family.id}>{t(family.label)}</option>
                      ))}
                    </select>
                  </div>
                ))}
              </div>
            </section>
          )}
          {active?.id === "language" && (
            <section className="settings-pane" aria-labelledby={headingId}>
              <h3 id={headingId}>{t("语言")}</h3>
              <div className="settings-field">
                <label htmlFor={languageId}>{t("界面语言")}</label>
                <select
                  id={languageId}
                  value={preferences.locale}
                  onChange={(event) => {
                    const locale = languages.find(({ id }) => id === event.currentTarget.value)?.id;
                    if (locale) onChange({ ...preferences, locale });
                  }}
                >
                  {languages.map(({ id, label }) => <option key={id} value={id}>{label}</option>)}
                </select>
              </div>
            </section>
          )}
          {!active && <p className="settings-empty" role="status">{t("没有匹配的设置")}</p>}
        </div>
        <footer className="settings-actions">
          <Button onClick={onApply} disabled={!dirty}>{t("应用")}</Button>
          <Dialog.Close asChild><Button>{t("取消")}</Button></Dialog.Close>
          <Button variant="primary" onClick={onConfirm}>{t("确定")}</Button>
        </footer>
      </Dialog.Content>
    </Dialog.Portal>
  );
}
