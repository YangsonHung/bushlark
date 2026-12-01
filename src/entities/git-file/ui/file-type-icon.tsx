import { useContext } from "react";
import { FileText } from "lucide-react";
import { fileIconPath } from "@/entities/git-file/lib/file-icon";
import { AppearanceContext } from "@/shared/lib/appearance";

const fileIconUrls = import.meta.glob<string>("./{default_file*,file_type*}.svg", {
  base: "/node_modules/@vscode-icons/vscode-icons-api/icons",
  eager: true,
  exhaustive: true,
  import: "default",
  query: "?no-inline",
});

export default function FileTypeIcon({ name }: { name: string }) {
  const { colorScheme } = useContext(AppearanceContext);
  const iconPath = fileIconPath(name, colorScheme);
  const iconUrl = iconPath === undefined ? undefined : fileIconUrls["./" + iconPath.slice(iconPath.lastIndexOf("/") + 1)];
  if (iconUrl === undefined) return <FileText size={14} aria-hidden="true" />;
  return <img className="file-row-icon" src={iconUrl} width={14} height={14} alt="" />;
}
