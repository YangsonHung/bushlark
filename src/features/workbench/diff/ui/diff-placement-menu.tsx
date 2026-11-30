import type { ReactElement } from "react";
import { AppWindow, Ellipsis, PanelsTopLeft } from "lucide-react";
import { ContextMenu, DropdownMenu } from "radix-ui";
import type { DiffPlacement } from "@/shared/lib/diff-placement";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

export function DiffPlacementMenu({ placement, onMove }: { placement: DiffPlacement; onMove: () => void }) {
  const { t } = useI18n();
  const MoveIcon = placement === "tab" ? AppWindow : PanelsTopLeft;
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <Button
          variant="quiet"
          className="diff-placement-trigger"
          aria-label={t("Diff 显示方式")}
          title={t("Diff 显示方式")}
        >
          <Ellipsis size={16} aria-hidden="true" />
        </Button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content className="menu-popover" align="end" sideOffset={5}>
          <DropdownMenu.Item className="menu-radio-item" onSelect={onMove}>
            <MoveIcon size={13} className="menu-radio-check" aria-hidden="true" />
            {t(placement === "tab" ? "在新窗口中打开 Diff" : "在编辑器标签页中打开 Diff")}
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

export function DiffTabContextMenu({ children, onMove }: { children: ReactElement; onMove: () => void }) {
  const { t } = useI18n();
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content className="menu-popover">
          <ContextMenu.Item className="menu-radio-item" onSelect={onMove}>
            <AppWindow size={13} className="menu-radio-check" aria-hidden="true" />
            {t("在新窗口中打开 Diff")}
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
