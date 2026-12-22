import { readQuery } from "@/features/search/search_query";

// The phone only offers settings under / and never resolves @ into a local prompt.
export const mobileFilters = [
  { prefix: "@", label: "Agents" },
  { prefix: "/", label: "Settings" },
  { prefix: "#", label: "This Space" },
  { prefix: "!", label: "Messages" },
];

export function parseMobileSearch(raw: string) {
  const query = readQuery(raw, []);
  const scope =
    query.kind === "commands"
      ? "settings"
      : query.kind === "chats"
        ? "agents"
        : query.kind === "space" || query.kind === "messages"
          ? query.kind
          : "all";
  return {
    typed: !!raw.trim(),
    scope,
    text: query.kind === "files" ? raw.trim() : query.text,
  } as const;
}
export type MobileSearchScope = ReturnType<typeof parseMobileSearch>["scope"];
