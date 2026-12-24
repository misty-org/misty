import type { RemoteExpected, RemoteFailure, RemoteFileJob, RemoteItem } from "@misty/work/files/remote_files";
import { firstPart, type Carrier } from "@misty/work/files/remote_transfers";
import { setHostTransport, type HostTransport } from "@misty/work/host/host_requests";
import { File } from "expo-file-system";
import { keptFile } from "@/library/contents";
import type { Computer } from "../computer_source";
import { freeName, pictured } from "../file_words";

type MockItem = {
  name: string;
  modifiedMs: number;
  size: number;
  source?: string;
  text?: string;
  bytes?: number;
  items?: MockItem[];
  closed?: boolean;
  restless?: boolean;
  busy?: number;
  most?: number;
  tags?: { name: string; color: number }[];
};

type MockDisk = {
  home: string;
  places: { name: string; path: string; kind: string }[];
  root: MockItem;
};

const mockFailure = (code: string, message = code) => Object.assign(new Error(message), { code });
const hours = (count: number) => Date.now() - count * 3_600_000;
const folder = (name: string, items: MockItem[], age = 30): MockItem => ({ name, items, size: 0, modifiedMs: hours(age) });
const fileItem = (name: string, age: number, more: Partial<MockItem> = {}): MockItem => ({
  name,
  size: 0,
  bytes: 0,
  modifiedMs: hours(age),
  ...more,
});
const textItem = (name: string, words: string, age: number, more: Partial<MockItem> = {}): MockItem => ({
  name,
  text: words,
  size: words.length,
  bytes: words.length,
  modifiedMs: hours(age),
  ...more,
});

const months = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

const macbook = (): MockDisk => ({
  home: "/Users/you",
  places: [
    { name: "Home", path: "/Users/you", kind: "home" },
    { name: "Desktop", path: "/Users/you/Desktop", kind: "desktop" },
    { name: "Documents", path: "/Users/you/Documents", kind: "documents" },
    { name: "Downloads", path: "/Users/you/Downloads", kind: "downloads" },
    { name: "Backup drive", path: "/Volumes/Backup drive", kind: "drive" },
  ],
  root: folder("", [
    folder("Users", [
      folder("you", [
        folder("Desktop", [
          fileItem("Winter launch plan.docx", 2, { tags: [{ name: "Important", color: 6 }, { name: "Shop", color: 4 }] }),
          fileItem("Launch review.pptx", 20),
          fileItem("Screenshot 2026-12-21 at 10.42.17 of the checkout page with the German prices, the discount and the shipping estimate.png", 26),
          fileItem("Winter stock.xlsx", 5),
        ], 2),
        folder("Documents", [
          folder("Boards", [fileItem("Checkout flow.canvas", 140), fileItem("Homepage sketch.excalidraw", 150)], 140),
          { ...folder("Contracts", [fileItem("Lease.pdf", 900), fileItem("Supplier agreement.docx", 700)], 700), tags: [{ name: "Green", color: 2 }] },
          folder("Empty folder", [], 48),
          folder("Invoices", months.map((month, index) => fileItem(`${index + 1} ${month}.pdf`, (12 - index) * 720)), 28),
          textItem("Meeting notes.md", "# Monday\n\nThe German prices are wrong on the last page. Lena looks into it.\n\n- Ask Marcus about the stock\n- Move the photo day to Thursday\n", 3, { restless: true }),
          { ...folder("Receipts", Array.from({ length: 900 }, (_, index) => fileItem(`Receipt ${index + 1}.pdf`, 60 + index)), 60), most: 400 },
          fileItem("Release notes.md", 23),
          fileItem("Restock requests.csv", 99, { size: 2_729, bytes: 2_729 }),
          fileItem("Returns policy.docx", 220),
          fileItem("Size guide.docx", 290),
        ], 3),
        folder("Downloads", [
          { name: "Fonts.zip", size: 48_300_000, bytes: 0, text: "", modifiedMs: hours(52), busy: 1 },
          fileItem("December postage.pdf", 28),
          fileItem("order-20391.json", 95),
          { name: "Printer driver 14.2.dmg", size: 312_000_000, bytes: 0, text: "", modifiedMs: hours(1200) },
        ], 28),
        folder("Movies", [
          fileItem("Blanket close-ups.mp4", 50),
          fileItem("Photo day, all of it.mp4", 74, { size: 3_840_000_000 }),
        ], 50),
        folder("Pictures", [
          folder("Site photos", Array.from({ length: 2000 }, (_, index) => fileItem(`IMG_${String(index + 1).padStart(4, "0")}.jpg`, 74 + index / 40)), 74),
          fileItem("Winter palette.jpg", 74),
        ], 74),
        folder("Private", [], 400),
        textItem(".zshrc", 'alias shop="cd ~/Projects/storefront"\n', 700),
        folder("Projects", [
          folder("storefront", [
            folder("src", [
              textItem("cart.ts", 'import { taxFor } from "./tax";\n\nexport type Line = { price: number; count: number };\n', 6),
              textItem("tax.ts", "const rates: Record<string, number> = { de: 0.19, fr: 0.2, nl: 0.21 };\n", 6),
            ], 6),
            textItem(".env.example", "SHOP_NAME=storefront\n", 200),
            textItem("package.json", '{\n  "name": "storefront",\n  "version": "2.4.0",\n  "private": true\n}\n', 30),
            textItem("README.md", "# Storefront\n\nThe shop's website. Run `npm start` to see it on this computer.\n", 200),
          ], 6),
        ], 6),
      ], 2),
    ]),
    folder("Volumes", [folder("Backup drive", [folder("2025", [fileItem("Photos 2025.mp4", 8000, { size: 18_600_000_000 })], 8000)], 8000)]),
  ]),
});

