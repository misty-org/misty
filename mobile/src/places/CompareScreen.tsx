import { ChatRow, ChoiceGroup, DiffView, EmptyState, FileKindMark, Notice, PageHeader, Text, useDiffRows } from "@misty/ui-native";
import type { CompareRow } from "@misty/work/files/remote_tools";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { File } from "expo-file-system";
import { Image } from "expo-image";
import { useCallback, useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { bytesText, dateText, markOf, shownAs } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { areSame, compareFolders } from "./tools/looking";
import { fileAt } from "./tools/walk";
import { openPlaced } from "./use_file_acts";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** What is different between two folders, or between two files. They can be in two places. */
export function CompareScreen() {
  const { left, right } = useRoute<RouteProp<Pages, "FilesCompare">>().params;
  return (
    <WithPlace placeId={left.placeId} title="Compare">
      {(one) => (
        <WithPlace placeId={right.placeId} title="Compare">
          {(two) => (left.file.folder ? <Folders left={{ at: one, file: left.file }} right={{ at: two, file: right.file }} /> : <Files left={{ at: one, file: left.file }} right={{ at: two, file: right.file }} />)}
        </WithPlace>
      )}
    </WithPlace>
  );
}

type Side = { at: OpenPlace; file: PhoneFile };
/** Two of the same name are told apart by where they are. */
const nameOf = ({ at, file }: Side, other: Side) => (file.name === other.file.name && at.place.id !== other.at.place.id ? `${file.name} on ${at.place.name}` : file.name);
const inside = ({ file: { path } }: Side, relative: string) => {
  const separator = path.includes("\\") ? "\\" : "/";
  return `${path.replace(/[\\/]$/, "")}${separator}${relative.split("/").join(separator)}`;
};

type Shown = "changed" | "only-left" | "only-right";
const states: Record<Shown, string> = { changed: "Different", "only-left": "Only in the first", "only-right": "Only in the second" };

function Folders({ left, right }: { left: Side; right: Side }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const [from, to] = [left.at.source, right.at.source];
  const look = useCallback(
    (signal: AbortSignal, told: (words: string) => void) => compareFolders({ source: from, path: left.file.path }, { source: to, path: right.file.path }, signal, told),
    [from, left.file.path, right.file.path, to],
  );
  const { answer, looking, problem, words, again, stop } = useLooking(look);
  const [shown, setShown] = useState<"all" | Shown>("all");
  const [trouble, setTrouble] = useState<string>();
  const different = useMemo(() => (answer?.items ?? []).filter(({ state }) => state !== "same"), [answer]);
  const rows = different.filter(({ state }) => shown === "all" || state === shown);
  const open = async (row: CompareRow) => {
    setTrouble(undefined);
    try {
      const [one, two] = await Promise.all([
        row.state === "only-right" ? undefined : fileAt(from, inside(left, row.relative)),
        row.state === "only-left" ? undefined : fileAt(to, inside(right, row.relative)),
      ]);
      if (!navigation.isFocused()) return;
      if (one && two) {
        if (one.folder !== two.folder) return setTrouble(`One “${one.name}” is a folder and the other is a file.`);
        navigation.push("FilesCompare", { left: { placeId: left.at.place.id, file: one }, right: { placeId: right.at.place.id, file: two } });
      } else if (one) openPlaced(navigation, left.at, one);
      else if (two) openPlaced(navigation, right.at, two);
    } catch (error) {
      setTrouble(error instanceof Error ? error.message : "It couldn't be opened. Try again.");
    }
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Compare folders" line={`${nameOf(left, right)} and ${nameOf(right, left)}`} onBack={navigation.goBack} />
      {!answer ? (
        <LookingState title="Comparing the folders" looking={looking} words={words} problem={problem} onAgain={again} onStop={stop} />
      ) : (
        <FlatList
          data={rows}
          keyExtractor={({ relative }) => relative}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1, paddingBottom: bottom + 18 }}
          ListHeaderComponent={
            different.length ? (
              <View className="gap-2 px-3 py-2">
                <Text size="meta" tone="muted" className="px-1">{`The first is ${nameOf(left, right)}, and the second is ${nameOf(right, left)}.`}</Text>
                <ChoiceGroup
                  label="Show"
                  value={shown}
                  options={[{ value: "all", label: "All" }, { value: "changed", label: "Different" }, { value: "only-left", label: "Only first" }, { value: "only-right", label: "Only second" }]}
                  onChange={setShown}
                />
                {answer.cut ? <Notice message="There is more in these folders than fits here." /> : null}
                {trouble ? <Notice tone="error" message={trouble} /> : null}
              </View>
            ) : undefined
          }
          ListEmptyComponent={different.length ? <EmptyState title="Nothing like that here" /> : <EmptyState title="The folders are the same" />}
          renderItem={({ item }) => {
            const name = item.relative.slice(item.relative.lastIndexOf("/") + 1);
            const above = item.relative.slice(0, Math.max(0, item.relative.length - name.length - 1));
            const sizes = item.folder ? "" : item.state === "changed" ? `${bytesText(item.leftSize ?? 0)} and ${bytesText(item.rightSize ?? 0)}` : bytesText(item.leftSize ?? item.rightSize ?? 0);
            return (
              <ChatRow
                face={<FileKindMark kind={markOf({ path: item.relative, name, folder: item.folder, size: 0, modifiedAt: 0 })} />}
                name={name}
                line={[states[item.state as Shown], sizes, above ? `in ${above}` : ""].filter(Boolean).join(", ")}
                onPress={() => void open(item)}
              />
            );
          }}
        />
      )}
    </View>
  );
}

