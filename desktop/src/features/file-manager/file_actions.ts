import { notify } from "@misty/ui";
import { pickPaths } from "@/shared/lib/file_pick";
import {
  computerFiles,
  disk,
  needsConfirm,
  type ExportFrom,
  type Failure,
  type FinderTag,
  sourcesAPI,
  type Plan,
  type Resolution,
  type Route,
} from "@/features/files";
import { dropClip, heldClip, holdClip } from "./computer_clip";
import {
  directionOf,
  folderLabel,
  noWay,
  takenNames,
  transferCloud,
  type Load,
  type Op,
} from "./cloud_moves";
import type { PutBackAnswers } from "./dialogs/PutBackDialog";
import type { FilesDialogs } from "./dialogs/UseFilesDialogs";
import { driveOf } from "./drives";
import { countText, isArchive, messageOf } from "./format";
import { isMac } from "./key_labels";
import { createIn } from "./list_folder";
import {
  childOf,
  computerKey,
  folderOf,
  idAt,
  landingOf,
  localPath,
  nameOf,
  parentOf,
  placeFolder,
  placeInside,
  sameHome,
  spotOf,
  type FileItem,
  type FilesPlace,
  type Spot,
} from "./model";
import { bySource, sourceOf, type FileSourceAdapter } from "./sources";
import { openRemote } from "./sources/remote_source";
import { lastPointer } from "./pointer_spot";
import { useGrantStore } from "./use_disk_grant";
import { refreshPlaces } from "./use_files_places";
import type { BrowserStore } from "./store/browser_store";
import { setCut, useCut } from "./store/cut_store";
import { itemTrashWords } from "./trash_words";
import { stepUndo, type Run } from "./use_operations";

export interface ActionDeps {
  store: BrowserStore;
  run: Run;
  ask(): FilesDialogs | null;
  changed(): void;
  /** The item to pick once these are gone: the next one shown, or the one before them. */
  next(gone: ReadonlySet<string>): string | undefined;
}

export const fail = (cause: unknown, fallback: string) =>
  notify({ message: messageOf(cause, fallback), tone: "error" });

/** Says what couldn't be done, and out of how many when that is known. */
export const failures = (failed: Failure[], verb: string, tried = failed.length) => {
  if (!failed.length) return;
  notify({
    message:
      failed.length === 1
        ? `${nameOf(failed[0].path) || "An item"} couldn't ${verb}: ${failed[0].error}`
        : `${tried > failed.length ? `${failed.length} of ` : ""}${countText(tried)} couldn't ${verb}.`,
    tone: "error",
  });
};

const pathsOf = (items: FileItem[]) => items.flatMap((item) => localPath(item) ?? []);
const titleFor = (items: FileItem[]) =>
  items.length === 1 ? `“${items[0].name}”` : countText(items.length);

/** What was picked, by the computer or the storage place it is in. */
function loadsOf(items: FileItem[]): Load[] {
  const loads: Load[] = [];
  for (const item of items) {
    const spot: Spot | undefined =
      item.source.kind === "source"
        ? { device: null, source: item.source.source, path: item.source.stat.path }
        : spotOf(item);
    if (!spot) continue;
    const { path, ...home } = spot;
    const load = loads.find((each) => sameHome(each, home));
    if (load) load.paths.push(path);
    else loads.push({ ...home, paths: [path] });
  }
  return loads;
}

/** Items on this computer apart by whether they are on the same drive as the folder they go to. */
function byDrive(load: Load, into: Spot): Load[] {
  if (load.device !== null || load.source !== undefined || !sameHome(load, into)) return [load];
  const drive = driveOf(into.path);
  const near = load.paths.filter((path) => driveOf(path) === drive);
  const far = load.paths.filter((path) => driveOf(path) !== drive);
  return [near, far].filter((paths) => paths.length).map((paths) => ({ ...load, paths }));
}

const HERE: Route = { from: null, to: null };

/** Tag changes go one at a time, since each writes a file's whole list of tags. */
let tagging: Promise<unknown> = Promise.resolve();
/** The tags last written to items in cloud storage, until their folder is read again. */
const writtenTags = new WeakMap<FileItem, FinderTag[]>();

