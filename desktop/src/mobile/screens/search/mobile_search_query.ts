import { readQuery } from "@misty/work/search/search_query";

// The phone only offers settings under / and uses @ for Bots.
export const mobileFilters = [
  { prefix: "@", label: "Bots" },
  { prefix: "/", label: "Settings" },
  { prefix: "#", label: "This Space" },
  { prefix: "!", label: "Messages" },
];

export function parseMobileSearch(raw: string) {
  const query = readQuery(raw);
  const scope =
    query.kind === "commands"
      ? "settings"
      : query.kind === "chats"
        ? "bots"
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