const mini = (): MockDisk => ({
  home: "/Users/you",
  places: [
    { name: "Home", path: "/Users/you", kind: "home" },
    { name: "Documents", path: "/Users/you/Documents", kind: "documents" },
  ],
  root: folder("", [
    folder("Users", [
      folder("you", [
        folder("Backups", [fileItem("Winter stock, November.xlsx", 900)], 900),
        folder("Documents", [fileItem("Ridge walk.docx", 30), fileItem("Winter palette.jpg", 74)], 30),
      ], 30),
    ]),
  ]),
});

const empty = (): MockDisk => ({ home: "/", places: [], root: folder("", []) });

function buildDisk(id: string): MockDisk {
  const disk = id === "mbp" ? macbook() : id === "mini" ? mini() : empty();
  const secret = id === "mbp" ? findItem(disk, "/Users/you/Private") : undefined;
  if (secret) secret.closed = true;
  return disk;
}

const partsOf = (path: string) => path.split("/").filter(Boolean);
const nameOf = (path: string) => partsOf(path).at(-1) ?? "/";
const parentOf = (path: string) => `/${partsOf(path).slice(0, -1).join("/")}`;
const childOf = (path: string, name: string) => `/${[...partsOf(path), name].join("/")}`;

function findItem(disk: MockDisk, path: string): MockItem | undefined {
  let at: MockItem | undefined = disk.root;
  for (const name of partsOf(path)) at = at?.items?.find((item) => item.name === name);
  return at;
}

function itemAt(disk: MockDisk, path: string): MockItem {
  const found = findItem(disk, path);
  if (!found) throw mockFailure("failed", `“${nameOf(path)}” isn't there any more.`);
  return found;
}

function itemsIn(disk: MockDisk, path: string): MockItem[] {
  const { items, closed } = itemAt(disk, path);
  if (closed) throw mockFailure("failed", "macOS keeps this folder closed to Misty.");
  if (!items) throw mockFailure("failed", `“${nameOf(path)}” isn't a folder.`);
  return items;
}

const entryOf = (item: MockItem, path: string) => ({
  name: item.name,
  path,
  kind: item.items ? ("folder" as const) : ("file" as const),
  size: item.size,
  modifiedMs: Math.round(item.modifiedMs),
  createdMs: Math.round(item.modifiedMs),
  hidden: item.name.startsWith("."),
  tags: item.tags,
  ext: item.items ? undefined : /\.([^.]+)$/.exec(item.name)?.[1]?.toLowerCase(),
});

function* under(item: MockItem, path: string): Generator<[MockItem, string]> {
  if (item.closed) return;
  for (const child of item.items ?? []) {
    const at = childOf(path, child.name);
    yield [child, at];
    yield* under(child, at);
  }
}

const weigh = (item: MockItem): number => [...under(item, "")].reduce((sum, [child]) => sum + child.size, item.size);
const copyOf = (item: MockItem): MockItem => ({ ...item, items: item.items?.map(copyOf) });

function copyName(name: string, taken: ReadonlySet<string>, isFolder: boolean) {
  const [, stem = name, extension = ""] = (isFolder ? undefined : /^(.+?)(\.[^.]+)?$/.exec(name)) ?? [];
  let free = `${stem} copy${extension}`;
  for (let count = 2; taken.has(free); count++) free = `${stem} copy ${count}${extension}`;
  return free;
}

