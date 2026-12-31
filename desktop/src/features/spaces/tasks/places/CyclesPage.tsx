import { useState, type ReactNode } from "react";
import { Pencil, Settings2, Star, StarOff } from "lucide-react";
import {
  EmptyState,
  ListRow,
  MenuItem,
  PaneLoading,
  RenameItemDialog,
  RingMeter,
  RowGroupSection,
  Text,
} from "@misty-ui/desktop";
import { cycleDays, cycleName, cyclesInOrder, shareOf } from "@misty/work/tasks/cycles";
import type { TeamCycle } from "@misty/work/tasks/projectTypes";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { CycleIcon } from "@/features/spaces/tasks/ToneIcon";
import { tasksAPI } from "@/features/spaces/tasks/tasksApi";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { PlaceColumn, PlaceFrame } from "./PlaceFrame";

/** How much of a cycle is done, as a ring and its count. */
export const CycleProgress = ({ cycle }: { cycle: TeamCycle }) => (
  <span className="flex items-center gap-1.5">
    <RingMeter value={shareOf(cycle.done_count, cycle.task_count) / 100} high={1} />
    <Text size="meta" tone="muted" className="tabular-nums">
      {`${cycle.done_count} of ${cycle.task_count} done`}
    </Text>
  </span>
);

/** A team's cycles: the one it is in, those to come, and those behind. */
export function CyclesPage({ s, lead }: { s: TasksPageState; lead?: ReactNode }) {
  const { team, work } = s;
  const [renaming, setRenaming] = useState<TeamCycle | null>(null);
  if (!team) return null;
  const { current, upcoming, past } = cyclesInOrder(work.cycles, team.id);
  const section = (title: string, cycles: readonly TeamCycle[]) =>
    cycles.length ? (
      <RowGroupSection title={title}>
        {cycles.map((cycle) => {
          const starred = work.isFavorite("cycle", cycle.id);
          return (
            <ListRow
              key={cycle.id}
              leading={CycleIcon}
              label={cycleName(cycle)}
              description={cycleDays(cycle)}
              trailing={<CycleProgress cycle={cycle} />}
              onOpen={() => s.go({ kind: "cycle", id: cycle.id })}
              menu={
                <>
                  <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(cycle)} />
                  <MenuItem
                    icon={starred ? StarOff : Star}
                    label={starred ? "Remove from favorites" : "Add to favorites"}
                    onSelect={() => work.toggleFavorite("cycle", cycle.id)}
                  />
                </>
              }
            />
          );
        })}
      </RowGroupSection>
    ) : null;
  return (
    <PlaceFrame
      label="Cycles"
      toolbar={[
        <TasksHeader
          key="header"
          s={s}
          lead={lead}
          menu={
            <MenuItem
              icon={Settings2}
              label="Cycle settings"
              onSelect={() => s.go({ kind: "settings", id: team.id })}
            />
          }
        />,
      ]}
    >
      {!work.cyclesReady ? (
        <PaneLoading label="Loading cycles" />
      ) : current || upcoming.length || past.length ? (
        <PlaceColumn>
          {section("Current", current ? [current] : [])}
          {section("Upcoming", upcoming)}
          {section("Past", past)}
        </PlaceColumn>
      ) : (
        <EmptyState
          title="No cycles yet"
          explain
          line="A cycle is a stretch of weeks the team plans its work in. What isn't done moves on to the next one."
          action={
            team.can_manage
              ? {
                  label: "Turn on cycles",
                  onClick: () => s.go({ kind: "settings", id: team.id }),
                }
              : undefined
          }
        />
      )}
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename cycle"
          fieldLabel="Name"
          initialName={renaming.name || cycleName(renaming)}
          onConfirm={async (name) => {
            await tasksAPI.updateCycle(s.place, renaming.id, { name });
            work.reload(["cycles"]);
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
    </PlaceFrame>
  );
}
