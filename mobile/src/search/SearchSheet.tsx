import { grouped, rankHits } from "@misty/work/search/search_groups";
import { readQuery } from "@misty/work/search/search_query";
import { markParts } from "@misty/work/search/search_rank";
import { BottomSheet, Notice, PropertyChip, SearchField, SearchRow, SectionHeading, Spinner, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { shortTime } from "@/chats/time";
import { reasonOf, useDoing } from "@/model/asked";
import { useSearchUses } from "@/model/search_store";
import { FoundFiles } from "@/places/FoundFiles";
import { useFilesFound } from "@/places/use_files_found";
import type { PagesNavigation } from "@/shell/pages";
import { searchKinds, type PhoneHit, type PhoneSearchKind } from "./hits";
import { useLocalHits } from "./use_local_hits";
import { useRemoteHits } from "./use_remote_hits";

/** Finds anything in Misty: work, chats, messages, tasks, files, memory, skills and settings. */
export function SearchSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const [raw, setRaw] = useState("");
  const [picked, setPicked] = useState<PhoneSearchKind>("all");
  const { doing, problem, setProblem, run } = useDoing();
  const { uses, note } = useSearchUses();
  const query = readQuery(raw);
  // The desktop's shortcuts work here too. What it calls commands are the phone's pages.
  const kind: PhoneSearchKind = !query.kind ? picked : query.kind === "commands" ? "settings" : query.kind;
  const words = query.text;
  const typed = Boolean(words);
  const local = useLocalHits(open, words);
  const remote = useRemoteHits(open, words, kind);
  // The person's own files. They come from each place on its own, so no place waits for another.
  const own = useFilesFound(open && (kind === "all" || kind === "files") ? words : "");
  const looking = own.some((item) => !item.files);
  const groups = useMemo(
    () => grouped(rankHits<PhoneHit>([...local, ...remote.hits], kind, words, uses).ranked, kind, typed),
    [kind, local, remote.hits, typed, uses, words],
  );
  const choose = (next: PhoneSearchKind) => {
    // A typed shortcut would win over the choice, so only its words stay.
    if (query.kind) setRaw(words);
    setPicked(next === kind ? "all" : next);
  };
  const openHit = (hit: PhoneHit) =>
    void run(hit.id, async () => {
      const go = await hit.open();
      note(hit.id, words);
      onClose();
      go(navigation);
    });
  const empty = typed ? `Nothing matches “${words}”` : searchKinds.find((item) => item.kind === kind)?.empty;
  return (
    <BottomSheet full open={open} onClose={onClose} label="Search">
      <SearchField autoFocus label="Search Misty" value={raw} onChangeText={setRaw} className="mx-3 mb-2" />
      <ScrollView horizontal keyboardShouldPersistTaps="handled" showsHorizontalScrollIndicator={false} className="mb-1 grow-0" contentContainerClassName="gap-1.5 px-3 py-1">
        {searchKinds.map((item) => (
          <PropertyChip key={item.kind} label="Search in" value={item.label} selected={item.kind === kind} onPress={() => choose(item.kind)} />
        ))}
      </ScrollView>
      {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-3 mb-2" /> : null}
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
            />
          ))}
        </View>
      ))}
      <FoundFiles
        found={own}
        words={words}
        go={(act) => {
          onClose();
          act();
        }}
      />
      {remote.waiting || looking ? (
        <View className="items-center py-4"><Spinner label="Searching" /></View>
      ) : groups.length || remote.problem || own.some((item) => item.files?.length) ? null : (
        <Text tone="muted" className="px-6 pt-8 text-center">{empty}</Text>
      )}
    </BottomSheet>
  );
}