function putIn(
  disk: MockDisk,
  into: string,
  item: MockItem,
  conflict: string,
  toTrash?: (old: MockItem, path: string) => void,
): string | undefined {
  const items = itemsIn(disk, into);
  const same = items.findIndex((other) => other.name === item.name);
  if (same >= 0 && conflict === "skip") return undefined;
  if (same >= 0 && conflict === "replace") items.splice(same, 1).forEach((old) => toTrash?.(old, childOf(into, old.name)));
  const name = freeName(item.name, new Set(items.map((other) => other.name)), Boolean(item.items));
  items.push({ ...copyOf(item), name });
  return childOf(into, name);
}

function takeOut(disk: MockDisk, path: string): MockItem {
  const item = itemAt(disk, path);
  const items = itemsIn(disk, parentOf(path));
  items.splice(items.indexOf(item), 1);
  return item;
}

const workComputers: (Computer & { online: boolean })[] = [
  { id: "mbp", name: "MacBook Pro", online: true },
  { id: "mini", name: "Mac mini", online: true },
  { id: "tower", name: "Linux tower", online: false },
];

const states: [Computer, string][] = [
  [{ id: "studio", name: "Studio Mac" }, "device_waiting"],
  [{ id: "office", name: "Office iMac" }, "app_closed"],
  [{ id: "living", name: "Living room Mac" }, "files_off"],
  [{ id: "old", name: "Old MacBook" }, "off"],
  [{ id: "laptop", name: "Work laptop" }, "device_refused"],
  [{ id: "desk", name: "Desk PC" }, "two_factor_required"],
  [{ id: "shop", name: "Shop computer" }, "timeout"],
];
const asksBeforeYes = 3;

export const mockComputers: Computer[] = [
  ...workComputers.map(({ id, name }) => ({ id, name })),
  ...states.map(([computer]) => computer),
];

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const disks = new Map<string, MockDisk>();
const diskOf = (id: string) => {
  if (!disks.has(id)) disks.set(id, buildDisk(id === "studio" ? "mini" : id));
  return disks.get(id)!;
};

type Ending = { created: string[]; error?: string };
type Job = RemoteFileJob & { computer: string; began: number; lasts: number; act?: () => Ending };
const jobs = new Map<string, Job>();
type Transfer = {
  next: number;
  from?: string;
  to?: string;
  sends?: MockItem;
  arrived?: (uri: string) => Promise<void>;
  ended?: boolean;
};
const transfers = new Map<string, Transfer>();
const trash = new Map<string, { computer: string; from: string; item: MockItem }>();
const asks = new Map<string, number>();
let made = 0;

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
const realSize = (item: MockItem) => item.bytes ?? item.size;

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

const toTrash = (computer: string) => (item: MockItem, from: string) => void trash.set(`trash-${++made}`, { computer, from, item });
const markOf = (item: MockItem) =>
  JSON.stringify([item.name, item.size, item.modifiedMs, ...[...under(item, "")].map(([one, path]) => [path, one.size, one.modifiedMs])]);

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

