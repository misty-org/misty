import { agentAccountId } from "@/features/agents/personal/agent_account";
import type { LocalToolRequest } from "@/features/agents/tools/host";
import type {
  ProjectChange,
  ProjectDetail,
  SpaceProject,
  TeamCycle,
} from "@misty/work/tasks/project_types";
import { cycleName, currentCycle } from "@misty/work/tasks/cycles";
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
import { pickTeam, teamNamed, teamsOf } from "./teams";

const STATUSES = ["backlog", "planned", "in_progress", "completed", "canceled"] as const;
const PRIORITIES = ["none", "low", "medium", "high", "urgent"] as const;
const HEALTHS = ["on_track", "at_risk", "off_track"] as const;
const NO_PROJECT = "no project with that name in this Space; call project_list";

export const projectsOf = (request: LocalToolRequest, space: SpaceRow) =>
  readRoute<{ projects: SpaceProject[] }>(request, spacePath(space.id, "/projects")).then(
    (result) => result.projects,
  );

async function projectNamed(request: LocalToolRequest, space: SpaceRow, reference: string) {
  const wanted = reference.trim().toLowerCase();
  const all = await projectsOf(request, space);
  const byId = all.find((project) => project.id === reference.trim());
  if (byId) return byId;
  const named = all.filter((project) => project.name.trim().toLowerCase() === wanted);
  const live = named.filter((project) => !project.archived_at);
  const [found, another] = live.length ? live : named;
  if (!found) throw refuse(NO_PROJECT);
  if (another) throw refuse("more than one project has that name; use its id from project_list");
  return found;
}

const askedProject = (request: LocalToolRequest, space: SpaceRow) =>
  projectNamed(
    request,
    space,
    text(request.input, "project", { required: true, min: 1, max: 200 }),
  );

export const cyclesOf = (request: LocalToolRequest, space: SpaceRow, teamId: string) =>
  readRoute<{ cycles: TeamCycle[] }>(request, spacePath(space.id, "/team-cycles")).then((result) =>
    result.cycles.filter((cycle) => cycle.team_id === teamId),
  );

async function cycleNamed(
  request: LocalToolRequest,
  space: SpaceRow,
  teamId: string,
  reference: string,
) {
  const wanted = reference.trim().toLowerCase();
  const cycles = await cyclesOf(request, space, teamId);
  const found =
    wanted === "current"
      ? currentCycle(cycles, teamId)
      : cycles.find(
          (cycle) =>
            cycle.id === reference.trim() ||
            String(cycle.number) === wanted ||
            cycleName(cycle).toLowerCase() === wanted,
        );
  if (!found) throw refuse("no cycle with that number or name in this team");
  return found;
}

/** Which project and cycle a list of tasks is narrowed to. */
export async function placeFilter(request: LocalToolRequest, space: SpaceRow, teamId?: string) {
  const project = text(request.input, "project", { min: 1, max: 200 });
  const cycle = text(request.input, "cycle", { min: 1, max: 80 });
  if (cycle && !teamId) throw refuse("say which team the cycle is of");
  return {
    ...(project ? { project: (await projectNamed(request, space, project)).id } : {}),
    ...(cycle && teamId ? { cycle: (await cycleNamed(request, space, teamId, cycle)).id } : {}),
  };
}

/** Where a task goes: its project and milestone, the cycle it is planned for, and its size. */
export async function placeChange(
  request: LocalToolRequest,
  space: SpaceRow,
  teamId: string,
  currentProjectId?: string,
) {
  const { input } = request;
  const project = text(input, "project", { min: 1, max: 200 }).trim();
  const milestone = text(input, "milestone", { min: 1, max: 200 }).trim();
  const cycle = text(input, "cycle", { min: 1, max: 80 }).trim();
  const estimate = integer(input, "estimate", 0, 64);
  const change: Record<string, unknown> = {};

  const chosen = project && project !== "none" ? await projectNamed(request, space, project) : null;
  if (project) change.project_id = chosen?.id ?? "";
  if (milestone === "none") change.milestone_id = "";
  else if (milestone) {
    const inside =
      chosen ??
      (project
        ? undefined
        : (await projectsOf(request, space)).find((item) => item.id === currentProjectId));
    const found = inside?.milestones.find(
      (item) => item.name.trim().toLowerCase() === milestone.toLowerCase(),
    );
    if (!found) throw refuse("no milestone with that name in the task's project; call project_get");
    change.milestone_id = found.id;
  }
  if (cycle)
    change.cycle_id = cycle === "none" ? "" : (await cycleNamed(request, space, teamId, cycle)).id;
  if (estimate !== undefined) change.estimate = estimate;
  return change;
}

const refusedChange = (refused: { status: number }) =>
  refused.status === 409
    ? "someone changed this project at the same time; read it again with project_get and retry"
    : refused.status === 400
      ? "a value was not accepted: check the status, priority, lead, teams and dates (YYYY-MM-DD)"
      : refused.status === 404
        ? NO_PROJECT
        : undefined;

function day(input: Record<string, unknown>, name: string, clears: boolean) {
  const value = text(input, name, { min: 1, max: 10 });
  if (clears && value === "none") return "";
  if (value && !/^\d{4}-\d{2}-\d{2}$/.test(value)) throw refuse(BAD_SCHEMA);
  return value || undefined;
}

