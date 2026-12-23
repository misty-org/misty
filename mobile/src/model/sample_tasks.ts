import { defaultColumns, taskIsOpen, type ProjectMember, type ProjectSetup, type SpaceProject, type SpaceTask, type TaskActivity, type TaskAttachment, type TaskChange, type TaskComment, type TaskDetail, type TaskLabel, type TaskLink, type TaskPriority, type TaskRelationKind, type TaskStatus, type TaskSummary, type TaskTemplate } from "@misty/work/tasks/task_types";
import { addDays, dayString } from "@misty/ui-native";
import { useDraftFiles } from "./draft_files";
import { now, refuse, type Body, type Route } from "./sample_route";

// Invented projects and tasks, and a server that keeps them like Misty's does. Delete this file when the real client lands.

const me = "me";
const day = (from: number) => dayString(addDays(new Date(), from));
const ago = (hours: number) => new Date(Date.now() - hours * 3_600_000).toISOString();
let made = 0;
const id = (kind: string) => `${kind}-new-${++made}`;

const pick = <Item,>(list: Item[], test: (item: Item) => boolean, what = "That"): Item => {
  const found = list.find(test);
  if (!found) throw refuse(`${what} no longer exists.`, 404);
  return found;
};
const drop = <Item,>(list: Item[], test: (item: Item) => boolean) => {
  for (let at = list.length - 1; at >= 0; at--) if (test(list[at]!)) list.splice(at, 1);
  return {};
};

const project = (key: string, space: string, name: string, position: number, more: Partial<SpaceProject> = {}): SpaceProject => ({
  id: key.toLowerCase(), space_id: space, name, key, description: "", position, owner_user_id: me, role: "admin", task_count: 0, done_count: 0, can_manage: true, revision: 1, created_at: ago(900), updated_at: ago(3), ...more,
});
const projects: SpaceProject[] = [
  project("STO", "harbor", "Storefront", 0, { description: "The shop people buy from.", repository_url: "https://github.com/harbor-goods/storefront.git", repository_default_branch: "main" }),
  project("ORD", "harbor", "Orders API", 1, { repository_url: "git@github.com:harbor-goods/orders-api.git", repository_default_branch: "main" }),
  project("WIN", "harbor", "Winter launch", 2, { owner_user_id: "lena", role: "member", can_manage: false }),
  project("RDG", "trail", "Ridge walk", 0),
];

const setups: ProjectSetup[] = [
  {
    project_id: "sto", icon: "store", include_subtasks: true,
    columns: [
      { id: "sto-todo", name: "Todo", kind: "todo", position: 0 },
      { id: "sto-doing", name: "In progress", kind: "in_progress", position: 1 },
      { id: "sto-review", name: "In review", kind: "in_review", position: 2 },
      { id: "sto-staging", name: "On staging", kind: "in_review", position: 3 },
      { id: "sto-done", name: "Done", kind: "done", position: 4 },
    ],
    fields: [
      { id: "browser", name: "Browser", kind: "multiselect", options: ["Safari", "Chrome", "Firefox"], hidden_options: [], required: false, default_value: "", position: 0 },
      { id: "size", name: "Size", kind: "select", options: ["Small", "Medium", "Large"], hidden_options: [], required: false, default_value: "", position: 1 },
    ],
    templates: [{ id: "bug", name: "Bug report", title: "", description: "**What happened**\n\n**What should have happened**\n\n**Steps**\n\n1. ", priority: "medium", label_ids: ["bug"], fields: {}, position: 0 }],
  },
  { project_id: "ord", icon: "server", include_subtasks: true, columns: defaultColumns, fields: [] },
  { project_id: "win", icon: "megaphone", include_subtasks: true, columns: defaultColumns, fields: [] },
  { project_id: "rdg", icon: "", include_subtasks: true, columns: defaultColumns, fields: [] },
];
const setupOf = (project: string | undefined) => pick(setups, (item) => item.project_id === project);

const members: Record<string, ProjectMember[]> = {
  sto: ["me:admin", "theo:member", "priya:member"].map(member), ord: ["me:admin", "marcus:member"].map(member), win: ["lena:admin", "me:member", "ana:member", "marcus:member"].map(member), rdg: ["me:admin", "sam:member"].map(member),
};
function member(said: string): ProjectMember {
  const [user_id = "", role] = said.split(":");
  return { user_id, role: role === "admin" ? "admin" : "member", created_at: ago(900) };
}

