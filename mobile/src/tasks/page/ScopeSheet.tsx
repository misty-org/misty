import { taskIsOpen } from "@misty/work/tasks/task_types";
import { BottomSheet, Button, Icon, OptionRow, SectionHeading } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { CircleUserRound, FolderCog, ListTodo, Plus } from "lucide-react-native";
import type { ReactNode } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { inScope, isActive, useTasks, type TaskScope } from "@/model/task_store";
import type { PagesNavigation } from "@/shell/pages";
import { ProjectMark } from "../ProjectMark";

/** Which tasks the page is about: the person's own, everyone's, or one project's. */
export function ScopeSheet({ open, onClose, onPick }: { open: boolean; onClose: () => void; onPick: (scope: TaskScope) => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { projects, scope } = useTasks();
  const spaces = useChats((state) => state.spaces);
  // Counted only while it shows, as there can be thousands.
  const waiting = useTasks((state) => (open ? state.tasks : undefined))?.filter((task) => taskIsOpen(task) && !task.archived_at && task.status !== "backlog");
  const active = projects.filter(isActive);
  const go = (page: "Projects" | "NewProject") => {
    onClose();
    navigation.navigate(page);
  };
  const choice = (value: TaskScope, label: string, mark: ReactNode) => (
    <OptionRow
      key={value}
      label={label}
      detail={String(waiting?.filter((task) => inScope(task, value)).length || "")}
      mark={mark}
      selected={value === scope}
      onPress={() => {
        onClose();
        onPick(value);
      }}
    />
  );
  return (
    <BottomSheet open={open} onClose={onClose} label="Show" footer={<Button size="lg" variant="secondary" label="Cancel" onPress={onClose} className="mx-3 mt-2" />}>
      {choice("mine", "My tasks", <Icon icon={CircleUserRound} color="cream-muted" />)}
      {choice("all", "All tasks", <Icon icon={ListTodo} color="cream-muted" />)}
      {spaces.map((space) => {
        const inside = active.filter((item) => item.space_id === space.id);
        return inside.length ? (
          <View key={space.id}>
            <SectionHeading title={space.name} />
            {inside.map((item) => choice(item.id, item.name, <ProjectMark id={item.id} />))}
          </View>
        ) : null;
      })}
      <SectionHeading title="Projects" />
      <OptionRow label="New project" mark={<Icon icon={Plus} color="cream-muted" />} onPress={() => go("NewProject")} />
      <OptionRow label="Manage projects" mark={<Icon icon={FolderCog} color="cream-muted" />} onPress={() => go("Projects")} />
    </BottomSheet>
  );
}
