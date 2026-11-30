import { Check, ChevronDown, GitBranch } from "lucide-react";
import { DropdownMenu } from "radix-ui";
import type { HistoryRef } from "@/shared/api/git";
import { referenceGroups, type ReferenceState } from "@/features/workbench/history/ui/references-pane";
import { useI18n } from "@/shared/lib/i18n";
import { Button } from "@/shared/ui/button";

export function HistoryScopeMenu({ references, scope, onSelect }: {
  references: ReferenceState;
  scope: HistoryRef | null;
  onSelect: (scope: HistoryRef | null) => void;
}) {
  const { t } = useI18n();
  const label = scope?.name ?? "HEAD";
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <Button className="history-scope" variant="quiet" aria-label={t("历史范围：{ref}", { ref: label })} title={t("历史范围：{ref}", { ref: label })}>
          <GitBranch size={13} aria-hidden="true" />
          <span>{label}</span>
          <ChevronDown size={12} aria-hidden="true" />
        </Button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content className="menu-popover history-scope-popover" align="start" sideOffset={5}>
          <DropdownMenu.RadioGroup
            value={scope?.id ?? ""}
            onValueChange={(id) => {
              if (id === "") onSelect(null);
              else if (references.kind === "ready") {
                const ref = references.refs.find((entry) => entry.id === id);
                if (ref) onSelect(ref);
              }
            }}
          >
            <DropdownMenu.RadioItem value="" className="menu-radio-item">
              <DropdownMenu.ItemIndicator className="menu-radio-check"><Check size={13} /></DropdownMenu.ItemIndicator>
              HEAD
            </DropdownMenu.RadioItem>
            {references.kind === "loading" && (
              <DropdownMenu.Label className="scope-menu-label" role="status">{t("正在读取引用")}</DropdownMenu.Label>
            )}
            {references.kind === "error" && (
              <DropdownMenu.Label className="scope-menu-label scope-menu-error" role="alert">
                {t(references.message)}
              </DropdownMenu.Label>
            )}
            {references.kind === "ready" && referenceGroups.map(({ kind, label: groupLabel }) => {
              const refs = references.refs.filter((ref) => ref.kind === kind);
              return refs.length > 0 && (
                <div key={kind}>
                  <DropdownMenu.Separator className="scope-menu-separator" />
                  <DropdownMenu.Label className="scope-menu-label">{t(groupLabel)}</DropdownMenu.Label>
                  {refs.map((ref) => (
                    <DropdownMenu.RadioItem key={ref.id} value={ref.id} title={ref.name} className="menu-radio-item">
                      <DropdownMenu.ItemIndicator className="menu-radio-check"><Check size={13} /></DropdownMenu.ItemIndicator>
                      {ref.name}
                    </DropdownMenu.RadioItem>
                  ))}
                </div>
              );
            })}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
