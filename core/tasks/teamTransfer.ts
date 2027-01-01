import type { SpaceTeam, SpaceTask, TaskChange, TaskPriority, TaskStatus } from "./taskTypes";
import type { TasksAPI } from "./tasksApi";

/** A team's tasks as the text of a JSON file, and that file's name. */
export function tasksFile(
  team: SpaceTeam,
  tasks: SpaceTask[],
  labels: { id: string; name: string; tone: number }[],
) {
  const body = {
    team: {
      name: team.name,
      key: team.key,
      description: team.description,
      exportedAt: new Date().toISOString(),
    },
    tasks: tasks.map((task) => ({
      key: task.key,
      title: task.title,
      description: task.description,
      status: task.status,
      priority: task.priority,
      startDate: task.start_on ?? null,
      dueDate: task.due_on ?? null,
      labels: task.label_ids
        .map((id) => labels.find((label) => label.id === id))
        .filter(Boolean)
        .map((label) => ({ name: label?.name, color: label?.tone })),
    })),
  };
  return {
    name: `${team.key.toLowerCase()}-tasks-export.json`,
    text: JSON.stringify(body, null, 2),
  };
}

export type TaskImportFormat =
  | "misty-json"
  | "trello-json"
  | "jira-json"
  | "linear-csv"
  | "jira-csv"
  | "asana-csv"
  | "notion-csv"
  | "todoist-csv"
  | "generic-csv";

export interface CsvColumnMapping {
  title: string;
  description?: string;
  status?: string;
  priority?: string;
  labels?: string;
  dueDate?: string;
  startDate?: string;
}

export interface ParsedTaskImportRow extends TaskChange {
  title: string;
  sourceKey?: string;
  labelNames?: string[];
}

interface TaskImportPreview {
  format: TaskImportFormat;
  headers: string[];
  mapping?: CsvColumnMapping;
  tasks: ParsedTaskImportRow[];
  skipped: number;
}

const statuses: TaskStatus[] = ["backlog", "todo", "in_progress", "in_review", "done", "canceled"];
const priorities: TaskPriority[] = ["none", "low", "medium", "high", "urgent"];

export function mapTaskStatus(raw: unknown): TaskStatus {
  const text = String(raw ?? "")
    .trim()
    .toLowerCase()
    .replace(/[\s-]+/g, "_");
  if (!text) return "todo";
  if (statuses.includes(text as TaskStatus)) return text as TaskStatus;
  if (
    text.includes("cancel") ||
    text.includes("won't") ||
    text.includes("wont") ||
    text === "duplicate"
  )
    return "canceled";
  if (
    text.includes("done") ||
    text.includes("complete") ||
    text.includes("closed") ||
    text.includes("resolved") ||
    text === "archived"
  )
    return "done";
  if (text.includes("review") || text.includes("qa") || text.includes("testing"))
    return "in_review";
  if (
    text.includes("progress") ||
    text.includes("doing") ||
    text.includes("started") ||
    text.includes("active")
  )
    return "in_progress";
  if (
    text.includes("backlog") ||
    text.includes("planned") ||
    text.includes("icebox") ||
    text.includes("later") ||
    text.includes("triage")
  )
    return "backlog";
  if (text === "to_do" || text === "open" || text === "new") return "todo";
  return "todo";
}

export function mapTaskPriority(raw: unknown): TaskPriority {
  const text = String(raw ?? "")
    .trim()
    .toLowerCase()
    .replace(/[\s_-]+/g, "");
  if (!text || text === "none" || text === "nopriority" || text === "0") return "none";
  if (
    text === "urgent" ||
    text === "critical" ||
    text === "highest" ||
    text === "p0" ||
    text === "p1" ||
    text === "1"
  )
    return "urgent";
  if (text === "high" || text === "p2" || text === "2") return "high";
  if (text === "medium" || text === "normal" || text === "med" || text === "p3" || text === "3")
    return "medium";
  if (text === "low" || text === "lowest" || text === "p4" || text === "4") return "low";
  return priorities.includes(text as TaskPriority) ? (text as TaskPriority) : "none";
}

const day = (value: unknown) => {
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  if (/^\d{4}-\d{2}-\d{2}/.test(trimmed)) return trimmed.slice(0, 10);
  const parsed = Date.parse(trimmed);
  if (!Number.isNaN(parsed)) return new Date(parsed).toISOString().slice(0, 10);
  return undefined;
};

