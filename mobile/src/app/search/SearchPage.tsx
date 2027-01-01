import { grouped, rankHits } from "@misty/core/search/searchGroups";
import { readQuery } from "@misty/core/search/searchQuery";
import { markParts } from "@misty/core/search/searchRank";
import { BottomSheet, Notice, PropertyChip, SearchField, SearchRow, SectionHeading, Spinner, Text, useTabBarRoom } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { shortTime } from "@/features/spaces/chats/time";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useSearchUses } from "@/state/searchStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { HitButtons, HitDetails } from "./HitDetails";
import { searchKinds, type PhoneHit, type PhoneSearchKind } from "./hits";
import { useLocalHits } from "./useLocalHits";
import { useRemoteHits } from "./useRemoteHits";

/** Finds anything in Misty: work, chats, messages, tasks, files, skills and settings. Nothing is read until its tab was opened. */
export function SearchPage({ shown, returns }: { shown: boolean; returns: number }) {
  const [visited, setVisited] = useState(shown);
  if (shown && !visited) setVisited(true);
  return visited ? <OpenSearchPage shown={shown} returns={returns} /> : null;
}

function OpenSearchPage({ shown, returns }: { shown: boolean; returns: number }) {
  const navigation = useNavigation<PagesNavigation>();
  const { top } = useSafeAreaInsets();
  const room = useTabBarRoom();
  const scroller = useRef<ScrollViewInstance>(null);
  const [raw, setRaw] = useState("");
  const [picked, setPicked] = useState<PhoneSearchKind>("all");
  /** The result whose details are shown. It stays while its sheet leaves. */
  const [about, setAbout] = useState<{ hit: PhoneHit; open: boolean }>();
  const { doing, problem, setProblem, run } = useDoing();
  const { uses, note } = useSearchUses();
  useEffect(() => {
    if (returns && shown) scroller.current?.scrollTo({ y: 0 });
  }, [returns, shown]);
  const query = readQuery(raw);
  // The desktop's shortcuts work here too. What it calls commands are the phone's pages.
  const kind: PhoneSearchKind = !query.kind
    ? picked
    : query.kind === "commands"
      ? "settings"
      : query.kind === "tabs"
        ? "all"
        : query.kind;
  const words = query.text;
  const typed = Boolean(words);
  const local = useLocalHits(shown, words);
  const remote = useRemoteHits(shown, words, kind);
  const groups = useMemo(
    () => grouped(rankHits<PhoneHit>([...local, ...remote.hits], kind, words, uses).ranked, kind, typed),
    [kind, local, remote.hits, typed, uses, words],
  );
  const choose = (next: PhoneSearchKind) => {
    // A typed shortcut would win over the choice, so only its words stay.
    if (query.kind) setRaw(words);
    setPicked(next === kind ? "all" : next);
  };
  const leave = () => setAbout((now) => now && { ...now, open: false });
  const openHit = (hit: PhoneHit) =>
    void run(hit.id, async () => {
      const go = await hit.open();
      note(hit.id, words);
      leave();
      go(navigation);
    });
  const empty = typed ? `Nothing matches “${words}”` : searchKinds.find((item) => item.kind === kind)?.empty;
  const trouble = problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-3 mb-2" /> : null;
  return (
    <View style={{ paddingTop: top + 8 }} className="flex-1">
      <SearchField label="Search Misty" value={raw} onChangeText={setRaw} className="mx-3 mb-2" />
      <ScrollView horizontal keyboardShouldPersistTaps="handled" showsHorizontalScrollIndicator={false} className="mb-1 grow-0" contentContainerClassName="gap-1.5 px-3 py-1">
        {searchKinds.map((item) => (
          <PropertyChip key={item.kind} label="Search in" value={item.label} selected={item.kind === kind} onPress={() => choose(item.kind)} />
        ))}
      </ScrollView>
      <ScrollView ref={scroller} keyboardShouldPersistTaps="handled" keyboardDismissMode="on-drag" contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
        {about?.open ? null : trouble}
        {remote.problem ? (
          <Notice tone="error" message={`Not everything could be searched. ${reasonOf(remote.problem)}`} action={{ label: "Try again", onPress: remote.retry }} className="mx-3 mb-2" />
        ) : null}
        {remote.asleep ? <Notice message="Files in workspaces can be searched while one of your computers is awake." className="mx-3 mb-2" /> : null}
        {groups.map(([heading, hits]) => (
          <View key={heading}>
            <SectionHeading title={heading} />
            {hits.map((hit) => (
              <SearchRow
                key={hit.id}
                mark={hit.mark}
                title={markParts(hit.title, words)}
                excerpt={hit.excerpt}
                detail={hit.detail}
                when={hit.updatedAt && shortTime(Date.parse(hit.updatedAt))}
                end={doing === hit.id ? <Spinner /> : undefined}
                onPress={() => openHit(hit)}
                onLongPress={hit.message || hit.facts || hit.link ? () => setAbout({ hit, open: true }) : undefined}
              />
            ))}
          </View>
        ))}
        {remote.waiting ? (
          <View className="items-center py-4"><Spinner label="Searching" /></View>
        ) : groups.length || remote.problem ? null : (
          <Text tone="muted" className="px-6 pt-8 text-center">{empty}</Text>
        )}
      </ScrollView>
      {about ? (
        <BottomSheet full open={about.open} onClose={leave} label={about.hit.title} footer={<HitButtons opening={doing === about.hit.id} onBack={leave} onOpen={() => openHit(about.hit)} />}>
          {trouble}
          <HitDetails hit={about.hit} onBack={leave} />
        </BottomSheet>
      ) : null}
    </View>
  );
}
