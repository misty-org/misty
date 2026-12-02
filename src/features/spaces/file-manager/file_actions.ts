import { notify } from "@misty/ui";
import { pickPaths } from "@/shared/lib/file_pick";
import { filesAPI } from "@/features/agents";
import {
  disk,
  needsConfirm,
  type ExportFrom,
  type Failure,
  type FinderTag,
  sourcesAPI,
  type Plan,
  type Resolution,
  type SourceTransfer,
} from "@/features/files";
import type { FilesDialogs } from "./dialogs/UseFilesDialogs";
import type { TransferWhere } from "./transfers";
import { countText, messageOf } from "./format";
import { createIn } from "./list_folder";
import {
  childOf,
  localPath,
  nameOf,
  parentOf,
  placeFolder,
  placeInside,
  type FileItem,
  type FilesPlace,
} from "./model";
import { bySource, sourceOf, type FileSourceAdapter } from "./sources";
import { openRemote } from "./sources/remote_source";
import { sourceUri } from "./SourceRows";
import { lastPointer } from "./pointer_spot";
import { refreshPlaces, usePlacesStore } from "./use_files_places";
import { diskSource } from "./sources/disk_source";
import type { BrowserStore } from "./store/browser_store";
import type { Run } from "./use_operations";

export interface ActionDeps {
  store: BrowserStore;
  granted: boolean;
  run: Run;
  ask(): FilesDialogs | null;
  changed(): void;
  pick?(items: FileItem[]): void;
}

export const fail = (cause: unknown, fallback: string) =>
  notify({ message: messageOf(cause, fallback), tone: "error" });

const failures = (failed: Failure[], verb: string) => {
  if (!failed.length) return;
  notify({
    message:
      failed.length === 1
        ? `${nameOf(failed[0].path) || "An item"} couldn't ${verb}: ${failed[0].error}`
        : `${countText(failed.length)} couldn't ${verb}.`,
    tone: "error",
  });
};

const existing = (cause: unknown) => {
  const message = messageOf(cause, "");
  return message.startsWith("exists:") ? message.slice("exists:".length) || "an item" : null;
};

const pathsOf = (items: FileItem[]) => items.flatMap((item) => localPath(item) ?? []);
const titleFor = (items: FileItem[]) =>
  items.length === 1 ? `“${items[0].name}”` : countText(items.length);

export const canPasteIn = (place: FilesPlace, granted: boolean) =>
  Boolean(placeFolder(place)) && (granted || place.kind === "project");

export const canCreateIn = (place: FilesPlace, granted: boolean) =>
  canPasteIn(place, granted) || (place.kind === "source" && place.writable);

