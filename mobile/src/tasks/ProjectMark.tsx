import { Icon, projectIcons } from "@misty/ui-native";
import { Box } from "lucide-react-native";
import { useProject } from "@/model/task_store";

/** The icon a project was given, or the one of any project. */
export function ProjectMark({ id, size }: { id?: string; size?: "detail" }) {
  const icon = useProject(id)?.icon;
  return <Icon icon={(icon && projectIcons[icon]) || Box} size={size} color="cream-muted" />;
}
