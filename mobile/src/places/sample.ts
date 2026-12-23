import type { RemoteExpected, RemoteFailure, RemoteFileJob, RemoteItem } from "@misty/work/files/remote_files";
import { firstPart, type Carrier } from "@misty/work/files/remote_transfers";
import type { HostTransport } from "@misty/work/host/host_requests";
import { File } from "expo-file-system";
import { contentsOf, keptFile } from "@/library/contents";
import { computers as workComputers } from "@/model/sample";
import { addSamples } from "@/model/sample_transport";
import type { Computer } from "./computer_source";
import { pictured } from "./file_words";
import {
  childOf, copyName, entryOf, itemAt, itemsIn, parentOf, putIn, sampleDisk, sampleFailure, takeOut, under, weigh, type SampleDisk, type SampleItem,
} from "./sample_disk";
import { samplePictures } from "./sample_pictures";

// Invented computers for designing the screens, answering in the shapes real ones do. Delete this file
// when the phone's sign-in engine lands, and give `sampleCarrier`'s users the engine's carrier.

/** One computer for each thing that can keep its files away, by the code it answers with. */
const states: [Computer, string][] = [
  [{ id: "studio", name: "Studio Mac" }, "device_waiting"],
  [{ id: "office", name: "Office iMac" }, "app_closed"],
  [{ id: "living", name: "Living room Mac" }, "files_off"],
  [{ id: "old", name: "Old MacBook" }, "off"],
  [{ id: "laptop", name: "Work laptop" }, "device_refused"],
  [{ id: "desk", name: "Desk PC" }, "two_factor_required"],
  [{ id: "shop", name: "Shop computer" }, "timeout"],
];
/** Studio Mac says yes when it is asked for the fourth time. */
const asksBeforeYes = 3;

export const sampleComputers: Computer[] = [...workComputers.map(({ id, name }) => ({ id, name })), ...states.map(([computer]) => computer)];

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const disks = new Map<string, SampleDisk>();
const diskOf = (id: string) => {
  if (!disks.has(id)) disks.set(id, sampleDisk(id === "studio" ? "mini" : id));
  return disks.get(id)!;
};

/** What a job made, by its full paths, and what went wrong with the rest. */
type Ending = { created: string[]; error?: string };
type Job = RemoteFileJob & { computer: string; began: number; lasts: number; act?: () => Ending };
const jobs = new Map<string, Job>();
type Transfer = { /** The part that comes next. */ next: number; from?: string; to?: string; sends?: SampleItem; arrived?: (uri: string) => Promise<void>; ended?: boolean };
const transfers = new Map<string, Transfer>();
const trash = new Map<string, { computer: string; from: string; item: SampleItem }>();
const asks = new Map<string, number>();
let made = 0;

/** How long a computer would take, kept short enough to watch. */
const lasting = (bytes: number) => Math.min(20_000, 900 + bytes / 200_000);

function addJob(computer: string, total: number, act?: () => Ending) {
  const id = `job-${++made}`;
  jobs.set(id, { id, computer, state: "running", done: 0, total, began: Date.now(), lasts: lasting(total), act });
  return id;
}

function jobNow(id: string): RemoteFileJob[] {
  const job = jobs.get(id);
  if (!job) return [];
  if (job.state === "running" && job.act) {
    const part = Math.min(1, (Date.now() - job.began) / job.lasts);
    job.done = Math.round(job.total * part);
    if (part === 1) {
      const { created, error } = job.act();
      Object.assign(job, { state: error ? "failed" : "completed", created, error });
    }
  }
  const { state, done, total, error, code, created } = job;
  return [{ id, state, done, total, error, code, created }];
}

type Args = Record<string, unknown>;
const text = (args: Args, key: string) => String(args[key] ?? "");
const list = (args: Args, key: string) => (args[key] ?? []) as string[];
const real = (item: SampleItem) => item.bytes ?? item.size;

/** Does something for each path, and goes on after one that fails, as a computer does. */
function eachOf(paths: readonly string[], act: (path: string) => string | undefined): Ending {
  const ending: Ending = { created: [] };
  for (const path of paths) {
    try {
      ending.created.push(...[act(path) ?? []].flat());
    } catch (error) {
      ending.error ??= error instanceof Error ? error.message : "It couldn't be copied.";
    }
  }
  return ending;
}

