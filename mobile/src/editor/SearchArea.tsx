import { folderOf, nameOf } from "@misty/work/files/workspace_files";
import { documentPath } from "@misty/work/project/open_documents";
import type { ProjectSearchHit, ProjectSearchOptions } from "@misty/work/project/project_access";
import { MOST_SEARCH_HITS, replacementsIn, wholeTextEdit } from "@misty/work/project/project_replace";
import { applyTextEdits } from "@misty/work/project/lsp_text_edits";
import { normalizedText } from "@misty/work/project/file_text";
import type { CodeFileEdit } from "@misty/work/project/lsp_replies";
import { ActionSheet, Button, ConfirmSheet, EmptyState, ExplorerRow, IconButton, keyboardDismissMode, KeyboardPage, Notice, PropertyChip, SearchField, Spinner, Text, TextField } from "@misty/ui-native";
import { FileText, Replace, SlidersHorizontal, X } from "lucide-react-native";
import { useState } from "react";
import { FlatList, View } from "react-native";
import { create } from "zustand";
import { projectChanged } from "@/git/project_reads";
import { kindOf } from "@/library/kinds";
import { reasonOf } from "@/model/reason";
import { documents } from "./documents";
import { openInEditor } from "./open_tabs";
import { projectAt } from "./projects";

type Search = {
  query: string;
  replacement: string;
  options: ProjectSearchOptions;
  replacing: boolean;
  filtering: boolean;
  /** What the list was found with. Only that can be replaced. */
  asked?: { query: string; options: ProjectSearchOptions };
  hits?: ProjectSearchHit[];
  searching: boolean;
  problem?: string;
  said?: { text: string; undo?: CodeFileEdit[] };
};
const nothing: Search = { query: "", replacement: "", options: {}, replacing: false, filtering: false, searching: false };

/** The search of each project. It is still there after a file was opened from it. */
const useSearches = create<Record<string, Search>>(() => ({}));
const put = (project: string, next: Partial<Search>) => useSearches.setState((state) => ({ [project]: { ...(state[project] ?? nothing), ...next } }));
export const forgetSearches = () => useSearches.setState({}, true);

let turn = 0;
async function search(project: string) {
  const { query, options } = useSearches.getState()[project] ?? nothing;
  const mine = ++turn;
  if (!query.trim()) return put(project, { hits: undefined, asked: undefined, problem: undefined, searching: false });
  put(project, { searching: true, problem: undefined });
  try {
    const hits = await projectAt(project).searchText(query, options);
    if (mine === turn) put(project, { hits, asked: { query, options }, searching: false });
  } catch (error) {
    if (mine === turn) put(project, { hits: undefined, asked: undefined, problem: reasonOf(error), searching: false });
  }
}

/** Replaces what was found in some files: in all of them, or in none. */
async function replaceIn(project: string, hits: readonly ProjectSearchHit[], replacement: string, { query, options }: NonNullable<Search["asked"]>) {
  const files: CodeFileEdit[] = [];
  const undo: CodeFileEdit[] = [];
  let count = 0;
  for (const relative of new Set(hits.map((hit) => hit.path))) {
    const found = hits.filter((hit) => hit.path === relative);
    const path = documentPath(project, relative);
    if (documents.get(path)) await documents.refresh(path);
    const text = documents.get(path)?.disk ?? (await projectAt(project).readFile(relative)).text;
    if (typeof text !== "string") throw new Error(`${relative} couldn't be read, so nothing was changed.`);
    const seen = normalizedText(text);
    const edits = replacementsIn(seen, found, query, replacement, options);
    count += edits.length;
    files.push({ relative, seen, edits });
    undo.push(wholeTextEdit(relative, applyTextEdits(seen, edits), seen));
  }
  const { unsaved } = await documents.applyEdits(project, files, "");
  const where = files.length === 1 ? nameOf(files[0]?.relative ?? "") : `${files.length} files`;
  put(project, { said: { text: `Replaced ${count} ${count === 1 ? "match" : "matches"} in ${where}.${unsaved ? " Save the open ones to keep it." : ""}`, undo } });
  projectChanged(project);
  await search(project);
}

const toggles: [keyof Pick<ProjectSearchOptions, "caseSensitive" | "wholeWord" | "regex">, string][] = [
  ["caseSensitive", "Match case"],
  ["wholeWord", "Whole word"],
  ["regex", "Regular expression"],
];

