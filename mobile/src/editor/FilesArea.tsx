import { compareDirEntries } from "@misty/work/files/file_name_sort";
import { folderOf, inFolder, nameOf, type WorkspaceEntry, type WorkspaceFileChange } from "@misty/work/files/workspace_files";
import { isUnsaved } from "@misty/work/project/open_documents";
import type { ProjectDirEntry } from "@misty/work/project/project_access";
import { getPreparedQuickOpenFiles, rankQuickOpenFiles } from "@misty/work/search/quick_open_path_search";
import { ActionSheet, afterSheet, EmptyState, ExplorerRow, keyboardDismissMode, KeyboardPage, Notice, PaneLoading, SearchField, Text } from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import { ChevronsDownUp, Copy, CopyPlus, FilePlus2, FolderPlus, History, Pencil, Trash2 } from "lucide-react-native";
import { useDeferredValue, useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useNavigation } from "@react-navigation/native";
import { FolderSheets, type FolderStep } from "@/files/FolderSheets";
import { projectChanged, useProjectRead, useProjectReads } from "@/git/project_reads";
import { kindOf } from "@/library/kinds";
import { useDoing } from "@/model/asked";
import type { PagesNavigation } from "@/shell/pages";
import { documents, useDocuments } from "./documents";
import { closeTabs, openInEditor, putEditorTabs, tabsMoved, useEditorTabs } from "./open_tabs";
import { projectAt } from "./projects";

type Row = { path: string; name: string; isDir: boolean; depth: number; ignored?: boolean; revision?: string; problem?: string };

const entryOf = (row: Row): WorkspaceEntry => ({ name: row.name, isDir: row.isDir, ignored: row.ignored, revision: row.revision });

