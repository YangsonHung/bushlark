import { useId, useState, type FormEvent, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";
import { Popover } from "radix-ui";
import type { HistoryFilters } from "@/shared/api/git";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

function FilterPopover({ label, value, children }: {
  label: string;
  value?: string;
  children: (close: () => void) => ReactNode;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <Button
          variant="quiet"
          className="history-filter"
          data-active={value !== undefined}
          title={value === undefined ? label : label + " " + value}
        >
          <span>{label}</span>
          {value !== undefined && <span className="history-filter-value">{value}</span>}
          <ChevronDown size={12} aria-hidden="true" />
        </Button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="menu-popover history-filter-popover" align="start" sideOffset={5} aria-label={label}>
          {children(() => setOpen(false))}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function FilterActions({ canClear, onClear }: { canClear: boolean; onClear: () => void }) {
  const { t } = useI18n();
  return (
    <div className="history-filter-actions">
      {canClear && <Button variant="quiet" onClick={onClear}>{t("清除")}</Button>}
      <Button type="submit" variant="primary">{t("应用")}</Button>
    </div>
  );
}

function TextFilterForm({ label, placeholder, value, onApply }: {
  label: string;
  placeholder: string;
  value?: string;
  onApply: (value: string | undefined) => void;
}) {
  const [draft, setDraft] = useState(value ?? "");
  return (
    <form onSubmit={(event) => {
      event.preventDefault();
      onApply(draft === "" ? undefined : draft);
    }}>
      <input
        className="history-filter-input"
        type="text"
        aria-label={label}
        placeholder={placeholder}
        value={draft}
        onChange={({ currentTarget }) => setDraft(currentTarget.value)}
      />
      <FilterActions canClear={value !== undefined} onClear={() => onApply(undefined)} />
    </form>
  );
}

function dateInputValue(timestamp: number | undefined): string {
  if (timestamp === undefined) return "";
  const date = new Date(timestamp * 1000);
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return [date.getFullYear(), month, day].join("-");
}

function DateFilterForm({ since, until, onApply }: {
  since?: number;
  until?: number;
  onApply: (dates: Pick<HistoryFilters, "since" | "until">) => void;
}) {
  const { t } = useI18n();
  const id = useId();
  const [start, setStart] = useState(() => dateInputValue(since));
  const [end, setEnd] = useState(() => dateInputValue(until));
  const [invalid, setInvalid] = useState(false);

  function apply(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const from = start ? Date.parse(start + "T00:00:00") / 1000 : undefined;
    const to = end ? Date.parse(end + "T23:59:59") / 1000 : undefined;
    if ((from !== undefined && !Number.isFinite(from)) ||
      (to !== undefined && !Number.isFinite(to)) ||
      (from !== undefined && to !== undefined && from > to)) {
      setInvalid(true);
      return;
    }
    onApply({ since: from, until: to });
  }

  return (
    <form onSubmit={apply}>
      <label className="history-filter-date" htmlFor={id + "-start"}>
        {t("起始日期")}
        <input
          id={id + "-start"}
          className="history-filter-input"
          type="date"
          value={start}
          onChange={({ currentTarget }) => { setStart(currentTarget.value); setInvalid(false); }}
        />
      </label>
      <label className="history-filter-date" htmlFor={id + "-end"}>
        {t("结束日期")}
        <input
          id={id + "-end"}
          className="history-filter-input"
          type="date"
          value={end}
          onChange={({ currentTarget }) => { setEnd(currentTarget.value); setInvalid(false); }}
        />
      </label>
      {invalid && <p className="history-filter-error" role="alert">{t("请选择有效的日期范围。")}</p>}
      <FilterActions
        canClear={since !== undefined || until !== undefined}
        onClear={() => onApply({ since: undefined, until: undefined })}
      />
    </form>
  );
}

export function HistoryFilterBar({ filters, onChange }: {
  filters: HistoryFilters | null;
  onChange: (filters: HistoryFilters) => void;
}) {
  const { locale, t } = useI18n();
  const { author, since, until, path } = filters ?? {};
  let dateRange: string | undefined;
  if (since !== undefined || until !== undefined) {
    const format = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
    if (since !== undefined && until !== undefined) {
      dateRange = t("{start} 至 {end}", { start: format.format(since * 1_000), end: format.format(until * 1_000) });
    } else if (since !== undefined) {
      dateRange = t("{date} 起", { date: format.format(since * 1_000) });
    } else if (until !== undefined) {
      dateRange = t("截至 {date}", { date: format.format(until * 1_000) });
    }
  }

  return (
    <>
      <FilterPopover label={t("作者")} value={author}>
        {(close) => (
          <TextFilterForm
            label={t("作者")}
            value={author}
            placeholder={t("姓名或邮箱")}
            onApply={(value) => {
              onChange({ ...filters, author: value?.trim() || undefined });
              close();
            }}
          />
        )}
      </FilterPopover>
      <FilterPopover label={t("日期")} value={dateRange}>
        {(close) => (
          <DateFilterForm
            since={since}
            until={until}
            onApply={(dates) => {
              onChange({ ...filters, ...dates });
              close();
            }}
          />
        )}
      </FilterPopover>
      <FilterPopover label={t("路径")} value={path}>
        {(close) => (
          <TextFilterForm
            label={t("路径")}
            value={path}
            placeholder={t("仓库内的文件或目录")}
            onApply={(value) => {
              onChange({ ...filters, path: value });
              close();
            }}
          />
        )}
      </FilterPopover>
    </>
  );
}