/** RFC-4180 CSV parser supporting quoted fields, escaped quotes, and multiline values. */
export function parseCsvRecords(text: string): string[][] {
  const clean = text.replace(/^\uFEFF/, "");
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;

  for (let i = 0; i < clean.length; i++) {
    const ch = clean[i]!;
    if (inQuotes) {
      if (ch === '"') {
        if (clean[i + 1] === '"') {
          cell += '"';
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        cell += ch;
      }
      continue;
    }
    if (ch === '"') {
      inQuotes = true;
    } else if (ch === ",") {
      row.push(cell);
      cell = "";
    } else if (ch === "\r") {
      if (clean[i + 1] === "\n") i++;
      row.push(cell);
      if (row.some((c) => c.trim() !== "")) rows.push(row);
      row = [];
      cell = "";
    } else if (ch === "\n") {
      row.push(cell);
      if (row.some((c) => c.trim() !== "")) rows.push(row);
      row = [];
      cell = "";
    } else {
      cell += ch;
    }
  }
  row.push(cell);
  if (row.some((c) => c.trim() !== "")) rows.push(row);
  return rows;
}

function detectCsvColumnMapping(headers: readonly string[]): CsvColumnMapping {
  const pick = (patterns: RegExp[]): string | undefined =>
    headers.find((h) => patterns.some((re) => re.test(h.trim().toLowerCase())));

  return {
    title:
      pick([/^summary$/, /^title$/, /^name$/, /^content$/, /^task(\s*name)?$/, /^issue$/]) ??
      headers[0] ??
      "",
    description: pick([/^description$/, /^notes$/, /^body$/, /^details$/]),
    status: pick([/^status$/, /^state$/, /^section(\/column)?$/, /^list$/, /^completed\s*at$/]),
    priority: pick([/^priority$/, /^urgency$/, /^severity$/]),
    labels: pick([/^labels?$/, /^tags?$/, /^categories?$/]),
    dueDate: pick([/^due(\s*date)?$/, /^due_on$/, /^deadline$/, /^date$/]),
    startDate: pick([/^start(\s*date)?$/, /^start_on$/]),
  };
}

export function detectTaskImportFormat(text: string): TaskImportFormat {
  const trimmed = text.trim();
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      const parsed = JSON.parse(trimmed) as Record<string, unknown>;
      if (Array.isArray(parsed.cards) && Array.isArray(parsed.lists)) return "trello-json";
      if (Array.isArray(parsed.issues)) return "jira-json";
      if (Array.isArray(parsed.tasks)) return "misty-json";
    } catch {
      // Fall through to CSV detection.
    }
  }
  const rows = parseCsvRecords(trimmed);
  const lower = (rows[0] ?? []).map((h) => h.trim().toLowerCase());
  if (lower.includes("type") && lower.includes("content") && lower.includes("priority")) {
    return "todoist-csv";
  }
  if (lower.includes("issue key") || (lower.includes("summary") && lower.includes("issue id"))) {
    return "jira-csv";
  }
  if (lower.includes("identifier") && lower.includes("title") && lower.includes("status")) {
    return "linear-csv";
  }
  if (
    lower.includes("task id") &&
    (lower.includes("section/column") || lower.includes("completed at"))
  ) {
    return "asana-csv";
  }
  if (lower.includes("name") && (lower.includes("tags") || lower.includes("status"))) {
    return "notion-csv";
  }
  return "generic-csv";
}

function resolveLabelIds(
  names: readonly string[],
  labels: readonly { id: string; name: string }[],
): string[] {
  const lower = new Set(names.map((n) => n.trim().toLowerCase()).filter(Boolean));
  return labels.filter((l) => lower.has(l.name.toLowerCase())).map((l) => l.id);
}