/** A project's folders and files as a tree, and a search that goes to a file by a part of its name. */
export function FilesArea({ project, onNew, making }: { project: string; /** Opens what the page's header has for new files. */ onNew: (open: boolean) => void; making: boolean }) {
  const navigation = useNavigation<PagesNavigation>();
  const { shown, folders } = useEditorTabs(project);
  const [query, setQuery] = useState("");
  const words = useDeferredValue(query.trim());
  const [refreshing, setRefreshing] = useState(false);
  const [step, setStep] = useState<{ folder: string; what: FolderStep }>();
  const [heldFolder, setHeldFolder] = useState("");
  if (step && step.folder !== heldFolder) setHeldFolder(step.folder);
  const [picked, setPicked] = useState<Row>();
  const [held, setHeld] = useState<Row>();
  if (picked && picked !== held) setHeld(picked);
  const [trashed, setTrashed] = useState<{ path: string; receipt: string }>();
  const { doing, problem, setProblem, run } = useDoing();
  const tree = useProjectReads(project, "folder", ["", ...folders], (access, folder) => access.listDir(folder));
  const index = useProjectRead(project, words ? "index" : undefined, async (access) => (await access.indexFiles()).filter((entry) => !entry.isDir).map((entry) => entry.rel));
  const open = useDocuments((state) => state.documents);
  const root = tree.of("");

  const rows = useMemo(() => {
    const add = (folder: string, depth: number): Row[] => {
      const { answer, problem: unread } = tree.of(folder);
      if (!answer) return unread && folder ? [{ path: `${folder}/`, name: unread, isDir: false, depth, problem: unread }] : [];
      return sorted(answer).flatMap((entry): Row[] => {
        const path = inFolder(folder, entry.name);
        const row = { path, name: entry.name, isDir: entry.isDir, depth, ignored: entry.ignored, revision: entry.mutationRevision };
        return entry.isDir && folders.includes(path) ? [row, ...add(path, depth + 1)] : [row];
      });
    };
    return add("", 0);
  }, [folders, tree]);
  const found = useMemo(() => (words && index.answer ? rankQuickOpenFiles(words, getPreparedQuickOpenFiles(index.answer)) : []), [index.answer, words]);

  const toggle = (path: string) => putEditorTabs(project, { folders: folders.includes(path) ? folders.filter((folder) => folder !== path && !folder.startsWith(`${path}/`)) : [...folders, path] });
  const change = async (what: WorkspaceFileChange) => {
    const access = projectAt(project);
    if (what.action === "createFile" || what.action === "createFolder") {
      await access.changeItems({ action: what.action, relative: what.path });
      const parent = folderOf(what.path);
      const missing = [parent, ...(what.action === "createFolder" ? [what.path] : [])].filter((folder) => folder && !folders.includes(folder));
      if (missing.length) putEditorTabs(project, { folders: [...folders, ...missing] });
    } else if (what.action === "rename") {
      await access.changeItems({ action: "rename", relative: what.path, name: what.name, expected: what.expected });
      const to = inFolder(folderOf(what.path), what.name);
      documents.moved(project, what.path, to);
      tabsMoved(project, what.path, to);
    } else if (what.action === "trash" || what.action === "duplicate") {
      const under = [...open.values()].filter((file) => file.folder === project && (file.relative === what.path || file.relative.startsWith(`${what.path}/`)));
      if (what.action === "trash" && under.some(isUnsaved)) throw new Error("Save or discard your open edits in it first.");
      const receipt = await access.changeItems({ action: what.action, relative: what.path, expected: what.expected });
      if (what.action === "trash") {
        for (const file of under) documents.close(file.path);
        closeTabs(project, under.map((file) => file.relative));
        setTrashed(typeof receipt === "string" ? { path: what.path, receipt } : undefined);
      }
    }
    projectChanged(project);
  };
  const putBack = () =>
    trashed &&
    void run("restore", async () => {
      await projectAt(project).changeItems({ action: "restoreTrash", relative: trashed.path, receipt: trashed.receipt });
      setTrashed(undefined);
      projectChanged(project);
    });
  const inside = held?.isDir ? held.path : folderOf(held?.path ?? "");

  return (
    <KeyboardPage>
      <View className="gap-2 px-3 pt-2 pb-1">
        <SearchField
          label="Go to file"
          value={query}
          onChangeText={setQuery}
          onSubmitEditing={() => {
            if (!found[0]) return;
            openInEditor(project, found[0].path);
            setQuery("");
          }}
        />
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} /> : null}
        {trashed ? <Notice message={`${nameOf(trashed.path)} is in the Trash.`} action={{ label: doing === "restore" ? "Putting back…" : "Undo", onPress: putBack }} /> : null}
      </View>
      {words ? (
        index.answer ? (
          <FlatList
            data={found}
            keyExtractor={(file) => file.path}
            className="flex-1"
            contentContainerClassName="grow pb-6"
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
            ListEmptyComponent={<EmptyState title="No file has this name" />}
            renderItem={({ item: { path } }) => (
              <ExplorerRow
                name={nameOf(path)}
                kind={kindOf(path)}
                folder={folderOf(path)}
                onPress={() => {
                  openInEditor(project, path);
                  setQuery("");
                }}
              />
            )}
          />
        ) : (
          <PaneLoading label="Reading the file names" problem={index.problem} onRetry={() => void index.reload()} />
        )
      ) : root.answer ? (
        <FlatList
          data={rows}
          keyExtractor={(row) => row.path}
          className="flex-1"
          contentContainerClassName="grow pb-6"
          refreshing={refreshing}
          onRefresh={() => {
            setRefreshing(true);
            void tree.reload().finally(() => setRefreshing(false));
          }}
          ListEmptyComponent={<EmptyState title="This folder is empty" action={{ label: "New file", onPress: () => setStep({ folder: "", what: { do: "createFile" } }) }} />}
          renderItem={({ item: row }) =>
            row.problem ? (
              <Text size="meta" tone="danger" style={{ paddingLeft: 50 + row.depth * 14 }} className="py-2 pr-4">{row.problem}</Text>
            ) : (
              <ExplorerRow
                name={row.name}
                kind={row.isDir ? undefined : kindOf(row.name)}
                ignored={row.ignored}
                depth={row.depth}
                expanded={row.isDir ? folders.includes(row.path) : undefined}
                selected={row.path === shown}
                onPress={() => (row.isDir ? toggle(row.path) : openInEditor(project, row.path))}
                onLongPress={() => setPicked(row)}
              />
            )
          }
        />
      ) : (
        <PaneLoading label="Reading the project" problem={root.problem} onRetry={() => void tree.reload()} />
      )}
      <ActionSheet
        open={making}
        onClose={() => onNew(false)}
        label="New"
        rows={[
          { label: "New file", icon: FilePlus2, onPress: () => setStep({ folder: "", what: { do: "createFile" } }) },
          { label: "New folder", icon: FolderPlus, onPress: () => setStep({ folder: "", what: { do: "createFolder" } }) },
          ...(folders.length ? [{ label: "Close all folders", icon: ChevronsDownUp, onPress: () => putEditorTabs(project, { folders: [] }) }] : []),
        ]}
      />
      <ActionSheet
        open={Boolean(picked)}
        onClose={() => setPicked(undefined)}
        label={held?.path ?? "File"}
        rows={
          held
            ? [
                ...(held.isDir
                  ? [
                      { label: "New file in it", icon: FilePlus2, onPress: () => setStep({ folder: inside, what: { do: "createFile" } }) },
                      { label: "New folder in it", icon: FolderPlus, onPress: () => setStep({ folder: inside, what: { do: "createFolder" } }) },
                    ]
                  : [{ label: "History", icon: History, onPress: () => navigation.navigate("FileHistory", { project, relative: held.path }) }]),
                { label: "Copy path", icon: Copy, onPress: () => void Clipboard.setStringAsync(held.path) },
                ...(held.revision
                  ? [
                      { label: "Rename", icon: Pencil, onPress: () => setStep({ folder: folderOf(held.path), what: { do: "rename", entry: entryOf(held) } }) },
                      { label: "Duplicate", icon: CopyPlus, onPress: () => setStep({ folder: folderOf(held.path), what: { do: "duplicate", entry: entryOf(held) } }) },
                      { label: "Move to Trash", icon: Trash2, danger: true, onPress: () => setStep({ folder: folderOf(held.path), what: { do: "trash", entry: entryOf(held) } }) },
                    ]
                  : []),
              ]
            : []
        }
      />
      <FolderSheets folder={heldFolder} step={step?.what} onStep={(what) => setStep(what && { folder: heldFolder, what })} onChange={change} onMade={(path) => afterSheet(() => openInEditor(project, path))} />
    </KeyboardPage>
  );
}

const sorted = (entries: readonly ProjectDirEntry[]) =>
  [...entries].sort((a, b) => compareDirEntries({ name: a.name, isDirectory: a.isDir }, { name: b.name, isDirectory: b.isDir }));
