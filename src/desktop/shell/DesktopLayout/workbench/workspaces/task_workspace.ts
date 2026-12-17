// Adapted from Orca task-page/use-task-page-workspace-actions.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { requestWorkspace, type WorkspaceCatalog } from "./catalog";
import { slugifyForWorkspaceName } from "./workspace_name";

type TaskSource = { id: string; key: string; title: string; projectId: string };

function seedName(task: Pick<TaskSource, "key" | "title">, items: WorkspaceCatalog["items"]) {
  const key = task.key.trim();
  const title = task.title.trim();
  const subject =
    title.slice(0, key.length).toLowerCase() === key.toLowerCase() &&
    /^[\s:-]/.test(title.slice(key.length))
      ? title.slice(key.length).replace(/^[\s:-]+/, "")
      : title;
  const seed = slugifyForWorkspaceName([key, subject].join(" ")) || "task";
  const used = new Set(items.map((item) => item.name.trim().toLowerCase()));
  if (!used.has(seed)) return seed;
  let suffix = 2;
  while (used.has(seed + "-" + suffix)) suffix++;
  return seed + "-" + suffix;
}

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
                suggestedName: seedName(task, catalog.items),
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
    const name = seedName(
      { key: source.type + "-" + source.number, title: source.title },
      catalog.items,
    );
    const branch = name.endsWith(".lock") ? name + "-work" : name;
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