function parseTrelloBoard(
  parsed: Record<string, unknown>,
  labels: readonly { id: string; name: string }[],
): { tasks: ParsedTaskImportRow[]; skipped: number } {
  const listNames = new Map<string, string>();
  for (const list of (Array.isArray(parsed.lists) ? parsed.lists : []) as Record<
    string,
    unknown
  >[]) {
    if (typeof list.id === "string" && typeof list.name === "string") {
      listNames.set(list.id, list.name);
    }
  }
  const checklistsByCard = new Map<string, string[]>();
  for (const cl of (Array.isArray(parsed.checklists) ? parsed.checklists : []) as Record<
    string,
    unknown
  >[]) {
    const cardId = typeof cl.idCard === "string" ? cl.idCard : "";
    const items = Array.isArray(cl.checkItems) ? (cl.checkItems as Record<string, unknown>[]) : [];
    if (!cardId || !items.length) continue;
    const lines = items.map(
      (item) => `- [${item.state === "complete" ? "x" : " "}] ${String(item.name ?? "").trim()}`,
    );
    checklistsByCard.set(cardId, [...(checklistsByCard.get(cardId) ?? []), ...lines]);
  }
  const tasks: ParsedTaskImportRow[] = [];
  let skipped = 0;
  for (const card of (Array.isArray(parsed.cards) ? parsed.cards : []) as Record<
    string,
    unknown
  >[]) {
    if (card.closed === true) {
      skipped++;
      continue;
    }
    const title = String(card.name ?? "").trim();
    if (!title) {
      skipped++;
      continue;
    }
    const listName = typeof card.idList === "string" ? listNames.get(card.idList) : undefined;
    const baseDesc = typeof card.desc === "string" ? card.desc.trim() : "";
    const checklist = typeof card.id === "string" ? checklistsByCard.get(card.id) : undefined;
    const description = [
      baseDesc,
      checklist?.length ? `### Checklist\n${checklist.join("\n")}` : "",
    ]
      .filter(Boolean)
      .join("\n\n");
    const labelNames = Array.isArray(card.labels)
      ? (card.labels as Record<string, unknown>[])
          .map((l) => String(l?.name ?? "").trim())
          .filter(Boolean)
      : [];
    tasks.push({
      title: title.slice(0, 240),
      description: description || undefined,
      status: mapTaskStatus(listName),
      priority: "none",
      due_on: day(card.due),
      start_on: day(card.start),
      labelNames,
      label_ids: resolveLabelIds(labelNames, labels),
      sourceKey: typeof card.shortLink === "string" ? card.shortLink : undefined,
    });
  }
  return { tasks, skipped };
}

function parseJiraJson(
  parsed: Record<string, unknown>,
  labels: readonly { id: string; name: string }[],
): { tasks: ParsedTaskImportRow[]; skipped: number } {
  const issues = Array.isArray(parsed.issues) ? (parsed.issues as Record<string, unknown>[]) : [];
  const tasks: ParsedTaskImportRow[] = [];
  let skipped = 0;
  for (const issue of issues) {
    const fields = (issue.fields ?? issue) as Record<string, unknown>;
    const title = String(fields.summary ?? fields.title ?? "").trim();
    if (!title) {
      skipped++;
      continue;
    }
    const statusObj = fields.status as { name?: string } | string | undefined;
    const priorityObj = fields.priority as { name?: string } | string | undefined;
    const rawDesc = typeof fields.description === "string" ? fields.description : undefined;
    const labelNames = Array.isArray(fields.labels)
      ? fields.labels.map((l) => String(l).trim()).filter(Boolean)
      : [];
    tasks.push({
      title: title.slice(0, 240),
      description: rawDesc,
      status: mapTaskStatus(typeof statusObj === "string" ? statusObj : statusObj?.name),
      priority: mapTaskPriority(typeof priorityObj === "string" ? priorityObj : priorityObj?.name),
      due_on: day(fields.duedate ?? fields.dueDate),
      labelNames,
      label_ids: resolveLabelIds(labelNames, labels),
      sourceKey: typeof issue.key === "string" ? issue.key : undefined,
    });
  }
  return { tasks, skipped };
}

