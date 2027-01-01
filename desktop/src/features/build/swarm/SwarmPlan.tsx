import { useMemo, useState } from "react";
import { ArrowDown, ArrowUp, MessageSquare, Pin, PinOff, Play, Square, Unplug } from "lucide-react";
import {
  ActionBar,
  AgentLogo,
  EmptyState,
  Input,
  MenuItem,
  MenuSeparator,
  Pressable,
  PropertyList,
  RowActions,
  RowGroupSection,
  RowGroupStack,
  RowItem,
  RowTools,
  StateMark,
  Text,
  useConfirmDelete,
  type ActionBarItem,
} from "@misty-ui/desktop";
import { formatTokens } from "@misty/agent-kit/conversation/chatUsage";
import { agentIdOf, engineName } from "@misty/agent-kit/engines/engineNames";
import {
  arrangeSwarm,
  removeSwarmPart,
  startSwarmPart,
  stopSwarmPart,
  swarmPart,
  type SwarmDetails,
  type SwarmPart,
} from "@misty/agent-kit/build/swarms";
import { partMark, partWords } from "./swarmWords";
import { useSavedText, useSwarmAction, useSwarmRead, type SwarmPlace } from "./useSwarms";

const over = (part: SwarmPart) =>
  ["done", "blocked", "failed", "stopped", "idle", "held"].includes(part.state);

/** Pinned ones first, then the owner's order. */
export function orderedPlan(plan: readonly SwarmPart[]): SwarmPart[] {
  return [...plan].sort(
    (a, b) =>
      Number(b.pinned) - Number(a.pinned) || a.position - b.position || (a.id < b.id ? -1 : 1),
  );
}

/** What one chat was asked for, what it says about it, and what can be done with it. */
function PartDetails({
  place,
  part,
  swarmOver,
  onOpenChat,
  onChanged,
}: {
  place: SwarmPlace;
  part: SwarmPart;
  swarmOver: boolean;
  onOpenChat(conversation: string): void;
  onChanged(): void;
}) {
  const { host, swarm } = place;
  const { data } = useSwarmRead(place, `part ${part.id}`, () =>
    swarmPart({ swarm, part: part.id }, host),
  );
  const { busy, act } = useSwarmAction(host, onChanged);
  const [words, setWords] = useState("");
  const section = useSavedText(
    part.section ?? "",
    (text) => void act(() => arrangeSwarm({ swarm, part: part.id, section: text.trim() }, host)),
  );
  const start = () =>
    void act(() =>
      startSwarmPart({ swarm, part: part.id, words: words.trim() || undefined }, host),
    ).then((worked) => {
      if (worked) setWords("");
    });
  const actions: ActionBarItem[] = [];
  if (part.conversation)
    actions.push({
      id: "open",
      icon: MessageSquare,
      label: "Open chat",
      variant: "secondary",
      priority: 3,
      disabled: !part.started,
      onSelect: () => onOpenChat(part.conversation),
    });
  if (over(part) && !swarmOver)
    actions.push({
      id: "start",
      icon: Play,
      label: part.state === "held" ? "Go on now" : "Start again",
      variant: "secondary",
      priority: 2,
      disabled: busy,
      onSelect: start,
    });
  if (!over(part) || part.state === "held")
    actions.push({
      id: "stop",
      icon: Square,
      label: "Stop",
      variant: "secondary",
      priority: 1,
      disabled: busy,
      onSelect: () => void act(() => stopSwarmPart({ swarm, part: part.id }, host)),
    });
  return (
    <div className="grid gap-3 px-2 pt-1 pb-3">
      {data?.report ? (
        <div className="grid gap-1">
          <Text size="meta" tone="muted">
            {data.report.outcome === "blocked" ? "Why it can’t go on" : "Report"}
          </Text>
          <Text size="control" wrap className="whitespace-pre-wrap">
            {data.report.summary}
          </Text>
          {data.report.not_checked ? (
            <Text size="meta" tone="muted" wrap>
              {`Not checked: ${data.report.not_checked}`}
            </Text>
          ) : null}
        </div>
      ) : null}
      {data?.work ? (
        <div className="grid gap-1">
          <Text size="meta" tone="muted">
            Its work
          </Text>
          <Text size="control" wrap className="whitespace-pre-wrap">
            {data.work}
          </Text>
        </div>
      ) : null}
      {data ? (
        <PropertyList
          layout="stacked"
          label="About this chat"
          items={[
            ...(data.files ? [{ label: "Files only it changes", value: lines(data.files) }] : []),
            ...(data.strayed
              ? [{ label: "Changed files of others", value: lines(data.strayed) }]
              : []),
            ...(data.branch ? [{ label: "Branch", value: data.branch }] : []),
            ...(data.checkout ? [{ label: "Folder", value: data.checkout }] : []),
          ]}
        />
      ) : null}
      <Input
        aria-label="Section"
        placeholder="Section"
        variant="quiet"
        maxLength={40}
        {...section}
      />
      {over(part) && !swarmOver ? (
        <Input
          aria-label="What it should do"
          placeholder="Tell it something first"
          value={words}
          disabled={busy}
          onChange={(event) => setWords(event.target.value)}
        />
      ) : null}
      <ActionBar label={`Actions for ${part.title}`} size="sm" items={actions} />
    </div>
  );
}

