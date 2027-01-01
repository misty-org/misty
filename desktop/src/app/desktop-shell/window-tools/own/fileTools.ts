import {
  type AlbumItemRef,
  albumsAPI,
  disk,
  type JobRow,
  type ShownItem,
  sourcesAPI,
  type SyncRule,
} from "@features/files/access";
import { dateOf, text, type Input } from "@app/desktop-shell/window-tools/hub/shared";

const DUPLICATES_SHOWN = 50;
const SIZES_SHOWN = 100;

interface Place {
  storageId?: string;
  path: string;
}

const placesIn = (value: unknown) => (Array.isArray(value) ? (value as Place[]) : []);

const albumItem = ({ storageId, path }: Place): AlbumItemRef =>
  storageId ? { kind: "place", source: storageId, path } : { kind: "disk", path };

const shownItem = (item: ShownItem) =>
  item.kind === "disk"
    ? { path: item.entry.path, name: item.entry.name }
    : { storageId: item.source, path: item.stat.path, name: item.stat.name };

const shownJob = ({ id, kind, label, status, progress, error, ...job }: JobRow) => ({
  id,
  kind,
  label,
  status,
  ...(progress ? { progress } : {}),
  ...(error ? { error } : {}),
  startedAt: dateOf(job.createdAt),
  finishedAt: dateOf(job.finishedAt),
});

const shownRule = (rule: SyncRule) => ({
  id: rule.id,
  from: { storageId: rule.fromSource, path: rule.fromPath },
  to: { storageId: rule.toSource, path: rule.toPath },
  lastRun: dateOf(rule.lastRun),
  lastCopied: rule.lastCopied,
  ...(rule.lastError ? { problem: rule.lastError } : {}),
});

async function jobControl(input: Input) {
  const op = text(input.op);
  if (op === "clear_finished") {
    await disk.clearFinishedJobs();
    return { cleared: true };
  }
  const id = text(input.jobId);
  if (!id) throw new Error("Say which work with jobId, from jobs_list.");
  const act = { pause: disk.pauseJob, resume: disk.resumeJob, cancel: disk.cancelJob }[op];
  if (!act) throw new Error("Say pause, resume, cancel or clear_finished with op.");
  await act(id);
  return { id, op };
}

export const fileTools = {
  "jobs.list": async () => ({ jobs: (await disk.jobs()).map(shownJob) }),
  "jobs.control": jobControl,

  "albums.list": async () => ({
    albums: (await albumsAPI.list()).map(({ id, name, count }) => ({ id, name, count })),
  }),
  "albums.items": async (input: Input) => ({
    items: (await albumsAPI.items(text(input.albumId))).map(shownItem),
  }),
  "albums.save": async (input: Input) => {
    const id = text(input.albumId);
    const name = text(input.name);
    if (!id) return { id: await albumsAPI.create(name), name };
    await albumsAPI.rename(id, name);
    return { id, name };
  },
  "albums.add": async (input: Input) => {
    const items = placesIn(input.items).map(albumItem);
    await albumsAPI.add(text(input.albumId), items);
    return { added: items.length };
  },
  "albums.take_out": async (input: Input) => {
    const items = placesIn(input.items).map(albumItem);
    await albumsAPI.take(text(input.albumId), items);
    return { takenOut: items.length };
  },
  "albums.delete": async (input: Input) => {
    await albumsAPI.remove(text(input.albumId));
    return { deleted: true };
  },

  "copies.duplicates": async (input: Input) => {
    const sets = await sourcesAPI.duplicates();
    const shown = sets
      .toSorted((a, b) => b.size * (b.copies.length - 1) - a.size * (a.copies.length - 1))
      .slice(0, Number(input.limit) || DUPLICATES_SHOWN);
    return {
      found: sets.length,
      duplicates: shown.map(({ size, copies }) => ({
        bytes: size,
        copies: copies.map(({ source, sourceName, path }) => ({
          storageId: source,
          storage: sourceName,
          path,
        })),
      })),
    };
  },
  "copies.sizes": async (input: Input) => {
    const parts = await sourcesAPI.sizeTree(text(input.storageId), text(input.path));
    return { parts: parts.toSorted((a, b) => b.bytes - a.bytes).slice(0, SIZES_SHOWN) };
  },
  "copies.trash": async (input: Input) => {
    const copyOf = ({ storageId, path }: Place) => {
      if (!storageId)
        throw new Error("Each copy needs its storageId, as copies_duplicates gives it.");
      return { source: storageId, path };
    };
    const items = placesIn(input.items).map(copyOf);
    const { failed, cancelled } = await sourcesAPI.trashDuplicates(
      copyOf(input.keep as Place),
      items,
    );
    if (cancelled) throw new Error("The owner said no, so nothing was moved.");
    return { trashed: items.length - failed.length, ...(failed.length ? { failed } : {}) };
  },

  "syncs.list": async () => ({ syncs: (await sourcesAPI.syncRules()).map(shownRule) }),
  "syncs.add": async (input: Input) =>
    shownRule(
      await sourcesAPI.syncAdd(
        text(input.from),
        text(input.fromPath),
        text(input.to),
        text(input.toPath),
      ),
    ),
  "syncs.run": async (input: Input) => {
    await sourcesAPI.syncRun(text(input.syncId));
    return { started: true, note: "jobs_list says how it goes." };
  },
  "syncs.remove": async (input: Input) => {
    await sourcesAPI.syncRemove(text(input.syncId));
    return { removed: true };
  },
};
