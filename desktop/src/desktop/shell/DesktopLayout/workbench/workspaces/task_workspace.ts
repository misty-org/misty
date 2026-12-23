import { requestWorkspace, type WorkspaceCatalog } from "./catalog";
import { sourceBranch, sourceName } from "@misty/work/workspaces/workspace_name";

type TaskSource = { id: string; key: string; title: string; projectId: string };

const namesOf = (catalog: WorkspaceCatalog) => catalog.items.map((item) => item.name);

export function taskWorkspaceActions(scope: string, catalog: WorkspaceCatalog) {
  const existing = new Map<string, string>();
  const pair = (projectId: string, taskId: string) => JSON.stringify([projectId, taskId]);
  for (const entry of catalog.items) {
    if (!entry.archived && entry.taskId && entry.projectId) {
      const key = pair(entry.projectId, entry.taskId);
      if (!existing.has(key)) existing.set(key, entry.id);
    }
  }
  return (task: TaskSource) => {
    const id = existing.get(pair(task.projectId, task.id));
    return {
      attached: !!id,
      onClick: () =>
        requestWorkspace.run(
          scope,
          id
            ? { kind: "resumeTask", id, projectId: task.projectId, taskId: task.id }
            : {
                kind: "new",
                suggestedName: sourceName(task, namesOf(catalog)),
                taskId: task.id,
                projectId: task.projectId,
              },
        ),
    };
  };
}

// Workspace setup resolves the existing checkout grant on open and on submit.
// Do not follow an upstream branch, fetch a fork, or switch the working tree.
export function repositoryWorkspaceActions(scope: string, catalog: WorkspaceCatalog) {
  return (source: {
    projectId: string;
    checkout: string;
    type: "issue" | "pr";
    number: number;
    title: string;
    headSha?: string;
  }) => {
    if (
      !source.projectId ||
      !source.checkout ||
      !Number.isSafeInteger(source.number) ||
      source.number < 1
    )
      return;
    const name = sourceName(
      { key: source.type + "-" + source.number, title: source.title },
      namesOf(catalog),
    );
    const branch = sourceBranch(name);
    const base =
      source.type === "pr" &&
      source.headSha &&
      /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(source.headSha)
        ? source.headSha
        : undefined;
    requestWorkspace.run(scope, {
      kind: "new",
      projectId: source.projectId,
      folder: source.checkout,
      isolated: true,
      suggestedName: name,
      repositorySource: { branch, base },
    });
  };
}
