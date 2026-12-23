import { createUiMemory } from "@misty/ui";
import { createGettingStarted, gettingStartedCards } from "@misty/work/tasks/getting_started";
import type { TaskLabel } from "@misty/work/tasks/task_types";
import { tasksAPI } from "./tasks_api";

type Started = { tasks: string[]; hidden?: boolean };

export const gettingStarted = createUiMemory<Started>({
  scope: "projects-getting-started",
  normalize: (stored) =>
    stored && typeof stored === "object" && Array.isArray((stored as Started).tasks)
      ? (stored as Started)
      : undefined,
});

export async function addGettingStarted(
  spaceId: string,
  projectId: string,
  options: { labels?: TaskLabel[]; assignee?: string } = {},
) {
  const made = await createGettingStarted(tasksAPI, spaceId, projectId, options);
  gettingStarted.set(projectId, {
    tasks: gettingStartedCards.map((card) => made[card.step].id),
  });
  return made;
}
