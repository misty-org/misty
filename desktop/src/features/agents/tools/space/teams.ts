import type { LocalToolRequest } from "@/features/agents/tools/host";
import { readRoute, refuse, spacePath } from "./api";
import { onlyFields, text } from "./args";
import { routedTool, type SpaceRow } from "./routing";

const NO_TEAM = "no team with that key or name in this Space; call team_list";

export interface Team {
  id: string;
  name: string;
  key: string;
  task_count: number;
  done_count: number;
  archived_at?: string;
}

interface Setup {
  team_id: string;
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
}

export const teamsOf = (request: LocalToolRequest, space: SpaceRow) =>
  readRoute<{ teams: Team[] }>(request, spacePath(space.id, "/teams")).then(
    (result) => result.teams,
  );

export async function setupOf(request: LocalToolRequest, space: SpaceRow, teamId: string) {
  const { setups } = await readRoute<{ setups: Setup[] }>(
    request,
    spacePath(space.id, "/team-setups"),
  );
  return setups.find((setup) => setup.team_id === teamId);
}

export function pickTeam(teams: readonly Team[], reference: string) {
  const wanted = reference.trim().toLowerCase();
  const found = teams.find(
    (team) =>
      team.id === reference ||
      team.key.toLowerCase() === wanted ||
      team.name.toLowerCase() === wanted,
  );
  if (!found) throw refuse(NO_TEAM);
  return found;
}

export const teamNamed = async (request: LocalToolRequest, space: SpaceRow, reference: string) =>
  pickTeam(await teamsOf(request, space), reference);

export const teamTools = {
  "team.list": routedTool("read", async (request, space) => {
    onlyFields(request.input, ["space"]);
    return {
      teams: (await teamsOf(request, space))
        .filter((team) => !team.archived_at)
        .map((team) => ({
          key: team.key,
          name: team.name,
          open: team.task_count - team.done_count,
          done: team.done_count,
        })),
    };
  }),
  "team.get": routedTool("read", async (request, space) => {
    onlyFields(request.input, ["team", "space"]);
    const team = await teamNamed(
      request,
      space,
      text(request.input, "team", { required: true, min: 1, max: 200 }),
    );
    const setup = await setupOf(request, space, team.id);
    return {
      team: { key: team.key, name: team.name },
      columns: (setup?.columns ?? []).map((column) => ({ name: column.name, state: column.kind })),
      fields: (setup?.fields ?? []).map((field) => ({
        name: field.name,
        type: field.kind,
        ...(field.options.length
          ? { options: field.options.filter((option) => !field.hidden_options.includes(option)) }
          : {}),
        required: field.required,
      })),
    };
  }),
};