const lines = (text: string) => <span className="whitespace-pre-wrap">{text}</span>;

/** The chats of a swarm: where each one stands, what it waits for and what it used. */
export function SwarmPlan({
  place,
  swarm,
  onOpenChat,
  onChanged,
}: {
  place: SwarmPlace;
  swarm: SwarmDetails;
  onOpenChat(conversation: string): void;
  onChanged(): void;
}) {
  const { host, swarm: id } = place;
  const { act } = useSwarmAction(host, onChanged);
  const { confirm, dialog } = useConfirmDelete();
  const [open, setOpen] = useState<string | null>(null);
  const [dragged, setDragged] = useState<string | null>(null);
  const plan = useMemo(() => orderedPlan(swarm.plan), [swarm.plan]);
  const sections = useMemo(() => {
    const found = new Map<string, SwarmPart[]>([["", []]]);
    for (const part of plan) {
      const name = part.section ?? "";
      found.set(name, [...(found.get(name) ?? []), part]);
    }
    return [...found].filter(([, parts]) => parts.length);
  }, [plan]);

  /** Puts a chat before another one, or at the end, and keeps the order of all. */
  const move = (part: string, before: string | undefined) => {
    const was = plan.map((item) => item.id);
    const order = was.filter((item) => item !== part);
    const at = before ? order.indexOf(before) : -1;
    order.splice(at < 0 ? order.length : at, 0, part);
    void act(() => arrangeSwarm({ swarm: id, order }, host));
  };
  const swarmOver = swarm.state === "stopped" || swarm.state === "finished";

  const row = (part: SwarmPart, siblings: readonly SwarmPart[]) => {
    const at = siblings.indexOf(part);
    const above = siblings[at - 1];
    const below = siblings[at + 1];
    const mark = partMark(part);
    const words = partWords(part, swarm.plan);
    const facts = [
      part.engine ? engineName(part.engine) : "",
      part.tokens ? `${formatTokens(part.tokens)} tokens` : "",
    ].filter(Boolean);
    const items = () => (
      <>
        <MenuItem
          icon={MessageSquare}
          label="Open chat"
          disabled={!part.started}
          reason={part.started ? undefined : "It hasn’t started yet"}
          onSelect={() => onOpenChat(part.conversation)}
        />
        <MenuItem
          icon={part.pinned ? PinOff : Pin}
          label={part.pinned ? "Unpin" : "Pin"}
          onSelect={() =>
            void act(() => arrangeSwarm({ swarm: id, part: part.id, pinned: !part.pinned }, host))
          }
        />
        <MenuItem
          icon={ArrowUp}
          label="Move up"
          disabled={!above}
          onSelect={() => above && move(part.id, above.id)}
        />
        <MenuItem
          icon={ArrowDown}
          label="Move down"
          disabled={!below}
          onSelect={() => below && move(below.id, part.id)}
        />
        <MenuSeparator />
        <MenuItem
          icon={Unplug}
          label="Take out of the swarm"
          onSelect={() =>
            void confirm({
              title: `Take “${part.title}” out of the swarm?`,
              what: part.started
                ? "It stays as an ordinary chat with its branch. The swarm doesn’t join that branch any more."
                : "It hasn’t started, so its part of the plan goes away.",
              confirmLabel: "Take out",
              onConfirm: async () => {
                await removeSwarmPart({ swarm: id, part: part.id }, host);
                onChanged();
              },
            })
          }
        />
      </>
    );
    return (
      <div
        key={part.id}
        draggable
        onDragStart={(event) => {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", part.title);
          setDragged(part.id);
        }}
        onDragOver={(event) => {
          if (dragged && dragged !== part.id) event.preventDefault();
        }}
        onDrop={(event) => {
          event.preventDefault();
          if (dragged && dragged !== part.id) move(dragged, part.id);
          setDragged(null);
        }}
        onDragEnd={() => setDragged(null)}
      >
        <RowItem multiline hover="row" selected={open === part.id}>
          <span className="flex size-4 shrink-0 items-center justify-center">
            {mark ? <StateMark kind={mark} label={words} /> : null}
          </span>
          <Pressable
            className="grid min-w-0 flex-1 gap-px after:absolute after:inset-0 after:content-['']"
            aria-expanded={open === part.id}
            onClick={() => setOpen(open === part.id ? null : part.id)}
          >
            <Text size="control" tone="bright">
              {part.title}
            </Text>
            <Text size="meta" tone={mark === "failed" ? "danger" : "muted"} wrap>
              {words}
            </Text>
            {facts.length ? (
              <span className="flex min-w-0 items-center gap-1.5">
                {part.engine ? <AgentLogo agent={agentIdOf(part.engine)} /> : null}
                <Text size="caption" tone="muted">
                  {facts.join(", ")}
                </Text>
              </span>
            ) : null}
          </Pressable>
          <RowTools reveal="hover">
            <RowActions label={`${part.title} actions`}>{items}</RowActions>
          </RowTools>
        </RowItem>
        {open === part.id ? (
          <PartDetails
            place={place}
            part={part}
            swarmOver={swarmOver}
            onOpenChat={onOpenChat}
            onChanged={onChanged}
          />
        ) : null}
      </div>
    );
  };

  return (
    <>
      <RowGroupStack>
        <RowGroupSection title="Coordinator">
          <RowItem multiline hover="row">
            <Pressable
              className="grid min-w-0 flex-1 gap-px after:absolute after:inset-0 after:content-['']"
              onClick={() => onOpenChat(swarm.coordinator)}
            >
              <Text size="control" tone="bright">
                Plans the work and reads the results
              </Text>
              <Text size="meta" tone="muted" wrap>
                {[
                  swarm.coordinator_rests ? "You stopped it. Write to it to go on" : "",
                  swarm.coordinator_tokens
                    ? `${formatTokens(swarm.coordinator_tokens)} tokens`
                    : "No turn yet",
                ]
                  .filter(Boolean)
                  .join(". ")}
              </Text>
            </Pressable>
          </RowItem>
        </RowGroupSection>
        {sections.map(([name, parts]) => (
          <RowGroupSection
            key={name}
            title={name || (sections.length > 1 ? "Other chats" : "Chats")}
            count={parts.length}
          >
            {parts.map((part) => row(part, parts))}
          </RowGroupSection>
        ))}
        {plan.length ? null : (
          <EmptyState inline title="The coordinator hasn’t split the work yet" />
        )}
      </RowGroupStack>
      {dialog}
    </>
  );
}
