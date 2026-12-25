import { CalendarDays, Hash } from "lucide-react";
import { InspectorRow, InspectorSection, TagDot, Text, dayLabel, type DayString } from "@misty/ui";
import type { AssignedSpaceTaskItem } from "./api/calendar_api";
import { calendarKinds } from "./calendar_kinds";

/** A Space task due on the calendar. It is changed in its Space's Tasks, so it is only read here. */
export function CalendarAssignedTask({ task }: { task: AssignedSpaceTaskItem }) {
  const { label, color } = calendarKinds.tasks;
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <InspectorSection>
        <Text size="page" weight="semibold" tone="bright" wrap className="px-0.5 py-1">
          {task.title}
        </Text>
      </InspectorSection>
      <InspectorSection label="When">
        <InspectorRow icon={CalendarDays}>
          <Text size="control" className="px-1.5">
            {`Due ${dayLabel(task.dueDate.slice(0, 10) as DayString)}`}
          </Text>
        </InspectorRow>
        <InspectorRow icon={Hash}>
          <Text size="control" className="px-1.5">
            {task.key ? `${task.key} in ${task.spaceName}` : task.spaceName}
          </Text>
        </InspectorRow>
      </InspectorSection>
      <InspectorSection label="Calendar">
        <InspectorRow icon={<TagDot shape="square" color={color} label={label} />}>
          <Text size="control" className="px-1.5">
            {label}
          </Text>
        </InspectorRow>
        <InspectorRow>
          <Text size="caption" tone="muted" wrap className="px-1.5">
            Edit this task in its Space.
          </Text>
        </InspectorRow>
      </InspectorSection>
    </div>
  );
}
