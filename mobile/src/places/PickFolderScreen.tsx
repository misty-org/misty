import { afterSheet, Button, ButtonPair, EmptyState, FileKindMark, ChatRow, IconButton, NavRow, Notice, PageHeader } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { FolderPlus, X } from "lucide-react-native";
import { useLayoutEffect, useMemo, useState, type ReactElement } from "react";
import { FlatList, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { useClashes } from "./ClashSheet";
import { isComputer } from "./computer_source";
import { startCopy } from "./copies";
import { PlaceIcon } from "./FileItem";
import { NameSheet } from "./FileSheets";
import { useFilePlaces } from "./file_places";
import { freeName, markOf, sorted, titleFor, type Step } from "./file_words";
import { FolderProblem, FolderReading, photosClosed } from "./FolderState";
import { useFiles } from "./files_store";
import type { FilePlace, OpenPlace, PhoneFile } from "./source";
import { folderAt, realPath } from "./tools/walk";
import { asProblem, useFolder } from "./use_folder";

type How = Pages["PickFolder"]["how"];
const verbs: Record<How, string> = { copy: "Copy", move: "Move", merge: "Merge", compare: "Compare" };

/** What Photos can keep. */
const photo = /\.(jpe?g|png|gif|webp|heic|heif|mp4|mov|m4v)$/i;

/** Asks where files should be copied, moved or merged to, or what they should be compared with, in any place that can take them. */
export function PickFolderScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { placeId, files, how } = useRoute<RouteProp<Pages, "PickFolder">>().params;
  const { bottom } = useSafeAreaInsets();
  const access = useFilePlaces();
  const { places, sourceOf } = access;
  const [at, setAt] = useState<OpenPlace>();
  const [trail, setTrail] = useState<Step[]>([]);
  const { ask, clashSheet } = useClashes();
  // Swiping goes back to the files, so it is only there while Back does the same.
  useLayoutEffect(() => navigation.setOptions({ gestureEnabled: !at, fullScreenGestureEnabled: !at }), [at, navigation]);
  const verb = verbs[how];
  const [first] = files;
  const home = places.find((item) => item.id === placeId);
  if (!home || !first) return <View className="flex-1 bg-charcoal-bg"><PageHeader title={verb} onBack={navigation.goBack} /><EmptyState title="These files aren't in Files any more" /></View>;
  const origin: OpenPlace = { place: home, source: sourceOf(home) };

  const takes = (place: FilePlace) => {
    const source = sourceOf(place);
    // Photos keeps no files in folders, so there is nothing to compare with there.
    if (how === "compare") return place.kind !== "photos" || !first.folder;
    if (how === "merge") return place.id === placeId;
    if (place.id === placeId) return Boolean(source.put);
    if (how === "move" && !origin.source.remove) return false;
    if (isComputer(origin.source) && isComputer(source)) return true;
    if (!source.add || (!source.createFolder && files.some((file) => file.folder))) return false;
    return place.kind !== "photos" || files.every((file) => photo.test(file.name));
  };
  const close = <IconButton label="Cancel" icon={X} onPress={navigation.goBack} />;
  if (!at)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title={how === "compare" ? `Compare ${titleFor(files)} with` : how === "merge" ? `Merge ${titleFor(files)} into` : `${verb} ${titleFor(files)} to`} actions={close} />
        <ScrollView className="flex-1" contentContainerClassName="pt-2" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
          {places.filter(takes).map((place) => (
            <NavRow
              key={place.id}
              mark={<PlaceIcon place={place} />}
              label={place.name}
              onPress={() => {
                setTrail([]);
                setAt({ place, source: sourceOf(place) });
              }}
            />
          ))}
        </ScrollView>
      </View>
    );
  const same = at.place.id === placeId;
  const compare = ({ place }: OpenPlace, file: PhoneFile) => navigation.replace("FilesCompare", { left: { placeId, file: first }, right: { placeId: place.id, file } });
  return (
    <>
      <Destination
        key={`${at.place.id}\n${trail.at(-1)?.path ?? ""}`}
        at={at}
        trail={trail}
        files={files}
        same={same}
        how={how}
        closed={photosClosed(at.place, access.photos, () => void access.askForPhotos().catch(() => undefined))}
        onBack={() => (trail.length ? setTrail(trail.slice(0, -1)) : setAt(undefined))}
        onOpen={(folder) => setTrail([...trail, { path: folder.path, name: folder.name }])}
        onFile={how === "compare" && !first.folder ? (file) => compare(at, file) : undefined}
        onPick={async (into, name) => {
          if (how === "compare" || how === "merge") {
            const path = await realPath(at.source, into);
            if (!navigation.isFocused()) return;
            if (how === "compare") return compare(at, folderAt(path, name));
            return navigation.replace("FilesArrange", { placeId, folder: first, into: { path, name } });
          }
          const goes = await ask(files, at, into, name, { how, here: same });
          // Leaving the page in the meantime is a no.
          if (!goes || !navigation.isFocused()) return;
          startCopy(origin, goes.files, at, into, name, how, goes.over);
          afterSheet(() => navigation.goBack());
        }}
        close={close}
      />
      {clashSheet}
    </>
  );
}