const label = (space_id: string, key: string, name: string, tone: number, position: number): TaskLabel => ({ id: key, space_id, name, tone, position });
const labels: TaskLabel[] = [
  label("harbor", "bug", "Bug", 6, 0),
  label("harbor", "design", "Design", 3, 1),
  label("harbor", "content", "Content", 5, 2),
  label("harbor", "speed", "Performance", 4, 3),
  label("harbor", "a11y", "Accessibility", 2, 4),
  label("trail", "gear", "Gear", 7, 0),
];

type Row = { id: string; projectId: string; number: number; status: TaskStatus; priority: TaskPriority; assigneeId?: string; labelIds: string[]; startOn?: string; dueOn?: string; parentId?: string; title: string; description: string };

const rows: Row[] = [
  {
    id: "sto-41", projectId: "sto", number: 41, status: "in_review", priority: "high", assigneeId: "me", labelIds: ["bug"], dueOn: day(1),
    title: "EU promo codes skip tax",
    description: "Orders in the EU that use a promo code are charged no VAT. `applyPromo` takes the discount off before it looks up the region.\n\nFour orders so far: 20377, 20391, 20402 and 20418.\n\n- [x] Work out the region first\n- [x] Tests for Germany, France and the Netherlands\n- [ ] Refund or correct the four orders\n- [ ] Tell Priya once it's live",
  },
  {
    id: "sto-44", projectId: "sto", number: 44, status: "todo", priority: "high", assigneeId: "me", labelIds: ["a11y", "content"], dueOn: day(-1),
    title: "Write alt text for the new product photos",
    description: "48 products, two photos each. Say what's in the picture, not how it makes you feel.",
  },
  {
    id: "win-12", projectId: "win", number: 12, status: "todo", priority: "medium", assigneeId: "me", labelIds: ["design"], dueOn: day(0),
    title: "Approve the green blanket as the hero",
    description: "We only have 60 grey throws until February, so Lena wants to lead with green instead.",
  },
  {
    id: "sto-38", projectId: "sto", number: 38, status: "todo", priority: "low", assigneeId: "me", labelIds: [], dueOn: day(5),
    title: "Update dependencies",
    description: "One at a time, running the tests after each. 6 of 14 are done.",
  },
  {
    id: "rdg-2", projectId: "rdg", number: 2, status: "todo", priority: "none", assigneeId: "me", labelIds: ["gear"], dueOn: day(4),
    title: "Pack the spare poles for Sam", description: "",
  },
  {
    id: "ord-17", projectId: "ord", number: 17, status: "in_progress", priority: "urgent", assigneeId: "me", labelIds: ["bug"], dueOn: day(0),
    title: "Retry failed webhook deliveries",
    description: "The warehouse endpoint timed out for seven minutes and four orders never arrived.\n\n- [x] Retry with backoff, starting at 30 seconds\n- [x] Give up after 24 hours\n- [ ] Check it against a real queue",
  },
  {
    id: "win-7", projectId: "win", number: 7, status: "in_progress", priority: "high", assigneeId: "ana", labelIds: ["design"], startOn: day(-6), dueOn: day(3),
    title: "Build the winter landing page",
    description: "Goes live with the collection on January 12. It's on staging: https://staging.harborgoods.example/winter",
  },
  {
    id: "win-8", projectId: "win", number: 8, status: "in_progress", priority: "medium", assigneeId: "ana", labelIds: ["content"], dueOn: day(1), parentId: "win-7",
    title: "Add the size guide", description: "",
  },
  { id: "win-10", projectId: "win", number: 10, status: "done", priority: "none", assigneeId: "ana", labelIds: ["bug"], parentId: "win-7", title: "Stop the filter bar jumping when it sticks", description: "" },
  { id: "win-11", projectId: "win", number: 11, status: "done", priority: "none", assigneeId: "lena", labelIds: ["design"], parentId: "win-7", title: "Open with two big photos", description: "" },
  {
    id: "win-9", projectId: "win", number: 9, status: "todo", priority: "high", assigneeId: "marcus", labelIds: [], dueOn: day(-2),
    title: "Get a restock date for the grey throws", description: "The mill said February. We need the week.",
  },
  {
    id: "win-13", projectId: "win", number: 13, status: "todo", priority: "medium", assigneeId: "lena", labelIds: ["content"], dueOn: day(9),
    title: "Write the launch email", description: "",
  },
  {
    id: "sto-45", projectId: "sto", number: 45, status: "in_review", priority: "medium", assigneeId: "theo", labelIds: ["speed"], dueOn: day(2),
    title: "Load product photos at the size they're shown", description: "Product pages send 2 MB of photos to a phone that shows 200 KB of them.",
  },
  { id: "sto-47", projectId: "sto", number: 47, status: "todo", priority: "none", labelIds: [], title: "Remember the last address used at checkout", description: "" },
  { id: "rdg-1", projectId: "rdg", number: 1, status: "in_progress", priority: "high", assigneeId: "sam", labelIds: [], dueOn: day(3), title: "Check the webcam for ice on the ridge", description: "" },
  { id: "rdg-3", projectId: "rdg", number: 3, status: "todo", priority: "low", labelIds: [], dueOn: day(4), title: "Book lunch for six at the hut", description: "" },
  { id: "sto-33", projectId: "sto", number: 33, status: "done", priority: "medium", assigneeId: "me", labelIds: ["a11y"], title: "Label the checkout buttons for VoiceOver", description: "Five buttons had no label." },
  { id: "sto-40", projectId: "sto", number: 40, status: "done", priority: "medium", assigneeId: "theo", labelIds: [], title: "Fill in the city from the postcode", description: "" },
  { id: "sto-29", projectId: "sto", number: 29, status: "canceled", priority: "low", assigneeId: "me", labelIds: [], title: "Add a countdown to the sale banner", description: "" },
  { id: "ord-14", projectId: "ord", number: 14, status: "backlog", priority: "medium", assigneeId: "me", labelIds: [], title: "Move nightly backups to R2", description: "The script is ready to test on the Linux tower." },
  { id: "ord-18", projectId: "ord", number: 18, status: "backlog", priority: "none", labelIds: [], title: "Alert someone when a delivery gives up", description: "" },
];

