import { Button, ChatRow, CheckMark, ConfirmSheet, EmptyState, FileKindMark, Notice, PageHeader, SectionHeading } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { useCallback, useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { CopyRows } from "./CopyRows";
import { bytesText, countText, folderAbove, markOf } from "./file_words";
import { removeFiles } from "./removing";
import type { OpenPlace, PhoneFile } from "./source";
import { findDuplicates, type Same } from "./tools/looking";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** Files in a folder with the very same contents. */
export function DuplicatesScreen() {
  const { placeId, folder } = useRoute<RouteProp<Pages, "FilesDuplicates">>().params;
  return <WithPlace placeId={placeId} title="Duplicates">{(at) => <Duplicates at={at} folder={folder} />}</WithPlace>;
}

type Row = { key: string; group: Same } | { key: string; group: Same; file: PhoneFile };

function Duplicates({ at, folder }: { at: OpenPlace; folder: PhoneFile }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { source } = at;
  const look = useCallback((signal: AbortSignal, told: (words: string) => void) => findDuplicates(source, folder.path, signal, told), [folder.path, source]);
  const { answer, looking, problem, words, again, stop } = useLooking(look);
  /** Those that went since the last look. */
  const [gone, setGone] = useState<ReadonlySet<string>>(new Set());
  /** What the person changed: all but the first of each group are picked until they say otherwise. */
  const [turned, setTurned] = useState<ReadonlySet<string>>(new Set());
  const [asking, setAsking] = useState(false);
  const groups = useMemo(
    () => (answer?.items ?? []).map((group) => ({ ...group, files: group.files.filter(({ path }) => !gone.has(path)) })).filter(({ files }) => files.length > 1),
    [answer, gone],
  );
  const firsts = useMemo(() => new Set(answer?.items.map(({ files }) => files[0]?.path)), [answer]);
  const isPicked = ({ path }: PhoneFile) => !firsts.has(path) !== turned.has(path);
  const picked = groups.flatMap((group) => group.files.filter(isPicked));
  // One of each has to stay, or the contents would be gone with the copies.
  const whole = groups.find((group) => group.files.every(isPicked));
  const freed = groups.reduce((sum, group) => sum + group.size * group.files.filter(isPicked).length, 0);
  const rows = groups.flatMap((group): Row[] => {
    const key = group.files[0]!.path;
    return [{ key: `group ${key}`, group }, ...group.files.map((file) => ({ key: file.path, group, file }))];
  });
  const trash = source.removes === "trash";
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Duplicates" line={folder.name} onBack={navigation.goBack} />
      {!answer ? (
        <LookingState title="Looking for duplicates" looking={looking} words={words} problem={problem} onAgain={again} onStop={stop} />
      ) : (
        <FlatList
          data={rows}
          extraData={turned}
          keyExtractor={({ key }) => key}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1, paddingBottom: 18 }}
          ListHeaderComponent={answer.cut ? <Notice className="mx-3 my-2" message="There are more duplicates than fit here. Look again after you removed some." /> : undefined}
          ListEmptyComponent={
            gone.size ? <EmptyState title="No duplicates left" /> : <EmptyState title="No duplicates" line="Every file in this folder is different." />
          }
          renderItem={({ item }) => {
            if (!("file" in item)) return <SectionHeading title={`${item.group.files.length.toLocaleString()} copies of ${bytesText(item.group.size)} each`} />;
            const { file } = item;
            const checked = isPicked(file);
            return (
              <ChatRow
                face={<FileKindMark kind={markOf(file)} />}
                name={file.name}
                line={folderAbove(file.path)}
                end={source.remove ? <CheckMark checked={checked} /> : undefined}
                accessibilityRole="checkbox"
                accessibilityState={{ checked }}
                onPress={() => {
                  const next = new Set(turned);
                  if (!next.delete(file.path)) next.add(file.path);
                  setTurned(next);
                }}
              />
            );
          }}
        />
      )}
      {groups.length && source.remove ? (
        <View style={{ paddingBottom: Math.max(bottom, 9) }} className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2">
          {whole ? <Notice message={`Every copy of “${whole.files[0]!.name}” is picked. Keep one of them.`} /> : null}
          <Button
            size="lg"
            variant="danger"
            label={picked.length ? (trash ? `Move ${countText(picked.length)} to Trash` : `Delete ${countText(picked.length)}`) : "Nothing picked"}
            disabled={!picked.length || Boolean(whole)}
            onPress={() => setAsking(true)}
          />
        </View>
      ) : null}
      <CopyRows last={!groups.length} />
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={trash ? `Move ${countText(picked.length)} to the Trash?` : `Delete ${countText(picked.length)}?`}
        body={`This frees ${bytesText(freed)}${trash ? " once the Trash is emptied" : ". You can't undo this"}. One of each stays.`}
        confirm={trash ? "Move to Trash" : "Delete"}
        danger
        onConfirm={async () => {
          try {
            if (await removeFiles(at, picked)) setGone(new Set([...gone, ...picked.map(({ path }) => path)]));
          } catch (error) {
            // Some of them can be gone, and only looking again tells which.
            again();
            throw error;
          }
        }}
      />
    </View>
  );
}
