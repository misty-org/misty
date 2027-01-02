import { ShieldCheck } from "lucide-react";
import { lazy, Suspense, useState } from "react";
import { IconButton } from "@misty-ui/desktop";
import { isSpacePage, type RulePage, type SpacePage } from "@misty/live/permissions/pageRules";
import type { RuleSide } from "./PageRulesDialog";

const PageRulesDialog = lazy(() =>
  import("./PageRulesDialog").then((module) => ({ default: module.PageRulesDialog })),
);

type RuleSpace = { id: string; name: string } | null | undefined;

const spaceSides = (page: SpacePage, space: RuleSpace, shared = ""): RuleSide[] => [
  ...(space
    ? [
        {
          id: "space",
          label: shared || space.name,
          page,
          spaceId: space.id,
          line: `Holds for everyone's agents in ${space.name}.`,
        },
      ]
    : []),
  {
    id: "mine",
    label: shared ? "Shared, only mine" : "Only mine",
    page,
    spaceId: "",
    contextSpaceId: space?.id,
    line: "Holds for your own agents in every Space, and only makes a Space's rules stricter.",
  },
];

/** The permits of a page. Work has the owner's own, and the Space's for its shared workspaces. */
export function ruleSides(page: RulePage, space: RuleSpace): RuleSide[] {
  if (isSpacePage(page)) return spaceSides(page, space);
  const own: RuleSide = {
    id: "own",
    label: "Mine",
    page,
    spaceId: "",
    line: "Holds for your agents and Bots, on all your devices.",
  };
  return page === "my_work" && space ? [own, ...spaceSides("work", space, "Shared")] : [own];
}

/** Opens what agents may do on the page it stands on. */
export function AgentRulesButton({ page, space }: { page: RulePage; space?: RuleSpace }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <IconButton label="Agent permits" onClick={() => setOpen(true)}>
        <ShieldCheck />
      </IconButton>
      {open ? (
        <Suspense fallback={null}>
          <PageRulesDialog
            initialPage={page}
            resolveSides={(selected) => ruleSides(selected, space)}
            onClose={() => setOpen(false)}
          />
        </Suspense>
      ) : null}
    </>
  );
}