function Destination({
  at,
  trail,
  files,
  same,
  how,
  closed,
  onBack,
  onOpen,
  onFile,
  onPick,
  close,
}: {
  at: OpenPlace;
  trail: readonly Step[];
  files: readonly PhoneFile[];
  /** The files are in this place already. */
  same: boolean;
  how: How;
  closed?: ReactElement;
  onBack: () => void;
  onOpen: (folder: PhoneFile) => void;
  /** Given where a file is picked and not a folder. */
  onFile?: (file: PhoneFile) => void;
  /** Looks at which names are taken there first, which can fail. */
  onPick: (into: string, name: string) => Promise<void>;
  close: ReactElement;
}) {
  const { bottom } = useSafeAreaInsets();
  const verb = verbs[how];
  const { place, source } = at;
  const path = trail.at(-1)?.path ?? place.root;
  const name = trail.at(-1)?.name ?? place.name;
  const { files: found, problem, again } = useFolder(place, source, path);
  const [naming, setNaming] = useState(false);
  const [looking, setLooking] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  const pick = async () => {
    setLooking(true);
    setTrouble(undefined);
    await onPick(path, name).catch((error: unknown) => setTrouble(asProblem(error).message));
    setLooking(false);
  };
  const back = () => {
    if (!looking) onBack();
  };
  useBack(true, back);
  const moving = useMemo(() => new Set(same ? files.map((file) => file.path) : []), [files, same]);
  // A folder can't go inside itself.
  const picksFile = Boolean(onFile);
  const folders = useMemo(
    // What is only looked at can be read-only.
    () => sorted((found ?? []).filter((file) => (file.folder ? !file.readOnly || how === "compare" : picksFile) && !moving.has(file.path)), "name"),
    [found, how, moving, picksFile],
  );
  const holds = found?.some((file) => moving.has(file.path)) ?? false;
  const there = (how === "move" || how === "merge") && holds;
  const ready = found !== undefined && !closed;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={name}
        line={how === "compare" ? `Compare with ${titleFor(files)}` : how === "merge" ? `Merge ${titleFor(files)} into this folder` : `${verb} ${titleFor(files)} here`}
        leading={<PlaceIcon place={place} />}
        onBack={back}
        actions={
          <>
            {ready && source.createFolder && how !== "compare" ? <IconButton label="New folder" icon={FolderPlus} onPress={() => setNaming(true)} /> : null}
            {close}
          </>
        }
      />
      {closed ?? (!found ? (
        problem ? <FolderProblem problem={problem} checks onAgain={() => void again()} /> : <FolderReading name={name} />
      ) : (
        <FlatList
          data={folders}
          keyExtractor={(folder) => folder.path}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1 }}
          ListHeaderComponent={
            <>
              {problem ? <Notice className="mx-3 my-2" tone="error" message={problem.message} action={{ label: "Try again", onPress: () => void again() }} /> : null}
              {found.cut ? <Notice className="mx-3 my-2" message="This folder holds more than fits here, so some folders may be missing." /> : null}
            </>
          }
          ListEmptyComponent={<EmptyState title={picksFile ? "Nothing to compare with in here" : "No folders in here"} />}
          renderItem={({ item }) => <ChatRow face={<FileKindMark kind={markOf(item)} />} name={item.name} onPress={() => !looking && (item.folder ? onOpen(item) : onFile?.(item))} />}
        />
      ))}
      <View style={{ paddingBottom: Math.max(bottom, 9) }} className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2">
        {trouble ? <Notice tone="error" message={trouble} /> : null}
        {onFile ? (
          <Button size="lg" variant="quiet" label="Back" onPress={back} />
        ) : (
          <ButtonPair>
            <Button size="lg" variant="quiet" label="Back" disabled={looking} onPress={back} />
            <Button
              size="lg"
              variant="primary"
              label={there ? (how === "merge" ? "It is in here" : "Already here") : how === "compare" ? "Compare with this" : `${verb} here`}
              disabled={!ready || there}
              busy={looking}
              onPress={() => void pick()}
            />
          </ButtonPair>
        )}
      </View>
      <NameSheet
        key={naming ? "open" : "closed"}
        open={naming}
        onClose={() => setNaming(false)}
        title="New folder"
        confirm="Create"
        name={freeName("untitled folder", new Set(found?.map((file) => file.name)), true)}
        folder
        onName={async (next) => {
          await source.createFolder?.(path, next);
          useFiles.getState().changed(place.id);
        }}
      />
    </View>
  );
}
