import {
  BottomSheet,
  Button,
  ChoiceGroup,
  EmptyState,
  Icon,
  IconButton,
  OptionRow,
  PageTitle,
  PropertyChip,
  SectionHeading,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { LayoutGrid, List, ListFilter, UsersRound } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { FlatList, ScrollView, View, type FlatList as FlatListInstance } from "react-native";
import { useChats } from "@/model/chat_store";
import { latest, useLibrary } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import type { PagesNavigation } from "@/shell/pages";
import { FileRow, FileTile } from "./FileRow";
import { FileSheets, type FileStep } from "./FileSheets";
import { filterOf, filters, titleOf, type LibraryFilter } from "./kinds";

/** The open Space's files: the ones that moved last as pictures, then all of them. */
export function LibraryScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { spaces, spaceId, openSpace } = useChats();
  const { files, layout, sort, setLayout, setSort } = useLibrary();
  const [kinds, setKinds] = useState<LibraryFilter[]>([]);
  const [choosing, setChoosing] = useState(false);
  const [viewing, setViewing] = useState(false);
  const [held, setHeld] = useState<{ id: string; step?: FileStep }>();
  const list = useRef<FlatListInstance>(null);
  const room = useTabBarRoom();

  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0 });
  }, [returns, spaceId]);

  const here = useMemo(
    () => files.filter((file) => file.spaceId === spaceId).sort((a, b) => latest(b).at - latest(a).at),
    [files, spaceId],
  );
  const shown = useMemo(() => {
    const kept = here.filter((file) => !kinds.length || kinds.includes(filterOf(file.name)));
    if (sort === "name") kept.sort((a, b) => titleOf(a.name).localeCompare(titleOf(b.name), undefined, { numeric: true }));
    if (sort === "size") kept.sort((a, b) => latest(b).size - latest(a).size);
    return kept;
  }, [here, kinds, sort]);

  const open = (file: LibraryFile) => navigation.navigate("File", { id: file.id });
  const hold = (file: LibraryFile) => setHeld({ id: file.id, step: "menu" });
  const heldFile = files.find((file) => file.id === held?.id);
  const grid = layout === "grid";
  // With only a few files, a shelf of the last ones would say everything twice.
  const shelf = !kinds.length && here.length > 5;
  return (
    <>
      <FlatList
        key={layout}
        ref={list}
        data={shown}
        numColumns={grid ? 2 : 1}
        keyExtractor={(file) => file.id}
        className="flex-1"
        contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
        columnWrapperClassName={grid ? "px-2.5" : undefined}
        ListHeaderComponent={
          <>
            <PageTitle
              title="Library"
              onPress={() => setChoosing(true)}
              actions={
                <>
                  <IconButton label={grid ? "Show as a list" : "Show as pictures"} icon={grid ? List : LayoutGrid} onPress={() => setLayout(grid ? "list" : "grid")} />
                  <IconButton label="Sort and filter" icon={ListFilter} active={kinds.length > 0 || sort !== "updated"} onPress={() => setViewing(true)} />
                </>
              }
            />
            {shelf ? (
              <>
                <SectionHeading title="Recent" />
                <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerClassName="px-2.5 pt-0.5">
                  {here.slice(0, 6).map((file) => (
                    <FileTile key={file.id} file={file} className="w-40" onPress={() => open(file)} onLongPress={() => hold(file)} />
                  ))}
                </ScrollView>
              </>
            ) : null}
            {shown.length ? <SectionHeading title={spaces.find((space) => space.id === spaceId)?.name ?? "Files"} count={shown.length} /> : null}
          </>
        }
        ListEmptyComponent={
          kinds.length ? (
            <EmptyState title="No files match" action={{ label: "Clear filters", onPress: () => setKinds([]) }} />
          ) : (
            <EmptyState title="Nothing in this library yet" action={{ label: "Add a file", onPress: onNew }} />
          )
        }
        renderItem={({ item }) =>
          grid ? (
            <FileTile file={item} className="w-1/2" onPress={() => open(item)} onLongPress={() => hold(item)} />
          ) : (
            <FileRow file={item} onPress={() => open(item)} onLongPress={() => hold(item)} />
          )
        }
      />
      <BottomSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        label="Space"
        footer={<Button size="lg" variant="secondary" label="Cancel" onPress={() => setChoosing(false)} className="mx-3 mt-2" />}
      >
        {spaces.map((space) => (
          <OptionRow
            key={space.id}
            label={space.name}
            mark={<Icon icon={UsersRound} color="cream-muted" />}
            detail={String(files.filter((file) => file.spaceId === space.id).length)}
            selected={space.id === spaceId}
            onPress={() => {
              setChoosing(false);
              openSpace(space.id);
            }}
          />
        ))}
      </BottomSheet>
      <BottomSheet
        open={viewing}
        onClose={() => setViewing(false)}
        label="Sort and filter"
        footer={
          <View className="flex-row gap-2 px-3 pt-3">
            <Button size="lg" variant="quiet" label="Clear filters" disabled={!kinds.length} className="flex-1" onPress={() => setKinds([])} />
            <Button size="lg" variant="primary" label="Done" className="flex-1" onPress={() => setViewing(false)} />
          </View>
        }
      >
        <SectionHeading title="Sort by" />
        <View className="px-4">
          <ChoiceGroup
            label="Sort by"
            value={sort}
            onChange={setSort}
            options={[
              { value: "updated", label: "Last changed" },
              { value: "name", label: "Name" },
              { value: "size", label: "Size" },
            ]}
          />
        </View>
        <SectionHeading title="Show only" />
        <View className="flex-row flex-wrap gap-1.5 px-4 pb-2">
          {filters.map(({ value, label }) => (
            <PropertyChip
              key={value}
              label="Kind"
              value={label}
              selected={kinds.includes(value)}
              onPress={() => setKinds(kinds.includes(value) ? kinds.filter((kind) => kind !== value) : [...kinds, value])}
            />
          ))}
        </View>
      </BottomSheet>
      {heldFile ? (
        <FileSheets
          file={heldFile}
          step={held?.step}
          onStep={(step) => setHeld({ id: heldFile.id, step })}
          onVersion={(version) => navigation.navigate("File", { id: heldFile.id, version: version.version })}
        />
      ) : null}
    </>
  );
}
