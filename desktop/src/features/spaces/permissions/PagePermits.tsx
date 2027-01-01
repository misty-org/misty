import { useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button, ErrorState, PaneLoading, SettingsRow } from "@misty-ui/desktop";
import { pageWords, type PageRules, type RulePage } from "@misty/live/permissions/pageRules";
import { useWindowSpace } from "@features/spaces/components/space-row/useWindowSpace";
import { ruleSides } from "./AgentRulesButton";
import { PageRulesDialog } from "./PageRulesDialog";
import { usePermits } from "./usePermits";

/** What a page's rules come down to, such as `Asks first: Push`. */
export function rulesInShort(page: RulePage, rules: PageRules): string {
  const named: [string, string][] = [
    ["Read", rules.read],
    ...Object.entries(pageWords[page].groups).map(([group, { label }]): [string, string] => [
      label,
      rules.change[group] ?? "ask",
    ]),
    ["Share outside", rules.share_outside],
  ];
  const those = (choice: string) =>
    named.flatMap(([label, chosen]) => (chosen === choice ? [label] : [])).join(", ");
  const [asks, never] = [those("ask"), those("no")];
  return (
    [asks && `Asks first: ${asks}.`, never && `Never: ${never}.`].filter(Boolean).join(" ") ||
    "Everything is allowed."
  );
}

/** What the person lets their own agents do on each page of Misty, with the way to change it. */
export function PagePermits() {
  const space = useWindowSpace();
  const { permits, problem, load } = usePermits("", true, space?.id);
  const [open, setOpen] = useState<RulePage>();
  if (problem)
    return (
      <ErrorState
        inline
        title="The rules couldn't load"
        line={problem}
        action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
      />
    );
  if (!permits) return <PaneLoading label="Pages" inline />;
  return (
    <>
      {permits.map(({ page, rules }) => (
        <SettingsRow
          key={page}
          label={pageWords[page].name}
          description={rulesInShort(page, rules)}
        >
          <Button aria-label={`Change ${pageWords[page].name}`} onClick={() => setOpen(page)}>
            Change
          </Button>
        </SettingsRow>
      ))}
      {open ? (
        <PageRulesDialog
          initialPage={open}
          resolveSides={(page) => ruleSides(page, space)}
          onClose={() => {
            setOpen(undefined);
            void load();
          }}
        />
      ) : null}
    </>
  );
}