export function createFileActions(deps: ActionDeps) {
  const { store, granted } = deps;
  const here = () => store.getState().place;
  const select = (ids: string[]) => store.getState().select(ids);
  const ask = () => {
    const dialogs = deps.ask();
    if (!dialogs) throw new Error("Files isn't open.");
    return dialogs;
  };
  const adapterFor = (item: FileItem): FileSourceAdapter =>
    granted && item.source.kind === "project" ? diskSource : sourceOf(item);

  const guard = async (work: () => Promise<unknown>, fallback: string) => {
    try {
      await work();
    } catch (cause) {
      fail(cause, fallback);
    } finally {
      deps.changed();
    }
  };

  const opened = (item: FileItem, attempt: (confirmed: boolean) => Promise<void>) =>
    void attempt(false).catch((cause: unknown) => {
      if (!needsConfirm(cause)) return fail(cause, `${item.name} couldn't open.`);
      void ask().confirm({
        title: `Open “${item.name}”?`,
        what: "It's an app or script that can run on this Mac.",
        confirmLabel: "Open",
        onConfirm: () => attempt(true),
      });
    });

  const transfer = async (op: "copy" | "move", sources: string[], dir: string) => {
    const moving = sources.filter((source) => !(op === "move" && parentOf(source) === dir));
    if (!moving.length) return;
    if (!granted) {
      for (const source of moving)
        await filesAPI.paste(source, dir).catch((cause) => fail(cause, "Couldn't paste."));
      return deps.changed();
    }
    try {
      const conflicts = await disk.conflicts(moving, dir);
      let resolutions: Record<string, Resolution> = {};
      if (conflicts.length) {
        const answers = await ask().conflicts(conflicts, op);
        if (!answers) return;
        resolutions = answers;
      }
      const result = await deps.run(
        op === "copy" ? "Copying" : "Moving",
        (opId) => disk.transfer(op, moving, dir, resolutions, opId),
        {
          from: moving.length === 1 ? moving[0] : parentOf(moving[0]),
          to: dir,
          items: moving.length,
          queuedNatively: true,
        },
      );
      failures(result.failed, op === "copy" ? "be copied" : "be moved");
      if (dir === placeFolder(here())) select(result.created);
    } catch (cause) {
      fail(cause, op === "copy" ? "Couldn't copy." : "Couldn't move.");
    } finally {
      deps.changed();
    }
  };

  const carried = async (label: string, direction: SourceTransfer, where: TransferWhere) => {
    try {
      const result = await deps.run(label, (opId) => sourcesAPI.transfer(direction, opId), {
        ...where,
        queuedNatively: true,
      });
      failures(result.failed, "be copied");
      if (direction.direction === "download" && direction.dir === placeFolder(here()))
        select(result.created);
    } catch (cause) {
      fail(cause, "Couldn't copy.");
    } finally {
      deps.changed();
    }
  };

  const intoHere = async (items: FileItem[], dir: string) => {
    const bySource = new Map<string, string[]>();
    for (const item of items)
      if (item.source.kind === "source")
        bySource.set(item.source.source, [
          ...(bySource.get(item.source.source) ?? []),
          item.source.stat.path,
        ]);
    for (const [source, paths] of bySource)
      await carried(
        "Copying",
        { direction: "download", source, paths, dir },
        {
          from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
          to: dir,
          items: paths.length,
        },
      );
  };

  const fromHere = (source: string, folder: string, paths: string[]) =>
    carried(
      "Copying",
      { direction: "upload", source, folder, paths },
      {
        from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
        to: folder,
        items: paths.length,
      },
    );

  const actions = {
    transfer,

    open(item: FileItem) {
      const inside = placeInside(item, here());
      if (inside) return store.getState().go(inside);
      if (deps.pick) return deps.pick([item]);
      if (item.found?.atMs !== undefined) return store.getState().setQuick(item);
      const source = item.source;
      if (source.kind === "disk") {
        const path = source.entry.path;
        return opened(item, async (confirmed) => {
          await disk.open([path], confirmed);
          void disk.noteRecent(path).catch(() => undefined);
        });
      }
      if (source.kind === "project") store.getState().setQuick(item);
      if (source.kind === "source")
        return opened(item, async (confirmed) => {
          const copy = await openRemote(item);
          await disk.open([copy], confirmed);
        });
    },

    openWith(item: FileItem, app: string) {
      const path = localPath(item);
      if (path) opened(item, (confirmed) => disk.openWith(path, app, confirmed));
    },

    rename(item: FileItem) {
      const adapter = adapterFor(item);
      if (!adapter.canRename || !adapter.rename) return;
      const rename = adapter.rename;
      ask().name({
        title: `Rename ${item.folder ? "folder" : "file"}`,
        initial: item.name,
        onConfirm: async (name) => {
          if (name === item.name) return;
          const done = async (replace: boolean) => {
            const renamed = await rename(item, name, replace);
            deps.changed();
            select([renamed]);
          };
          try {
            await done(false);
          } catch (cause) {
            const taken = existing(cause);
            if (!taken) throw cause;
            void ask().confirm({
              title: `Replace “${taken}”?`,
              what: "The one already in this folder moves to the Trash.",
              confirmLabel: "Replace",
              onConfirm: () => done(true),
            });
          }
        },
      });
    },

    create(kind: "folder" | "file") {
      const place = here();
      if (!canCreateIn(place, granted)) return;
      ask().name({
        title: kind === "folder" ? "New folder" : "New file",
        initial: kind === "folder" ? "untitled folder" : "untitled.txt",
        confirmLabel: "Create",
        onConfirm: async (name) => {
          const made = await createIn(place, kind, name, granted);
          deps.changed();
          select([made]);
        },
      });
    },

    duplicate(items: FileItem[]) {
      const paths = pathsOf(items);
      void guard(async () => {
        const made = granted
          ? await disk.duplicate(paths)
          : await Promise.all(paths.map(async (path) => (await filesAPI.duplicate(path)).path));
        select(made);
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
        if (!to) return;
        const result = await deps.run("Exporting", (opId) => disk.exportArchive(from, to, opId), {
          from: item.name,
          to,
          items: 1,
          queuedNatively: true,
        });
        failures(result.failed, "be exported");
      }, "Couldn't export.");
    },

    compress(items: FileItem[]) {
      const paths = pathsOf(items);
      if (!paths.length) return;
      const where = {
        from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
        to: parentOf(paths[0]),
        items: paths.length,
      };
      void guard(
        async () =>
          select([await deps.run("Compressing", (opId) => disk.compress(paths, opId), where)]),
        "Couldn't zip.",
      );
    },

    extract(item: FileItem) {
      const path = localPath(item);
      if (path)
        void guard(
          async () =>
            select([
              await deps.run("Expanding", (opId) => disk.extract(path, opId), {
                from: path,
                to: parentOf(path),
                items: 1,
              }),
            ]),
          "Couldn't expand.",
        );
    },

    makeAlias(item: FileItem) {
      const path = localPath(item);
      if (path)
        void guard(async () => select([await disk.makeLink(path)]), "Couldn't make an alias.");
    },

    tag(items: FileItem[], tag: FinderTag, on: boolean) {
      void guard(
        () =>
          Promise.all(
            items.flatMap((item) => {
              const rest = item.tags.filter((other) => other.name !== tag.name);
              const next = on ? [...rest, tag] : rest;
              if (item.source.kind === "source")
                return [sourcesAPI.setTags(item.source.source, [item.source.stat.path], next)];
              const path = localPath(item);
              if (!path) return [];
              return [disk.setTags([path], next)];
            }),
          ),
        "Couldn't change the tags.",
      );
    },

    sendTo(items: FileItem[], computer: { device: string; name: string }) {
      const paths = pathsOf(items);
      if (!paths.length) return;
      void carried(
        `Sending to ${computer.name}`,
        { direction: "send", device: computer.device, computer: computer.name, paths },
        {
          from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
          to: computer.name,
          items: paths.length,
        },
      );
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
          actions.tag(items, tag, true);
          refreshPlaces();
        },
      });
    },

    star(items: FileItem[], on: boolean) {
      void guard(() => disk.star(pathsOf(items), on), on ? "Couldn't star." : "Couldn't unstar.");
    },

    clip(items: FileItem[], cut: boolean) {
      const paths = pathsOf(items);
      if (!paths.length) return;
      store.getState().setCut(cut ? items.map((item) => item.id) : []);
      const done = granted ? disk.copyToClipboard(paths, cut) : filesAPI.clipboardSetFiles(paths);
      void done.catch((cause) => fail(cause, "Couldn't copy."));
    },

    async paste() {
      const folder = placeFolder(here());
      if (!folder || !canPasteIn(here(), granted)) return;
      if (!granted) {
        await filesAPI.pasteClipboard(folder).then(
          (result) => {
            select(result.created.map((made) => made.path));
            if (result.failed.length)
              notify({
                message: `${countText(result.failed.length)} couldn't be pasted.`,
                tone: "error",
              });
          },
          (cause) => fail(cause, "Couldn't paste."),
        );
        return deps.changed();
      }
      const clip = await disk.clipboard().catch(() => null);
      if (clip?.paths.length) await transfer(clip.cut ? "move" : "copy", clip.paths, folder);
      if (clip?.cut) store.getState().setCut([]);
    },

    copyPath(items: FileItem[]) {
      const pathOf = (item: FileItem) => localPath(item) ?? item.name;
      void navigator.clipboard
        .writeText(items.map(pathOf).join("\n"))
        .catch((cause) => fail(cause, "Couldn't copy the path."));
    },

    reveal(item: FileItem) {
      void adapterFor(item)
        .reveal?.(item)
        .catch((cause) => fail(cause, "Couldn't show it."));
    },

    async trash(items: FileItem[]) {
      if (!items.length) return;
      await guard(async () => {
        const failed: Failure[] = [];
        const groups = new Map<FileSourceAdapter, FileItem[]>();
        for (const item of items) {
          const adapter = adapterFor(item);
          if (adapter.canTrash) groups.set(adapter, [...(groups.get(adapter) ?? []), item]);
        }
        for (const [adapter, group] of groups)
          if (adapter.trash) failed.push(...(await adapter.trash(group)));
        failures(failed, "be moved to the Trash");
      }, "Couldn't move it to the Trash.");
    },

    deleteNow(items: FileItem[]) {
      const paths = pathsOf(items);
      if (!paths.length || !granted) return;
      void ask().confirm({
        title: `Delete ${titleFor(items)} immediately?`,
        what: "It skips the Trash. You can't undo this.",
        onConfirm: async () => {
          try {
            const failed = await deps.run("Deleting", (opId) => disk.deleteNow(paths, opId), {
              from: paths.length === 1 ? paths[0] : parentOf(paths[0]),
              items: paths.length,
            });
            if (failed.length) throw new Error(failed[0].error);
          } finally {
            deps.changed();
          }
        },
      });
    },

    putBack(items: FileItem[]) {
      void guard(async () => {
        const failed: Failure[] = [];
        for (const [adapter, group] of bySource(items))
          if (adapter.restore) failed.push(...(await adapter.restore(group)));
        failures(failed, "be put back");
      }, "Couldn't put it back.");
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

    async drop(
      items: FileItem[],
      target: { dir: string } | { source: string; path: string },
      copy: boolean,
    ) {
      if ("source" in target) {
        const paths = pathsOf(items);
        if (paths.length) await fromHere(target.source, target.path, paths);
        return;
      }
      await intoHere(items, target.dir);
      const paths = pathsOf(items);
      if (!paths.length) return;
      return transfer(copy ? "copy" : "move", paths, target.dir);
    },

    dropInto(folder: FilesPlace, dropped: FileItem[], copy: boolean) {
      if (folder.kind === "source" && folder.writable)
        void actions.drop(dropped, { source: folder.source, path: folder.path }, copy);
      else if (folder.kind === "disk" || folder.kind === "project")
        void actions.drop(dropped, { dir: folder.path }, copy);
    },

    batchRename(items: FileItem[]) {
      ask().batchRename(pathsOf(items), (created) => {
        deps.changed();
        select(created);
      });
    },

    compare(items: FileItem[]) {
      const [left, right] = pathsOf(items);
      if (left && right) ask().compare(left, right);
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
      if (path) ask().attributes(path);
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

    lend(item: FileItem) {
      if (!item.folder) return;
      const path = localPath(item);
      if (path) return ask().lend(path);
      if (item.source.kind !== "source") return;
      const at = item.source;
      const source = usePlacesStore
        .getState()
        .sourcePlaces?.sources.find((each) => each.id === at.source);
      if (source) ask().lend(`${sourceUri(source)}/${at.stat.path}`.replace(/\/+$/, ""));
    },

    goToFolder(home: string | undefined) {
      if (!granted) return;
      ask().name({
        title: "Go to folder",
        initial: placeFolder(here()) ?? home ?? "",
        confirmLabel: "Go",
        fieldLabel: "Folder",
        onConfirm: async (typed) => {
          const path =
            typed === "~"
              ? home
              : typed.startsWith("~/") && home
                ? childOf(home, typed.slice(2))
                : typed;
          if (!path) throw new Error("Write the folder's full path.");
          const info = await disk.info(path).catch(() => null);
          if (!info) throw new Error("There's no folder there.");
          if (info.entry.kind !== "folder") throw new Error(`${info.entry.name} isn't a folder.`);
          store.getState().go({ kind: "disk", path: info.entry.path });
        },
      });
    },
  };
  return actions;
}

export type FileActions = ReturnType<typeof createFileActions>;
