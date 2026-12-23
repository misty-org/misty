import { Clock, Download, FileText, HardDrive, House, Monitor, Star, Trash2 } from "lucide-react";
import type { MouseEvent } from "react";
import type { Places } from "@/features/files";
import { canCreateIn, canPasteIn } from "./file_actions";
import type { FilesView } from "./files_choices";
import type { FilesKeyCommands } from "./files_keys";
import type { SearchLocation } from "./FilesSearch";
import { foldersAbove, localPath, nameOf, parentOf, spotOf, type FilesPlace } from "./model";
import { sendToOther } from "./other_pane";
import type { PaneAPI } from "./pane_context";
import { sourceOf } from "./sources";
import { lowerName } from "./store/arrange";
import type { TabsStore } from "./store/tabs_store";
import { FINDER_COLORS } from "./finder_colors";
import { usePlacesStore } from "./use_files_places";

const listNames: Partial<Record<FilesPlace["kind"], string>> = {
  recent: "Recent",
  screenshots: "Screenshots",
  videos: "Videos",
  starred: "Starred",
  trash: "Trash",
};

function folderLabel(path: string, places: Places | null): string {
  if (path === "/") return "/";
  const drive = places?.drives.find((each) => each.path === path);
  if (drive) return drive.name;
  return nameOf(path) || path;
}

export interface PathSegment {
  id: string;
  label: string;
  onSelect?(...press: [MouseEvent?]): void;
}

export function pathSegments(
  place: FilesPlace,
  places: Places | null,
  go: (place: FilesPlace, ...press: [MouseEvent?]) => void,
): PathSegment[] {
  switch (place.kind) {
    case "disk": {
      return foldersAbove(place.path).map((path) => ({
        id: path,
        label: folderLabel(path, places),
        onSelect: (...press: [MouseEvent?]) => go({ kind: "disk", path }, ...press),
      }));
    }
    case "tag":
      return [{ id: "tag", label: place.name }];
    case "source": {
      const parts = place.path.split("/").filter(Boolean);
      return [
        {
          id: "",
          label: place.name,
          onSelect: (...press: [MouseEvent?]) => go({ ...place, path: "" }, ...press),
        },
        ...parts.map((part, index) => {
          const path = parts.slice(0, index + 1).join("/");
          return {
            id: path,
            label: part,
            onSelect: (...press: [MouseEvent?]) => go({ ...place, path }, ...press),
          };
        }),
      ];
    }
    case "computer":
      return [
        {
          id: "",
          label: place.name,
          onSelect: (...press: [MouseEvent?]) => go({ ...place, path: "" }, ...press),
        },
        ...(place.path ? foldersAbove(place.path) : []).map((path) => ({
          id: path,
          label: nameOf(path) || path,
          onSelect: (...press: [MouseEvent?]) => go({ ...place, path }, ...press),
        })),
      ];
    default:
      return [{ id: place.kind, label: listNames[place.kind] ?? "Files" }];
  }
}

export function typedPath(place: FilesPlace): string {
  return place.kind === "disk" || place.kind === "computer" ? place.path : "";
}

export function searchLocations(places: Places | null): SearchLocation[] {
  const list: SearchLocation[] = [];
  if (places) {
    const fixed: [string | undefined, string, SearchLocation["icon"]][] = [
      [places.home, "Home", House],
      [places.desktop, "Desktop", Monitor],
      [places.documents, "Documents", FileText],
      [places.downloads, "Downloads", Download],
    ];
    for (const [path, label, icon] of fixed)
      if (path) list.push({ id: path, label, detail: path, icon, place: { kind: "disk", path } });
    for (const drive of places.drives)
      list.push({
        id: drive.path,
        label: drive.name,
        detail: drive.path,
        icon: HardDrive,
        place: { kind: "disk", path: drive.path },
      });
    list.push(
      {
        id: "recent",
        label: "Recent",
        detail: "Files you opened",
        icon: Clock,
        place: { kind: "recent" },
      },
      {
        id: "starred",
        label: "Starred",
        detail: "Starred items",
        icon: Star,
        place: { kind: "starred" },
      },
      {
        id: "trash",
        label: "Trash",
        detail: "Moved to the Trash",
        icon: Trash2,
        place: { kind: "trash" },
      },
    );
  }
  return list;
}