/** Finds text in all of a project's files, and replaces it. */
export function SearchArea({ project }: { project: string }) {
  const { query, replacement, options, replacing, filtering, asked, hits, searching, problem, said } = useSearches((state) => state[project]) ?? nothing;
  const [picked, setPicked] = useState<ProjectSearchHit>();
  const [held, setHeld] = useState<ProjectSearchHit>();
  if (picked && picked !== held) setHeld(picked);
  const [confirming, setConfirming] = useState<{ file?: string }>();
  const [undoing, setUndoing] = useState(false);
  const { file } = confirming ?? {};
  const chosen = (hits ?? []).filter((hit) => file === undefined || hit.path === file);
  const count = new Set(chosen.map((hit) => hit.path)).size;
  const files = new Set(hits?.map((hit) => hit.path)).size;
  // Other words in the box than the list was found with can't be replaced yet.
  const current = asked && asked.query === query && JSON.stringify(asked.options) === JSON.stringify(options);
  const more = (hits?.length ?? 0) >= MOST_SEARCH_HITS;
  const setOptions = (next: ProjectSearchOptions) => {
    put(project, { options: { ...options, ...next } });
    if (asked) void search(project);
  };
  const takeBack = async () => {
    if (!said?.undo) return;
    setUndoing(true);
    try {
      const { unsaved } = await documents.applyEdits(project, said.undo, "");
      put(project, { said: { text: unsaved ? "Undone. Save the open files to keep it." : "Undone." } });
      projectChanged(project);
      await search(project);
    } catch (error) {
      put(project, { problem: reasonOf(error) });
    } finally {
      setUndoing(false);
    }
  };
  return (
    <KeyboardPage>
      <View className="gap-2 px-3 pt-2 pb-2">
        <View className="flex-row items-center gap-1">
          <SearchField label="Search in files" value={query} className="flex-1" onChangeText={(next) => put(project, { query: next })} onSubmitEditing={() => void search(project)} />
          <IconButton label="Replace" icon={Replace} active={replacing} onPress={() => put(project, { replacing: !replacing })} />
          <IconButton label="Choose files" icon={SlidersHorizontal} active={filtering || Boolean(options.include || options.exclude)} onPress={() => put(project, { filtering: !filtering })} />
        </View>
        {replacing ? (
          <View className="flex-row items-center gap-2">
            <TextField label="Replace with" value={replacement} autoCapitalize="none" autoCorrect={false} spellCheck={false} className="min-w-0 flex-1" onChangeText={(next) => put(project, { replacement: next })} />
            <Button label="Replace all" disabled={!current || !hits?.length || searching} onPress={() => setConfirming({})} />
          </View>
        ) : null}
        {filtering ? (
          <>
            <TextField label="Files to search, such as src/**, *.ts" value={options.include ?? ""} autoCapitalize="none" autoCorrect={false} onChangeText={(include) => put(project, { options: { ...options, include } })} onSubmitEditing={() => void search(project)} />
            <TextField label="Files to leave out" value={options.exclude ?? ""} autoCapitalize="none" autoCorrect={false} onChangeText={(exclude) => put(project, { options: { ...options, exclude } })} onSubmitEditing={() => void search(project)} />
          </>
        ) : null}
        <View className="flex-row flex-wrap gap-1.5">
          {toggles.map(([name, label]) => <PropertyChip key={name} label={label} value={label} selected={Boolean(options[name])} onPress={() => setOptions({ [name]: !options[name] })} />)}
        </View>
        {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void search(project) }} /> : null}
        {said ? <Notice message={said.text} action={said.undo ? { label: undoing ? "Undoing…" : "Undo", onPress: () => void takeBack() } : { label: "OK", onPress: () => put(project, { said: undefined }) }} /> : null}
        {hits?.length ? (
          <Text size="meta" tone="muted" className="px-1" accessibilityLiveRegion="polite">
            {more ? `The first ${hits.length} lines in ${files} files. Search for more words to narrow it.` : `${hits.length} ${hits.length === 1 ? "line" : "lines"} in ${files} ${files === 1 ? "file" : "files"}`}
          </Text>
        ) : null}
      </View>
      {searching && !hits ? (
        <View className="flex-1 items-center justify-center"><Spinner label="Searching" size="leading" /></View>
      ) : (
        <FlatList
          data={hits ?? []}
          keyExtractor={(hit) => `${hit.path}:${hit.line}`}
          className="flex-1"
          contentContainerClassName="grow pb-6"
          keyboardDismissMode={keyboardDismissMode}
          keyboardShouldPersistTaps="handled"
          ListEmptyComponent={problem ? undefined : <EmptyState title={asked ? "Nothing found" : "Search this project"} line={asked ? undefined : "Type some words, then press Search on the keyboard."} />}
          renderItem={({ item: hit, index }) => (
            <ExplorerRow name={nameOf(hit.path)} kind={kindOf(hit.path)} folder={folderOf(hit.path)} same={hits?.[index - 1]?.path === hit.path} found={hit} onPress={() => openInEditor(project, hit.path, hit.line)} onLongPress={() => setPicked(hit)} />
          )}
        />
      )}
      <ActionSheet
        open={Boolean(picked)}
        onClose={() => setPicked(undefined)}
        label={held ? `${nameOf(held.path)}, line ${held.line}` : "Line"}
        rows={
          held
            ? [
                { label: "Open", icon: FileText, onPress: () => openInEditor(project, held.path, held.line) },
                ...(replacing && current ? [{ label: "Replace in this file", icon: Replace, onPress: () => setConfirming({ file: held.path }) }] : []),
                { label: "Leave this line out", icon: X, onPress: () => put(project, { hits: hits?.filter((hit) => hit !== held) }) },
                { label: "Leave this file out", icon: X, onPress: () => put(project, { hits: hits?.filter((hit) => hit.path !== held.path) }) },
              ]
            : []
        }
      />
      <ConfirmSheet
        open={Boolean(confirming)}
        onClose={() => setConfirming(undefined)}
        title={file ? `Replace in ${nameOf(file)}?` : `Replace in ${count} ${count === 1 ? "file" : "files"}?`}
        body={`${replacement ? `“${replacement}” takes the place of what was found` : "What was found is removed"} on ${chosen.length} ${chosen.length === 1 ? "line" : "lines"}.${more ? " There are more in the project than the list shows, and those stay." : ""}`}
        confirm="Replace"
        onConfirm={() => asked && replaceIn(project, chosen, replacement, asked)}
      />
    </KeyboardPage>
  );
}
