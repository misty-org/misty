import type { LocalToolHandler, LocalToolRequest } from "@/features/agents/tools/host";
import { loadRunEntry } from "@/features/agents/tools/run_contexts";
import {
  BAD_SCHEMA,
  readRoute,
  refuse,
  rewordRefusal,
  segment,
  spacePath,
  writeRoute,
} from "./api";
import { clipText, integer, onlyFields, text, textList } from "./args";
import { routedTool, type SpaceRow } from "./routing";

const STATUSES = ["backlog", "todo", "in_progress", "in_review", "done", "canceled"] as const;
const PRIORITIES = ["none", "low", "medium", "high", "urgent"] as const;
const NO_TASK = "no task with that key in this Space; call task_list";
const NO_PROJECT = "no project with that key or name in this Space; call project_list";
const LIST_LIMIT = 100;

interface Project {
  id: string;
  name: string;
  key: string;
  github_repo: string;
  task_count: number;
  done_count: number;
  archived_at?: string;
}

interface PullRequest {
  number: number;
  url: string;
  title: string;
  state: string;
}

interface Task {
  id: string;
  project_id: string;
  key: string;
  title: string;
  description: string;
  status: string;
  priority: string;
  assignee_user_id?: string;
  assignee_agent_id?: string;
  agent_thread_id?: string;
  start_on?: string;
  due_on?: string;
  column_id?: string;
  recurrence?: Recurrence;
  fields?: Record<string, string>;
  parent_task_id?: string;
  label_ids: string[];
  subtask_count: number;
  subtasks_done: number;
  pull_requests: PullRequest[];
  revision: number;
  updated_at: string;
}

interface Label {
  id: string;
  name: string;
}

interface Recurrence {
  frequency: "daily" | "weekly" | "monthly" | "yearly";
  interval: number;
  weekdays?: number[];
  time_zone?: string;
}

interface Setup {
  project_id: string;
  icon: string;
  columns: { id: string; name: string; kind: string }[];
  fields: {
    id: string;
    name: string;
    kind: string;
    options: string[];
    hidden_options: string[];
    required: boolean;
    default_value: string;
  }[];
  rules: { event: string; column_id: string }[];
}

interface Detail {
  task: Task;
  subtasks: Task[];
  comments: {
    author_user_id?: string;
    author_agent_id?: string;
    body: string;
    created_at: string;
  }[];
  activity: {
    kind: string;
    actor_user_id?: string;
    actor_agent_id?: string;
    actor_github?: string;
    data: unknown;
    created_at: string;
  }[];
  relations?: {
    id: string;
    kind: string;
    direction: string;
    task: { id: string; key: string; title: string; status: string };
  }[];
  links?: { id: string; url: string; title: string }[];
  attachments?: { id: string; name: string; mime_type: string; byte_size: number }[];
  time_entries?: { user_id?: string; started_at: string; ended_at?: string; note: string }[];
  ancestors?: { key: string; title: string }[];
}

async function runIdentity(request: LocalToolRequest) {
  const entry = await loadRunEntry(request.runId).catch(() => null);
  return { agentId: entry?.agentId ?? "", threadId: entry?.conversationId ?? "" };
}

const projects = (request: LocalToolRequest, space: SpaceRow) =>
  readRoute<{ projects: Project[] }>(request, spacePath(space.id, "/projects")).then(
    (result) => result.projects,
  );

async function setupOf(request: LocalToolRequest, space: SpaceRow, projectId: string) {
  const { setups } = await readRoute<{ setups: Setup[] }>(
    request,
    spacePath(space.id, "/project-setups"),
  );
  return setups.find((setup) => setup.project_id === projectId);
}

async function projectNamed(request: LocalToolRequest, space: SpaceRow, reference: string) {
  const wanted = reference.trim().toLowerCase();
  const found = (await projects(request, space)).find(
    (project) =>
      project.id === reference ||
      project.key.toLowerCase() === wanted ||
      project.name.toLowerCase() === wanted,
  );
  if (!found) throw refuse(NO_PROJECT);
  return found;
}

