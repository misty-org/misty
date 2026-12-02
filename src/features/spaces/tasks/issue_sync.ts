import { invoke } from "@/native/invoke";
import { spaceRequest } from "@/features/spaces/api/api";
import { tasksAPI } from "./tasks_api";
import {
  taskIsOpen,
  type ProjectSetup,
  type SpaceProject,
  type SpaceTask,
  type TaskComment,
  type TaskLabel,
} from "./task_types";

interface IssueComment {
  id: string;
  author_login: string;
  body: string;
  created_at: string;
  url: string;
}

interface RepoIssue {
  number: number;
  title: string;
  body: string;
  open: boolean;
  labels: string[];
  url: string;
  updated_at: string;
  author_login: string;
  comments: IssueComment[];
}

interface IssueLink {
  task_id: string;
  repo: string;
  number: number;
  url: string;
  synced_title: string;
  synced_body_hash: string;
  synced_open: boolean;
  synced_labels: string[];
  copied_issue_comments: string[];
  copied_task_comments: string[];
  updated_at?: string;
}

const fromMisty = "in Misty</sub>";
const fromGitHub = /^\*\*[^*]+\*\* on GitHub:\n\n/;
const settleMs = 60_000;
const lastRun = new Map<string, number>();
const running = new Map<string, Promise<void>>();

function hash(text: string) {
  let value = 0x811c9dc5;
  for (let index = 0; index < text.length; index++) {
    value ^= text.charCodeAt(index);
    value = Math.imul(value, 0x01000193) >>> 0;
  }
  return value.toString(16);
}

