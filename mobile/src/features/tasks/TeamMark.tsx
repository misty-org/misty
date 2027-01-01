import { Icon, projectIcons } from "@misty-ui/mobile";
import { FolderKanban } from "lucide-react-native";
import { useSetup } from "@/state/taskStore";

/** The icon a team was given, or the one of any team. */
export function TeamMark({ id, size }: { id?: string; size?: "detail" }) {
  const icon = useSetup(id)?.icon;
  return (
    <Icon icon={(icon && projectIcons[icon]) || FolderKanban} size={size} color="cream-muted" />
  );
}