async function taskNamed(
  request: LocalToolRequest,
  space: SpaceRow,
  reference: string,
): Promise<Task> {
  const wanted = reference.trim().toUpperCase();
  const match = /^([A-Z][A-Z0-9]{1,4})-(\d+)$/.exec(wanted);
  if (!match) {
    const detail = await rewordRefusal(
      () => readRoute<Detail>(request, spacePath(space.id, `/tasks/${segment(reference.trim())}`)),
      (refused) => ([400, 403, 404].includes(refused.status) ? NO_TASK : undefined),
    );
    return detail.task;
  }
  const project = await projectNamed(request, space, match[1]);
  const open = await readRoute<{ tasks: Task[] }>(
    request,
    spacePath(space.id, `/tasks?project=${segment(project.id)}`),
  );
  const hit = open.tasks.find((task) => task.key === wanted);
  if (hit) return hit;
  let before = "";
  for (let page = 0; page < 10; page += 1) {
    const query = new URLSearchParams({ scope: "closed", project: project.id });
    if (before) query.set("before", before);
    const closed = await readRoute<{ tasks: Task[]; next?: string }>(
      request,
      spacePath(space.id, `/tasks?${query}`),
    );
    const found = closed.tasks.find((task) => task.key === wanted);
    if (found) return found;
    if (!closed.next) break;
    before = closed.next;
  }
  throw refuse(NO_TASK);
}

function brief(task: Task, projectKeys: Map<string, string>) {
  return {
    key: task.key,
    title: task.title,
    status: task.status,
    priority: task.priority,
    project: projectKeys.get(task.project_id) ?? "",
    assignee: task.assignee_agent_id
      ? { agent_id: task.assignee_agent_id }
      : task.assignee_user_id
        ? { user_id: task.assignee_user_id }
        : null,
    start_on: task.start_on ?? null,
    due_on: task.due_on ?? null,
    ...(task.recurrence ? { repeats: task.recurrence } : {}),
    subtasks: task.subtask_count ? `${task.subtasks_done}/${task.subtask_count}` : undefined,
    pull_requests: task.pull_requests.map((pr) => ({
      number: pr.number,
      state: pr.state,
      url: pr.url,
    })),
  };
}

async function labelIds(request: LocalToolRequest, space: SpaceRow, names: string[]) {
  const { labels } = await readRoute<{ labels: Label[] }>(
    request,
    spacePath(space.id, "/task-labels"),
  );
  const ids: string[] = [];
  for (const name of names) {
    const wanted = name.trim();
    const known = labels.find((label) => label.name.toLowerCase() === wanted.toLowerCase());
    if (known) {
      ids.push(known.id);
      continue;
    }
    const made = await writeRoute<Label>(request, spacePath(space.id, "/task-labels"), "POST", {
      name: wanted,
      tone: 0,
    });
    ids.push(made.id);
  }
  return ids;
}

async function assigneeChange(request: LocalToolRequest, raw: string) {
  const value = raw.trim();
  if (!value) return {};
  if (value === "nobody") return { assignee_user_id: "", assignee_agent_id: "" };
  if (value === "me") {
    const { agentId, threadId } = await runIdentity(request);
    if (!agentId)
      throw refuse("this run has no agent to give the task to; pass a member's user id");
    return { assignee_agent_id: agentId, assignee_user_id: "", agent_thread_id: threadId };
  }
  return value.startsWith("agent:")
    ? { assignee_agent_id: value.slice(6), assignee_user_id: "" }
    : { assignee_user_id: value, assignee_agent_id: "" };
}

async function asAgent(request: LocalToolRequest, space: SpaceRow) {
  const { agentId } = await runIdentity(request);
  if (!agentId) return {};
  const { agents } = await readRoute<{ agents: { agent_id: string }[] }>(
    request,
    spacePath(space.id, "/agents"),
  );
  return agents.some((agent) => agent.agent_id === agentId) ? { as_agent: agentId } : {};
}

