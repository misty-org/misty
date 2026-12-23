import { BottomSheet, Button, ChoiceGroup, PriorityMark, PropertyChip, SectionHeading, TagDot, taskPriorities, taskPriorityName } from "@misty/ui-native";
import type { ReactNode } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { noFilter, useTasks } from "@/model/task_store";
import { TaskFace } from "./TaskFace";
import { filterCount } from "./groups";

const toggled = <Item,>(items: Item[], item: Item) =>
  items.includes(item) ? items.filter((each) => each !== item) : [...items, item];

/** How the list is grouped, and what it leaves out. The list changes behind it as things are picked. */
export function TaskViewSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { scope, projects, labels, groupBy, filter, setGroupBy, setFilter } = useTasks();
  const { people, spaces } = useChats();
  const spaceId = projects.find((project) => project.id === scope)?.spaceId;
  const members = new Set(spaces.filter((space) => !spaceId || space.id === spaceId).flatMap((space) => space.memberIds));
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      label="Group and filter"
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
      <SectionHeading title="Priority" />
      <Chips>
        {taskPriorities.map((priority) => (
          <PropertyChip
            key={priority}
            label="Priority"
            value={taskPriorityName(priority)}
            mark={<PriorityMark priority={priority} bare />}
            selected={filter.priorities.includes(priority)}
            onPress={() => setFilter({ ...filter, priorities: toggled(filter.priorities, priority) })}
          />
        ))}
      </Chips>
      <SectionHeading title="Labels" />
      <Chips>
        {labels
          .filter((label) => !spaceId || label.spaceId === spaceId)
          .map((label) => (
            <PropertyChip
              key={label.id}
              label="Label"
              value={label.name}
              mark={<TagDot color={label.color} />}
              selected={filter.labelIds.includes(label.id)}
              onPress={() => setFilter({ ...filter, labelIds: toggled(filter.labelIds, label.id) })}
            />
          ))}
      </Chips>
      {scope === "mine" ? null : (
        <>
          <SectionHeading title="Assignee" />
          <Chips>
            {[{ id: "none", name: "No one" }, ...people.filter((person) => !person.ownerId && members.has(person.id))].map((person) => (
              <PropertyChip
                key={person.id}
                label="Assignee"
                value={person.name}
                mark={<TaskFace personId={person.id} />}
                selected={filter.assigneeIds.includes(person.id)}
                onPress={() => setFilter({ ...filter, assigneeIds: toggled(filter.assigneeIds, person.id) })}
              />
            ))}
          </Chips>
        </>
      )}
    </BottomSheet>
  );
}

function Chips({ children }: { children: ReactNode }) {
  return <View className="flex-row flex-wrap gap-1.5 px-4 pb-2">{children}</View>;
}