async function setTag(item: FileItem, tag: FinderTag, on: boolean) {
  const withIt = (tags: FinderTag[]) => {
    const rest = tags.filter((other) => other.name !== tag.name);
    return on ? [...rest, tag] : rest;
  };
  if (item.source.kind === "source") {
    const next = withIt(writtenTags.get(item) ?? item.tags);
    await sourcesAPI.setTags(item.source.source, [item.source.stat.path], next);
    writtenTags.set(item, next);
    return;
  }
  const path = localPath(item);
  if (!path) return;
  const now = await disk.info(path);
  await disk.setTags([path], withIt(now ? (now.entry.tags ?? []) : item.tags));
}

/**
 * The cut on this computer's clipboard that was already moved, by its stamp. The clipboard itself
 * is left alone: something else may have been copied by then.
 */
let movedCut: number | undefined;

export const canPasteIn = (place: FilesPlace) => landingOf(place) !== undefined;

export const canCreateIn = (place: FilesPlace) =>
  canPasteIn(place) || (place.kind === "source" && place.writable);

/** Another computer makes folders only. */
export const createsFiles = (place: FilesPlace) => place.kind !== "computer";

export function createFileActions(deps: ActionDeps) {
  const { store } = deps;
  const here = () => store.getState().place;
  const select = (ids: string[]) => store.getState().select(ids);
  const ask = () => {
    const dialogs = deps.ask();
    if (!dialogs) throw new Error("Files isn't open.");
    return dialogs;
  };
  const guard = async (work: () => Promise<unknown>, fallback: string) => {
    try {
      await work();
    } catch (cause) {
      fail(cause, fallback);
    } finally {
      deps.changed();
    }
  };

  /** Whether to go on with what moves items on this computer to the Trash. */
  const trashReady = async () => (await deps.ask()?.trashReady()) !== false;

  const opened = (items: FileItem[], attempt: (confirmed: boolean) => Promise<void>) =>
    void attempt(false).catch((cause: unknown) => {
      const one = items.length === 1;
      if (!needsConfirm(cause))
        return fail(cause, `${one ? items[0].name : "Some items"} couldn't open.`);
      void ask().confirm({
        title: `Open ${titleFor(items)}?`,
        what: one
          ? "It's an app or script that can run on this computer."
          : "Some are apps or scripts that can run on this computer.",
        confirmLabel: "Open",
        onConfirm: () => attempt(true),
      });
    });

  /** All at once, so a set with an app or script in it asks one time. */
  const openAll = (items: FileItem[]) => {
    const paths = pathsOf(items);
    let copies: string[] | null = null;
    opened(items, async (confirmed) => {
      copies ??= await Promise.all(
        items.filter((item) => item.source.kind === "source").map(openRemote),
      );
      await disk.open([...paths, ...copies], confirmed);
      for (const path of paths) void disk.noteRecent(path).catch(() => undefined);
    });
  };

  /** Picks what comes after items as they leave, unless the person has picked something else. */
  const leaving = (items: FileItem[]) => {
    const gone = new Set(items.map((item) => item.id));
    const next = deps.next(gone);
    return () => {
      const { selected } = store.getState();
      if (selected.size && [...selected].every((id) => gone.has(id))) select(next ? [next] : []);
    };
  };

  /** Picks what an operation made here, unless the person picked something else while it ran. */
  const landing = () => {
    let { selected } = store.getState();
    return (made: string[]) => {
      const now = store.getState().selected;
      if (now.size && now !== selected) return;
      select(made);
      ({ selected } = store.getState());
    };
  };

  const step = async (which: "undo" | "redo") => {
    await stepUndo(which);
    deps.changed();
  };

  /** Answers whether it ran: not when the person stopped at the question, or it couldn't start. */
  const transfer = async (
    op: "copy" | "move",
    sources: string[],
    dir: string,
    route: Route = HERE,
    land = landing(),
  ): Promise<boolean> => {
    const { from, to } = route;
    const local = from === null && to === null;
    const stays = (source: string) => op === "move" && from === to && parentOf(source) === dir;
    const moving = sources.filter((source) => !stays(source));
    if (!moving.length) return true;
    try {
      const conflicts = local
        ? await disk.conflicts(moving, dir)
        : await computerFiles.conflicts(route, moving, dir);
      let resolutions: Record<string, Resolution> = {};
      if (conflicts.length) {
        const answers = await ask().conflicts(conflicts, op, dir);
        if (!answers) return false;
        // What is replaced on another computer goes to that computer's Trash.
        const trashesHere = to === null && Object.values(answers).includes("replace");
        if (trashesHere && !(await trashReady())) return false;
        resolutions = answers;
      }
      const result = await deps.run(
        op === "copy" ? "Copying" : "Moving",
        (opId) =>
          local
            ? disk.transfer(op, moving, dir, resolutions, opId)
            : computerFiles.transfer(op, route, moving, dir, resolutions, opId),
        {
          from: moving.length === 1 ? moving[0] : parentOf(moving[0]),
          to: dir,
          items: moving.length,
          queuedNatively: true,
          ...(local ? {} : { noPause: true }),
          again: {
            kind: "bring",
            op,
            from: { device: from, paths: moving },
            into: { device: to, path: dir },
          },
        },
      );
      failures(result.failed, op === "copy" ? "be copied" : "be moved");
      const shown = landingOf(here());
      if (shown && sameHome(shown, { device: to }) && shown.path === dir)
        land(result.created.map((path) => idAt({ device: to, path })));
      return true;
    } catch (cause) {
      fail(cause, op === "copy" ? "Couldn't copy." : "Couldn't move.");
      return false;
    } finally {
      deps.changed();
    }
  };

  /** A copy or a move with cloud storage at one end or both. */
  const carryCloud = async (
    op: Op,
    from: Load,
    into: Spot,
    land: (made: string[]) => void,
  ): Promise<boolean> => {
    const stays = (path: string) =>
      op === "move" && sameHome(from, into) && folderOf({ ...from, path }) === into.path;
    const load = { ...from, paths: from.paths.filter((path) => !stays(path)) };
    const { paths } = load;
    const direction = directionOf(load, into);
    if (!direction) return false;
    if (!paths.length) return true;
    try {
      const taken = await takenNames(load, into);
      const label = folderLabel(into);
      const answers = taken.length ? await ask().conflicts(taken, op, label) : null;
      if (taken.length && !answers) return false;
      const replaces = Object.values(answers ?? {}).includes("replace");
      const trashesHere =
        direction.direction === "download"
          ? replaces
          : direction.direction === "upload" && op === "move";
      if (trashesHere && !(await trashReady())) return false;
      const result = await deps.run(
        op === "copy" ? "Copying" : "Moving",
        (opId) => transferCloud(op, direction, answers, opId),
        {
          from:
            paths.length === 1
              ? paths[0]
              : folderLabel({ source: from.source, path: folderOf({ ...from, path: paths[0] }) }),
          to: label,
          items: paths.length,
          queuedNatively: true,
          again: { kind: "bring", op, from: load, into },
        },
      );
      failures(result.failed, op === "copy" ? "be copied" : "be moved");
      const shown = landingOf(here());
      if (shown && sameHome(shown, into) && shown.path === into.path)
        land(result.created.map((path) => idAt({ ...into, path })));
      return true;
    } catch (cause) {
      fail(cause, op === "copy" ? "Couldn't copy." : "Couldn't move.");
      return false;
    } finally {
      deps.changed();
    }
  };

  /** Copies or moves items of one computer or storage place into a folder, wherever that is. */
  const bring = async (op: Op, from: Load, into: Spot, land = landing()): Promise<boolean> => {
    const refused = noWay(from, into);
    if (refused) {
      notify({ message: refused });
      return false;
    }
    if (from.source !== undefined || into.source !== undefined)
      return carryCloud(op, from, into, land);
    return transfer(op, from.paths, into.path, { from: from.device, to: into.device }, land);
  };

  const exportTo = async (from: ExportFrom, name: string, to: string) => {
    const result = await deps.run("Exporting", (opId) => disk.exportArchive(from, to, opId), {
      from: name,
      to,
      items: 1,
      queuedNatively: true,
      again: { kind: "export", from, name, to },
    });
    failures(result.failed, "be exported");
  };

  const actions = {
    async transfer(op: Op, sources: string[], dir: string) {
      await transfer(op, sources, dir);
    },

    async bring(op: Op, from: Load, into: Spot) {
      await bring(op, from, into);
    },

    undo: () => step("undo"),
    redo: () => step("redo"),

    open(item: FileItem) {
      const inside = placeInside(item, here());
      if (inside) return store.getState().go(inside);
      // No app here can open it, so it is only looked at.
      if (item.source.kind === "computer") return store.getState().setQuick(item);
      const path = item.source.kind === "disk" && !item.folder ? localPath(item) : undefined;
      if (path && isArchive(item.name)) return actions.lookInside(item, path);
      if (item.source.kind !== "trash") openAll([item]);
    },

    openFiles(items: FileItem[]) {
      const files = items.filter(
        (item) => !item.folder && item.source.kind !== "trash" && item.source.kind !== "computer",
      );
      if (files.length) openAll(files);
    },

    openWith(item: FileItem, app: string) {
      const path = localPath(item);
      if (path) opened([item], (confirmed) => disk.openWith(path, app, confirmed));
    },

    rename(item: FileItem) {
      const adapter = sourceOf(item);
      if (!adapter.canRename || !adapter.rename) return;
      const rename = adapter.rename;
      ask().name({
        title: `Rename ${item.folder ? "folder" : "file"}`,
        initial: item.name,
        onConfirm: async (name) => {
          if (name === item.name) return;
          const renamed = await rename(item, name);
          deps.changed();
          select([renamed]);
        },
      });
    },

    create(kind: "folder" | "file") {
      const place = here();
      if (!canCreateIn(place)) return;
      ask().name({
        title: kind === "folder" ? "New folder" : "New file",
        initial: kind === "folder" ? "untitled folder" : "untitled.txt",
        confirmLabel: "Create",
        onConfirm: async (name) => {
          const made = await createIn(place, kind, name);
          deps.changed();
          select([made]);
        },
      });
    },

    /** Puts the items in a new folder beside them, in one step that Undo takes back. */
    folderWith(items: FileItem[]) {
      const paths = pathsOf(items);
      if (!paths.length) return;
      const dir = placeFolder(here()) ?? parentOf(paths[0]);
      ask().name({
        title: `New folder with ${countText(paths.length)}`,
        initial: "untitled folder",
        confirmLabel: "Create",
        onConfirm: async (typed) => {
          const name = typed.trim();
          if (!name || name === "." || name === ".." || /[\\/]/.test(name))
            throw new Error("A folder can't have this name.");
          const into = childOf(dir, name);
          const taken = await disk.info(into).then(
            (found) => Boolean(found),
            () => false,
          );
          if (taken) throw new Error(`The name ${name} is already taken.`);
          const moves = paths.map((from) => ({
            from,
            to: into,
            name: nameOf(from),
            replace: false,
          }));
          await actions.applyPlan({ moves, skipped: [], trashAfter: [] }, "New folder", dir);
          select([into]);
        },
      });
    },

    duplicate(items: FileItem[]) {
      const land = landing();
      const loads = loadsOf(items.filter((item) => spotOf(item)));
      void guard(async () => {
        const made: string[] = [];
        for (const { device, source, paths } of loads) {
          if (source !== undefined) continue;
          if (device === null) {
            made.push(...(await disk.duplicate(paths)));
            continue;
          }
          const { created, failed } = await computerFiles.duplicate(device, paths);
          made.push(...created.map((path) => computerKey(device, path)));
          failures(failed, "be duplicated");
        }
        if (made.length) land(made);
        for (const load of loads) {
          if (load.source === undefined) continue;
          const folders = new Map<string, string[]>();
          for (const path of load.paths) {
            const folder = folderOf({ ...load, path });
            folders.set(folder, [...(folders.get(folder) ?? []), path]);
          }
          for (const [path, paths] of folders)
            await carryCloud(
              "copy",
              { ...load, paths },
              { device: null, source: load.source, path },
              land,
            );
        }
      }, "Couldn't duplicate.");
    },

    exportArchive(item: FileItem) {
      const from: ExportFrom | null =
        item.source.kind === "disk"
          ? { kind: "disk", path: item.source.entry.path }
          : item.source.kind === "source"
            ? { kind: "place", source: item.source.source, path: item.source.stat.path }
            : null;
      if (!from) return;
      void guard(async () => {
        const [to] = await pickPaths({ folders: true, title: "Choose where the archive goes" });
        if (to) await exportTo(from, item.name, to);
      }, "Couldn't export.");
    },

    exportAgain: (from: ExportFrom, name: string, to: string) =>
      guard(() => exportTo(from, name, to), "Couldn't export."),

    compress: (items: FileItem[]) => void actions.compressPaths(pathsOf(items)),

    async compressPaths(paths: string[]) {
      if (!paths.length) return;
      const land = landing();
      await guard(
        async () =>
          land([
            await deps.run("Compressing", (opId) => disk.compress(paths, opId), {
              from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
              to: parentOf(paths[0]),
              items: paths.length,
              again: { kind: "compress", paths },
            }),
          ]),
        "Couldn't compress.",
      );
    },

    extract(item: FileItem) {
      const path = localPath(item);
      if (path) void actions.extractPath(path);
    },

    async extractPath(path: string) {
      const land = landing();
      await guard(
        async () =>
          land([
            await deps.run("Expanding", (opId) => disk.extract(path, opId), {
              from: path,
              to: parentOf(path),
              items: 1,
              again: { kind: "extract", path },
            }),
          ]),
        "Couldn't expand.",
      );
    },

    lookInside(item: FileItem, path: string) {
      ask().archive(path, item.modifiedMs, (items) =>
        items ? void actions.extractSome(path, items) : actions.extract(item),
      );
    },

    async extractSome(path: string, items: string[]) {
      const land = landing();
      await guard(
        async () =>
          land([
            await deps.run("Extracting", (opId) => disk.extractSome(path, items, opId), {
              from: path,
              to: parentOf(path),
              items: items.length,
              again: { kind: "extract", path, items },
            }),
          ]),
        "Couldn't extract.",
      );
    },

    makeAlias(item: FileItem) {
      const path = localPath(item);
      const land = landing();
      if (path)
        void guard(async () => land([await disk.makeLink(path)]), "Couldn't make an alias.");
    },

    /** Adds a tag or takes it off, leaving the tags the items have by then. Answers whether it could. */
    async tag(items: FileItem[], tag: FinderTag, on: boolean): Promise<boolean> {
      let done = false;
      await guard(async () => {
        const mine = tagging.then(() =>
          Promise.allSettled(items.map((item) => setTag(item, tag, on))),
        );
        tagging = mine;
        for (const each of await mine) if (each.status === "rejected") throw each.reason;
        done = true;
      }, "Couldn't change the tags.");
      return done;
    },

    share(items: FileItem[]) {
      const paths = pathsOf(items);
      if (!paths.length) return;
      const at = lastPointer();
      void disk.share(paths, at.x, at.y).catch((cause) => fail(cause, "Couldn't share."));
    },

    newTag(items: FileItem[]) {
      ask().name({
        title: "New tag",
        initial: "",
        fieldLabel: "Tag",
        confirmLabel: "Add",
        onConfirm: async (name) => {
          const tag = { name: name.trim(), color: 0 };
          if (!tag.name) throw new Error("A tag needs a name.");
          void actions.tag(items, tag, true);
          refreshPlaces();
        },
      });
    },

    star(items: FileItem[], on: boolean) {
      void guard(() => disk.star(pathsOf(items), on), on ? "Couldn't star." : "Couldn't unstar.");
    },

    clip(items: FileItem[], cut: boolean) {
      const taken = cut ? items.filter((item) => spotOf(item)) : items;
      const loads = loadsOf(taken);
      const [load] = loads;
      if (!load) return;
      setCut(cut ? taken.map((item) => item.id) : []);
      if (loads.length > 1 || load.device !== null || load.source !== undefined)
        return holdClip(loads, cut);
      dropClip();
      void disk.copyToClipboard(load.paths, cut).catch((cause) => fail(cause, "Couldn't copy."));
    },

    async paste() {
      const into = landingOf(here());
      if (!into) return;
      const land = landing();
      const marks = useCut.getState().ids;
      const held = await heldClip();
      const system = held ? null : await disk.clipboard().catch(() => null);
      const clip = held ?? system;
      if (system?.cut && system.stamp !== undefined && system.stamp === movedCut)
        return void notify({ message: "What you cut was already moved. Cut it again to move it." });
      const loads: Load[] =
        held?.loads ?? (system?.paths.length ? [{ device: null, paths: system.paths }] : []);
      const left: Load[] = [];
      for (const load of loads)
        if (!(await bring(clip?.cut ? "move" : "copy", load, into, land))) left.push(load);
      if (!held && system?.paths && !system.paths.length) {
        if (into.source !== undefined)
          notify({ message: "Only copied files can be pasted in cloud storage." });
        else if (into.device !== null)
          notify({ message: "Only copied files can be pasted on another computer." });
        else await guard(async () => land([await disk.pasteNew(into.path)]), "Couldn't paste.");
      }
      if (!clip?.cut || useCut.getState().ids !== marks) return;
      if (system && !left.length) movedCut = system.stamp;
      // What didn't go stays cut, so it can be pasted somewhere else.
      if (held && !left.length) dropClip();
      else if (held) holdClip(left, true);
      setCut(left.flatMap(({ paths, ...home }) => paths.map((path) => idAt({ ...home, path }))));
    },

    copyPath(items: FileItem[]) {
      const pathOf = (item: FileItem) =>
        localPath(item) ??
        (item.source.kind === "computer" ? item.source.entry.path : undefined) ??
        item.name;
      void navigator.clipboard
        .writeText(items.map(pathOf).join("\n"))
        .catch((cause) => fail(cause, "Couldn't copy the path."));
    },

    reveal(item: FileItem) {
      void sourceOf(item)
        .reveal?.(item)
        .catch((cause) => fail(cause, "Couldn't show it."));
    },

    async trash(items: FileItem[]) {
      if (!items.length) return;
      if (items.some((item) => localPath(item)) && !(await trashReady())) return;
      const left = leaving(items);
      await guard(
        async () => {
          let all = true;
          const groups = new Map<FileSourceAdapter, FileItem[]>();
          for (const item of items) {
            const adapter = sourceOf(item);
            if (adapter.canTrash) groups.set(adapter, [...(groups.get(adapter) ?? []), item]);
          }
          for (const [adapter, group] of groups) {
            if (!adapter.trash) continue;
            const { failed, cancelled } = await adapter.trash(group);
            failures(failed, itemTrashWords(group).verb, group.length);
            if (failed.length || cancelled) all = false;
            if (cancelled) break;
          }
          if (all) left();
        },
        `That couldn't ${itemTrashWords(items).verb}.`,
      );
    },

    deleteNow(items: FileItem[]) {
      const paths = pathsOf(items);
      if (!paths.length) return;
      void ask().confirm({
        title: `Delete ${titleFor(items)} immediately?`,
        what: "It skips the Trash. You can't undo this.",
        // The answer closes the question. Transfers shows the work, and a notice says what failed.
        onConfirm: () => {
          const left = leaving(items);
          void guard(async () => {
            const result = await deps.run("Deleting", (opId) => disk.deleteNow(paths, opId), {
              from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
              items: paths.length,
              atOnce: true,
              noRetry: true,
            });
            if (result.cancelled)
              notify({ message: "Deleting stopped. What was already deleted is gone for good." });
            else if (result.failed.length) failures(result.failed, "be deleted");
            else left();
          }, "Couldn't delete.");
        },
      });
    },

    putBack(items: FileItem[]) {
      void guard(async () => {
        const ids = items.flatMap(({ source }) =>
          source.kind === "trash" ? [source.item.id] : [],
        );
        const doubts = (ids.length ? await disk.putBackDoubts(ids) : null) ?? [];
        const answers: PutBackAnswers | null = doubts.length ? await ask().putBack(doubts) : {};
        if (!answers) return;
        const wanted = (item: FileItem) =>
          item.source.kind === "trash" ? (answers[item.source.item.id] ?? "back") : "back";
        const failed: Failure[] = [];
        for (const [adapter, group] of bySource(items.filter((item) => wanted(item) === "back")))
          if (adapter.restore) failed.push(...(await adapter.restore(group)));
        failures(failed, "be put back");
        const moved = items.filter((item) => wanted(item) === "move");
        if (moved.length) await actions.moveFromTrash(moved);
      }, "Couldn't put it back.");
    },

    /** Moves items out of the Trash into a folder the person picks. */
    async moveFromTrash(items: FileItem[]) {
      const paths = items.flatMap(({ source }) =>
        source.kind === "trash" ? [source.item.trashedPath] : [],
      );
      if (!paths.length) return;
      const [dir] = await pickPaths({
        folders: true,
        title: `Choose where ${titleFor(items)} ${items.length === 1 ? "goes" : "go"}`,
      });
      if (dir) await transfer("move", paths, dir);
    },

    emptyTrash() {
      void guard(async () => {
        const trashed = (await disk.trashed()) ?? [];
        if (!trashed.length) return void notify({ message: "The Trash is already empty." });
        const closed = isMac && useGrantStore.getState().grant.status === "system";
        await ask().confirm({
          title: `Delete ${countText(trashed.length)} in the Trash?`,
          what: [
            `${trashed.length === 1 ? "It is" : "They are"} deleted for good. You can't undo this.`,
            closed ? "Only what Misty moved there is shown. Finder can empty the rest." : "",
          ]
            .filter(Boolean)
            .join(" "),
          confirmLabel: "Empty Trash",
          onConfirm: () => {
            void guard(async () => {
              const ids = trashed.map((item) => item.id);
              const { failed } = await deps.run(
                "Emptying the Trash",
                async () => ({ failed: (await disk.deleteTrashed(ids)) ?? [], cancelled: false }),
                { items: ids.length, atOnce: true, noRetry: true, stoppable: false },
              );
              failures(failed, "be deleted", ids.length);
            }, "Couldn't empty the Trash.");
          },
        });
      }, "Couldn't empty the Trash.");
    },

    deleteFromTrash(items: FileItem[]) {
      void ask().confirm({
        title: `Delete ${titleFor(items)}?`,
        what: "It is deleted for good. You can't undo this.",
        onConfirm: async () => {
          try {
            const failed: Failure[] = [];
            for (const [adapter, group] of bySource(items))
              if (adapter.purge) failed.push(...(await adapter.purge(group)));
            if (failed.length) throw new Error(failed[0].error);
          } finally {
            deps.changed();
          }
        },
      });
    },

    /**
     * Puts what was dropped into a folder. Within one drive, one computer or one storage place it
     * moves. To another it copies, unless `across` says it should move.
     */
    async drop(
      items: FileItem[],
      target: { dir: string; device?: string } | { source: string; path: string },
      copy: boolean,
      across: Op = "copy",
    ) {
      const land = landing();
      const into: Spot =
        "source" in target
          ? { device: null, source: target.source, path: target.path }
          : { device: target.device ?? null, path: target.dir };
      const said = new Set<string>();
      for (const load of loadsOf(items).flatMap((each) => byDrive(each, into))) {
        const refused = noWay(load, into);
        if (refused) {
          if (!said.has(refused)) notify({ message: refused });
          said.add(refused);
          continue;
        }
        const near =
          sameHome(load, into) &&
          (into.device !== null ||
            into.source !== undefined ||
            driveOf(load.paths[0]) === driveOf(into.path));
        await bring(copy ? "copy" : near ? "move" : across, load, into, land);
      }
    },

    dropInto(folder: FilesPlace, dropped: FileItem[], copy: boolean, across: Op = "copy") {
      const into = landingOf(folder);
      if (!into) return;
      const target =
        into.source !== undefined
          ? { source: into.source, path: into.path }
          : { dir: into.path, device: into.device ?? undefined };
      void actions.drop(dropped, target, copy, across);
    },

    batchRename(items: FileItem[]) {
      ask().batchRename(pathsOf(items), (created, failed) => {
        deps.changed();
        select(created);
        failures(failed, "be renamed");
      });
    },

    compare(items: FileItem[]) {
      const [left, right] = pathsOf(items);
      if (!left || !right) return;
      if (items.every((item) => item.folder)) ask().compare(left, right, deps.changed);
      else ask().compareText(left, right, deps.changed);
    },

    duplicates(dir: string) {
      ask().duplicates(dir);
    },

    organize(dir: string) {
      ask().arrange({ kind: "organize", dir });
    },

    flatten(dir: string) {
      ask().arrange({ kind: "flatten", dir });
    },

    merge(items: FileItem[]) {
      const [first, second] = pathsOf(items);
      if (first && second) ask().arrange({ kind: "merge", folders: [first, second] });
    },

    sizes(path: string) {
      ask().sizes({ kind: "disk", path });
    },

    attributes(item: FileItem) {
      const path = localPath(item);
      if (path) ask().attributes(path, deps.changed);
    },

    async applyPlan(plan: Plan, title: string, dir: string) {
      const result = await deps.run(title, (opId) => disk.arrange(plan, title, dir, opId), {
        to: dir,
        items: plan.moves.length,
        queuedNatively: true,
      });
      failures(result.failed, "be moved");
      deps.changed();
    },

    addLocation() {
      ask().addLocation();
    },
  };
  return actions;
}

export type FileActions = ReturnType<typeof createFileActions>;
