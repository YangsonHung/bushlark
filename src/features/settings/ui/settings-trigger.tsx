import { Settings } from "lucide-react";
import { Dialog } from "radix-ui";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

export function SettingsTrigger({ className, disabled }: { className?: string; disabled: boolean }) {
  const { t } = useI18n();
  return (
    <Dialog.Trigger asChild>
      <Button variant="quiet" className={className} disabled={disabled} aria-keyshortcuts="Meta+,">
        <Settings size={16} aria-hidden="true" />
        {t("设置")}
      </Button>
    </Dialog.Trigger>
  );
}