const operations: Record<string, (computer: string, disk: MockDisk, args: Args) => unknown> = {
  "files.hello": (computer, { home, places }) => ({
    name: mockComputers.find(({ id }) => id === computer)?.name,
    platform: "macos",
    home,
    places,
  }),
  "files.list": (_, disk, args) => {
    const path = text(args, "path");
    const entries = itemsIn(disk, path)
      .map((item) => entryOf(item, childOf(path, item.name)))
      .filter((entry) => args.hidden === true || !entry.hidden);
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
    return looks ? { mime: "image/jpeg", data: "/9j/4AAQSkZJRgABAQAAAQABAAD/" } : null;
  },
  "files.find": (_, disk, args) => {
    const words = text(args, "query").toLowerCase();
    const found = [...under(disk.root, "/")].filter(([item]) => item.name.toLowerCase().includes(words)).slice(0, Number(args.limit));
    return { state: "ready", items: found.map(([item, path]) => entryOf(item, path)) };
  },
  "files.create_folder": (_, disk, args) => {
    const [into, name] = [text(args, "dir"), text(args, "name")];
    if (itemsIn(disk, into).some((item) => item.name === name)) throw mockFailure("failed", `“${name}” is already here.`);
    itemsIn(disk, into).push({ name, size: 0, modifiedMs: Date.now(), items: [] });
    return entryOf(itemAt(disk, childOf(into, name)), childOf(into, name));
  },
  "files.rename": (_, disk, args) => {
    const [path, name] = [text(args, "path"), text(args, "name")];
    const item = itemAt(disk, path);
    if (itemsIn(disk, parentOf(path)).some((other) => other !== item && other.name === name)) throw mockFailure("failed", `“${name}” is already here.`);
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
      if ("mark" in args && args.mark !== markOf(itemAt(disk, path))) throw mockFailure("changed", "It changed since, so it was left where it is.");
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
      return putIn(
        disk,
        parentOf(path),
        { ...item, name: copyName(item.name, new Set(beside.map(({ name }) => name)), Boolean(item.items)) },
        "keep_both",
      );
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
      if (into === path || into.startsWith(`${path}/`)) throw mockFailure("failed", "A folder can't go inside itself.");
      const item = itemAt(disk, path);
      if (item.busy) {
        item.busy--;
        throw mockFailure("failed", `“${item.name}” is open in another app there. Close it, then try again.`);
      }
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
    if (!transfer || transfer.from !== computer) throw mockFailure("failed", "Another computer was asked to send this.");
    const item = itemAt(disk, text(args, "path"));
    transfer.sends = item;
    if (item.restless) setTimeout(() => (item.modifiedMs = Date.now()), 4000);
    return {
      name: item.name,
      folder: Boolean(item.items),
      size: transfer.to ? item.size : realSize(item),
      modified_ms: Math.round(item.modifiedMs),
      job: "",
    };
  },
  "files.receive": (computer, disk, args) => {
    const transfer = transfers.get(text(args, "transfer"));
    if (!transfer || transfer.to !== computer) throw mockFailure("failed", "Another computer was asked to take this.");
    const [into, conflict] = [text(args, "into"), text(args, "conflict")];
    itemsIn(disk, into);
    const expected = args.expected as RemoteExpected | undefined;
    const changed = () => {
      if (!expected) return false;
      const now = itemsIn(disk, into).find((item) => item.name === text(args, "name"));
      return now?.size !== expected.size || Math.round(now.modifiedMs) !== expected.modified_ms;
    };
    if (changed()) throw mockFailure("changed");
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
  const code = workComputers.some(({ id, online }) => id === computer && !online)
    ? "asleep"
    : states.find(([{ id }]) => id === computer)?.[1];
  if (!code) return;
  const count = (asks.get(computer) ?? 0) + 1;
  asks.set(computer, count);
  if (code === "device_waiting" && count > asksBeforeYes) return;
  throw mockFailure(code);
}

export const mockHostTransport: HostTransport = {
  request: async <T>(computer: string, op: string, args: Args = {}) => {
    await pause(op === "files.thumbnail" ? 120 : 260);
    if (computer === "shop") await pause(2500);
    refuse(computer);
    const act = operations[op];
    if (!act) throw mockFailure("op_not_allowed");
    return act(computer, diskOf(computer), args) as T;
  },
  stream: () => Promise.reject(new Error("Mock computers do not open live streams.")),
};

export function installMockHostTransport() {
  setHostTransport(() => mockHostTransport);
}

const openTransfer = (id: string) => {
  const transfer = transfers.get(id);
  if (!transfer) throw mockFailure("unknown_transfer");
  if (transfer.ended) throw mockFailure("stopped");
  return transfer;
};

function takePart(transfer: Transfer, part: number) {
  if (part !== transfer.next && part !== transfer.next - 1) throw mockFailure("wrong_part", "That part isn't the next one.");
  transfer.next = part + 1;
}

async function travel(id: string, bytes: number, lasts: number, moved: (bytes: number) => void) {
  const steps = Math.ceil(lasts / 150);
  for (let step = 1; step <= steps; step++) {
    await pause(150);
    openTransfer(id);
    moved(Math.round((bytes * step) / steps));
  }
}

export const mockCarrier: Carrier = {
  start: async (ends) => {
    const id = `transfer-${++made}`;
    transfers.set(id, { ...ends, next: firstPart });
    return id;
  },
  take: async ({ transfer, part, to }, moved) => {
    const item = openTransfer(transfer).sends;
    if (!item) throw mockFailure("waiting");
    takePart(openTransfer(transfer), part);
    await travel(transfer, realSize(item), lasting(item.size), moved);
    const file = new File(to);
    if (item.source === undefined) await file.write(item.text ?? "");
    else await new File(item.source).copy(file, { overwrite: true });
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
