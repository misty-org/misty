import { viewHolds } from "@misty/work/tasks/task_display";
import { BottomSheet, Button, Icon, OptionRow, SectionHeading } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { FolderCog, ListTodo, Plus } from "lucide-react-native";
import type { ReactNode } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { inScope, isActive, useTasks, type TaskScope } from "@/model/task_store";
import type { PagesNavigation } from "@/shell/pages";
import { TeamMark } from "../TeamMark";

/** Which tasks the page is about: those of every Space, or one team's. */
export function ScopeSheet({ open, onClose, onPick }: { open: boolean; onClose: () => void; onPick: (scope: TaskScope) => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { teams, scope } = useTasks();
  const spaces = useChats((state) => state.spaces);
  // Counted only while it shows, as there can be thousands.
  const waiting = useTasks((state) => (open ? state.tasks : undefined))?.filter((task) => viewHolds("active", task, "") && !task.archived_at);
  const active = teams.filter(isActive);
  const go = (page: "Teams" | "NewTeam") => {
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
      {choice("all", "All teams", <Icon icon={ListTodo} color="cream-muted" />)}
      {spaces.map((space) => {
        const inside = active.filter((item) => item.space_id === space.id);
        return inside.length ? (
          <View key={space.id}>
            <SectionHeading title={space.name} />
            {inside.map((item) => choice(item.id, item.name, <TeamMark id={item.id} />))}
          </View>
        ) : null;
      })}
      <SectionHeading title="Teams" />
      <OptionRow label="New team" mark={<Icon icon={Plus} color="cream-muted" />} onPress={() => go("NewTeam")} />
      <OptionRow label="Manage teams" mark={<Icon icon={FolderCog} color="cream-muted" />} onPress={() => go("Teams")} />
    </BottomSheet>
  );
}