const refusedChange = (refused: { status: number; code?: string }) =>
  refused.status === 409
    ? "someone changed this task at the same time; read it again with task_get and retry"
    : refused.status === 400
      ? "a value was not accepted: check the status, priority, assignee and due date (YYYY-MM-DD)"
      : refused.status === 404
        ? NO_TASK
        : undefined;

const projectList = routedTool("read", async (request, space) => {
  onlyFields(request.input, ["space"]);
  return {
    projects: (await projects(request, space))
      .filter((project) => !project.archived_at)
      .map((project) => ({
        key: project.key,
        name: project.name,
        ...(project.github_repo ? { repository: project.github_repo } : {}),
        open: project.task_count - project.done_count,
        done: project.done_count,
      })),
  };
});

const taskList = routedTool("read", async (request, space) => {
  onlyFields(request.input, ["project", "status", "assignee", "space"]);
  const projectRef = text(request.input, "project", { min: 1, max: 200 });
  const status =
    text(request.input, "status", { allowed: [...STATUSES, "open", "closed"] }) || "open";
  const assignee = text(request.input, "assignee", { min: 1, max: 200 }).trim();
  const all = await projects(request, space);
  const keys = new Map(all.map((project) => [project.id, project.key]));
  const project = projectRef ? await projectNamed(request, space, projectRef) : null;
  const closed = status === "closed" || status === "done" || status === "canceled";
  const query = new URLSearchParams();
  if (project) query.set("project", project.id);
  if (closed) query.set("scope", "closed");
  const { tasks } = await readRoute<{ tasks: Task[] }>(
    request,
    spacePath(space.id, `/tasks?${query}`),
  );
  const me = assignee === "me" ? (await runIdentity(request)).agentId : "";
  const shown = tasks.filter(
    (task) =>
      (status === "open" || status === "closed" || task.status === status) &&
      (!assignee ||
        (assignee === "me"
          ? task.assignee_agent_id === me
          : assignee === "nobody"
            ? !task.assignee_agent_id && !task.assignee_user_id
            : task.assignee_user_id === assignee ||
              task.assignee_agent_id === assignee.replace(/^agent:/, ""))),
  );
  return {
    tasks: shown.slice(0, LIST_LIMIT).map((task) => brief(task, keys)),
    more: Math.max(0, shown.length - LIST_LIMIT),
  };
});

const taskGet = routedTool("read", async (request, space) => {
  onlyFields(request.input, ["task", "space"]);
  const reference = text(request.input, "task", { required: true, min: 1, max: 200 });
  const found = await taskNamed(request, space, reference);
  const detail = await readRoute<Detail>(
    request,
    spacePath(space.id, `/tasks/${segment(found.id)}`),
  );
  const keys = new Map(
    (await projects(request, space)).map((project) => [project.id, project.key]),
  );
  const setup = await setupOf(request, space, detail.task.project_id);
  return {
    task: {
      ...brief(detail.task, keys),
      description: clipText(detail.task.description, 8000),
      revision: detail.task.revision,
    },
    subtasks: detail.subtasks.map((task) => brief(task, keys)),
    comments: detail.comments.slice(-30).map((comment) => ({
      by: comment.author_agent_id
        ? { agent_id: comment.author_agent_id }
        : { user_id: comment.author_user_id },
      text: clipText(comment.body, 2000),
      at: comment.created_at,
    })),
    parents: (detail.ancestors ?? []).map((item) => item.key),
    column:
      setup?.columns.find((column) => column.id === detail.task.column_id)?.name ??
      setup?.columns.find((column) => column.kind === detail.task.status)?.name ??
      null,
    fields: Object.fromEntries(
      (setup?.fields ?? []).map((field) => [field.name, detail.task.fields?.[field.id] ?? null]),
    ),
    relations: (detail.relations ?? []).map((relation) => ({
      kind:
        relation.kind === "related"
          ? "related"
          : relation.direction === "out"
            ? "blocks"
            : "blocked_by",
      task: relation.task.key,
      title: relation.task.title,
      status: relation.task.status,
    })),
    links: (detail.links ?? []).map((link) => ({ url: link.url, title: link.title })),
    files: (detail.attachments ?? []).map((file) => ({
      name: file.name,
      type: file.mime_type,
      bytes: file.byte_size,
    })),
    time_logged_minutes: Math.round(
      (detail.time_entries ?? []).reduce(
        (sum, entry) =>
          sum +
          ((entry.ended_at ? Date.parse(entry.ended_at) : Date.now()) -
            Date.parse(entry.started_at)) /
            60000,
        0,
      ),
    ),
    activity: detail.activity.slice(-20).map((entry) => ({
      kind: entry.kind,
      by: entry.actor_agent_id
        ? { agent_id: entry.actor_agent_id }
        : entry.actor_github
          ? { github: entry.actor_github }
          : { user_id: entry.actor_user_id },
      data: entry.data,
      at: entry.created_at,
    })),
  };
});

