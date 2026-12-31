import { useState } from "react";
import { CalendarDays, Diamond, Plus, X } from "lucide-react";
import {
  IconButton,
  Input,
  ListRow,
  RowGroup,
  SectionHeading,
  TaskChip,
  Text,
} from "@misty-ui/desktop";
import type { ProjectMilestone } from "@misty/work/tasks/projectTypes";
import { plainDay } from "@misty/work/tasks/taskDates";
import { TaskDatePicker } from "@/features/spaces/tasks/TaskPickers";

/** A milestone without an id is a new one. */
export type MilestoneDraft = Omit<ProjectMilestone, "id"> & { id?: string };

export const MilestoneDate = ({
  milestone,
  onChange,
}: {
  milestone: Pick<ProjectMilestone, "name" | "target_on">;
  onChange(day: string): void;
}) => (
  <TaskDatePicker
    label="Target date"
    placeholder="Set target date…"
    value={milestone.target_on ?? ""}
    onChange={onChange}
    trigger={
      <TaskChip label={`Target date of ${milestone.name}`}>
        {milestone.target_on ? (
          <Text size="meta" tone="muted">
            {plainDay(milestone.target_on)}
          </Text>
        ) : (
          <CalendarDays aria-hidden="true" />
        )}
      </TaskChip>
    }
  />
);

/** Takes one name after another until it is left empty. */
export function NewMilestoneRow({
  onAdd,
  onClose,
}: {
  onAdd(name: string): void;
  onClose(): void;
}) {
  const [draft, setDraft] = useState("");
  const add = () => {
    const name = draft.trim();
    if (!name) return onClose();
    onAdd(name);
    setDraft("");
  };
  return (
    <div className="flex h-9 items-center gap-2 px-2">
      <Diamond aria-hidden="true" />
      <Input
        variant="bare"
        autoFocus
        value={draft}
        placeholder="Milestone name…"
        aria-label="Milestone name"
        maxLength={80}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={() => {
          add();
          onClose();
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            add();
          } else if (event.key === "Escape") {
            event.stopPropagation();
            setDraft("");
            onClose();
          }
        }}
      />
    </div>
  );
}

/** The milestones of a project that isn't made yet. */
export function DraftMilestones({
  milestones,
  onChange,
}: {
  milestones: readonly MilestoneDraft[];
  onChange(milestones: MilestoneDraft[]): void;
}) {
  const [adding, setAdding] = useState(false);
  return (
    <section aria-label="Milestones" className="grid min-w-0 gap-1">
      <SectionHeading
        kind="label"
        title="Milestones"
        count={milestones.length || undefined}
        action={{ label: "Add milestone", icon: Plus, onSelect: () => setAdding(true) }}
      />
      {milestones.length ? (
        <RowGroup>
          {milestones.map((milestone, at) => (
            <ListRow
              key={`${at}:${milestone.name}`}
              leading={Diamond}
              label={milestone.name}
              trailing={
                <span className="flex items-center gap-1">
                  <MilestoneDate
                    milestone={milestone}
                    onChange={(target_on) =>
                      onChange(
                        milestones.map((item) =>
                          item === milestone ? { ...item, target_on } : item,
                        ),
                      )
                    }
                  />
                  <IconButton
                    label={`Remove ${milestone.name}`}
                    onClick={() => onChange(milestones.filter((item) => item !== milestone))}
                  >
                    <X />
                  </IconButton>
                </span>
              }
            />
          ))}
        </RowGroup>
      ) : null}
      {adding ? (
        <NewMilestoneRow
          onAdd={(name) => onChange([...milestones, { name, description: "" }])}
          onClose={() => setAdding(false)}
        />
      ) : null}
    </section>
  );
}