/** Text is compared line by line up to this size. */
const mostText = 2_000_000;
const reads = ({ name, size }: PhoneFile) => ["text", "markdown"].includes(shownAs(name)) && size <= mostText;

function Files({ left, right }: { left: Side; right: Side }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const [from, to] = [left.at.source, right.at.source];
  const [a, b] = [left.file, right.file];
  const look = useCallback(
    async (signal: AbortSignal) => {
      const bring = async () => Promise.all([from.contents(a, undefined, signal, true), to.contents(b, undefined, signal, true)]);
      if (reads(a) && reads(b)) {
        const [one, two] = await bring();
        const [before, after] = await Promise.all([new File(one.uri).text(), new File(two.uri).text()]);
        return { same: before === after, text: { path: b.name, before, after } };
      }
      if (shownAs(a.name) === "image" && shownAs(b.name) === "image") {
        const [one, two] = await bring();
        return { same: await areSame(from, one.file, to, two.file, signal), pictures: [one.uri, two.uri] as const };
      }
      return { same: await areSame(from, a, to, b, signal) };
    },
    [a, b, from, to],
  );
  const { answer, looking, problem, again, stop } = useLooking(look);
  const rows = useDiffRows(answer?.text && !answer.same ? answer.text : undefined);
  const about = (side: Side, which: string, other: Side) => (
    <View className="px-1">
      <Text>{`${which}: ${nameOf(side, other)}`}</Text>
      <Text size="meta" tone="muted">{[side.file.size ? bytesText(side.file.size) : "", dateText(side.file.modifiedAt), side.at.place.name].filter(Boolean).join(", ")}</Text>
    </View>
  );
  const header = (
    <View className="gap-2 px-3 py-3">
      {about(left, "First", right)}
      {about(right, "Second", left)}
    </View>
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Compare files" line={answer ? (answer.same ? "They are the same" : "They are different") : undefined} onBack={navigation.goBack} />
      {!answer ? (
        <LookingState title="Comparing the files" looking={looking} problem={problem} onAgain={again} onStop={stop} />
      ) : rows.length ? (
        <DiffView rows={rows} header={header} />
      ) : (
        <View className="flex-1" style={{ paddingBottom: bottom }}>
          {header}
          {answer.pictures ? (
            <View className="flex-1 gap-2 p-3">
              {answer.pictures.map((uri, index) => (
                <Image key={index} source={uri} accessibilityLabel={index ? "Second picture" : "First picture"} contentFit="contain" style={{ flex: 1 }} />
              ))}
            </View>
          ) : (
            <EmptyState title={answer.same ? "The files are the same" : "The files are different"} line={answer.same ? undefined : "What is different in this kind of file can't be shown."} />
          )}
        </View>
      )}
    </View>
  );
}
