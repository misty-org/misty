import { isSpacePage, pageWords, type RulePage, type SpacePage } from "@misty/work/permissions/page_rules";

/** One document of a page: a Space's, or the person's own when it has no Space. */
export type RuleSide = { id: string; label: string; page: RulePage; spaceId: string; /** Who it holds for. */ line: string };

type RuleSpace = { id: string; name: string } | undefined;

const spaceSides = (page: SpacePage, space: RuleSpace, shared = ""): RuleSide[] => [
  ...(space ? [{ id: "space", label: shared || space.name, page, spaceId: space.id, line: `Holds for everyone’s agents in ${space.name}.` }] : []),
  { id: "mine", label: shared ? "Shared, only mine" : "Only mine", page, spaceId: "", line: "Holds for your own agents in every Space, and only makes a Space’s rules stricter." },
];

/** The documents of a page. Work has the person's own, and the Space's for its shared workspaces. */
export function ruleSides(page: RulePage, space: RuleSpace): RuleSide[] {
  if (isSpacePage(page)) return spaceSides(page, space);
  const own: RuleSide = { id: "own", label: "Mine", page, spaceId: "", line: "Holds for your agents and Bots, on all your devices." };
  return page === "my_work" && space ? [own, ...spaceSides("work", space, "Shared")] : [own];
}

export const rulesTitle = (page: RulePage) => `What agents can do in ${pageWords[page].name}`;
