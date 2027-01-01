import { tagToneName } from "@misty-ui/shared/tasks";
import { taskIsOpen, type TaskLabel } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  afterSheet,
  BottomSheet,
  ConfirmSheet,
  EmptyState,
  GroupRow,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  RowGroup,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Pencil, Plus, Trash2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useChats } from "@/state/chatStore";
import { tasksApi, useTasks } from "@/state/taskStore";
import type { Pages } from "@/app/shell/pages";
import { LabelForm } from "@/features/tasks/LabelForm";
import { ToneMark } from "@/features/tasks/ToneMark";

/** A Space's labels, which sort tasks across all its teams. */
export function LabelsScreen({ route, navigation }: NativeStackScreenProps<Pages, "Labels">) {
  const { spaceId } = route.params;
  const { ready, problem, labels: all, tasks, load } = useTasks();
  const space = useChats((state) => state.spaces.find((item) => item.id === spaceId));
  const { bottom } = useSafeAreaInsets();
  const [held, setHeld] = useState<{ label?: TaskLabel; step?: "menu" | "edit" | "delete" }>({});
  useEffect(() => void load(), [load]);
  const labels = all.filter((label) => label.space_id === spaceId);
  const step = (next?: typeof held.step) => setHeld({ label: held.label, step: next });
  const used = (label: TaskLabel) => {
    const count = tasks.filter(
      (task) => taskIsOpen(task) && !task.archived_at && task.label_ids.includes(label.id),
    ).length;
    return count === 1 ? "On 1 open task" : `On ${count} open tasks`;
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Labels"
        line={space?.name}
        onBack={navigation.goBack}
        actions={
          <IconButton label="New label" icon={Plus} onPress={() => setHeld({ step: "edit" })} />
        }
      />
      {!ready ? (
        <PaneLoading label="Reading the labels" problem={problem} onRetry={() => void load()} />
      ) : (
        <ScrollView
          className="flex-1"
          contentContainerClassName="gap-3 pt-3"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
        >
          {problem ? (
            <Notice
              tone="error"
              message={problem}
              action={{ label: "Try again", onPress: () => void load() }}
              className="mx-3"
            />
          ) : null}
          {labels.length ? (
            <RowGroup note="Labels sort tasks across every team in this Space.">
              {labels.map((label) => (
                <GroupRow
                  key={label.id}
                  face={<ToneMark tone={label.tone} />}
                  label={label.name}
                  line={used(label)}
                  spoken={`${label.name}, ${tagToneName(label.tone)}, ${used(label)}`}
                  acts
                  onPress={() => setHeld({ label, step: "menu" })}
                />
              ))}
            </RowGroup>
          ) : (
            <EmptyState
              title="No labels yet"
              action={{ label: "New label", onPress: () => setHeld({ step: "edit" }) }}
            />
          )}
        </ScrollView>
      )}
      <ActionSheet
        open={held.step === "menu"}
        onClose={() => step()}
        label={held.label?.name ?? "Label"}
        rows={[
          { label: "Edit", icon: Pencil, onPress: () => afterSheet(() => step("edit")) },
          {
            label: "Delete",
            icon: Trash2,
            danger: true,
            onPress: () => afterSheet(() => step("delete")),
          },
        ]}
      />
      <BottomSheet
        open={held.step === "edit"}
        onClose={() => step()}
        title={held.label ? "Edit label" : "New label"}
      >
        {held.step === "edit" ? (
          <LabelForm
            key={held.label?.id ?? "new"}
            spaceId={spaceId}
            label={held.label}
            onDone={() => step()}
          />
        ) : null}
      </BottomSheet>
      <ConfirmSheet
        open={held.step === "delete"}
        onClose={() => step()}
        title={`Delete ${held.label?.name ?? "label"}?`}
        body="It comes off every task that has it."
        confirm="Delete"
        danger
        onConfirm={async () => {
          if (held.label) await tasksApi.deleteLabel(spaceId, held.label.id);
          await load();
        }}
      />
    </View>
  );
}
