import { brainOf, canShare, factsAbout, findMemory, learnedFrom, sourceName, subjectId, whoSees, type BrainNode } from "@misty/work/memory/memory_brain";
import type { MemoryEvent, MemoryGraphData, MemoryGraphFact, MemoryHowTo, MemoryNow } from "@misty/work/memory/memory_types";
import { Button, Field, FormBody, GroupRow, Markdown, MemoryDot, memoryPart, Notice, PageHeader, Press, RowGroup, SectionHeading, Spinner, Text, type MemoryPart } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { EyeOff, Lock, UsersRound } from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { useLoaded } from "@/model/loaded";
import { memoryApi, memoryFilesApi, useMemory } from "@/model/memory_store";
import { requirePresenceStepUp } from "@/model/presence_lock";
import type { Pages } from "@/shell/pages";
import { MemoryNotice } from "./MemoryNotice";
import { MemoryRows } from "./MemoryRows";

const day = (at: string) => new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

type Going = { onOpen: (id: string) => void; onGone: () => void; spaceName: string };

function Line({ name, children }: { name: string; children: ReactNode }) {
  return (
    <View className="gap-0.5 px-4">
      <Text size="meta" tone="muted">{name}</Text>
      {typeof children === "string" ? <Text>{children}</Text> : children}
    </View>
  );
}

function Head({ part, own, name, children }: { part: MemoryPart; own?: boolean; name?: string; children: ReactNode }) {
  return (
    <View className="gap-1.5 px-4">
      <View className="flex-row items-center gap-2">
        <MemoryDot part={part} own={own} />
        <Text size="meta" tone="muted">{name ?? memoryPart(part).name}</Text>
      </View>
      {children}
    </View>
  );
}

const Title = ({ children }: { children: string }) => <Text size="title" weight="medium" tone="bright" accessibilityRole="header">{children}</Text>;

function Rows({ title, nodes, onOpen }: { title: string; nodes: readonly BrainNode[]; onOpen: (id: string) => void }) {
  if (!nodes.length) return null;
  return (
    <View>
      <SectionHeading title={title} />
      <MemoryRows nodes={nodes} onOpen={onOpen} />
    </View>
  );
}

/** Text that is corrected where it stands: tap it, change it, and leaving it saves it. */
function Correctable({ text, label, onSave, children }: { text: string; label: string; onSave: (text: string) => void; children: ReactNode }) {
  const [draft, setDraft] = useState<string>();
  if (draft === undefined)
    return <Press accessibilityRole="button" accessibilityLabel={text} accessibilityHint={`Changes ${label}`} onPress={() => setDraft(text)}>{children}</Press>;
  return (
    <Field
      multiline
      autoFocus
      label={label}
      value={draft}
      onChangeText={setDraft}
      onBlur={() => {
        const next = draft.trim();
        if (next && next !== text.trim()) onSave(next);
        setDraft(undefined);
      }}
    />
  );
}

const factNode = (fact: MemoryGraphFact): BrainNode => ({ id: fact.id, part: "facts", label: fact.statement, own: !fact.shared, at: Date.parse(fact.learned_at) });