export function enclosing(place: FilesPlace): FilesPlace | undefined {
  if (place.kind === "disk") {
    const up = parentOf(place.path);
    return up === place.path ? undefined : { kind: "disk", path: up };
  }
  if ((place.kind === "computer" || place.kind === "source") && place.path) {
    const up = parentOf(place.path);
    return { ...place, path: up === place.path ? "" : up };
  }
  return undefined;
}

export interface KeyExtras {
  setInfo(next: (on: boolean) => boolean): void;
  setView(view: FilesView): void;
  toggleHidden(): void;
  focusSearch(): void;
  tabs: TabsStore;
}

export function keyCommands(pane: PaneAPI, extras: KeyExtras): FilesKeyCommands {
  const { actions, store } = pane;
  const state = store.getState();
  const shown = pane.shown.current;
  const picked = [...state.selected].flatMap((id) => shown.get(id) ?? []);
  const order = () => {
    const reported = pane.order.current;
    return reported.ids.length === shown.size ? reported : { ids: [...shown.keys()], perRow: 1 };
  };
  const one = picked.length === 1 ? picked[0] : undefined;
  const local = picked.length > 0 && picked.every((item) => localPath(item));
  const carried = picked.length > 0 && picked.every(spotOf);
  const far = picked.some((item) => item.source.kind === "computer");
  const renamable = one !== undefined && sourceOf(one).canRename;
  const up = enclosing(state.place);
  const trashable = picked.length > 0 && picked.every((item) => sourceOf(item).canTrash);
  const fixed = usePlacesStore.getState().places;
  const { sides, active } = extras.tabs.getState();
  const two = sides.length > 1;
  const goTo = (which: "home" | "desktop" | "documents" | "downloads" | "applications") => {
    const path = fixed?.[which];
    if (path) state.go({ kind: "disk", path }, { root: true });
  };
  return {
    order,
    selected: [...state.selected],
    move: (delta, extend) => state.move(delta, order().ids, extend),
    selectAll: () => state.selectAll(order().ids),
    typeSelect: (text) => {
      const match = order().ids.find((id) => {
        const item = shown.get(id);
        return item !== undefined && lowerName(item).startsWith(text);
      });
      if (match) state.pick(match, order().ids);
    },
    open: () => (one ? actions.open(one) : actions.openFiles(picked)),
    up: () => up && state.go(up),
    back: state.back,
    forward: state.forward,
    quickLook: () => one && !one.folder && state.setQuick(one),
    info: () => extras.setInfo((on) => !on),
    rename: one && renamable ? () => actions.rename(one) : undefined,
    duplicate: carried ? () => actions.duplicate(picked) : undefined,
    copy: carried ? () => actions.clip(picked, false) : undefined,
    cut: carried ? () => actions.clip(picked, true) : undefined,
    paste: canPasteIn(state.place) ? () => void actions.paste() : undefined,
    copyPath: () => picked.length && actions.copyPath(picked),
    reveal: () => one && actions.reveal(one),
    trash: trashable ? () => void actions.trash(picked) : undefined,
    deleteNow: local ? () => actions.deleteNow(picked) : undefined,
    newFolder: canCreateIn(state.place) ? () => actions.create("folder") : undefined,
    undo: () => void actions.undo(),
    redo: () => void actions.redo(),
    search: extras.focusSearch,
    toggleHidden: extras.toggleHidden,
    view: (which) => extras.setView(which),
    goTo,
    goToFolder: state.editPath,
    tagKey:
      picked.length && !far
        ? (index) => {
            const tags = usePlacesStore.getState().tags;
            const tag = (tags.length ? tags : FINDER_COLORS)[index];
            if (!tag) return;
            const on = !picked.every((item) => item.tags.some((other) => other.name === tag.name));
            void actions.tag(picked, tag, on);
          }
        : undefined,
    clear: () => state.select([]),
    twoPanes: () => extras.tabs.getState().toggleSides(),
    nextPane: two && sides[0].id === active ? () => extras.tabs.getState().switchSide() : undefined,
    copyToOther: two && picked.length ? () => sendToOther(extras.tabs, picked, true) : undefined,
    moveToOther: two && picked.length ? () => sendToOther(extras.tabs, picked, false) : undefined,
  };
}
