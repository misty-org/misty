import type { SpaceTask, TaskChange } from "@misty/core/tasks/taskTypes";
import {
  BottomSheet,
  Button,
  ConfirmSheet,
  EditBar,
  EditBarGap,
  Notice,
  OptionRow,
  Text,
} from "@misty-ui/mobile";
import { AccessibilityInfo, View } from "react-native";
import { useState } from "react";
import { useDoing } from "@/state/asked";
import { changeTasks, removeTasks, useTasks } from "@/state/taskStore";
import { fieldIcons, TaskFieldSheet } from "../TaskFieldSheet";
import { ToneMark } from "../ToneMark";
import { Archive, ArrowDownToLine, ArrowUpFromLine, Trash2 } from "lucide-react-native";

const countOf = (count: number) => `${count} ${count === 1 ? "task" : "tasks"}`;

/** What can be done with several picked tasks at once. It stands over the tab bar. */
export function BulkBar({
  tasks,
  onPickAll,
  onDone,
  bottom,
}: {
  tasks: readonly SpaceTask[];
  /** Left out once all of them are picked. */ onPickAll?: () => void;
  onDone: () => void;
  bottom: number;
}) {
  const [step, setStep] = useState<
    "status" | "priority" | "assignee" | "due" | "label" | "archive" | "delete"
  >();
  const { doing, problem, setProblem, run } = useDoing();
  const labels = useTasks((state) => state.labels);
  const first = tasks[0];
  const none = !first || Boolean(doing);
  const backlog = tasks.length > 0 && tasks.every((task) => task.status === "backlog");
  const oneSpace = tasks.every((task) => task.space_id === first?.space_id);
  const oneTeam = tasks.every((task) => task.team_id === first?.team_id);
  const inside = labels.filter((label) => label.space_id === first?.space_id);
  const close = () => setStep(undefined);
  const bulk = (change: TaskChange | ((task: SpaceTask) => TaskChange), to = tasks) =>
    void run("change", () => changeTasks(to, change)).then((worked) => {
      if (!worked) return;
      AccessibilityInfo.announceForAccessibility(`${countOf(to.length)} updated`);
      onDone();
    });
  const field =
    step === "status" || step === "priority" || step === "assignee" || step === "due"
      ? step
      : undefined;
  return (
    <View
      style={{ bottom }}
      className="absolute inset-x-3 overflow-hidden rounded-xl border-[0.5px] border-charcoal-border-strong bg-charcoal-card pb-1"
    >
      <View className="min-h-11 flex-row items-center gap-1 pr-2 pl-3">
        <Text weight="medium" accessibilityLiveRegion="polite" className="flex-1">
          {tasks.length ? `${countOf(tasks.length)} picked` : "Pick tasks"}
        </Text>
        {onPickAll ? <Button variant="quiet" label="Pick all" onPress={onPickAll} /> : null}
        <Button variant="quiet" label="Done" onPress={onDone} />
      </View>
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
          className="mx-2 mb-1"
        />
      ) : null}
      <EditBar label="Change the picked tasks">
        {backlog ? null : (
          <Button
            variant="quiet"
            label="Status"
            icon={fieldIcons.status}
            disabled={none}
            onPress={() => setStep("status")}
          />
        )}
        <Button
          variant="quiet"
          label="Priority"
          icon={fieldIcons.priority}
          disabled={none}
          onPress={() => setStep("priority")}
        />
        {/* People and labels are a Space's own. */}
        {oneSpace ? (
          <Button
            variant="quiet"
            label="Assignee"
            icon={fieldIcons.assignee}
            disabled={none}
            onPress={() => setStep("assignee")}
          />
        ) : null}
        {oneSpace && inside.length ? (
          <Button
            variant="quiet"
            label="Add label"
            icon={fieldIcons.labels}
            disabled={none}
            onPress={() => setStep("label")}
          />
        ) : null}
        <Button
          variant="quiet"
          label="Due date"
          icon={fieldIcons.due}
          disabled={none}
          onPress={() => setStep("due")}
        />
        <EditBarGap />
        <Button
          variant="quiet"
          label={backlog ? "Move to board" : "Move to backlog"}
          icon={backlog ? ArrowUpFromLine : ArrowDownToLine}
          disabled={none}
          onPress={() => bulk({ status: backlog ? "todo" : "backlog" })}
        />
        {first && tasks.every((task) => task.can_manage) ? (
          <>
            <Button
              variant="quiet"
              label="Archive"
              icon={Archive}
              disabled={none}
              onPress={() => setStep("archive")}
            />
            <Button
              variant="danger"
              label="Delete"
              icon={Trash2}
              disabled={none}
              onPress={() => setStep("delete")}
            />
          </>
        ) : null}
      </EditBar>
      {first ? (
        <TaskFieldSheet
          mixed
          field={field}
          // A team's own columns are only offered when all of them are in it.
          task={{
            ...first,
            team_id: field === "status" && !oneTeam ? "" : first.team_id,
            due_on: tasks.find((task) => task.due_on)?.due_on,
            start_on: undefined,
          }}
          onChange={(change) => bulk(change)}
          onMove={() => undefined}
          onClose={close}
        />
      ) : null}
      <BottomSheet
        open={step === "label"}
        onClose={close}
        label="Add label"
        title="Add label"
        footer={
          <Button
            size="lg"
            variant="secondary"
            label="Cancel"
            onPress={close}
            className="mx-3 mt-2"
          />
        }
      >
        {inside.map((label) => (
          <OptionRow
            key={label.id}
            label={label.name}
            mark={<ToneMark tone={label.tone} />}
            onPress={() => {
              close();
              const without = tasks.filter((task) => !task.label_ids.includes(label.id));
              if (without.length)
                bulk((task) => ({ label_ids: [...task.label_ids, label.id] }), without);
              else onDone();
            }}
          />
        ))}
      </BottomSheet>
      <ConfirmSheet
        open={step === "archive"}
        onClose={close}
        title={`Archive ${countOf(tasks.length)}?`}
        body="They leave the list and move to Archived."
        confirm="Archive"
        onConfirm={async () => {
          await changeTasks(tasks, { archived: true });
          onDone();
        }}
      />
      <ConfirmSheet
        open={step === "delete"}
        onClose={close}
        title={`Delete ${countOf(tasks.length)}?`}
        body="They and everything on them go for good."
        confirm="Delete"
        danger
        onConfirm={async () => {
          await removeTasks(tasks);
          onDone();
        }}
      />
    </View>
  );
}