/** What is replaced goes to the computer's Trash, as what is removed does. */
const toTrash = (computer: string) => (item: SampleItem, from: string) => void trash.set(`trash-${++made}`, { computer, from, item });

/** What an item is with all that is in it, so that any change shows. */
const markOf = (item: SampleItem) => JSON.stringify([item.name, item.size, item.modifiedMs, ...[...under(item, "")].map(([one, path]) => [path, one.size, one.modifiedMs])]);

/** Does what it can of a list, and says what went wrong with the rest. */
function eachTried<T>(paths: readonly string[], act: (path: string) => T) {
  const [done, failed]: [T[], RemoteFailure[]] = [[], []];
  for (const path of paths) {
    try {
      done.push(act(path));
    } catch (error) {
      const { code, message } = error as { code?: string; message: string };
      failed.push({ path, error: message, ...(code && code !== "failed" ? { code } : {}) });
    }
  }
  return { done, failed };
}

const operations: Record<string, (computer: string, disk: SampleDisk, args: Args) => unknown> = {
  "files.hello": (computer, { home, places }) => ({ name: sampleComputers.find(({ id }) => id === computer)?.name, platform: "macos", home, places }),
  "files.list": (_, disk, args) => {
    const path = text(args, "path");
    const entries = itemsIn(disk, path).map((item) => entryOf(item, childOf(path, item.name))).filter((entry) => args.hidden === true || !entry.hidden);
    const { most = 20_000 } = itemAt(disk, path);
    return { path, truncated: entries.length > most, entries: entries.slice(0, most) };
  },
  "files.info": (_, disk, args) => {
    const path = text(args, "path");
    return { entry: entryOf(itemAt(disk, path), path), kindLabel: "", parent: parentOf(path), permissions: "rw-r--r--", ownedByYou: true };
  },
  "files.folder_size": (_, disk, args) => {
    const all = [...under(itemAt(disk, text(args, "path")), "")];
    return { bytes: all.reduce((sum, [item]) => sum + item.size, 0), items: all.length };
  },
  "files.thumbnail": (_, disk, args) => {
    const path = text(args, "path");
    const entry = entryOf(itemAt(disk, path), path);
    const looks = /^(jpg|png|mp4)$/.test(entry.ext ?? "") && pictured({ ...entry, folder: false, modifiedAt: 0 });
    return looks ? { mime: "image/jpeg", data: samplePictures[[...entry.name].reduce((sum, letter) => sum + letter.charCodeAt(0), 0) % samplePictures.length] } : null;
  },
  "files.find": (_, disk, args) => {
    const words = text(args, "query").toLowerCase();
    const found = [...under(disk.root, "/")].filter(([item]) => item.name.toLowerCase().includes(words)).slice(0, Number(args.limit));
    return { state: "ready", items: found.map(([item, path]) => entryOf(item, path)) };
  },
  "files.create_folder": (_, disk, args) => {
    const [into, name] = [text(args, "dir"), text(args, "name")];
    if (itemsIn(disk, into).some((item) => item.name === name)) throw sampleFailure("failed", `“${name}” is already here.`);
    itemsIn(disk, into).push({ name, size: 0, modifiedMs: Date.now(), items: [] });
    return entryOf(itemAt(disk, childOf(into, name)), childOf(into, name));
  },
  "files.rename": (_, disk, args) => {
    const [path, name] = [text(args, "path"), text(args, "name")];
    const item = itemAt(disk, path);
    if (itemsIn(disk, parentOf(path)).some((other) => other !== item && other.name === name)) throw sampleFailure("failed", `“${name}” is already here.`);
    item.name = name;
    return entryOf(item, childOf(parentOf(path), name));
  },
  "files.marks": (_, disk, args) =>
    list(args, "paths").map((path) => {
      try {
        return { path, mark: markOf(itemAt(disk, path)) };
      } catch {
        return { path, mark: null };
      }
    }),
  "files.trash": (computer, disk, args) => {
    const { done, failed } = eachTried(list(args, "paths"), (path) => {
      if ("mark" in args && args.mark !== markOf(itemAt(disk, path))) throw sampleFailure("changed", "It changed since, so it was left where it is.");
      const item = takeOut(disk, path);
      const id = `trash-${++made}`;
      trash.set(id, { computer, from: path, item });
      const { kind, size, name } = entryOf(item, path);
      return { id, name, originalPath: path, trashedPath: `/Users/you/.Trash/${name}`, trashedAt: Date.now(), kind, size };
    });
    return { trashed: done, failed };
  },
  "files.put_back": (computer, disk, args) => {
    const [back, gone, failed]: [string[], string[], RemoteFailure[]] = [[], [], []];
    const created = list(args, "ids").flatMap((id) => {
      const kept = trash.get(id);
      trash.delete(id);
      const path = kept?.computer === computer ? putIn(disk, parentOf(kept.from), kept.item, "keep_both") : undefined;
      (path ? back : gone).push(id);
      if (!path) failed.push({ path: kept?.from ?? id, error: "It isn't in the Trash any more." });
      return path ?? [];
    });
    return { created, back, gone, failed };
  },
  "files.duplicate": (_, disk, args) => {
    const { done, failed } = eachTried(list(args, "paths"), (path) => {
      const item = itemAt(disk, path);
      const beside = itemsIn(disk, parentOf(path));
      return putIn(disk, parentOf(path), { ...item, name: copyName(item.name, new Set(beside.map(({ name }) => name)), Boolean(item.items)) }, "keep_both");
    });
    return { created: done, failed };
  },
  "files.conflicts": (_, disk, args) => {
    const dir = text(args, "dir");
    const there = itemsIn(disk, dir);
    return list(args, "sources").flatMap((source) => {
      const existing = parentOf(source) === dir ? undefined : there.find((item) => item.name === itemAt(disk, source).name);
      return existing ? [{ source, existing: entryOf(existing, childOf(dir, existing.name)) }] : [];
    });
  },
  "files.transfer": (computer, disk, args) => {
    const paths = list(args, "paths");
    const sizes = paths.map((path) => weigh(itemAt(disk, path)));
    const into = text(args, "into");
    const act = (path: string) => {
      if (into === path || into.startsWith(`${path}/`)) throw sampleFailure("failed", "A folder can't go inside itself.");
      const item = itemAt(disk, path);
      if (item.busy) {
        item.busy--;
        throw sampleFailure("failed", `“${item.name}” is open in another app there. Close it, then try again.`);
      }
      // What is there already stays where it is, and isn't named as something new.
      if (args.move && parentOf(path) === into) return undefined;
      const beside = itemsIn(disk, into);
      if (parentOf(path) !== into) return putIn(disk, into, args.move ? takeOut(disk, path) : item, text(args, "conflict"), toTrash(computer));
      return putIn(disk, into, { ...item, name: copyName(item.name, new Set(beside.map(({ name }) => name)), Boolean(item.items)) }, "keep_both");
    };
    return { jobs: paths.map((path, index) => addJob(computer, sizes[index]!, () => eachOf([path], act))) };
  },
  "files.jobs": (_computer, _disk, args) => list(args, "ids").flatMap(jobNow),
  "files.job_stop": (_computer, _disk, args) => {
    for (const id of list(args, "ids")) {
      const job = jobs.get(id);
      if (job?.state === "running") job.state = "cancelled";
    }
    return {};
  },
  "files.send": (computer, disk, args): RemoteItem & { job: string } => {
    const transfer = transfers.get(text(args, "transfer"));
    if (!transfer || transfer.from !== computer) throw sampleFailure("failed", "Another computer was asked to send this.");
    const item = itemAt(disk, text(args, "path"));
    transfer.sends = item;
    if (item.restless) setTimeout(() => (item.modifiedMs = Date.now()), 4000);
    return { name: item.name, folder: Boolean(item.items), size: transfer.to ? item.size : real(item), modified_ms: Math.round(item.modifiedMs), job: "" };
  },
  "files.receive": (computer, disk, args) => {
    const transfer = transfers.get(text(args, "transfer"));
    if (!transfer || transfer.to !== computer) throw sampleFailure("failed", "Another computer was asked to take this.");
    const [into, conflict] = [text(args, "into"), text(args, "conflict")];
    itemsIn(disk, into);
    const expected = args.expected as RemoteExpected | undefined;
    const changed = () => {
      if (!expected) return false;
      const now = itemsIn(disk, into).find((item) => item.name === text(args, "name"));
      return now?.size !== expected.size || Math.round(now.modifiedMs) !== expected.modified_ms;
    };
    if (changed()) throw sampleFailure("changed");
    const { sends } = transfer;
    if (sends) return { job: addJob(computer, weigh(sends), () => eachOf([into], () => putIn(disk, into, sends, conflict, toTrash(computer)))) };
    const job = addJob(computer, Number(args.size));
    transfer.arrived = async (uri) => {
      const kept = keptFile(text(args, "name"));
      await new File(uri).copy(kept);
      if (changed()) return void Object.assign(jobs.get(job)!, { state: "failed", error: "The file changed in the meantime.", code: "changed" });
      const item = { name: text(args, "name"), size: kept.size, modifiedMs: Number(args.modified_ms), source: kept.uri };
      const path = putIn(disk, into, item, conflict, toTrash(computer));
      Object.assign(jobs.get(job)!, { state: "completed", done: kept.size, created: path ? [path] : [] });
    };
    return { job };
  },
};

