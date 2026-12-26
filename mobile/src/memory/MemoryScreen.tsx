import { brainOf, isRefreshing, type BrainNode } from "@misty/work/memory/memory_brain";
import type { MemoryRefresh } from "@misty/work/memory/memory_types";
import { ActionSheet, Button, ButtonPair, EmptyState, GroupRow, IconButton, MemoryDot, memoryPart, memoryParts, Notice, PageHeader, PhoneMemoryGraph, RowGroup, SearchField, Spinner, Text, type MemoryPart } from "@misty/ui-native";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { RefreshCw } from "lucide-react-native";
import { useCallback, useMemo, useState, type ReactNode } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { agoText } from "@/account/words";
import { useChats } from "@/model/chat_store";
import { memoryApi, memoryFilesApi, useMemory } from "@/model/memory_store";
import type { Pages } from "@/shell/pages";
import { MemoryNotice } from "./MemoryNotice";
import { MemoryRows } from "./MemoryRows";
import { SearchHits } from "./SearchHits";

const FIRST_ROWS = 40;
const DAY = 86_400_000;

function refreshText(refresh: MemoryRefresh): string {
  if (isRefreshing(refresh)) return "Waiting for your computer to refresh";
  if (!refresh.last_at) return refresh.every_minutes ? "Not refreshed yet" : "Refresh is off";
  return `Refreshed ${agoText(Date.parse(refresh.last_at)).toLowerCase()}`;
}

function AskCard({ title, line, children }: { title: string; line: string; children: ReactNode }) {
  return (
    <View className="mx-3 gap-3 rounded-xl bg-row-hover p-3.5">
      <View className="gap-1">
        <Text weight="medium">{title}</Text>
        <Text size="meta" tone="muted">{line}</Text>
      </View>
      {children}
    </View>
  );
}

/** What Misty asks: whether to keep a how-to, and where how-tos of a Space I left go. */
function Asks({ spaceId, spaceName }: { spaceId: string; spaceName: string }) {
  const { data, left, change } = useMemory();
  const [now] = useState(() => Date.now());
  const offer = data?.offers[0];
  const answer = (keep: boolean) => {
    if (offer) void change(() => memoryApi.answerOffer(offer.id, keep, spaceId), { message: keep ? "Kept, only for you" : "Not kept" });
  };
  const move = () =>
    void change(() => Promise.all(left.map((file) => memoryFilesApi.move(file.id, { target_space_id: spaceId, target_path: file.path, expected_version: file.version }))), { message: `Moved to ${spaceName}` });
  const ends = left.reduce((first, file) => Math.min(first, Date.parse(file.move_deadline_at ?? "") || first), now + 30 * DAY);
  const days = Math.max(1, Math.ceil((ends - now) / DAY));
  return (
    <>
      {offer ? (
        <AskCard title="Keep this how-to?" line={`“${offer.title}”. ${offer.reason}`}>
          <ButtonPair>
            <Button variant="quiet" label="Not now" onPress={() => answer(false)} />
            <Button label="Keep" onPress={() => answer(true)} />
          </ButtonPair>
        </AskCard>
      ) : null}
      {left.length ? (
        <AskCard
          title={`Keep ${left.length === 1 ? "a how-to" : `${left.length} how-tos`} from a Space you left?`}
          line={`They go away in ${days} ${days === 1 ? "day" : "days"}. Moved here, they stay only yours.`}
        >
          <Button label={`Move to ${spaceName}`} className="self-start" onPress={move} />
        </AskCard>
      ) : null}
    </>
  );
}

