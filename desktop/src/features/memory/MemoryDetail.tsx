import { useEffect, useState, type ReactNode } from "react";
import {
  Button,
  EmptyState,
  MemoryDot,
  memoryPart,
  notify,
  PaneLoading,
  RowGroupSection,
  Text,
  Textarea,
  type MemoryPart,
} from "@misty/ui";
import {
  brainOf,
  canShare,
  factsAbout,
  findMemory,
  learnedFrom,
  sourceName,
  subjectId,
  whoSees,
  type BrainNode,
} from "@misty/work/memory/memory_brain";
import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import type {
  MemoryEvent,
  MemoryEventDetail,
  MemoryFact,
  MemoryGraphData,
  MemoryGraphFact,
  MemoryHowTo,
  MemoryNow,
} from "@misty/work/memory/memory_types";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { errorText } from "@/shared/lib/format";
import { MemoryRow } from "./MemoryRow";
import { memoryAPI, memoryFilesAPI } from "./memory_api";
import { useMemory } from "./memory_store";

const fail = (reason: unknown) => {
  notify({ message: errorText(reason), tone: "error" });
  void useMemory.getState().load();
};
const reload = () => useMemory.getState().load();
const day = (at: string) =>
  new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

/** Reads one memory in full, and again whenever memory changed. */
function useRead<T>(read: () => Promise<T>, id: string) {
  const round = useMemory((state) => state.round);
  const [found, setFound] = useState<{ value?: T; problem?: string }>({});
  useEffect(() => {
    let current = true;
    void read().then(
      (value) => current && setFound({ value }),
      (reason: unknown) => current && setFound({ problem: errorText(reason) }),
    );
    return () => {
      current = false;
    };
    // `read` is made anew on each render. The memory it reads is what counts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, round]);
  return { ...found, set: (value: T) => setFound({ value }) };
}

function Line({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="grid gap-0.5 px-2">
      <Text size="meta" tone="muted">
        {name}
      </Text>
      <Text as="div" size="control" wrap className="[overflow-wrap:anywhere]">
        {children}
      </Text>
    </div>
  );
}

function Head({
  part,
  own,
  name,
  children,
}: {
  part: MemoryPart;
  own?: boolean;
  name?: string;
  children: ReactNode;
}) {
  return (
    <div className="grid gap-1">
      <div className="flex items-center gap-2 px-2">
        <MemoryDot part={part} own={own} />
        <Text size="meta" tone="muted">
          {name ?? memoryPart(part).name}
        </Text>
      </div>
      {children}
    </div>
  );
}

const Title = ({ children }: { children: string }) => (
  <Text
    as="h2"
    size="body"
    weight="medium"
    tone="bright"
    wrap
    className="px-2 [overflow-wrap:anywhere]"
  >
    {children}
  </Text>
);

/** Text that is corrected where it stands. Leaving it saves it, Escape puts it back. */
function Correctable({
  text,
  label,
  onSave,
  autoFocus,
  lines = false,
}: {
  text: string;
  label: string;
  onSave: (text: string) => void;
  autoFocus?: boolean;
  /** Takes more than one line, so Enter starts a new one. */
  lines?: boolean;
}) {
  const [value, setValue] = useState(text);
  useEffect(() => setValue(text), [text]);
  return (
    <Textarea
      variant="quiet"
      aria-label={label}
      autoFocus={autoFocus}
      value={value}
      onChange={(event) => setValue(event.target.value)}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Escape") {
          setValue(text);
          const field = event.currentTarget;
          requestAnimationFrame(() => field.blur());
        } else if (event.key === "Enter" && !lines) {
          event.preventDefault();
          event.currentTarget.blur();
        }
      }}
      onBlur={() => {
        const next = value.trim();
        if (!next) setValue(text);
        if (!next || next === text.trim()) onSave(text);
        else onSave(next);
      }}
    />
  );
}

function Rows({
  title,
  nodes,
  onOpen,
}: {
  title: string;
  nodes: BrainNode[];
  onOpen: (id: string) => void;
}) {
  if (!nodes.length) return null;
  return (
    <RowGroupSection title={title}>
      {nodes.map((node) => (
        <MemoryRow key={node.id} node={node} onOpen={onOpen} />
      ))}
    </RowGroupSection>
  );
}

const factNode = (fact: MemoryGraphFact): BrainNode => ({
  id: fact.id,
  part: "facts",
  label: fact.statement,
  own: !fact.shared,
  at: Date.parse(fact.learned_at),
});