function fields(input: Record<string, unknown>) {
  return {
    title: text(input, "title", { min: 1, max: 240 }),
    description: text(input, "description", { max: 20000 }),
    status: text(input, "status", { allowed: STATUSES }),
    priority: text(input, "priority", { allowed: PRIORITIES }),
    assignee: text(input, "assignee", { min: 1, max: 200 }),
    due: text(input, "due_on", { max: 10 }),
    start: text(input, "start_on", { max: 10 }),
    column: text(input, "column", { min: 1, max: 40 }),
    repeats: text(input, "repeats", {
      allowed: ["none", "daily", "weekly", "monthly", "yearly"],
    }),
    every: integer(input, "repeat_every", 1, 99),
    weekdays: textList(input, "repeat_on", { max: 7, itemMin: 2, itemMax: 3 }),
    fieldValues: input.fields,
    labels: textList(input, "labels", { max: 20, itemMin: 1, itemMax: 40 }),
  };
}

const weekdayNames = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

function recurrenceOf(input: ReturnType<typeof fields>) {
  if (!input.repeats) return {};
  if (input.repeats === "none") return { recurrence: null };
  const weekdays = (input.weekdays ?? []).map((day) =>
    weekdayNames.indexOf(day.slice(0, 3).toLowerCase()),
  );
  if (weekdays.some((day) => day < 0) || (weekdays.length && input.repeats !== "weekly"))
    throw refuse(BAD_SCHEMA);
  let zone: string | undefined;
  try {
    zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  } catch {
    zone = undefined;
  }
  return {
    recurrence: {
      frequency: input.repeats,
      interval: input.every ?? 1,
      ...(weekdays.length ? { weekdays: [...new Set(weekdays)].sort() } : {}),
      ...(zone ? { time_zone: zone } : {}),
    },
  };
}

async function columnAndFields(
  request: LocalToolRequest,
  space: SpaceRow,
  projectId: string,
  input: ReturnType<typeof fields>,
) {
  if (!input.column && input.fieldValues === undefined) return {};
  const setup = await setupOf(request, space, projectId);
  const change: Record<string, unknown> = {};
  if (input.column) {
    const wanted = input.column.trim().toLowerCase();
    const column = setup?.columns.find((item) => item.name.toLowerCase() === wanted && item.id);
    if (column) change.column_id = column.id;
    else {
      const byKind = setup?.columns.find((item) => item.name.toLowerCase() === wanted);
      if (!byKind) throw refuse("no column with that name in this project; call project_get");
      change.status = byKind.kind;
    }
  }
  if (input.fieldValues !== undefined) {
    if (
      !input.fieldValues ||
      typeof input.fieldValues !== "object" ||
      Array.isArray(input.fieldValues)
    )
      throw refuse(BAD_SCHEMA);
    const values: Record<string, string> = {};
    for (const [name, raw] of Object.entries(input.fieldValues as Record<string, unknown>)) {
      const field = setup?.fields.find(
        (item) => item.name.toLowerCase() === name.trim().toLowerCase(),
      );
      if (!field) throw refuse(`no field named ${name} in this project; call project_get`);
      if (raw === null || raw === "") values[field.id] = "";
      else if (field.kind === "multiselect")
        values[field.id] = JSON.stringify(Array.isArray(raw) ? raw.map(String) : [String(raw)]);
      else if (field.kind === "checkbox")
        values[field.id] = raw === true || raw === "true" ? "true" : "false";
      else values[field.id] = String(raw);
    }
    change.fields = values;
  }
  return change;
}

