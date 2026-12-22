import type { SearchKind } from "./search_types";

export interface SearchQuery {
  text: string;
  kind?: SearchKind;
  ask?: { agentId: string; prompt: string };
}

export const prefixes: Record<string, SearchKind> = {
  "/": "commands",
  "#": "space",
  "!": "messages",
  "~": "files",
};

export const jumpPrefix = "w:";
export function readQuery(
  raw: string,
  agents: { id: string; name: string }[],
  workbench = false,
): SearchQuery {
  const typed = raw.trimStart();
  if (workbench && typed.startsWith(jumpPrefix))
    return { kind: "workspaces", text: typed.slice(jumpPrefix.length).trim() };
  const first = typed[0];
  const narrowed = first ? prefixes[first] : undefined;
  if (narrowed) return { text: typed.slice(1).trim(), kind: narrowed };
  if (first === "@") {
    const rest = typed.slice(1);
    const lower = rest.toLocaleLowerCase();
    const agent = [...agents]
      .sort((a, b) => b.name.length - a.name.length)
      .find((item) => {
        const name = item.name.toLocaleLowerCase();
        return (
          lower.startsWith(name) && (lower.length === name.length || /\s/.test(lower[name.length]))
        );
      });
    if (agent) {
      const prompt = rest.slice(agent.name.length).trim();
      return { text: prompt, ask: { agentId: agent.id, prompt } };
    }
    return { text: rest.trim(), kind: "chats" };
  }
  return { text: typed.trim() };
}