function FactDetail({
  fact,
  spaceName,
  onOpen,
}: {
  fact: MemoryGraphFact;
  spaceName: string;
  onOpen: (id: string | null) => void;
}) {
  const { value: full, problem, set } = useRead(() => memoryAPI.fact(fact.id), fact.id);
  const update = (patch: Parameters<typeof memoryAPI.updateFact>[1], said?: string) => {
    if (!full) return;
    void memoryAPI.updateFact(fact.id, { ...patch, revision: full.revision }).then((next) => {
      set(next);
      if (said) {
        const undo = () =>
          void memoryAPI.updateFact(fact.id, { private: !patch.private }).then(reload, fail);
        notify({ message: said, action: { label: "Undo", onSelect: undo } });
      }
    }, fail);
  };
  const forget = () => {
    void memoryAPI.forget("facts", fact.id).then(() => {
      onOpen(null);
      notify({
        message: "Forgotten",
        action: {
          label: "Undo",
          onSelect: () => void memoryAPI.restore("facts", fact.id).then(reload, fail),
        },
      });
      return reload();
    }, fail);
  };
  const heard = (item: MemoryFact) =>
    item.sources.length
      ? item.sources.map((source) => `${sourceName(source)}, ${day(source.happened_at)}`)
      : [day(item.learned_at)];
  return (
    <>
      <Head part="facts" own={!fact.shared}>
        {full?.mine && !fact.until ? (
          <Correctable
            text={full.statement}
            label="What is known"
            onSave={(statement) => statement !== full.statement && update({ statement })}
          />
        ) : (
          <Title>{fact.statement}</Title>
        )}
      </Head>
      {fact.until ? <Line name="Known until">{day(fact.until)}</Line> : null}
      {full?.needs_look && full.mine ? (
        <div className="grid gap-2 px-2">
          <Text size="meta" tone="muted" wrap>
            This came from outside. Agents don't use it by themselves until you say it is right.
          </Text>
          <div>
            <Button size="sm" variant="secondary" onClick={() => update({ needs_look: false })}>
              It is right
            </Button>
          </div>
        </div>
      ) : null}
      {full ? (
        <>
          <Line name="Learned from">
            {full.mine ? null : <div>{full.owner_name}</div>}
            {heard(full).map((line) => (
              <div key={line}>{line}</div>
            ))}
          </Line>
          <Line name="Who can see it">{whoSees(full, spaceName)}</Line>
          {full.before.length ? (
            <Line name="Before">
              {full.before.map((before) => (
                <div key={before.id}>
                  {before.statement}, until {day(before.until)}
                </div>
              ))}
            </Line>
          ) : null}
          {full.uses ? (
            <Line name="Used">{`In ${full.uses} ${full.uses === 1 ? "chat" : "chats"}`}</Line>
          ) : null}
          <Rows
            title="About"
            nodes={full.subjects.map((subject) => ({
              id: subjectId(subject.key),
              part: "facts",
              label: subject.name,
              at: 0,
            }))}
            onOpen={onOpen}
          />
          {full.mine ? (
            <div className="flex gap-1.5 px-2">
              {full.shared ? (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => update({ private: true }, "Only you now")}
                >
                  Make private
                </Button>
              ) : canShare(full) ? (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => update({ private: false }, `Shared with ${spaceName}`)}
                >
                  Share with {spaceName}
                </Button>
              ) : null}
              <Button size="sm" variant="secondary" onClick={forget}>
                Forget
              </Button>
            </div>
          ) : null}
        </>
      ) : problem || fact.until ? null : (
        <PaneLoading label="Memory" inline />
      )}
    </>
  );
}

function EventDetail({
  event,
  data,
  onOpen,
}: {
  event: MemoryEvent;
  data: MemoryGraphData;
  onOpen: (id: string | null) => void;
}) {
  const { value: full } = useRead<MemoryEventDetail>(() => memoryAPI.event(event.id), event.id);
  const forget = () => {
    void memoryAPI.forget("events", event.id).then(() => {
      onOpen(null);
      notify({
        message: "Forgotten",
        action: {
          label: "Undo",
          onSelect: () => void memoryAPI.restore("events", event.id).then(reload, fail),
        },
      });
      return reload();
    }, fail);
  };
  return (
    <>
      <Head part="past" own>
        <Title>{event.title || event.line}</Title>
      </Head>
      {event.title && event.line ? <Line name="What happened">{event.line}</Line> : null}
      <Line name="When">{day(event.happened_at)}</Line>
      <Rows
        title="Learned from it"
        nodes={learnedFrom(data, event).map(factNode)}
        onOpen={onOpen}
      />
      {full?.turns.map((turn) => (
        <Line key={turn.happened_at} name={turn.asked}>
          {turn.answered ? <MistyMarkdown size="meta">{turn.answered}</MistyMarkdown> : null}
        </Line>
      ))}
      <div className="px-2">
        <Button size="sm" variant="secondary" onClick={forget}>
          Forget
        </Button>
      </div>
    </>
  );
}

