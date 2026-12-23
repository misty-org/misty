import { assigneeKey, filterCount, manualSort, noFilter, setSubject, toggleValue, type BaseSubject, type TaskSortField } from "@misty/work/tasks/task_view";
import { BottomSheet, Button, ChoiceGroup, PriorityMark, PropertyChip, SectionHeading, TagDot, taskPriorities, taskPriorityName } from "@misty/ui-native";
import type { ReactNode } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { useTasks } from "@/model/task_store";
import { TaskFace } from "./TaskFace";

const sorts: { value: TaskSortField; label: string }[] = [
  { value: "manual", label: "By hand" },
  { value: "priority", label: "Priority" },
  { value: "due", label: "Due" },
  { value: "created", label: "Newest" },
];

/** How the list is grouped and sorted, and what it leaves out. The list changes behind it as things are picked. */
export function TaskViewSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { scope, projects, labels, groupBy, sort, filter, setGroupBy, setSort, setFilter } = useTasks();
  const { people, spaces } = useChats();
  const spaceId = projects.find((project) => project.id === scope)?.space_id;
  const members = new Set(spaces.filter((space) => !spaceId || space.id === spaceId).flatMap((space) => space.memberIds));
  const chip = (subject: BaseSubject, label: string, value: string, name: string, mark: ReactNode) => {
    const picked = filter.subjects.find((item) => item.subject === subject)?.values ?? [];
    const on = picked.includes(value);
    return <PropertyChip key={value} label={label} value={name} mark={mark} selected={on} onPress={() => setFilter(setSubject(filter, { subject, negated: false, values: toggleValue(picked, value, !on) }))} />;
  };
  const inside = labels.filter((label) => !spaceId || label.space_id === spaceId);
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      label="Group, sort and filter"
      footer={
        <View className="flex-row gap-2 px-3 pt-3">
          <Button size="lg" variant="quiet" label="Clear filters" disabled={!filterCount(filter)} className="flex-1" onPress={() => setFilter(noFilter)} />
          <Button size="lg" variant="primary" label="Done" className="flex-1" onPress={onClose} />
        </View>
      }
    >
      <SectionHeading title="Group by" />
      <View className="px-4">
        <ChoiceGroup
          label="Group by"
          value={groupBy}
          onChange={setGroupBy}
          options={[
            { value: "status", label: "Status" },
            { value: "due", label: "Due date" },
            { value: "project", label: "Project" },
          ]}
        />
      </View>
      <SectionHeading title="Sort by" />
      <View className="px-4">
        <ChoiceGroup label="Sort by" value={sort.field} options={sorts} onChange={(field) => setSort(field === "manual" ? manualSort : { field, descending: field !== "due" })} />
      </View>
      <SectionHeading title="Priority" />
      <Chips>{taskPriorities.map((priority) => chip("priority", "Priority", priority, taskPriorityName(priority), <PriorityMark priority={priority} bare />))}</Chips>
      {inside.length ? (
        <>
          <SectionHeading title="Labels" />
          <Chips>{inside.map((label) => chip("labels", "Label", label.id, label.name, <TagDot color={label.tone} />))}</Chips>
        </>
      ) : null}
      {scope === "mine" ? null : (
        <>
          <SectionHeading title="Assignee" />
          <Chips>
            {[undefined, ...people.filter((person) => !person.ownerId && members.has(person.id))].map((person) =>
              chip("assignee", "Assignee", assigneeKey({ assignee_user_id: person?.id }), person?.name ?? "No one", <TaskFace personId={person?.id} />),
            )}
          </Chips>
        </>
      )}
    </BottomSheet>
  );
}

function Chips({ children }: { children: ReactNode }) {
  return <View className="flex-row flex-wrap gap-1.5 px-4 pb-2">{children}</View>;
}
