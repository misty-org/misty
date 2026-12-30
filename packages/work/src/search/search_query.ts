import type { SearchKind } from "./search_types";

export interface SearchQuery {
  text: string;
  kind?: SearchKind;
}

export const prefixes: Record<string, SearchKind> = {
  "/": "commands",
  ">": "commands",
  "#": "space",
  "!": "messages",
  "~": "files",
};

export const jumpPrefix = "w:";
export function readQuery(raw: string, workbench = false): SearchQuery {
  const typed = raw.trimStart();
  if (workbench && typed.startsWith(jumpPrefix))
    return { kind: "workspaces", text: typed.slice(jumpPrefix.length).trim() };
  const first = typed[0];
  const narrowed = first ? prefixes[first] : undefined;
  if (narrowed) return { text: typed.slice(1).trim(), kind: narrowed };
  if (first === "@") return { text: typed.slice(1).trim(), kind: workbench ? "workspaces" : "chats" };
  return { text: typed.trim() };
}
