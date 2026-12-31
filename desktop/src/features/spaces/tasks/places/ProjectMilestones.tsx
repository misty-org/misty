import { useState } from "react";
import { Diamond, Pencil, Plus, Trash2 } from "lucide-react";
import {
  ListRow,
  MenuItem,
  RenameItemDialog,
  RingMeter,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/desktop";
import { shareOf } from "@misty/work/tasks/cycles";
import type { ProjectMilestone, SpaceProject } from "@misty/work/tasks/projectTypes";
import type { SpaceTask } from "@misty/work/tasks/taskTypes";
import type { TaskPageActions } from "@/features/spaces/tasks/useTaskPageActions";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { MilestoneDate, NewMilestoneRow, type MilestoneDraft } from "./MilestoneFields";
import { changeProject } from "./ProjectMenu";

/** The steps on the way to the end of a project, and how much of each is done. */
export function ProjectMilestones({
  s,
  a,
  project,
  tasks,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  project: SpaceProject;
  /** The project's tasks, finished ones too. */
  tasks: readonly SpaceTask[];
}) {
  const [adding, setAdding] = useState(false);
  const [renaming, setRenaming] = useState<ProjectMilestone | null>(null);
  const save = (milestones: MilestoneDraft[], words?: string) =>
    changeProject(s, a, project, { milestones }, words);
  const put = (id: string, change: Partial<MilestoneDraft>) =>
    save(project.milestones.map((item) => (item.id === id ? { ...item, ...change } : item)));
  return (
    <section aria-label="Milestones" className="grid min-w-0 gap-1">
      <SectionHeading
        kind="label"
        title="Milestones"
        count={project.milestones.length || undefined}
        action={{ label: "Add milestone", icon: Plus, onSelect: () => setAdding(true) }}
      />
      {project.milestones.length ? (
        <RowGroup>
          {project.milestones.map((milestone) => {
            const own = tasks.filter((task) => task.milestone_id === milestone.id);
            const done = own.filter((task) => task.status === "done").length;
            return (
              <ListRow
                key={milestone.id}
                leading={Diamond}
                label={milestone.name}
                onOpen={() => a.narrowTo("milestone", milestone.id, project.id)}
                trailing={
                  <span className="flex items-center gap-2">
                    <span className="flex items-center gap-1.5">
                      <RingMeter value={shareOf(done, own.length) / 100} high={1} />
                      <Text size="meta" tone="muted" className="tabular-nums">
                        {`${done}/${own.length}`}
                      </Text>
                    </span>
                    <MilestoneDate
                      milestone={milestone}
                      onChange={(target_on) => put(milestone.id, { target_on })}
                    />
                  </span>
                }
                menu={
                  <>
                    <MenuItem
                      icon={Pencil}
                      label="Rename"
                      onSelect={() => setRenaming(milestone)}
                    />
                    <MenuItem
                      icon={Trash2}
                      label="Delete"
                      danger
                      onSelect={() =>
                        void s.confirm({
                          title: `Delete ${milestone.name}?`,
                          what: "Its tasks stay in the project.",
                          onConfirm: async () => {
                            await s.work.changeProject(project, {
                              milestones: project.milestones.filter(
                                (item) => item.id !== milestone.id,
                              ),
                            });
                          },
                        })
                      }
                    />
                  </>
                }
              />
            );
          })}
        </RowGroup>
      ) : null}
      {adding ? (
        <NewMilestoneRow
          onAdd={(name) => save([...project.milestones, { name, description: "" }])}
          onClose={() => setAdding(false)}
        />
      ) : project.milestones.length ? null : (
        <Text size="meta" tone="muted" className="px-0.5">
          Break the project into steps, each with a date.
        </Text>
      )}
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename milestone"
          fieldLabel="Name"
          initialName={renaming.name}
          onConfirm={async (name) => {
            await s.work.changeProject(project, {
              milestones: project.milestones.map((item) =>
                item.id === renaming.id ? { ...item, name } : item,
              ),
            });
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
    </section>
  );
}