async function changeOf(
  request: LocalToolRequest,
  space: SpaceRow,
  input: ReturnType<typeof fields>,
) {
  if (input.due && !/^\d{4}-\d{2}-\d{2}$/.test(input.due)) throw refuse(BAD_SCHEMA);
  if (input.start && !/^\d{4}-\d{2}-\d{2}$/.test(input.start)) throw refuse(BAD_SCHEMA);
  return {
    ...(input.start ? { start_on: input.start } : {}),
    ...recurrenceOf(input),
    ...(input.title ? { title: input.title } : {}),
    ...(input.description ? { description: input.description } : {}),
    ...(input.status ? { status: input.status } : {}),
    ...(input.priority ? { priority: input.priority } : {}),
    ...(input.due ? { due_on: input.due } : {}),
    ...(input.labels ? { label_ids: await labelIds(request, space, input.labels) } : {}),
    ...(await assigneeChange(request, input.assignee)),
    ...(await asAgent(request, space)),
  };
}

const taskCreate = routedTool("create", async (request, space) => {
  onlyFields(request.input, [
    "project",
    "title",
    "description",
    "status",
    "priority",
    "assignee",
    "due_on",
    "start_on",
    "column",
    "fields",
    "repeats",
    "repeat_every",
    "repeat_on",
    "labels",
    "parent",
    "space",
  ]);
  const project = await projectNamed(
    request,
    space,
    text(request.input, "project", { required: true, min: 1, max: 200 }),
  );
  const input = fields(request.input);
  if (!input.title.trim()) throw refuse(BAD_SCHEMA);
  const parentRef = text(request.input, "parent", { min: 1, max: 200 });
  const parent = parentRef ? await taskNamed(request, space, parentRef) : null;
  const made = await rewordRefusal(
    async () =>
      writeRoute<Task>(request, spacePath(space.id, "/tasks"), "POST", {
        project_id: project.id,
        ...(await changeOf(request, space, input)),
        ...(await columnAndFields(request, space, project.id, input)),
        ...(parent ? { parent_task_id: parent.id } : {}),
      }),
    refusedChange,
  );
  return { task: { key: made.key, title: made.title, status: made.status } };
});