const linksPath = (spaceId: string, projectId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/projects/${encodeURIComponent(projectId)}/issue-links`;

function sameSet(a: string[], b: string[]) {
  const left = [...a].map((item) => item.toLowerCase()).sort();
  const right = [...b].map((item) => item.toLowerCase()).sort();
  return left.length === right.length && left.every((item, index) => item === right[index]);
}

async function labelIdsFor(spaceId: string, names: string[], labels: TaskLabel[]) {
  const ids: string[] = [];
  for (const name of names.slice(0, 20)) {
    const known = labels.find((label) => label.name.toLowerCase() === name.toLowerCase());
    if (known) ids.push(known.id);
    else {
      try {
        const made = await tasksAPI.createLabel(spaceId, name.slice(0, 40), 0);
        labels.push(made);
        ids.push(made.id);
      } catch {
        continue;
      }
    }
  }
  return ids;
}

function labelNames(task: SpaceTask, labels: TaskLabel[]) {
  return task.label_ids
    .map((id) => labels.find((label) => label.id === id)?.name)
    .filter((name): name is string => Boolean(name));
}

async function syncProject(
  spaceId: string,
  project: SpaceProject,
  setup: ProjectSetup,
  tasks: SpaceTask[],
  names: Map<string, string>,
) {
  const issues = await invoke<RepoIssue[] | null>("project_repo_issues", {
    repo: project.github_repo,
  });
  if (!issues) return;
  const { links } = await spaceRequest<{ links: IssueLink[] }>(linksPath(spaceId, project.id));
  const labels = (await tasksAPI.labels(spaceId)).labels;
  const byNumber = new Map(links.map((link) => [link.number, link]));
  const byTask = new Map(links.map((link) => [link.task_id, link]));
  const changed: IssueLink[] = [];
  const projectTasks = new Map(
    tasks.filter((task) => task.project_id === project.id).map((task) => [task.id, task]),
  );

  for (const issue of issues) {
    const link = byNumber.get(issue.number);
    if (!link) {
      const made = await tasksAPI.createTask(spaceId, {
        project_id: project.id,
        title: issue.title.slice(0, 240) || `Issue ${issue.number}`,
        description: issue.body.slice(0, 20000),
        status: issue.open ? "todo" : "done",
        label_ids: await labelIdsFor(spaceId, issue.labels, labels),
      });
      projectTasks.set(made.id, made);
      const fresh: IssueLink = {
        task_id: made.id,
        repo: project.github_repo,
        number: issue.number,
        url: issue.url,
        synced_title: issue.title.slice(0, 300),
        synced_body_hash: hash(issue.body),
        synced_open: issue.open,
        synced_labels: issue.labels,
        copied_issue_comments: [],
        copied_task_comments: [],
      };
      byTask.set(made.id, fresh);
      changed.push(fresh);
      continue;
    }
    let task = projectTasks.get(link.task_id);
    if (!task) {
      try {
        task = (await tasksAPI.task(spaceId, link.task_id)).task;
      } catch {
        continue;
      }
    }
    const issueMoved =
      issue.title !== link.synced_title ||
      hash(issue.body) !== link.synced_body_hash ||
      issue.open !== link.synced_open ||
      !sameSet(issue.labels, link.synced_labels);
    const taskLabels = labelNames(task, labels);
    const taskMoved =
      task.title !== link.synced_title ||
      hash(task.description) !== link.synced_body_hash ||
      taskIsOpen(task) !== link.synced_open ||
      !sameSet(taskLabels, link.synced_labels);
    const issueNewer = issue.updated_at > task.updated_at;
    let next = { ...link };
    if (issueMoved && (!taskMoved || issueNewer)) {
      await tasksAPI.updateTask(spaceId, task.id, {
        title: issue.title.slice(0, 240) || task.title,
        description: issue.body.slice(0, 20000),
        ...(issue.open !== taskIsOpen(task) ? { status: issue.open ? "todo" : "done" } : {}),
        label_ids: await labelIdsFor(spaceId, issue.labels, labels),
      });
      next = {
        ...next,
        synced_title: issue.title.slice(0, 300),
        synced_body_hash: hash(issue.body),
        synced_open: issue.open,
        synced_labels: issue.labels,
      };
    } else if (taskMoved) {
      const add = taskLabels.filter(
        (name) => !issue.labels.some((label) => label.toLowerCase() === name.toLowerCase()),
      );
      const remove = issue.labels.filter(
        (name) => !taskLabels.some((label) => label.toLowerCase() === name.toLowerCase()),
      );
      const ok = await invoke<boolean>("project_issue_update", {
        repo: project.github_repo,
        number: issue.number,
        title: task.title !== issue.title ? task.title : null,
        body: hash(task.description) !== hash(issue.body) ? task.description : null,
        open: taskIsOpen(task) !== issue.open ? taskIsOpen(task) : null,
        addLabels: add.length ? add : null,
        removeLabels: remove.length ? remove : null,
      }).catch(() => false);
      if (ok)
        next = {
          ...next,
          synced_title: task.title,
          synced_body_hash: hash(task.description),
          synced_open: taskIsOpen(task),
          synced_labels: taskLabels,
        };
    }
    const copiedIssue = new Set(next.copied_issue_comments);
    const copiedTask = new Set(next.copied_task_comments);
    let comments: TaskComment[] | null = null;
    for (const comment of issue.comments) {
      if (copiedIssue.has(comment.id)) continue;
      copiedIssue.add(comment.id);
      if (comment.body.trimEnd().endsWith(fromMisty)) continue;
      const body = `**${comment.author_login || "Someone"}** on GitHub:\n\n${comment.body}`.slice(
        0,
        10000,
      );
      await tasksAPI.comment(spaceId, task.id, body).catch(() => undefined);
    }
    if (taskIsOpen(task) || task.updated_at > (link.updated_at ?? "")) {
      comments = (await tasksAPI.task(spaceId, task.id).catch(() => null))?.comments ?? null;
    }
    for (const comment of comments ?? []) {
      if (copiedTask.has(comment.id)) continue;
      copiedTask.add(comment.id);
      if (fromGitHub.test(comment.body)) continue;
      const author = comment.author_user_id
        ? names.get(comment.author_user_id)
        : comment.author_agent_id
          ? "an agent"
          : undefined;
      await invoke<boolean>("project_issue_comment", {
        repo: project.github_repo,
        number: issue.number,
        body: `${comment.body}\n\n<sub>From ${author ?? "someone"} ${fromMisty}`,
      }).catch(() => false);
    }
    next = {
      ...next,
      copied_issue_comments: [...copiedIssue],
      copied_task_comments: [...copiedTask],
    };
    if (JSON.stringify(next) !== JSON.stringify(link)) changed.push(next);
  }

  const since = setup.issue_sync_since ?? "";
  for (const task of projectTasks.values()) {
    if (byTask.has(task.id) || task.status === "canceled" || task.created_at < since) continue;
    const made = await invoke<{ number: number; url: string } | null>("project_issue_create", {
      repo: project.github_repo,
      title: task.title,
      body: task.description,
    }).catch(() => null);
    if (!made) continue;
    if (!taskIsOpen(task))
      await invoke("project_issue_update", {
        repo: project.github_repo,
        number: made.number,
        open: false,
      }).catch(() => undefined);
    const taskLabelNames = labelNames(task, labels);
    if (taskLabelNames.length)
      await invoke("project_issue_update", {
        repo: project.github_repo,
        number: made.number,
        addLabels: taskLabelNames,
      }).catch(() => undefined);
    changed.push({
      task_id: task.id,
      repo: project.github_repo,
      number: made.number,
      url: made.url,
      synced_title: task.title,
      synced_body_hash: hash(task.description),
      synced_open: taskIsOpen(task),
      synced_labels: taskLabelNames,
      copied_issue_comments: [],
      copied_task_comments: [],
    });
  }

  if (changed.length)
    await spaceRequest(linksPath(spaceId, project.id), {
      method: "PUT",
      body: JSON.stringify({ links: changed }),
    });
}

export function syncIssues(
  spaceId: string,
  project: SpaceProject,
  setup: ProjectSetup | undefined,
  tasks: SpaceTask[],
  names: Map<string, string>,
  options: { now?: boolean } = {},
): Promise<void> {
  if (!project.github_repo || !setup?.issue_sync) return Promise.resolve();
  const key = `${spaceId}:${project.id}`;
  const busy = running.get(key);
  if (busy) return busy;
  if (!options.now && Date.now() - (lastRun.get(key) ?? 0) < settleMs) return Promise.resolve();
  lastRun.set(key, Date.now());
  const work = syncProject(spaceId, project, setup, tasks, names).finally(() =>
    running.delete(key),
  );
  running.set(key, work);
  return work;
}
