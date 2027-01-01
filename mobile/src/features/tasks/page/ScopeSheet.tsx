import { viewHolds } from "@misty/core/tasks/taskDisplay";
import { BottomSheet, Button, Icon, OptionRow, SectionHeading } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { FolderCog, ListTodo, Plus } from "lucide-react-native";
import type { ReactNode } from "react";
import { useChats } from "@/state/chatStore";
import { inScope, teamsOf, useTasks, type TaskScope } from "@/state/taskStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { TeamMark } from "../TeamMark";

/** Which tasks the page is about: those of the whole Space, or one team's. */
export function ScopeSheet(props: {
  open: boolean;
  onClose: () => void;
  onPick: (scope: TaskScope) => void;
}) {
  if (!props.open) return null;
  return <OpenScopeSheet {...props} />;
}

function OpenScopeSheet({
  open,
  onClose,
  onPick,
}: {
  open: boolean;
  onClose: () => void;
  onPick: (scope: TaskScope) => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const teams = useTasks((state) => state.teams);
  const scope = useTasks((state) => state.scope);
  const spaceId = useChats((state) => state.spaceId);
  // Counted only while it shows, as there can be thousands.
  const waiting = useTasks((state) => state.tasks).filter(
    (task) => viewHolds("active", task, "") && !task.archived_at,
  );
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
    <BottomSheet
      open={open}
      onClose={onClose}
      label="Show"
      footer={
        <Button
          size="lg"
          variant="secondary"
          label="Cancel"
          onPress={onClose}
          className="mx-3 mt-2"
        />
      }
    >
      {choice(spaceId, "All teams", <Icon icon={ListTodo} color="cream-muted" />)}
      <SectionHeading title="Teams" />
      {teamsOf(spaceId, teams).map((item) => choice(item.id, item.name, <TeamMark id={item.id} />))}
      <OptionRow
        label="New team"
        mark={<Icon icon={Plus} color="cream-muted" />}
        onPress={() => go("NewTeam")}
      />
      <OptionRow
        label="Manage teams"
        mark={<Icon icon={FolderCog} color="cream-muted" />}
        onPress={() => go("Teams")}
      />
    </BottomSheet>
  );
}
