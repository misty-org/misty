import { ListTodo, MessageCircle, type LucideIcon } from "lucide-react";
import type { SpaceSearchHit } from "@/features/spaces";

export const icon = (Icon: LucideIcon) => <Icon aria-hidden />;

export const spaceIcons: Record<SpaceSearchHit["kind"], LucideIcon> = {
  message: MessageCircle,
  task: ListTodo,
};

export const spaceGroups: Record<SpaceSearchHit["kind"], string> = {
  message: "Messages",
  task: "Tasks",
};
