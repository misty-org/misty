import type { MemoryTreeNode as WorkNode } from "@misty/work/memory/memory_file_types";
import { buildMemoryTree } from "@misty/work/memory/memory_tree";
import { extractFileIdFromNodeId, extractFolderPrefix } from "@misty/work/memory/memory_words";
import { ActionSheet, afterSheet, Badge, ConfirmSheet, EmptyState, GroupRow, IconButton, Notice, PageHeader, PhoneMemoryTree, RowGroup, SearchField, type MemoryTreeNode } from "@misty/ui-native";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Ellipsis, Lock, Plus, RefreshCw, Trash2 } from "lucide-react-native";
import { useCallback, useMemo, useState } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { currentUserId, useChats } from "@/model/chat_store";
import { useMemory } from "@/model/memory_store";
import type { Pages } from "@/shell/pages";
import { LeftSpacesSheet } from "./LeftSpacesSheet";
import { SearchHits } from "./SearchHits";
import { TrashSheet } from "./TrashSheet";

const kinds = { space: "space", owner_root: "branch", teammates_root: "branch", teammate: "folder", folder: "folder", file: "file" } as const;

function drawn(node: WorkNode): MemoryTreeNode {
  const { file } = node;
  return {
    id: node.id,
    name: node.name,
    kind: kinds[node.kind],
    visibility: file ? (node.is_public ? "public" : "private") : undefined,
    readOnly: node.read_only,
    provenance: !file ? undefined : file.origin === "you" ? "owner" : file.origin === "teammate" ? "teammate" : "outside",
    needsCheck: node.needs_check,
    provenanceLabel: node.needs_check ? (node.origin === "website" ? "From website" : "Needs check") : undefined,
    ownerName: file?.owner_display_name,
    detail: file ? `v${file.version}` : undefined,
    children: node.children.map(drawn),
  };
}

/** What my Bots and I remember in each Space, as files in folders, with what teammates share there. */
export function MemoryScreen({ navigation }: NativeStackScreenProps<Pages, "Memory">) {
  const { files, trashedFiles, activeSpaceId, problem, loaded, setActiveSpaceId, load, makeFolderAllPrivate } = useMemory();
  const spaces = useChats((state) => state.spaces);
  const { bottom } = useSafeAreaInsets();
  const me = currentUserId();
  const [zoomed, setZoomed] = useState<string | null>(null);
  const [words, setWords] = useState("");
  const [sheet, setSheet] = useState<"more" | "trash" | "left" | "private">();
  const [told, setTold] = useState<string>();
  const close = () => setSheet(undefined);

  useFocusEffect(
    useCallback(() => {
      void load();
    }, [load]),
  );

  const trees = useMemo(() => buildMemoryTree(spaces.map(({ id, name }) => ({ id, name })), files, me), [files, me, spaces]);
  const trash = useMemo(() => trashedFiles.filter((file) => file.owner_user_id === me), [me, trashedFiles]);
  const left = useMemo(() => files.filter((file) => file.owner_user_id === me && (file.departed_at !== null || file.space_id === null)), [files, me]);
  const tree = trees.find((root) => root.path === activeSpaceId) ?? trees[0];
  const root = useMemo(() => (tree ? drawn(tree) : undefined), [tree]);
  const folder = extractFolderPrefix(zoomed ?? "");
  const ownFolder = folder && folder.spaceId !== "departed" ? folder : null;
  const folderName = ownFolder?.prefix ? `“${ownFolder.prefix}”` : `your files in ${spaces.find((space) => space.id === ownFolder?.spaceId)?.name ?? "this Space"}`;

  const compose = () => navigation.navigate("MemoryEditor", { spaceId: tree && tree.path !== "departed" ? tree.path : spaces[0]?.id, prefix: ownFolder?.prefix });
  const openFile = (id: string) => navigation.navigate("MemoryEditor", { id });

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Memory"
        onBack={navigation.goBack}
        actions={
          <View className="flex-row items-center gap-1">
            <IconButton label="New memory file" icon={Plus} disabled={!spaces.length} onPress={compose} />
            <IconButton label="More" icon={Ellipsis} onPress={() => setSheet("more")} />
          </View>
        }
      />
      <View className="px-3 py-2"><SearchField label="Search memory" value={words} onChangeText={setWords} /></View>
      {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load() }} className="mx-3 mb-2" /> : null}
      {told ? <Notice message={told} action={{ label: "Dismiss", onPress: () => setTold(undefined) }} className="mx-3 mb-2" /> : null}
      {words.trim() ? (
        <SearchHits words={words.trim()} onOpen={openFile} />
      ) : (
        <View className="flex-1" style={{ paddingBottom: bottom }}>
          {left.length ? (
            <View className="pb-2">
              <RowGroup>
                <GroupRow label="Move files from left Spaces" line="Within 30 days, or they are deleted" end={<Badge label={String(left.length)} tone="amber" />} onPress={() => setSheet("left")} />
              </RowGroup>
            </View>
          ) : null}
          {root && tree ? (
            <PhoneMemoryTree
              searchable={false}
              root={root}
              spaces={trees.map((space) => ({ id: space.path, name: space.name }))}
              activeSpaceId={tree.path}
              onSpaceChange={(next) => {
                setActiveSpaceId(next);
                setZoomed(null);
              }}
              zoomedNodeId={zoomed}
              onZoomChange={setZoomed}
              onSelect={(node) => {
                const id = extractFileIdFromNodeId(node.id);
                if (id) openFile(id);
              }}
              emptyTitle={loaded ? "No memory files in this folder" : "Loading memory"}
            />
          ) : (
            <EmptyState title="No Spaces yet" line="Memory is kept in Spaces. Join or create one first." />
          )}
        </View>
      )}

      <ActionSheet
        open={sheet === "more"}
        onClose={close}
        label="Memory"
        rows={[
          ...(ownFolder ? [{ label: "Make all private", detail: ownFolder.prefix ? "This folder" : "All your files here", icon: Lock, onPress: () => afterSheet(() => setSheet("private")) }] : []),
          { label: "Trash", detail: trash.length ? String(trash.length) : undefined, icon: Trash2, onPress: () => afterSheet(() => setSheet("trash")) },
          { label: "Refresh memory", icon: RefreshCw, onPress: () => void load() },
        ]}
      />
      <ConfirmSheet
        open={sheet === "private"}
        onClose={close}
        title="Make all private?"
        body={`Teammates and their agents can no longer read ${folderName}.`}
        confirm="Make private"
        onConfirm={async () => {
          if (!ownFolder) return;
          const count = await makeFolderAllPrivate(ownFolder.spaceId, ownFolder.prefix);
          setTold(count ? `Switched ${count} ${count === 1 ? "file" : "files"} to private.` : "All files in this folder are already private.");
        }}
      />
      <TrashSheet open={sheet === "trash"} files={trash} onClose={close} />
      <LeftSpacesSheet open={sheet === "left"} files={left} onClose={close} />
    </View>
  );
}
