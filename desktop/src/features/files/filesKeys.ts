// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import type { KeyboardEvent } from "react";
import { shortcutBindingMatches } from "@features/settings/shortcuts";
import { filesCommands } from "@shared/shortcuts/filesCommands";
import { isMac } from "./keyLabels";

export interface FilesKeyCommands {
  order(): { ids: string[]; perRow: number };
  selected: readonly string[];
  move(delta: number, extend: boolean): void;
  selectAll(): void;
  typeSelect(text: string): void;
  open(): void;
  up(): void;
  back(): void;
  forward(): void;
  quickLook(): void;
  info(): void;
  rename?(): void;
  duplicate?(): void;
  copy?(): void;
  cut?(): void;
  paste?(): void;
  copyPath(): void;
  reveal(): void;
  trash?(): void;
  deleteNow?(): void;
  newFolder?(): void;
  undo?(): void;
  redo?(): void;
  search(): void;
  toggleHidden?(): void;
  view(which: "grid" | "list" | "columns"): void;
  goTo?(place: "home" | "desktop" | "documents" | "downloads" | "applications"): void;
  goToFolder?(): void;
  tagKey?(index: number): void;
  clear(): void;
  twoPanes?(): void;
  nextPane?(): void;
  copyToOther?(): void;
  moveToOther?(): void;
}

type Run = (() => void) | undefined;

const goTo =
  (place: Parameters<NonNullable<FilesKeyCommands["goTo"]>>[0]) =>
  ({ goTo }: FilesKeyCommands): Run =>
    goTo && (() => goTo(place));
const picked =
  (run: (commands: FilesKeyCommands) => Run) =>
  (commands: FilesKeyCommands): Run =>
    commands.selected.length ? run(commands) : undefined;

const runs: Record<string, (commands: FilesKeyCommands) => Run> = {
  "files.open": picked(({ open }) => open),
  "files.up": ({ up }) => up,
  "files.back": ({ back }) => back,
  "files.forward": ({ forward }) => forward,
  "files.go_to_folder": ({ goToFolder }) => goToFolder,
  "files.go_home": goTo("home"),
  "files.go_desktop": goTo("desktop"),
  "files.go_documents": goTo("documents"),
  "files.go_downloads": goTo("downloads"),
  "files.go_applications": goTo("applications"),
  "files.quick_look": picked(({ quickLook }) => quickLook),
  "files.info": ({ info }) => info,
  "files.search": ({ search }) => search,
  "files.select_all": ({ selectAll }) => selectAll,
  "files.copy": ({ copy }) => copy,
  "files.cut": ({ cut }) => cut,
  "files.paste": ({ paste }) => paste,
  "files.copy_path": picked(({ copyPath }) => copyPath),
  "files.duplicate": ({ duplicate }) => duplicate,
  "files.rename": ({ rename }) => rename,
  "files.new_folder": ({ newFolder }) => newFolder,
  "files.trash": ({ trash }) => trash,
  "files.delete_now": ({ deleteNow }) => deleteNow,
  "files.undo": ({ undo }) => undo,
  "files.redo": ({ redo }) => redo,
  "files.reveal": picked(({ reveal }) => reveal),
  "files.toggle_hidden": ({ toggleHidden }) => toggleHidden,
  "files.view_grid":
    ({ view }) =>
    () =>
      view("grid"),
  "files.view_list":
    ({ view }) =>
    () =>
      view("list"),
  "files.view_columns":
    ({ view }) =>
    () =>
      view("columns"),
  "files.two_panes": ({ twoPanes }) => twoPanes,
  "files.copy_to_other": ({ copyToOther }) => copyToOther,
  "files.move_to_other": ({ moveToOther }) => moveToOther,
};
for (let index = 0; index < 7; index += 1)
  runs[`files.tag_${index + 1}`] = ({ tagKey }) => tagKey && (() => tagKey(index));

/** What a command does here and now, or nothing when it has nothing to work on. */
export const filesRun = (id: string, commands: FilesKeyCommands): Run => runs[id]?.(commands);

type KeyPress = Pick<
  globalThis.KeyboardEvent,
  "key" | "code" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey"
>;

/** The command a key press is bound to, with the person's own changes from Settings. */
export const filesCommandFor = (event: KeyPress) =>
  filesCommands.find(({ id }) => shortcutBindingMatches(id, event as globalThis.KeyboardEvent))?.id;

/** Where keys belong to what is typed in, or to an open menu. */
export const keepsItsKeys = (target: Element) =>
  Boolean(target.closest("input, textarea, select, [contenteditable='true'], [role='menu']"));

const typed = { text: "", at: 0 };
const TYPE_SELECT_MS = 1000;

export function handleFilesKey(
  event: KeyboardEvent<HTMLElement>,
  commands: FilesKeyCommands,
  columns: boolean,
) {
  if (event.defaultPrevented) return;
  const target = event.target as HTMLElement;
  if (keepsItsKeys(target)) return;
  const key = event.key;
  // A held key repeats. Only moving through the items does it each time, as each step shows;
  // anything else would act again on whatever is picked by then.
  const run = (command: Run, whileHeld = false) => {
    if (!command) return;
    event.preventDefault();
    if (whileHeld || !event.repeat) command();
  };

  const command = filesCommandFor(event);
  if (command) return run(filesRun(command, commands));
  if (event.metaKey || event.ctrlKey || event.altKey) return;

  if (key === "Escape") return run(commands.clear);
  if (key === "Tab") {
    const onItems = target === event.currentTarget || target.getAttribute("role") === "listbox";
    return run(onItems && !event.shiftKey ? commands.nextPane : undefined);
  }

  if (event.repeat && key.length === 1) return event.preventDefault();
  const typing = event.timeStamp - typed.at < TYPE_SELECT_MS && typed.text !== "";
  if (key.length === 1 && (key !== " " || typing)) {
    typed.text = (typing ? typed.text : "") + key.toLocaleLowerCase();
    typed.at = event.timeStamp;
    return run(() => commands.typeSelect(typed.text));
  }
  if (key === " ") return run(commands.selected.length === 1 ? commands.quickLook : undefined);
  if (key === "Enter") {
    if (!commands.selected.length) return;
    return run(isMac && commands.selected.length === 1 ? commands.rename : commands.open);
  }
  if (columns) return;

  const { ids, perRow } = commands.order();
  if (!ids.length) return;
  const delta =
    key === "ArrowDown"
      ? perRow
      : key === "ArrowUp"
        ? -perRow
        : key === "ArrowRight" && perRow > 1
          ? 1
          : key === "ArrowLeft" && perRow > 1
            ? -1
            : key === "Home"
              ? -ids.length
              : key === "End"
                ? ids.length
                : 0;
  if (delta) run(() => commands.move(delta, event.shiftKey), true);
}
