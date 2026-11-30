import { useI18n, type Locale } from "@/shared/lib/i18n";

function dateTimeFormats(locale: Locale) {
  return {
    full: new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "medium",
    }),
    short: new Intl.DateTimeFormat(locale, {
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
    }),
  };
}

const formats = {
  en: dateTimeFormats("en"),
  "zh-CN": dateTimeFormats("zh-CN"),
};

export function CommitTime({ timestamp, compact = false }: { timestamp: number; compact?: boolean }) {
  const { locale } = useI18n();
  const date = new Date(timestamp * 1_000);
  const { full, short } = formats[locale];
  const label = full.format(date);
  return <time dateTime={date.toISOString()} title={label}>{compact ? short.format(date) : label}</time>;
}