const inProject = (project: string | undefined) => pick(projects, (item) => item.id === project, "This project");
const sizedFields: Record<string, string> = { browser: '["Safari","Chrome"]', size: "Small" };
const tasks: SpaceTask[] = rows.map((row, index) => ({
  id: row.id, space_id: inProject(row.projectId).space_id, project_id: row.projectId, number: row.number, key: `${inProject(row.projectId).key}-${row.number}`, title: row.title, description: row.description,
  status: row.status, priority: row.priority, rank: String(index).padStart(4, "0"), assignee_user_id: row.assigneeId, fields: row.id === "sto-41" ? sizedFields : {},
  start_on: row.startOn, due_on: row.dueOn, parent_task_id: row.parentId, created_by_user_id: me, label_ids: row.labelIds, subtask_count: 0, subtasks_done: 0, can_manage: true, revision: 1,
  recurrence: row.id === "sto-38" ? { frequency: "monthly", interval: 1 } : undefined, created_at: ago(170 - index), updated_at: ago(5),
}));

type Relation = { id: string; kind: "blocks" | "related"; from: string; to: string };
const relations: Relation[] = [
  { id: "r1", kind: "blocks", from: "ord-17", to: "ord-18" },
  { id: "r2", kind: "blocks", from: "win-12", to: "win-7" },
];
const links: (TaskLink & { task: string })[] = [
  { id: "l1", task: "win-12", url: "https://staging.harborgoods.example/winter?hero=green", title: "Both heroes on staging", created_at: ago(1) },
  { id: "l2", task: "sto-41", url: "https://github.com/harbor-goods/storefront/pull/212", title: "", created_at: ago(2) },
];
const attachments: (TaskAttachment & { task: string })[] = [
  { id: "a1", task: "ord-17", name: "failed-deliveries.csv", mime_type: "text/csv", byte_size: 8214, uploader_user_id: "marcus", created_at: ago(5) },
];

type Entry = TaskActivity & { task: string };
let entries = 0;
const entry = (task: string, actor: string, hours: number, kind: string, data: Record<string, unknown> = {}): Entry => ({ id: ++entries, task, actor_user_id: actor, kind, data, created_at: ago(hours) });
const activity: Entry[] = [
  entry("sto-41", "priya", 28, "created"),
  entry("sto-41", "theo", 27.6, "priority", { to: "high" }),
  entry("sto-41", "me", 27, "assignee", { user_id: "me" }),
  entry("sto-41", "me", 2.2, "status", { from: "in_progress", to: "in_review" }),
  entry("ord-17", "me", 23, "created"),
  entry("ord-17", "me", 6, "status", { from: "todo", to: "in_progress" }),
  entry("win-7", "ana", 150, "created"),
  entry("win-12", "lena", 0.3, "created"),
  entry("win-12", "lena", 0.3, "assignee", { user_id: "me" }),
];