function refuse(computer: string) {
  const code = workComputers.some(({ id, online }) => id === computer && !online) ? "asleep" : states.find(([{ id }]) => id === computer)?.[1];
  if (!code) return;
  const count = (asks.get(computer) ?? 0) + 1;
  asks.set(computer, count);
  if (code === "device_waiting" && count > asksBeforeYes) return;
  throw sampleFailure(code);
}

const transport: HostTransport = {
  request: async <T>(computer: string, op: string, args: Args = {}) => {
    await pause(op === "files.thumbnail" ? 120 : 260);
    if (computer === "shop") await pause(2500);
    refuse(computer);
    const act = operations[op];
    if (!act) throw sampleFailure("op_not_allowed");
    return act(computer, diskOf(computer), args) as T;
  },
  stream: () => Promise.reject(new Error("The sample computers have no live connection.")),
};
addSamples("files.", transport);

const openTransfer = (id: string) => {
  const transfer = transfers.get(id);
  if (!transfer) throw sampleFailure("unknown_transfer");
  if (transfer.ended) throw sampleFailure("stopped");
  return transfer;
};

/** Parts count from 0 and come in order. Only the last one can be asked for again. */
function takePart(transfer: Transfer, part: number) {
  if (part !== transfer.next && part !== transfer.next - 1) throw sampleFailure("wrong_part", "That part isn't the next one.");
  transfer.next = part + 1;
}