/** Parses Misty JSON, Trello JSON, Jira JSON, or Linear/Jira/Asana/Notion/Todoist/generic CSV. */
export function parseTaskImportText(
  text: string,
  labels: readonly { id: string; name: string }[],
  overrideMapping?: CsvColumnMapping,
): TaskImportPreview {
  const format = detectTaskImportFormat(text);
  if (format === "misty-json") {
    const rows = tasksIn(text, [...labels]);
    const tasks = rows.filter((r): r is TaskChange & { title: string } => Boolean(r));
    return { format, headers: [], tasks, skipped: rows.length - tasks.length };
  }
  if (format === "trello-json") {
    const parsed = JSON.parse(text) as Record<string, unknown>;
    const { tasks, skipped } = parseTrelloBoard(parsed, labels);
    return { format, headers: [], tasks, skipped };
  }
  if (format === "jira-json") {
    const parsed = JSON.parse(text) as Record<string, unknown>;
    const { tasks, skipped } = parseJiraJson(parsed, labels);
    return { format, headers: [], tasks, skipped };
  }

  const records = parseCsvRecords(text);
  if (records.length < 2) {
    return { format, headers: records[0] ?? [], tasks: [], skipped: 0 };
  }
  const headers = records[0]!.map((h) => h.trim());
  const mapping = overrideMapping ?? detectCsvColumnMapping(headers);
  const idx = (col?: string) => (col ? headers.indexOf(col) : -1);
  const iTitle = idx(mapping.title);
  const iDesc = idx(mapping.description);
  const iStatus = idx(mapping.status);
  const iPriority = idx(mapping.priority);
  const iLabels = idx(mapping.labels);
  const iDue = idx(mapping.dueDate);
  const iStart = idx(mapping.startDate);
  const iType = headers.findIndex((h) => h.toLowerCase() === "type");
  const iCompletedAt = headers.findIndex((h) => h.toLowerCase() === "completed at");
  const iKey = headers.findIndex((h) => /^(identifier|issue key|key)$/i.test(h));

  const tasks: ParsedTaskImportRow[] = [];
  let skipped = 0;

  for (const row of records.slice(1)) {
    if (format === "todoist-csv" && iType >= 0) {
      const kind = (row[iType] ?? "").trim().toLowerCase();
      if (kind && kind !== "task") {
        skipped++;
        continue;
      }
    }
    const title = iTitle >= 0 ? (row[iTitle] ?? "").trim() : "";
    if (!title) {
      skipped++;
      continue;
    }
    const rawStatus =
      iCompletedAt >= 0 && (row[iCompletedAt] ?? "").trim()
        ? "done"
        : iStatus >= 0
          ? row[iStatus]
          : undefined;
    const rawLabels = iLabels >= 0 ? (row[iLabels] ?? "") : "";
    const labelNames = rawLabels
      .split(/[,;|]/)
      .map((s) => s.trim())
      .filter(Boolean);
    tasks.push({
      title: title.slice(0, 240),
      description: iDesc >= 0 ? (row[iDesc] ?? "").trim() || undefined : undefined,
      status: mapTaskStatus(rawStatus),
      priority: mapTaskPriority(iPriority >= 0 ? row[iPriority] : undefined),
      due_on: day(iDue >= 0 ? row[iDue] : undefined),
      start_on: day(iStart >= 0 ? row[iStart] : undefined),
      labelNames,
      label_ids: resolveLabelIds(labelNames, labels),
      sourceKey: iKey >= 0 ? (row[iKey] ?? "").trim() || undefined : undefined,
    });
  }

  return { format, headers, mapping, tasks, skipped };
}

/** The tasks in an exported Misty JSON file. A row without a title is `undefined`. */
function tasksIn(
  text: string,
  labels: { id: string; name: string }[],
): ((TaskChange & { title: string }) | undefined)[] {
  let parsed: { tasks?: unknown[] };
  try {
    parsed = JSON.parse(text) as { tasks?: unknown[] };
  } catch {
    throw new Error("That file isn't JSON.");
  }
  return (Array.isArray(parsed.tasks) ? parsed.tasks : []).map((raw) => {
    const row = (raw ?? {}) as Record<string, unknown>;
    const title = String(row.title ?? "").trim();
    if (!title) return undefined;
    const priority = mapTaskPriority(row.priority);
    const names = Array.isArray(row.labels)
      ? row.labels.map((label) =>
          String((label as { name?: unknown })?.name ?? label).toLowerCase(),
        )
      : [];
    return {
      title: title.slice(0, 240),
      description: typeof row.description === "string" ? row.description : undefined,
      status: mapTaskStatus(row.status),
      priority: priorities.includes(priority) ? priority : "none",
      start_on: day(row.startDate ?? row.start_on),
      due_on: day(row.dueDate ?? row.due_on),
      label_ids: labels
        .filter((label) => names.includes(label.name.toLowerCase()))
        .map((label) => label.id),
    };
  });
}

/** Makes the tasks of an exported file in a team, and says how that went. */
export async function importTasksFile(
  api: Pick<TasksAPI, "createTask">,
  spaceId: string,
  teamId: string,
  text: string,
  labels: { id: string; name: string }[],
) {
  let made = 0;
  let missed = 0;
  for (const row of tasksIn(text, labels)) {
    try {
      if (!row) throw new Error("No title");
      await api.createTask(spaceId, { team_id: teamId, ...row });
      made++;
    } catch {
      missed++;
    }
  }
  return missed ? `${made} tasks imported, ${missed} couldn't be` : `${made} tasks imported`;
}