/** What agents remember in a Space, as a brain that fills itself. */
export function MemoryScreen({ navigation }: NativeStackScreenProps<Pages, "Memory">) {
  const { data, spaceId, problem, open, load, change } = useMemory();
  const spaces = useChats((state) => state.spaces);
  const current = useChats((state) => state.spaceId);
  const { bottom } = useSafeAreaInsets();
  const { height } = useWindowDimensions();
  const [part, setPart] = useState<MemoryPart | null>(null);
  const [most, setMost] = useState(FIRST_ROWS);
  const [words, setWords] = useState("");
  const [choosing, setChoosing] = useState(false);
  const space = spaces.find((item) => item.id === spaceId) ?? spaces.find((item) => item.id === current) ?? spaces[0];
  const id = space?.id ?? "";

  useFocusEffect(
    useCallback(() => {
      if (id) void open(id);
    }, [id, open]),
  );

  const shown = spaceId === id ? data : null;
  const brain = useMemo(() => (shown ? brainOf(shown) : { nodes: [], links: [] }), [shown]);
  const byPart = useMemo(() => {
    const lists: Record<MemoryPart, BrainNode[]> = { now: [], past: [], facts: [], how_tos: [] };
    for (const node of brain.nodes) if (!node.subject && node.until === undefined) lists[node.part].push(node);
    for (const list of Object.values(lists)) list.sort((a, b) => b.at - a.at);
    return lists;
  }, [brain]);
  const zoom = (next: MemoryPart | null) => {
    setPart(next);
    setMost(FIRST_ROWS);
  };
  const openMemory = (memory: string) => navigation.push("MemoryItem", { id: memory });
  const list = part ? byPart[part] : [];

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Memory"
        line={space?.name}
        onBack={part ? () => zoom(null) : navigation.goBack}
        onPress={spaces.length > 1 ? () => setChoosing(true) : undefined}
        actions={
          shown ? <IconButton label="Refresh now" icon={RefreshCw} disabled={isRefreshing(shown.refresh)} onPress={() => void change(() => memoryApi.updateRefresh({ now: true }))} /> : undefined
        }
      />
      {shown ? <View className="px-3 py-2"><SearchField label="Search memory" value={words} onChangeText={setWords} /></View> : null}
      {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load() }} className="mx-3 mb-2" /> : null}
      {!space ? (
        <EmptyState title="Join or create a Space to start remembering" />
      ) : !shown ? (
        problem ? null : <View className="items-center py-10"><Spinner label="Opening memory" /></View>
      ) : words.trim() ? (
        <SearchHits words={words.trim()} spaceId={id} onOpen={openMemory} />
      ) : (
        <ScrollView contentContainerClassName="w-full max-w-3xl self-center gap-4" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
          <View style={{ height: Math.round(height * 0.4) }}>
            <PhoneMemoryGraph nodes={brain.nodes} links={brain.links} part={part} onPartChange={zoom} onSelect={openMemory} className="flex-1" />
          </View>
          {part ? (
            <>
              <View className="gap-1 px-4">
                <Text weight="medium" tone="bright">{memoryPart(part).name}</Text>
                <Text size="meta" tone="muted">{memoryPart(part).about}</Text>
              </View>
              {list.length ? <MemoryRows nodes={list.slice(0, most)} onOpen={openMemory} /> : <Text tone="muted" className="px-4">Nothing yet</Text>}
              {list.length > most ? <Button variant="quiet" label={`${list.length - most} more`} onPress={() => setMost(most + 100)} /> : null}
            </>
          ) : (
            <>
              <Asks spaceId={id} spaceName={space.name} />
              <RowGroup note={refreshText(shown.refresh)}>
                {memoryParts.map((info) => (
                  <GroupRow key={info.id} label={info.name} line={info.line} face={<MemoryDot part={info.id} />} value={String(byPart[info.id].length)} onPress={() => zoom(info.id)} />
                ))}
              </RowGroup>
            </>
          )}
        </ScrollView>
      )}
      <ActionSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        label="Space"
        rows={spaces.map((item) => ({
          label: item.name,
          selected: item.id === id,
          onPress: () => {
            zoom(null);
            setWords("");
            void open(item.id);
          },
        }))}
      />
      <MemoryNotice />
    </View>
  );
}
