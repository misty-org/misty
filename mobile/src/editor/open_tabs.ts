// Which files each project has open in the Editor, and which one shows. The text of the files is in `documents`.
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";

export type EditorArea = "code" | "files" | "search" | "git" | "terminal" | "chat";

export type EditorTabs = {
  files: string[];
  /** The one that shows. */
  shown?: string;
  /** Where to go in it. `turn` counts, so the same line can be asked for again. */
  place?: { line: number; turn: number };
  area: EditorArea;
  /** The folders that are open in the tree. */
  folders: string[];
  /** The conversation in the Chat area. */
  chat?: string;
};

type State = { projects: Record<string, EditorTabs> };
const empty: EditorTabs = { files: [], area: "files", folders: [] };

const useTabs = create<State>()(persist((): State => ({ projects: {} }), { name: "editor_tabs", storage: keptOnPhone<State>() }));

export const useEditorTabs = (project: string) => useTabs((state) => state.projects[project]) ?? empty;
export const editorTabs = (project: string) => useTabs.getState().projects[project] ?? empty;

export const putEditorTabs = (project: string, next: Partial<EditorTabs>) =>
  useTabs.setState(({ projects }) => ({ projects: { ...projects, [project]: { ...(projects[project] ?? empty), ...next } } }));

/** Opens a file next to the ones that are open, and shows it. */
export function openInEditor(project: string, relative: string, line?: number) {
  const { files, place } = editorTabs(project);
  putEditorTabs(project, {
    files: files.includes(relative) ? files : [...files, relative],
    shown: relative,
    place: line === undefined ? undefined : { line, turn: (place?.turn ?? 0) + 1 },
    area: "code",
  });
}

/** Closes tabs. When the shown one goes, the one after it shows, or the one before. */
export function closeTabs(project: string, closed: readonly string[]) {
  const { files, shown, place } = editorTabs(project);
  const left = files.filter((file) => !closed.includes(file));
  if (left.length === files.length) return;
  const stays = shown !== undefined && left.includes(shown);
  const at = files.indexOf(shown ?? "");
  const next = stays ? shown : (files.slice(at + 1).find((file) => left.includes(file)) ?? left.at(-1));
  putEditorTabs(project, { files: left, shown: next, place: stays ? place : undefined, ...(left.length ? {} : { area: "files" }) });
}

/** A file or a folder got another name, and what is open of it goes along. */
export function tabsMoved(project: string, from: string, to: string) {
  const moved = (path: string) => (path === from || path.startsWith(`${from}/`) ? to + path.slice(from.length) : path);
  const { files, shown, folders } = editorTabs(project);
  putEditorTabs(project, { files: files.map(moved), shown: shown === undefined ? undefined : moved(shown), folders: folders.map(moved) });
}

export const forgetTabs = () => useTabs.setState({ projects: {} });
