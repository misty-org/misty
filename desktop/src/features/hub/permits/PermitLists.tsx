import { useCachedResource } from "@api/cache/cachedResource";
import {
  permitOutsideTakeBack,
  permitProviderRules,
  permitRecord,
  permitYesTakeBack,
  type Answer,
  type Permit,
} from "@api/native/permit";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { AgentLogo, Button, Disclosure, ErrorState, PaneLoading, Text } from "@misty-ui/desktop";
import { shortAgo } from "@features/agents";
import { DesktopSettingsRow as Row } from "@features/settings";
import { openThreads } from "@shared/lib/threadFoldersPort";
import { doneInShort } from "./permitWords";

interface ListProps {
  permit: Permit;
  working: boolean;
  change(how: () => Promise<void>): Promise<void>;
}

const day = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });

function chatNames() {
  const threads = openThreads();
  return (chat: string) => threads.find((thread) => thread.id === chat)?.title;
}

/** What the person said yes to for longer than once. */
export function PermitYeses({ permit, working, change }: ListProps) {
  const chatName = chatNames();
  if (!permit.yeses.length) return <Row label="Nothing yet">{null}</Row>;
  return permit.yeses.map((yes) => (
    <Row
      key={yes.id}
      label={yes.label}
      description={`${yes.chat ? `In ${chatName(yes.chat) ?? "one chat"}` : "In every chat"}, since ${day(yes.since)}${yes.until ? `, until ${day(yes.until)}` : ""}`}
    >
      <Button
        aria-label={`Take back ${yes.label}`}
        disabled={working}
        onClick={() => void change(() => permitYesTakeBack(yes.id))}
      >
        Take back
      </Button>
    </Row>
  ));
}

/** Folders whose agents may use Misty when the person starts them in another program. */
export function PermitOutside({ permit, working, change }: ListProps) {
  if (!permit.outside.length) return <Row label="No folders yet">{null}</Row>;
  return permit.outside.map(({ folder, since }) => (
    <Row key={folder} label={folder} description={`Since ${day(since)}`}>
      <Button
        aria-label={`Take back ${folder}`}
        disabled={working}
        onClick={() => void change(() => permitOutsideTakeBack(folder))}
      >
        Take back
      </Button>
    </Row>
  ));
}

const answers: Record<Answer, string> = { yes: "Yes", ask: "Ask", no: "No" };

/** What the person set in Claude Code and Codex themselves. It is shown here and changed there. */
export function PermitProviderRules() {
  const listing = useCachedResource("agents/permit-provider-rules", permitProviderRules);
  const rules = listing.data;
  if (!rules)
    return listing.error && !listing.loading ? (
      <ErrorState
        inline
        title="Couldn't read these rules"
        line="Check the agent's own settings file, then try again."
        action={{ label: "Try again", onClick: () => void listing.reload() }}
      />
    ) : (
      <PaneLoading label="Agents' own rules" inline />
    );
  if (!rules.length) return <Row label="No rules of their own">{null}</Row>;
  return [...new Set(rules.map((rule) => rule.provider))].map((provider) => {
    const own = rules.filter((rule) => rule.provider === provider);
    return (
      <Disclosure
        key={provider}
        kind="row"
        title={
          <span className="flex items-center gap-2">
            <AgentLogo agent={provider} />
            {`${engineName(provider)}, ${own.length} ${own.length === 1 ? "rule" : "rules"}`}
          </span>
        }
      >
        {own.map((rule, at) => (
          <Row key={`${at} ${rule.rule}`} label={rule.rule}>
            <Text tone="muted">{answers[rule.answer]}</Text>
          </Row>
        ))}
      </Disclosure>
    );
  });
}

/** What agents changed, and what was refused. */
export function PermitRecord() {
  const chatName = chatNames();
  const listing = useCachedResource("agents/permit-record", permitRecord);
  const record = listing.data;
  if (!record)
    return listing.error && !listing.loading ? (
      <ErrorState
        inline
        title="Couldn't read the record"
        line="Something went wrong on this device. Try again in a moment."
        action={{ label: "Try again", onClick: () => void listing.reload() }}
      />
    ) : (
      <PaneLoading label="What agents did" inline />
    );
  if (!record.length) return <Row label="Nothing yet">{null}</Row>;
  const now = Date.now();
  return (
    <Disclosure kind="row" title={`The last ${record.length} changes`}>
      {record.map((done, at) => (
        <Row
          key={`${done.at} ${at}`}
          label={done.target ? `${done.title}: ${done.target}` : done.title}
          description={[
            doneInShort(done),
            done.provider && engineName(done.provider),
            done.chat && chatName(done.chat),
          ]
            .filter(Boolean)
            .join(", ")}
        >
          <Text tone="muted">{shortAgo(new Date(done.at * 1000).toISOString(), now)}</Text>
        </Row>
      ))}
    </Disclosure>
  );
}