async function detailsOf(
  request: LocalToolRequest,
  space: SpaceRow,
  clears: boolean,
): Promise<ProjectChange> {
  const { input } = request;
  const name = text(input, "name", { min: 1, max: 80 }).trim();
  const teams = textList(input, "teams", { min: 1, max: 20, itemMin: 1, itemMax: 200 });
  const lead = text(input, "lead", { min: 1, max: 200 }).trim();
  const change: ProjectChange = {
    name: name || undefined,
    summary: text(input, "summary", { max: 255 }) || undefined,
    description: text(input, "description", { max: 20000 }) || undefined,
    status: (text(input, "status", { allowed: STATUSES }) || undefined) as ProjectChange["status"],
    priority: (text(input, "priority", { allowed: PRIORITIES }) ||
      undefined) as ProjectChange["priority"],
    lead_user_id:
      lead === "me" ? agentAccountId() : clears && lead === "nobody" ? "" : lead || undefined,
    start_on: day(input, "start_on", clears),
    target_on: day(input, "target_on", clears),
  };
  if (teams) {
    const known = await teamsOf(request, space);
    change.team_ids = [...new Set(teams.map((team) => pickTeam(known, team).id))];
  }
  return Object.fromEntries(Object.entries(change).filter(([, value]) => value !== undefined));
}

const DETAILS = [
  "name",
  "teams",
  "summary",
  "description",
  "status",
  "priority",
  "lead",
  "start_on",
  "target_on",
  "space",
];

const person = (userId?: string) => (userId ? { user_id: userId } : null);

function brief(project: SpaceProject, teamKeys: Map<string, string>) {
  return {
    id: project.id,
    name: project.name,
    summary: project.summary,
    status: project.status,
    health: project.health ?? null,
    priority: project.priority,
    lead: person(project.lead_user_id),
    teams: project.team_ids.map((id) => teamKeys.get(id) ?? id),
    start_on: project.start_on ?? null,
    target_on: project.target_on ?? null,
    open: project.task_count - project.done_count,
    done: project.done_count,
  };
}

const keysOf = async (request: LocalToolRequest, space: SpaceRow) =>
  new Map((await teamsOf(request, space)).map((team) => [team.id, team.key]));

export const projectTools = {
  "project.list": routedTool("read", async (request, space) => {
    onlyFields(request.input, ["team", "space"]);
    const reference = text(request.input, "team", { min: 1, max: 200 });
    const team = reference ? await teamNamed(request, space, reference) : null;
    const keys = await keysOf(request, space);
    return {
      projects: (await projectsOf(request, space))
        .filter((project) => !project.archived_at && (!team || project.team_ids.includes(team.id)))
        .map((project) => brief(project, keys)),
    };
  }),
  "project.get": routedTool("read", async (request, space) => {
    onlyFields(request.input, ["project", "space"]);
    const { id } = await askedProject(request, space);
    const detail = await readRoute<ProjectDetail>(
      request,
      spacePath(space.id, `/projects/${segment(id)}`),
    );
    return {
      project: {
        ...brief(detail.project, await keysOf(request, space)),
        members: detail.project.member_ids.map((userId) => ({ user_id: userId })),
        description: clipText(detail.description, 8000),
      },
      milestones: detail.project.milestones.map((milestone) => ({
        name: milestone.name,
        description: milestone.description,
        target_on: milestone.target_on ?? null,
      })),
      updates: detail.updates.slice(0, 10).map((update) => ({
        by: person(update.author_user_id),
        health: update.health,
        text: clipText(update.body, 2000),
        at: update.created_at,
      })),
      links: detail.resources.map((link) => ({ url: link.url, title: link.title })),
    };
  }),
  "project.create": routedTool("create", async (request, space) => {
    onlyFields(request.input, DETAILS);
    const details = await detailsOf(request, space, false);
    if (!details.name || !details.team_ids) throw refuse(BAD_SCHEMA);
    const made = await rewordRefusal(
      () => writeRoute<SpaceProject>(request, spacePath(space.id, "/projects"), "POST", details),
      refusedChange,
    );
    return { project: { id: made.id, name: made.name, status: made.status } };
  }),
  "project.update": routedTool("change", async (request, space) => {
    onlyFields(request.input, ["project", ...DETAILS]);
    const found = await askedProject(request, space);
    const change = await detailsOf(request, space, true);
    if (!Object.keys(change).length) throw refuse(BAD_SCHEMA);
    const updated = await rewordRefusal(
      () =>
        writeRoute<SpaceProject>(
          request,
          spacePath(space.id, `/projects/${segment(found.id)}`),
          "PATCH",
          { ...change, revision: found.revision },
        ),
      refusedChange,
    );
    return { project: { id: updated.id, name: updated.name, status: updated.status } };
  }),
  "project.add_update": routedTool("change", async (request, space) => {
    onlyFields(request.input, ["project", "health", "message", "space"]);
    const found = await askedProject(request, space);
    const health = text(request.input, "health", { required: true, allowed: HEALTHS });
    const body = text(request.input, "message", { required: true, min: 1, max: 10000 });
    if (!body.trim()) throw refuse(BAD_SCHEMA);
    await rewordRefusal(
      () =>
        writeRoute(request, spacePath(space.id, `/projects/${segment(found.id)}/updates`), "POST", {
          health,
          body,
        }),
      refusedChange,
    );
    return { updated: found.name, health };
  }),
};