/** Pretends to move bytes for a while, in the steps an engine would report. */
async function travel(id: string, bytes: number, lasts: number, moved: (bytes: number) => void) {
  const steps = Math.ceil(lasts / 150);
  for (let step = 1; step <= steps; step++) {
    await pause(150);
    openTransfer(id);
    moved(Math.round((bytes * step) / steps));
  }
}

/** Stands in for the engine: it copies the sample files on this phone and sends nothing anywhere. */
export const sampleCarrier: Carrier = {
  start: async (ends) => {
    const id = `transfer-${++made}`;
    transfers.set(id, { ...ends, next: firstPart });
    return id;
  },
  take: async ({ transfer, part, to }, moved) => {
    const item = openTransfer(transfer).sends;
    if (!item) throw sampleFailure("waiting");
    takePart(openTransfer(transfer), part);
    await travel(transfer, real(item), lasting(item.size), moved);
    const file = new File(to);
    if (item.source === undefined) await file.write(item.text ?? "");
    else await new File(await contentsOf({ version: 1, size: item.size, savedBy: "", at: 0, source: item.source })).copy(file, { overwrite: true });
    return { size: file.size, hash: `size-${file.size}` };
  },
  send: async ({ transfer, part, from, size, hash }, moved) => {
    takePart(openTransfer(transfer), part);
    await travel(transfer, size, lasting(size), moved);
    if (hash) await openTransfer(transfer).arrived?.(from);
  },
  hash: async (file) => `size-${new File(file).size}`,
  end: async (id) => {
    const transfer = transfers.get(id);
    if (transfer) transfer.ended = true;
  },
};
