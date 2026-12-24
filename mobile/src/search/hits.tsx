import type { FoundHit } from "@misty/work/search/search_types";
import { FileKindMark, Icon, TaskStatusMark } from "@misty/ui-native";
import { ListTodo, MessageCircle, type LucideIcon } from "lucide-react-native";
import type { ReactNode } from "react";
import { Face } from "@/chats/Face";
import { kindOf } from "@/library/kinds";
import { useChats } from "@/model/chat_store";
import { useTasks } from "@/model/task_store";
import type { PagesNavigation } from "@/shell/pages";

export type Go = (navigation: PagesNavigation) => void;

/** Something the phone's search found. */
export type PhoneHit = FoundHit & {
  mark: ReactNode;
  /** Gives where it opens. A chat that has to be made first takes a moment, and can fail. */
  open: () => Go | Promise<Go>;
  /** Another page it can open on, such as the Editor. */
  elsewhere?: { label: string; go: Go };
  /** Opens the same thing in Misty on a computer. */
  link?: string;
  /** What is known about it, shown before it is opened. */
  facts?: { label: string; value: string }[];
  /** Given for a message, which is shown with the ones around it. */
  message?: { spaceId: string; id: string };
};

/** What can be searched on its own. The desktop's kinds, called what the phone's tabs are called. */
export const searchKinds = [
  { kind: "all", label: "All", empty: "Nothing opened from here yet" },
  { kind: "workspaces", label: "Work", empty: "No conversations yet" },
  { kind: "chats", label: "Chats", empty: "Search channels, groups, people and Bots" },
  { kind: "messages", label: "Messages", empty: "Search messages in every Space" },
  { kind: "space", label: "Tasks and Library", empty: "No tasks or files yet" },
  { kind: "files", label: "Files", empty: "Search your own files and your workspaces" },
  { kind: "settings", label: "Settings", empty: "Search settings, memory and skills" },
] as const;

export type PhoneSearchKind = (typeof searchKinds)[number]["kind"];

export const glyph = (icon: LucideIcon) => <Icon icon={icon} color="cream-muted" />;
export const fileMark = (name: string) => <FileKindMark kind={kindOf(name)} bare />;

/** A task's status. One this phone hasn't read, such as a finished one, gets a plain glyph. */
export function TaskMark({ id }: { id: string }) {
  const status = useTasks((state) => state.tasks.find((task) => task.id === id)?.status);
  return status ? <TaskStatusMark status={status} bare /> : glyph(ListTodo);
}

export function AuthorFace({ id }: { id?: string }) {
  const person = useChats((state) => state.people.find((item) => item.id === id));
  return person ? <Face person={person} size="sm" /> : glyph(MessageCircle);
}
