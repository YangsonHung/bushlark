import type { ComponentProps } from "react";
import { SettingsTrigger } from "@/features/settings";
import { Workbench } from "@/widgets/workbench";

type WorkbenchPageProps = Omit<ComponentProps<typeof Workbench>, "windowActions">;

export function WorkbenchPage(props: WorkbenchPageProps) {
  return (
    <Workbench
      {...props}
      windowActions={<SettingsTrigger className="brand-action" disabled={props.closing ?? false} />}
    />
  );
}
