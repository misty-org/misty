import { ActionSheet, afterSheet, Button, ConfirmSheet, EmptyState, IconButton, PageHeader, TagDot } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { CircleCheck, CircleMinus, Ellipsis, ListX, PencilLine, Trash2 } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { AlbumNameSheet } from "./AlbumSheet";
import { countText } from "./file_words";
import { allTags, deleteAlbum, forgetRecent, keyFor, label, recentShown, star, takeFromAlbum, useKept, type KeptItem } from "./kept_items";
import { PlacedFiles } from "./PlacedFiles";

const empties = {
  recent: { title: "Nothing opened yet", line: "Files you open show up here." },
  starred: { title: "Nothing starred yet", line: "Hold a file or folder and choose Add star." },
  tag: { title: "Nothing has this tag any more", line: undefined },
  album: { title: "This album is empty", line: "Hold a picture or video in Files and choose Add to album." },
};

/** The files that were opened last, the starred ones, or those of one tag or album. */
export function KeptScreen() {
  const { what, key = "" } = useRoute<RouteProp<Pages, "FilesKept">>().params;
  const navigation = useNavigation<PagesNavigation>();
  const { recent, starred, tagged, albums } = useKept();
  const album = what === "album" ? albums.find(({ id }) => id === key) : undefined;
  const tag = what === "tag" ? allTags({ tagged }).find(({ name }) => name === key) : undefined;
  const items = useMemo((): readonly KeptItem[] => {
    if (what === "recent") return recent.slice(0, recentShown);
    if (what === "starred") return starred;
    if (what === "tag") return tagged.filter(({ tags }) => tags.some(({ name }) => name === key));
    return album?.items ?? [];
  }, [album, key, recent, starred, tagged, what]);
  const [picked, setPicked] = useState<ReadonlySet<string>>();
  const [sheet, setSheet] = useState<"more" | "name" | "delete" | "clear">();
  const close = () => setSheet(undefined);
  const selecting = picked !== undefined;
  useBack(selecting, () => setPicked(undefined));
  const title = what === "recent" ? "Recent" : what === "starred" ? "Starred" : what === "tag" ? key : (album?.name ?? "Album");
  if (what === "album" && !album)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title={title} onBack={navigation.goBack} />
        <EmptyState title="This album was deleted" />
      </View>
    );
  const off = (gone: KeptItem[]) => {
    if (what === "recent") gone.forEach(forgetRecent);
    else if (what === "album") takeFromAlbum(key, gone);
    else
      for (const placeId of new Set(gone.map((item) => item.placeId))) {
        const files = gone.filter((item) => item.placeId === placeId).map(({ file }) => file);
        if (what === "starred") star(placeId, files, false);
        else if (tag) label(placeId, files, tag, false);
      }
    setPicked(undefined);
  };
  const count = picked ? items.filter((item) => picked.has(keyFor(item))).length : 0;
  return (
    <View className="flex-1 bg-charcoal-bg">
      {selecting ? (
        <PageHeader
          title={count ? `${count} selected` : "Select files"}
          line={title}
          actions={
            <>
              <Button label={count === items.length ? "Select none" : "Select all"} variant="quiet" onPress={() => setPicked(new Set(count === items.length ? [] : items.map(keyFor)))} />
              <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={() => setPicked(undefined)} />
            </>
          }
        />
      ) : (
        <PageHeader
          title={title}
          line={items.length ? countText(items.length) : undefined}
          leading={tag ? <TagDot color={tag.color} /> : undefined}
          onBack={navigation.goBack}
          actions={items.length || album ? <IconButton label="More" icon={Ellipsis} onPress={() => setSheet("more")} /> : undefined}
        />
      )}
      <PlacedFiles
        items={items}
        grid={what === "album"}
        empty={<EmptyState {...empties[what]} />}
        picked={picked}
        onPicked={setPicked}
        away={{ label: what === "starred" ? "Remove star" : what === "tag" ? "Remove tag" : what === "album" ? "Remove from album" : "Remove from list", icon: CircleMinus, act: off }}
      />
      <ActionSheet
        open={sheet === "more"}
        onClose={close}
        label={title}
        rows={[
          ...(items.length ? [{ label: "Select several", icon: CircleCheck, onPress: () => setPicked(new Set<string>()) }] : []),
          ...(what === "recent" && items.length ? [{ label: "Clear the list", icon: ListX, onPress: () => afterSheet(() => setSheet("clear")) }] : []),
          ...(album
            ? [
                { label: "Rename album", icon: PencilLine, onPress: () => afterSheet(() => setSheet("name")) },
                { label: "Delete album", icon: Trash2, danger: true, onPress: () => afterSheet(() => setSheet("delete")) },
              ]
            : []),
        ]}
      />
      {album ? <AlbumNameSheet key={album.name} open={sheet === "name"} onClose={close} album={album} /> : null}
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title={`Delete “${title}”?`}
        body="Only the album goes. Its pictures and videos stay where they are."
        confirm="Delete"
        danger
        onConfirm={() =>
          afterSheet(() => {
            navigation.goBack();
            deleteAlbum(key);
          })
        }
      />
      <ConfirmSheet open={sheet === "clear"} onClose={close} title="Clear the list of recent files?" body="The files stay where they are." confirm="Clear" onConfirm={() => forgetRecent()} />
    </View>
  );
}
