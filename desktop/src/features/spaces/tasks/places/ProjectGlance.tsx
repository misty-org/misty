import type { ReactNode } from "react";
import { Button, FramedBar, FramedPage, Text } from "@misty/ui";
import type { SpaceProject } from "@misty/work/tasks/project_types";
import { ProjectMark } from "@/features/spaces/tasks/ToneIcon";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { PlaceColumn } from "./PlaceFrame";
import { ProjectDetails } from "./ProjectPage";
import { UpdateMessage } from "./ProjectUpdates";

/** A project as the inbox shows it: its updates, with its facts beside them. */
export function ProjectGlance({
  s,
  a,
  project,
  tools,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  project: SpaceProject;
  tools: ReactNode;
}) {
  const updates = s.work.updates.filter((update) => update.project_id === project.id);
  return (
    <FramedPage
      autoSaveId="task-page"
      toolbar={
        <FramedBar
          start={
            <span className="flex min-w-0 items-center gap-2 pl-2">
              <ProjectMark project={project} />
              <Text size="control" weight="medium" tone="bright">
                {project.name}
              </Text>
            </span>
          }
        >
          <div className="flex items-center gap-0.5">
            <Button variant="quiet" onClick={() => s.go({ kind: "project", id: project.id })}>
              Open project
            </Button>
            {tools}
          </div>
        </FramedBar>
      }
      end={{
        id: "project-details",
        label: "Resize the details",
        width: 300,
        minWidth: 220,
        maxWidth: 420,
        narrow: "hide",
        content: <ProjectDetails s={s} a={a} project={project} />,
      }}
    >
      <main aria-label={project.name} className="min-h-0 min-w-0 flex-1 overflow-y-auto">
        <PlaceColumn>
          {updates.length ? (
            updates.map((update) => (
              <UpdateMessage key={update.id} s={s} update={update} project={project} />
            ))
          ) : (
            <Text wrap tone="muted">
              {project.summary || "No updates yet."}
            </Text>
          )}
        </PlaceColumn>
      </main>
    </FramedPage>
  );
}