const said = (key: string, task_id: string, author: string, hours: number, body: string): TaskComment => ({ id: key, task_id, author_user_id: author, body, can_edit: author === me, created_at: ago(hours) });
const comments: TaskComment[] = [
  said("c1", "sto-41", "theo", 27.5, "It only happens when the code is typed at checkout. Codes from an email link are fine."),
  said("c2", "sto-41", "me", 2.1, "Fixed and ready for a look. Orders outside the EU are unchanged."),
  said("c3", "sto-41", "priya", 0.7, "Works for me on staging with **WINTER10** and **HELLO5** 👍"),
  said("c4", "ord-17", "marcus", 5, "Can we see which orders were retried? I'd like to match them against the shelf."),
  said("c5", "win-12", "lena", 0.2, "Both versions are on staging. Add `?hero=green` to the address to see the new one."),
];

const taskOf = (key: string | undefined) => pick(tasks, (item) => item.id === key, "This task");
const partsOf = (key: string) => tasks.filter((item) => item.parent_task_id === key && item.status !== "canceled" && !item.archived_at);
const shown = (task: SpaceTask): SpaceTask => {
  const parts = partsOf(task.id);
  return { ...task, subtask_count: parts.length, subtasks_done: parts.filter((item) => item.status === "done").length };
};
const counted = (item: SpaceProject): SpaceProject => {
  const inside = tasks.filter((task) => task.project_id === item.id && !task.archived_at);
  return { ...item, task_count: inside.length, done_count: inside.filter((task) => task.status === "done").length };
};
const summary = ({ id, key, title, status, priority, assignee_user_id }: SpaceTask): TaskSummary => ({ id, key, title, status, priority, assignee_user_id });
const did = (task: SpaceTask, kind: string, data: Record<string, unknown> = {}) => {
  activity.push({ id: ++entries, task: task.id, actor_user_id: me, kind, data, created_at: now() });
  Object.assign(task, { updated_at: now(), revision: task.revision + 1 });
};
const nextNumber = (project: string) => Math.max(0, ...tasks.filter((task) => task.project_id === project).map((task) => task.number)) + 1;

function detail(task: SpaceTask): TaskDetail {
  const above: SpaceTask[] = [];
  for (let at = task.parent_task_id; at; at = above[0]?.parent_task_id) above.unshift(taskOf(at));
  const mine = <Item extends { task: string }>(list: Item[]) => list.filter((item) => item.task === task.id);
  return {
    task: shown(task),
    subtasks: tasks.filter((item) => item.parent_task_id === task.id && !item.archived_at).map(shown),
    comments: comments.filter((item) => item.task_id === task.id),
    activity: mine(activity),
    relations: relations.flatMap(({ id, kind, from, to }): TaskDetail["relations"] =>
      from === task.id ? [{ id, kind, direction: "out", task: summary(taskOf(to)), created_at: ago(20) }] : to === task.id ? [{ id, kind, direction: "in", task: summary(taskOf(from)), created_at: ago(20) }] : [],
    ),
    links: mine(links),
    attachments: mine(attachments),
    ancestors: above.map(summary),
  };
}

