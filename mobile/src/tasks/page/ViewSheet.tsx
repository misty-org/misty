import {
  groupingNames,
  isScheduled,
  layoutNames,
  shownFacts,
  sortFields,
  sortFrom,
  weekStarts,
  type TaskGrouping,
  type TaskLayout,
} from "@misty/work/tasks/taskDisplay";
import type { TeamField } from "@misty/work/tasks/taskTypes";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  PropertyChip,
  RowGroup,
  SectionHeading,
  SwitchRow,
} from "@misty-ui/mobile";
import { View } from "react-native";
import { useTasks, useTaskView } from "@/model/taskStore";
import { layOut } from "./PageSheets";
import { usePlanning } from "./usePlanning";

const optionsOf = <Value extends string>(names: Record<Value, string>) =>
  (Object.keys(names) as Value[]).map((value) => ({ value, label: names[value] }));
const layouts = optionsOf<TaskLayout>(layoutNames);
const groupings = optionsOf<TaskGrouping>(groupingNames);
const flipped = <Value,>(all: readonly Value[], value: Value) =>
  all.includes(value) ? all.filter((item) => item !== value) : [...all, value];

/** How the open view looks. The tasks change behind it as things are picked. */
export function ViewSheet({
  open,
  fields,
  onClose,
}: {
  open: boolean;
  fields: readonly TeamField[];
  onClose: () => void;
}) {
  const { display } = useTaskView();
  const { uses } = usePlanning();
  const { changeDisplay: change, resetDisplay } = useTasks.getState();
  const { layout, sort, hidden, hiddenFields } = display;
  const scheduled = isScheduled(layout);
  const chip = (id: string, label: string, on: boolean, flip: () => void) => (
    <PropertyChip key={id} label="Shown" value={label} selected={on} onPress={flip} />
  );
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      label="View"
      title="View"
      footer={
        <ButtonPair className="px-3 pt-3">
          <Button size="lg" variant="quiet" label="Reset" onPress={resetDisplay} />
          <Button size="lg" variant="primary" label="Done" onPress={onClose} />
        </ButtonPair>
      }
    >
      <View className="gap-2 pb-1">
        <View className="px-3">
          <ChoiceGroup label="Layout" value={layout} options={layouts} onChange={layOut} />
        </View>
        <RowGroup>
          <SwitchRow
            label="Include subtasks"
            on={display.includeSubtasks}
            onChange={(includeSubtasks) => change({ includeSubtasks })}
          />
        </RowGroup>
        {layout === "list" ? (
          <View>
            <SectionHeading title="Group by" />
            <View className="px-3">
              <ChoiceGroup
                label="Group by"
                value={display.groupBy}
                options={groupings.filter(({ value }) => uses(value))}
                onChange={(groupBy) => change({ groupBy })}
              />
            </View>
          </View>
        ) : null}
        {scheduled ? (
          <View>
            <SectionHeading title="First day of the week" />
            <View className="px-3">
              <ChoiceGroup
                label="First day of the week"
                value={String(display.weekStart)}
                options={weekStarts.map(({ value, label }) => ({ value: String(value), label }))}
                onChange={(value) =>
                  change({
                    weekStart: weekStarts.find((item) => String(item.value) === value)?.value ?? 1,
                  })
                }
              />
            </View>
          </View>
        ) : null}
        {scheduled ? null : (
          <>
            <View>
              <SectionHeading title="Sort by" />
              <View className="flex-row flex-wrap gap-1.5 px-4 pt-1">
                {sortFields
                  .filter(({ value }) => uses(value))
                  .map(({ value, label }) => (
                    <PropertyChip
                      key={value}
                      label="Sort by"
                      value={label}
                      selected={value === sort.field}
                      onPress={() =>
                        change({ sort: value === sort.field ? sort : sortFrom(value) })
                      }
                    />
                  ))}
              </View>
              {sort.field === "manual" ? null : (
                <View className="px-3 pt-2">
                  <ChoiceGroup
                    label="Order"
                    value={sort.descending ? "down" : "up"}
                    options={[
                      { value: "up", label: "Ascending" },
                      { value: "down", label: "Descending" },
                    ]}
                    onChange={(value) =>
                      change({ sort: { ...sort, descending: value === "down" } })
                    }
                  />
                </View>
              )}
            </View>
            <View>
              <SectionHeading title={layout === "board" ? "Show on cards" : "Show on rows"} />
              <View className="flex-row flex-wrap gap-1.5 px-4 pt-1">
                {shownFacts
                  .filter(({ value }) => uses(value))
                  .map(({ value, label }) =>
                    chip(value, label, !hidden.includes(value), () =>
                      change({ hidden: flipped(hidden, value) }),
                    ),
                  )}
                {fields.map(({ id, name }) =>
                  chip(id, name, !hiddenFields.includes(id), () =>
                    change({ hiddenFields: flipped(hiddenFields, id) }),
                  ),
                )}
              </View>
            </View>
          </>
        )}
      </View>
    </BottomSheet>
  );
}