function Fact({ fact, spaceName, onOpen, onGone }: { fact: MemoryGraphFact } & Going) {
  const change = useMemory((state) => state.change);
  const { answer: full, problem, reload } = useLoaded(`${fact.id} ${fact.statement} ${fact.shared}`, () => memoryApi.fact(fact.id));
  const update = async (patch: Parameters<typeof memoryApi.updateFact>[1], message?: string) => {
    if (patch.private === false) await requirePresenceStepUp("Share this with everyone in its Space").catch(() => Promise.reject(new Error("Nothing was shared.")));
    return change(
      () => memoryApi.updateFact(fact.id, { ...patch, revision: full?.revision }),
      message ? { message, undo: patch.private ? () => memoryApi.updateFact(fact.id, { private: false }) : undefined } : undefined,
    ).then(reload);
  };
  const say = useMemory((state) => state.tell);
  const attempt = (patch: Parameters<typeof update>[0], message?: string) =>
    void update(patch, message).catch((reason: unknown) => say({ message: reason instanceof Error ? reason.message : "That didn't work.", tone: "error" }));
  return (
    <>
      <Head part="facts" own={!fact.shared}>
        {full?.mine && !fact.until ? (
          <Correctable text={full.statement} label="What is known" onSave={(statement) => attempt({ statement })}>
            <Title>{full.statement}</Title>
          </Correctable>
        ) : (
          <Title>{fact.statement}</Title>
        )}
      </Head>
      {fact.until ? <Line name="Known until">{day(fact.until)}</Line> : null}
      {full?.needs_look && full.mine ? (
        <View className="mx-3 gap-3 rounded-xl bg-row-hover p-3.5">
          <Text size="meta" tone="muted">This came from outside. Agents don't use it by themselves until you say it is right.</Text>
          <Button label="It is right" className="self-start" onPress={() => attempt({ needs_look: false })} />
        </View>
      ) : null}
      {full ? (
        <>
          <Line name="Learned from">
            {full.mine ? null : <Text>{full.owner_name}</Text>}
            {full.sources.length ? full.sources.map((source) => <Text key={`${source.kind}:${source.item_id ?? source.place_id}`}>{`${sourceName(source)}, ${day(source.happened_at)}`}</Text>) : <Text>{day(full.learned_at)}</Text>}
          </Line>
          <Line name="Who can see it">{whoSees(full, spaceName)}</Line>
          {full.before.length ? (
            <Line name="Before">
              {full.before.map((before) => <Text key={before.id}>{`${before.statement}, until ${day(before.until)}`}</Text>)}
            </Line>
          ) : null}
          {full.uses ? <Line name="Used">{`In ${full.uses} ${full.uses === 1 ? "chat" : "chats"}`}</Line> : null}
          <Rows title="About" nodes={full.subjects.map((subject) => ({ id: subjectId(subject.key), part: "facts", label: subject.name, at: 0 }))} onOpen={onOpen} />
          {full.mine ? (
            <RowGroup>
              {full.shared ? <GroupRow icon={Lock} label="Make private" onPress={() => attempt({ private: true }, "Only you now")} /> : null}
              {!full.shared && canShare(full) ? <GroupRow icon={UsersRound} label={`Share with ${spaceName}`} onPress={() => attempt({ private: false }, `Shared with ${spaceName}`)} /> : null}
              <GroupRow
                icon={EyeOff}
                label="Forget"
                onPress={() => void change(() => memoryApi.forget("facts", fact.id), { message: "Forgotten", undo: () => memoryApi.restore("facts", fact.id) }).then((done) => done && onGone())}
              />
            </RowGroup>
          ) : null}
        </>
      ) : problem && !fact.until ? (
        <Notice tone="error" message={problem} action={{ label: "Try again", onPress: reload }} className="mx-3" />
      ) : null}
    </>
  );
}

function Event({ event, data, onOpen, onGone }: { event: MemoryEvent; data: MemoryGraphData } & Going) {
  const change = useMemory((state) => state.change);
  const { answer: full } = useLoaded(event.id, () => memoryApi.event(event.id));
  return (
    <>
      <Head part="past" own><Title>{event.title || event.line}</Title></Head>
      {event.title && event.line ? <Line name="What happened">{event.line}</Line> : null}
      <Line name="When">{day(event.happened_at)}</Line>
      <Rows title="Learned from it" nodes={learnedFrom(data, event).map(factNode)} onOpen={onOpen} />
      {full?.turns.map((turn) => <Line key={turn.happened_at} name={turn.asked}>{turn.answered ? <Markdown text={turn.answered} /> : null}</Line>)}
      <RowGroup>
        <GroupRow
          icon={EyeOff}
          label="Forget"
          onPress={() => void change(() => memoryApi.forget("events", event.id), { message: "Forgotten", undo: () => memoryApi.restore("events", event.id) }).then((done) => done && onGone())}
        />
      </RowGroup>
    </>
  );
}