function HowToDetail({
  howTo,
  spaceName,
  onOpen,
}: {
  howTo: MemoryHowTo;
  spaceName: string;
  onOpen: (id: string | null) => void;
}) {
  const {
    value: file,
    problem,
    set,
  } = useRead<MemoryFileRecord>(() => memoryFilesAPI.get(howTo.id), howTo.id);
  const [writing, setWriting] = useState(false);
  const save = (content: string) => {
    setWriting(false);
    if (!file?.space_id || content.trim() === file.content.trim()) return;
    const { space_id, path, version } = file;
    void memoryFilesAPI
      .write({ space_id, path, content, expected_version: version, origin: "you" })
      .then(set, fail);
  };
  const share = (shared: boolean) => {
    void memoryFilesAPI
      .get(howTo.id)
      .then((now) =>
        memoryFilesAPI.setPublic(howTo.id, { is_public: shared, expected_version: now.version }),
      )
      .then((next) => {
        set(next);
        notify({
          message: shared ? `Shared with ${spaceName}` : "Only you now",
          action: { label: "Undo", onSelect: () => share(!shared) },
        });
        return reload();
      }, fail);
  };
  const forget = () => {
    if (!file) return;
    void memoryFilesAPI.trash(file.id, file.version).then((gone) => {
      onOpen(null);
      notify({
        message: "Forgotten",
        action: {
          label: "Undo",
          onSelect: () => void memoryFilesAPI.restore(gone.id, gone.version).then(reload, fail),
        },
      });
      return reload();
    }, fail);
  };
  return (
    <>
      <Head part="how_tos" own={!howTo.shared}>
        <Title>{howTo.title}</Title>
      </Head>
      {file ? (
        writing ? (
          <Correctable text={file.content} label="How it is done" autoFocus lines onSave={save} />
        ) : (
          <div className="px-2">
            <MistyMarkdown size="control">{file.content}</MistyMarkdown>
          </div>
        )
      ) : problem ? (
        <EmptyState inline title={problem} />
      ) : (
        <PaneLoading label="How-to" inline />
      )}
      <Line name="Kept since">{day(howTo.created_at)}</Line>
      <Line name="Who can see it">
        {howTo.shared ? `Everyone in ${spaceName}` : "Only you"}
        {howTo.mine ? "" : `, kept by ${howTo.owner_name}`}
      </Line>
      {howTo.mine && file ? (
        <div className="flex gap-1.5 px-2">
          <Button size="sm" variant="secondary" onClick={() => setWriting(true)}>
            Edit
          </Button>
          <Button size="sm" variant="secondary" onClick={() => share(!howTo.shared)}>
            {howTo.shared ? "Make private" : `Share with ${spaceName}`}
          </Button>
          <Button size="sm" variant="secondary" onClick={forget}>
            Forget
          </Button>
        </div>
      ) : null}
    </>
  );
}

function NowDetail({
  now,
  data,
  onOpen,
}: {
  now: MemoryNow;
  data: MemoryGraphData;
  onOpen: (id: string | null) => void;
}) {
  const used = new Set(now.uses);
  return (
    <>
      <Head part="now" own>
        <Title>{now.title}</Title>
      </Head>
      <Line name="Now">{now.state === "needs_you" ? "Waiting for you" : "Working"}</Line>
      <Rows
        title="Loaded for this work"
        nodes={brainOf(data).nodes.filter((node) => used.has(node.id))}
        onOpen={onOpen}
      />
    </>
  );
}

/** One memory in full, with where it came from, who can see it and why. */
export function MemoryDetail({
  id,
  data,
  spaceName,
  onOpen,
}: {
  id: string;
  data: MemoryGraphData;
  spaceName: string;
  onOpen: (id: string | null) => void;
}) {
  const found = findMemory(data, id);
  switch (found?.kind) {
    case "fact":
      return <FactDetail fact={found.fact} spaceName={spaceName} onOpen={onOpen} />;
    case "event":
      return <EventDetail event={found.event} data={data} onOpen={onOpen} />;
    case "how_to":
      return <HowToDetail howTo={found.howTo} spaceName={spaceName} onOpen={onOpen} />;
    case "now":
      return <NowDetail now={found.now} data={data} onOpen={onOpen} />;
    case "subject":
      return (
        <>
          <Head part="facts" name="Everything about">
            <Title>{found.subject.name}</Title>
          </Head>
          <Rows
            title="Known"
            nodes={factsAbout(data, found.subject.key).map(factNode)}
            onOpen={onOpen}
          />
        </>
      );
    default:
      return <EmptyState inline title="This memory is gone" />;
  }
}
