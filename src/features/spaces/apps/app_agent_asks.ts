import { homeSpaceOf, startTaskThread, usePersonalAgentsStore } from "@/features/agents";
import { confirmAction } from "@/shared/lib/confirm_action";
import { HostError } from "./protocol";

const MAX_PROMPT = 2_000;

function agentsIn(spaceId: string) {
  const { accountId, agents } = usePersonalAgentsStore.getState();
  return agents.filter(
    (agent) => agent.enabled !== false && homeSpaceOf(accountId, agent) === spaceId,
  );
}

export function spaceAgentsFor(spaceId: string) {
  return agentsIn(spaceId).map((agent) => ({ agent_id: agent.id, name: agent.name }));
}

function placeOf(route: unknown): string {
  if (!route || typeof route !== "object") return "";
  const { path, params } = route as { path?: unknown; params?: unknown };
  if (typeof path !== "string" || !path) return "";
  const shown =
    params && typeof params === "object"
      ? Object.entries(params as Record<string, unknown>)
          .filter(([, value]) => typeof value === "string")
          .map(([key, value]) => `${key} ${value as string}`)
          .join(", ")
      : "";
  return shown ? `${path} (${shown})` : path;
}

export async function askSpaceAgent(input: {
  spaceId: string;
  appName: string;
  agentId: unknown;
  prompt: unknown;
  route?: unknown;
}): Promise<{ asked: boolean }> {
  const agent = agentsIn(input.spaceId).find((item) => item.id === input.agentId);
  if (!agent) throw new HostError("not_found", "That agent isn't in this Space.");
  const prompt = typeof input.prompt === "string" ? input.prompt.trim() : "";
  if (!prompt) throw new HostError("invalid", "Say what to ask the agent.");
  if (prompt.length > MAX_PROMPT)
    throw new HostError("invalid", `Keep the request under ${MAX_PROMPT} characters.`);
  const yes = await confirmAction(
    `${input.appName} wants ${agent.name} to: ${prompt}`,
    `Ask ${agent.name}?`,
  );
  if (!yes) return { asked: false };
  const place = placeOf(input.route);
  const instruction = [
    prompt,
    `This request comes from the ${input.appName} app in this Space${place ? `, at ${place}` : ""}. Use ${input.appName}'s own tools to do it.`,
  ].join("\n\n");
  await startTaskThread({
    agentId: agent.id,
    title: `${input.appName}: ${prompt}`.slice(0, 80),
    instruction,
  });
  return { asked: true };
}