function HowTo({ howTo, spaceName, onGone }: { howTo: MemoryHowTo } & Going) {
  const { change, shareHowTo } = useMemory();
  const { answer: file, problem, reload } = useLoaded(`${howTo.id} ${howTo.shared}`, () => memoryFilesApi.get(howTo.id));
  const share = (shared: boolean) =>
    void change(() => shareHowTo(howTo.id, shared), {
      message: shared ? `Shared with ${spaceName}` : "Only you now",
      undo: () => shareHowTo(howTo.id, !shared),
    });
  const save = (content: string) => {
    if (!file?.space_id) return;
    const { space_id, path, version } = file;
    void change(() => memoryFilesApi.write({ space_id, path, content, expected_version: version, origin: "you" })).then(reload);
  };
  return (
    <>
      <Head part="how_tos" own={!howTo.shared}><Title>{howTo.title}</Title></Head>
      {file ? (
        <View className="px-4">
          {howTo.mine ? <Correctable text={file.content} label="How it is done" onSave={save}><Markdown text={file.content} /></Correctable> : <Markdown text={file.content} />}
        </View>
      ) : problem ? (
        <Notice tone="error" message={problem} action={{ label: "Try again", onPress: reload }} className="mx-3" />
      ) : (
        <View className="items-center py-6"><Spinner label="Opening the how-to" /></View>
      )}
      <Line name="Kept since">{day(howTo.created_at)}</Line>
      <Line name="Who can see it">{`${howTo.shared ? `Everyone in ${spaceName}` : "Only you"}${howTo.mine ? "" : `, kept by ${howTo.owner_name}`}`}</Line>
      {howTo.mine && file ? (
        <RowGroup>
          <GroupRow icon={howTo.shared ? Lock : UsersRound} label={howTo.shared ? "Make private" : `Share with ${spaceName}`} onPress={() => share(!howTo.shared)} />
          <GroupRow
            icon={EyeOff}
            label="Forget"
            onPress={() => void change(() => memoryFilesApi.trash(file.id, file.version), { message: "Forgotten", undo: () => memoryFilesApi.restore(file.id) }).then((done) => done && onGone())}
          />
        </RowGroup>
      ) : null}
    </>
  );
}

function Now({ now, data, onOpen }: { now: MemoryNow; data: MemoryGraphData; onOpen: (id: string) => void }) {
  const used = new Set(now.uses);
  return (
    <>
      <Head part="now" own><Title>{now.title}</Title></Head>
      <Line name="Now">{now.state === "needs_you" ? "Waiting for you" : "Working"}</Line>
      <Rows title="Loaded for this work" nodes={brainOf(data).nodes.filter((node) => used.has(node.id))} onOpen={onOpen} />
    </>
  );
}

/** One memory in full, with where it came from, who can see it and why. */
export function MemoryItemScreen({ route, navigation }: NativeStackScreenProps<Pages, "MemoryItem">) {
  const { data, spaceId } = useMemory();
  const spaceName = useChats((state) => state.spaces.find((space) => space.id === spaceId)?.name ?? "this Space");
  const found = data ? findMemory(data, route.params.id) : null;
  const going: Going = { spaceName, onOpen: (id) => navigation.push("MemoryItem", { id }), onGone: navigation.goBack };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Memory" line={spaceName} onBack={navigation.goBack} />
      <FormBody contentStyle={{ paddingTop: 9, paddingBottom: 18, gap: 18 }}>
        {found?.kind === "fact" ? <Fact fact={found.fact} {...going} /> : null}
        {found?.kind === "event" && data ? <Event event={found.event} data={data} {...going} /> : null}
        {found?.kind === "how_to" ? <HowTo howTo={found.howTo} {...going} /> : null}
        {found?.kind === "now" && data ? <Now now={found.now} data={data} onOpen={going.onOpen} /> : null}
        {found?.kind === "subject" && data ? (
          <>
            <Head part="facts" name="Everything about"><Title>{found.subject.name}</Title></Head>
            <Rows title="Known" nodes={factsAbout(data, found.subject.key).map(factNode)} onOpen={going.onOpen} />
          </>
        ) : null}
        {found ? null : <Text tone="muted" className="px-4">This memory is gone.</Text>}
      </FormBody>
      <MemoryNotice />
    </View>
  );
}