/** Changes a task, says so in its activity, and makes the next one of a task that repeats. */
function change(task: SpaceTask, { revision: _, after, archived, recurrence, column_id, fields, ...given }: TaskChange) {
  const setup = setupOf(task.project_id);
  const column = column_id ? pick(setup.columns, (item) => item.id === column_id, "This column") : undefined;
  const status = column?.kind ?? given.status;
  const note = (kind: string, from: unknown, to: unknown, data = {}) => (from ?? "") !== (to ?? "") && did(task, kind, { from, to, ...data });
  if (status) {
    const finished = status === "done" && task.status !== "done";
    if (task.status === status && column) note("column", undefined, column.name);
    else note("status", task.status, status);
    Object.assign(task, { status, column_id: column?.id, completed_at: status === "done" ? now() : undefined });
    if (finished && task.recurrence) {
      const next = add({ ...task, project_id: task.project_id, status: "todo", column_id: undefined, due_on: task.due_on && dayString(addDays(new Date(), { daily: 1, weekly: 7, monthly: 30, yearly: 365 }[task.recurrence.frequency] * task.recurrence.interval)) }, { repeats: task.key });
      next.recurrence = task.recurrence;
      task.recurrence = undefined;
    }
  }
  const { title, description, priority, assignee_user_id, label_ids, start_on, due_on, parent_task_id } = given;
  if (title !== undefined) note("title", task.title, title);
  if (description !== undefined && description !== task.description) did(task, "description");
  if (priority !== undefined) note("priority", task.priority, priority);
  if (assignee_user_id !== undefined && assignee_user_id !== (task.assignee_user_id ?? "")) did(task, "assignee", { user_id: assignee_user_id });
  if (label_ids) did(task, "labels", { to: label_ids });
  if (start_on !== undefined) note("start", task.start_on, start_on);
  if (due_on !== undefined) note("due", task.due_on, due_on);
  if (parent_task_id !== undefined) note("parent", task.parent_task_id, parent_task_id);
  if (recurrence !== undefined) did(task, "recurrence", { on: Boolean(recurrence) });
  for (const [key, value] of Object.entries(fields ?? {})) did(task, "field", { name: pick(setup.fields, (item) => item.id === key, "This field").name, to: value });
  if (archived !== undefined) did(task, archived ? "archived" : "restored");
  if (after !== undefined) task.rank = `${tasks.find((item) => item.id === after)?.rank ?? "0000"}5`;
  const blank = (value: string | undefined, last: string | undefined) => (value === undefined ? last : value || undefined);
  return Object.assign(task, {
    title: title ?? task.title, description: description ?? task.description, priority: priority ?? task.priority, label_ids: label_ids ?? task.label_ids,
    assignee_user_id: blank(assignee_user_id, task.assignee_user_id), start_on: blank(start_on, task.start_on), due_on: blank(due_on, task.due_on), parent_task_id: blank(parent_task_id, task.parent_task_id),
    recurrence: recurrence === undefined ? task.recurrence : (recurrence ?? undefined), fields: { ...task.fields, ...fields }, archived_at: archived === undefined ? task.archived_at : archived ? now() : undefined,
  });
}

function add(input: TaskChange & { project_id?: string; title?: string }, data: Record<string, unknown> = {}) {
  const home = inProject(input.project_id);
  const column = setupOf(home.id).columns.find((item) => item.id && item.id === input.column_id);
  const number = nextNumber(home.id);
  const task: SpaceTask = {
    id: id("task"), space_id: home.space_id, project_id: home.id, number, key: `${home.key}-${number}`, title: input.title ?? "", description: input.description ?? "", status: column?.kind ?? input.status ?? "todo", column_id: column?.id,
    priority: input.priority ?? "none", rank: `${Date.now()}`, assignee_user_id: input.assignee_user_id || undefined, fields: input.fields ?? {}, start_on: input.start_on || undefined, due_on: input.due_on || undefined, parent_task_id: input.parent_task_id || undefined,
    recurrence: input.recurrence ?? undefined, created_by_user_id: me, label_ids: input.label_ids ?? [], subtask_count: 0, subtasks_done: 0, can_manage: true, revision: 1, created_at: now(), updated_at: now(),
  };
  tasks.push(task);
  did(task, "created", data);
  return task;
}

const S = "^/spaces/([^/?]+)";
const at = (rest: string) => new RegExp(`${S}${rest}$`);
const listed = (space: string | undefined, query: string | undefined) => {
  const asked = new URLSearchParams(query ?? "");
  const scope = asked.get("scope");
  const inside = tasks.filter((task) => task.space_id === space && (!asked.get("project") || task.project_id === asked.get("project")));
  const found = scope === "archived" ? inside.filter((task) => task.archived_at) : inside.filter((task) => !task.archived_at && taskIsOpen(task) === (scope !== "closed"));
  return { tasks: found.map(shown) };
};
const changeIn = (body: Body) => body as unknown as TaskChange;