const taskUpdate = routedTool("change", async (request, space) => {
  onlyFields(request.input, [
    "task",
    "title",
    "description",
    "status",
    "priority",
    "assignee",
    "due_on",
    "start_on",
    "column",
    "fields",
    "repeats",
    "repeat_every",
    "repeat_on",
    "labels",
    "parent",
    "space",
  ]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const input = fields(request.input);
  const parentRef = text(request.input, "parent", { min: 1, max: 200 });
  const parent =
    parentRef && parentRef !== "none" ? await taskNamed(request, space, parentRef) : null;
  const change = {
    ...(await changeOf(request, space, input)),
    ...(await columnAndFields(request, space, found.project_id, input)),
    ...(parentRef ? { parent_task_id: parent?.id ?? "" } : {}),
  };
  if (Object.keys(change).every((key) => key === "as_agent")) throw refuse(BAD_SCHEMA);
  const updated = await rewordRefusal(
    () =>
      writeRoute<Task>(request, spacePath(space.id, `/tasks/${segment(found.id)}`), "PATCH", {
        ...change,
        revision: found.revision,
      }),
    refusedChange,
  );
  return { task: { key: updated.key, status: updated.status, priority: updated.priority } };
});

const taskComment = routedTool("change", async (request, space) => {
  onlyFields(request.input, ["task", "message", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const message = text(request.input, "message", { required: true, min: 1, max: 10000 });
  if (!message.trim()) throw refuse(BAD_SCHEMA);
  await rewordRefusal(
    async () =>
      writeRoute(request, spacePath(space.id, `/tasks/${segment(found.id)}/comments`), "POST", {
        body: message,
        ...(await asAgent(request, space)),
      }),
    refusedChange,
  );
  return { commented: found.key };
});

const taskLinkPullRequest = routedTool("change", async (request, space) => {
  onlyFields(request.input, ["task", "url", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const url = text(request.input, "url", { required: true, min: 20, max: 300 }).trim();
  if (!/^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/pull\/\d+\/?$/.test(url)) {
    throw refuse("pass the pull request's GitHub address, https://github.com/owner/repo/pull/123");
  }
  const owner = (await projects(request, space)).find((project) => project.id === found.project_id);
  if (owner && !owner.github_repo) {
    throw refuse("this task's project has no GitHub repository, so it can't link a pull request");
  }
  const updated = await rewordRefusal(
    async () =>
      writeRoute<Task>(
        request,
        spacePath(space.id, `/tasks/${segment(found.id)}/pull-requests`),
        "POST",
        {
          url,
          ...(await asAgent(request, space)),
        },
      ),
    refusedChange,
  );
  return { task: { key: updated.key, status: updated.status } };
});

const projectGet = routedTool("read", async (request, space) => {
  onlyFields(request.input, ["project", "space"]);
  const project = await projectNamed(
    request,
    space,
    text(request.input, "project", { required: true, min: 1, max: 200 }),
  );
  const setup = await setupOf(request, space, project.id);
  return {
    project: {
      key: project.key,
      name: project.name,
      ...(project.github_repo ? { repository: project.github_repo } : {}),
    },
    columns: (setup?.columns ?? []).map((column) => ({ name: column.name, state: column.kind })),
    fields: (setup?.fields ?? []).map((field) => ({
      name: field.name,
      type: field.kind,
      ...(field.options.length
        ? { options: field.options.filter((option) => !field.hidden_options.includes(option)) }
        : {}),
      required: field.required,
    })),
    automations: (setup?.rules ?? []).map((rule) => ({
      when: rule.event === "pr_opened" ? "pull request opened" : "pull request merged",
      move_to: setup?.columns.find((column) => column.id === rule.column_id)?.name ?? "",
    })),
  };
});

const labelList = routedTool("read", async (request, space) => {
  onlyFields(request.input, ["space"]);
  const { labels } = await readRoute<{ labels: Label[] }>(
    request,
    spacePath(space.id, "/task-labels"),
  );
  return { labels: labels.map((label) => label.name) };
});

const taskRelate = routedTool("change", async (request, space) => {
  onlyFields(request.input, ["task", "other", "kind", "remove", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const other = await taskNamed(
    request,
    space,
    text(request.input, "other", { required: true, min: 1, max: 200 }),
  );
  const kind =
    text(request.input, "kind", { allowed: ["blocks", "blocked_by", "related"] }) || "related";
  if (request.input.remove === true) {
    const detail = await readRoute<Detail>(
      request,
      spacePath(space.id, `/tasks/${segment(found.id)}`),
    );
    const relation = (detail.relations ?? []).find((item) => item.task.id === other.id);
    if (!relation) throw refuse("these tasks aren't linked");
    await rewordRefusal(
      () =>
        writeRoute(
          request,
          spacePath(space.id, `/tasks/${segment(found.id)}/relations/${segment(relation.id)}`),
          "DELETE",
        ),
      refusedChange,
    );
    return { unlinked: [found.key, other.key] };
  }
  await rewordRefusal(
    async () =>
      writeRoute(request, spacePath(space.id, `/tasks/${segment(found.id)}/relations`), "POST", {
        task_id: other.id,
        kind,
        ...(await asAgent(request, space)),
      }),
    (refused) =>
      refused.status === 409 ? "these tasks are already linked" : refusedChange(refused),
  );
  return { linked: { task: found.key, kind, other: other.key } };
});

const taskAddLink = routedTool("change", async (request, space) => {
  onlyFields(request.input, ["task", "url", "title", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const url = text(request.input, "url", { required: true, min: 3, max: 2000 }).trim();
  const title = text(request.input, "title", { max: 200 });
  await rewordRefusal(
    async () =>
      writeRoute(request, spacePath(space.id, `/tasks/${segment(found.id)}/links`), "POST", {
        url,
        title,
        ...(await asAgent(request, space)),
      }),
    refusedChange,
  );
  return { task: found.key, linked: url };
});

const taskMove = routedTool("change", async (request, space) => {
  onlyFields(request.input, ["task", "project", "status", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const project = await projectNamed(
    request,
    space,
    text(request.input, "project", { required: true, min: 1, max: 200 }),
  );
  const status = text(request.input, "status", { allowed: STATUSES });
  const moved = await rewordRefusal(
    async () =>
      writeRoute<Task>(request, spacePath(space.id, `/tasks/${segment(found.id)}/move`), "POST", {
        project_id: project.id,
        ...(status ? { status } : {}),
        ...(await asAgent(request, space)),
      }),
    refusedChange,
  );
  return { moved: { from: found.key, to: moved.key } };
});

const taskDuplicate = routedTool("create", async (request, space) => {
  onlyFields(request.input, ["task", "title", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const title = text(request.input, "title", { min: 1, max: 240 });
  const made = await rewordRefusal(
    async () =>
      writeRoute<Task>(
        request,
        spacePath(space.id, `/tasks/${segment(found.id)}/duplicate`),
        "POST",
        {
          ...(title ? { title } : {}),
          ...(await asAgent(request, space)),
        },
      ),
    refusedChange,
  );
  return { task: { key: made.key, title: made.title } };
});

const taskTime = routedTool("change", async (request, space) => {
  onlyFields(request.input, ["task", "action", "minutes", "note", "space"]);
  const found = await taskNamed(
    request,
    space,
    text(request.input, "task", { required: true, min: 1, max: 200 }),
  );
  const action = text(request.input, "action", {
    required: true,
    allowed: ["start", "stop", "log"],
  });
  const minutes = integer(request.input, "minutes", 1, 100000);
  const note = text(request.input, "note", { max: 500 });
  const path = spacePath(space.id, `/tasks/${segment(found.id)}/time`);
  if (action === "log") {
    if (!minutes) throw refuse("say how many minutes to log");
    const end = new Date();
    const start = new Date(end.getTime() - minutes * 60000);
    await rewordRefusal(
      () =>
        writeRoute(request, path, "POST", {
          started_at: start.toISOString(),
          ended_at: end.toISOString(),
          note,
        }),
      refusedChange,
    );
    return { task: found.key, logged_minutes: minutes };
  }
  await rewordRefusal(
    () => writeRoute(request, path, "POST", action === "stop" ? { stop: true } : {}),
    (refused) =>
      refused.status === 409
        ? "a timer is already running on this task"
        : refused.status === 404 && action === "stop"
          ? "no timer of yours is running on this task"
          : refusedChange(refused),
  );
  return { task: found.key, timer: action === "start" ? "running" : "stopped" };
});

export const taskTools: Record<string, LocalToolHandler> = {
  "project.get": projectGet,
  "label.list": labelList,
  "task.relate": taskRelate,
  "task.add_link": taskAddLink,
  "task.move": taskMove,
  "task.duplicate": taskDuplicate,
  "task.time": taskTime,
  "project.list": projectList,
  "task.list": taskList,
  "task.get": taskGet,
  "task.create": taskCreate,
  "task.update": taskUpdate,
  "task.comment": taskComment,
  "task.link_pr": taskLinkPullRequest,
};