export const taskRoutes: Route[] = [
  ["GET", at("/projects"), (_, space) => ({ projects: projects.filter((item) => item.space_id === space).map(counted) })],
  ["POST", at("/projects"), ({ name, key, ...more }, space) => {
    const short = String(key ?? name).toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, 3) || "NEW";
    const taken = projects.some((item) => item.space_id === space && item.key === short);
    const item = { ...project(taken ? `${short}${projects.length}` : short, space ?? "", name, projects.length, more), id: id("project") };
    projects.push(item);
    setups.push({ project_id: item.id, icon: "", include_subtasks: true, columns: defaultColumns, fields: [] });
    members[item.id] = [member("me:admin")];
    return item;
  }],
  ["PUT", at("/project-order"), () => ({})],
  ["PATCH", at("/projects/([^/]+)"), ({ archived, revision: _, ...change }, space, found) => {
    const item = inProject(found);
    const { key } = change as { key?: string };
    if (key !== undefined && !key) throw refuse("A project needs a key.", 400);
    if (key && projects.some((other) => other !== item && other.space_id === space && other.key === key)) throw refuse(`${key} is another project’s key.`, 409);
    Object.assign(item, change, { revision: item.revision + 1, updated_at: now() }, archived === undefined ? {} : { archived_at: archived ? now() : undefined });
    if (key) for (const task of tasks) if (task.project_id === item.id) task.key = `${key}-${task.number}`;
    return counted(item);
  }],
  ["DELETE", at("/projects/([^/]+)"), (_, __, found) => {
    drop(tasks, (task) => task.project_id === found);
    return drop(projects, (item) => item.id === found);
  }],
  ["GET", at("/projects/([^/]+)/members"), (_, __, found) => ({ members: members[found ?? ""] ?? [] })],
  ["POST", at("/projects/([^/]+)/members"), ({ user_id, role }, _, found) => {
    const inside = (members[found ?? ""] ??= []);
    if (!inside.some((item) => item.user_id === user_id)) inside.push(member(`${user_id}:${role}`));
    return { members: inside };
  }],
  ["PATCH", at("/projects/([^/]+)/members/([^/]+)"), ({ role }, _, found, user) => {
    const inside = members[found ?? ""] ?? [];
    if (role !== "admin" && !inside.some((item) => item.role === "admin" && item.user_id !== user)) throw refuse("A project needs at least one admin.", 409);
    Object.assign(pick(inside, (item) => item.user_id === user), { role });
    return { members: inside };
  }],
  ["DELETE", at("/projects/([^/]+)/members/([^/]+)"), (_, __, found, user) => {
    const inside = members[found ?? ""] ?? [];
    if (!inside.some((item) => item.role === "admin" && item.user_id !== user)) throw refuse("A project needs at least one admin.", 409);
    return drop(inside, (item) => item.user_id === user);
  }],
  ["GET", at("/project-setups"), (_, space) => ({ setups: setups.filter((item) => projects.some((home) => home.id === item.project_id && home.space_id === space)) })],
  ["PATCH", at("/projects/([^/]+)/setup"), (input, _, found) => {
    const placed = <Item extends { id: string }>(list: Item[], kind: string) => list.map((item, position) => ({ ...item, id: item.id || id(kind), position }));
    const { columns, fields, templates, ...rest } = input as unknown as Partial<ProjectSetup>;
    return Object.assign(setupOf(found), rest, columns && { columns: placed(columns, "column") }, fields && { fields: placed(fields, "field") }, templates && { templates: placed<TaskTemplate>(templates, "template") });
  }],
  ["GET", at("/tasks(?:\\?(.*))?"), (_, space, query) => listed(space, query)],
  ["POST", at("/tasks"), (input) => shown(add(changeIn(input)))],
  ["GET", at("/tasks/search\\?(.*)"), (_, space, query) => {
    const words = (new URLSearchParams(query).get("q") ?? "").toLowerCase();
    const has = (text: string) => text.toLowerCase().includes(words);
    return {
      hits: tasks.flatMap((task) => {
        if (task.space_id !== space || task.archived_at) return [];
        const where = has(task.title) || task.key.toLowerCase() === words ? "title" : has(task.description) ? "description" : "comment";
        const excerpt = where === "title" ? "" : where === "description" ? task.description : comments.find((item) => item.task_id === task.id && has(item.body))?.body;
        return excerpt === undefined ? [] : [{ task: summary(task), excerpt, where }];
      }),
    };
  }],
  ["GET", at("/tasks/([^/?]+)"), (_, __, found) => detail(taskOf(found))],
  ["PATCH", at("/tasks/([^/?]+)"), (input, _, found) => shown(change(taskOf(found), changeIn(input)))],
  ["DELETE", at("/tasks/([^/?]+)"), (_, __, found) => drop(tasks, (task) => task.id === found)],
  ["POST", at("/tasks/([^/]+)/move"), ({ project_id }, _, found) => {
    const task = taskOf(found);
    const from = inProject(task.project_id).name;
    const home = inProject(project_id);
    const number = nextNumber(home.id);
    Object.assign(task, { project_id: home.id, number, key: `${home.key}-${number}`, column_id: undefined, fields: {} });
    did(task, "moved", { from, to_project: home.name });
    return shown(task);
  }],
  ["POST", at("/tasks/([^/]+)/duplicate"), ({ title }, _, found) => {
    const task = taskOf(found);
    return shown(add({ ...task, title: title ?? task.title, status: "todo", column_id: undefined }, { copied_from: task.key }));
  }],
  ["POST", at("/tasks/([^/]+)/comments"), ({ body }, _, found) => {
    const comment = { ...said(id("comment"), taskOf(found).id, me, 0, body) };
    comments.push(comment);
    return comment;
  }],
  ["PATCH", at("/task-comments/([^/]+)"), ({ body }, _, found) => Object.assign(pick(comments, (item) => item.id === found, "This comment"), { body, edited_at: now() })],
  ["DELETE", at("/task-comments/([^/]+)"), (_, __, found) => drop(comments, (item) => item.id === found)],
  ["POST", at("/tasks/([^/]+)/relations"), ({ task_id, kind }, _, found) => {
    const task = taskOf(found);
    const other = taskOf(task_id);
    if (task === other) throw refuse("A task can’t be linked to itself.", 400);
    const way = kind as TaskRelationKind;
    relations.push({ id: id("relation"), kind: way === "related" ? "related" : "blocks", from: way === "blocked_by" ? other.id : task.id, to: way === "blocked_by" ? task.id : other.id });
    did(task, "relation", { kind, task: other.key, added: true });
    return shown(task);
  }],
  ["DELETE", at("/tasks/([^/]+)/relations/([^/]+)"), (_, __, found, relation) => {
    drop(relations, (item) => item.id === relation);
    return shown(taskOf(found));
  }],
  ["POST", at("/tasks/([^/]+)/links"), ({ url, title }, _, found) => {
    const task = taskOf(found);
    links.push({ id: id("link"), task: task.id, url, title, created_by_user_id: me, created_at: now() });
    did(task, "link", { url, title, added: true });
    return shown(task);
  }],
  ["DELETE", at("/tasks/([^/]+)/links/([^/]+)"), (_, __, found, link) => {
    drop(links, (item) => item.id === link);
    return shown(taskOf(found));
  }],
  ["POST", at("/tasks/([^/]+)/attachments"), ({ attachment_ids }, _, found) => {
    const task = taskOf(found);
    const picked = Object.values(useDraftFiles.getState().byDraft).flat().filter((file) => file.sent && (attachment_ids as string[]).includes(file.sent.id));
    for (const file of picked) attachments.push({ id: file.sent!.id, task: task.id, name: file.name, mime_type: file.mime, byte_size: file.size, uploader_user_id: me, created_at: now() });
    did(task, "attachment", { names: picked.map((file) => file.name), added: true });
    return shown(task);
  }],
  ["DELETE", at("/tasks/([^/]+)/attachments/([^/]+)"), (_, __, found, file) => {
    drop(attachments, (item) => item.id === file);
    return shown(taskOf(found));
  }],
  ["GET", at("/task-labels"), (_, space) => ({ labels: labels.filter((item) => item.space_id === space) })],
  ["POST", at("/task-labels"), ({ name, tone }, space) => {
    if (labels.some((item) => item.space_id === space && item.name.toLowerCase() === String(name).toLowerCase())) throw refuse(`There is already a label called ${name}.`, 409);
    const item = label(space ?? "", id("label"), name, tone, labels.length);
    labels.push(item);
    return item;
  }],
  ["PATCH", at("/task-labels/([^/]+)"), (change, _, found) => Object.assign(pick(labels, (item) => item.id === found, "This label"), change)],
  ["DELETE", at("/task-labels/([^/]+)"), (_, __, found) => {
    for (const task of tasks) task.label_ids = task.label_ids.filter((item) => item !== found);
    return drop(labels, (item) => item.id === found);
  }],
];
