import { files as libraryFiles } from "@/model/library_sample";
import { freeName } from "./file_words";

// Invented content for designing the screens. Delete this file when the real client lands.

export type SampleItem = {
  name: string;
  modifiedMs: number;
  /** Shown in lists. A few sample films say they are larger than what is really behind them. */
  size: number;
  /** What is really behind it: a file packed with the app, one on this phone, or its text. */
  source?: string | number;
  text?: string;
  bytes?: number;
  /** Given for a folder. */
  items?: SampleItem[];
  /** The computer keeps it closed. */
  closed?: boolean;
  /** Something on the computer writes it again soon after it was opened. */
  restless?: boolean;
  /** Another app on the computer has it open, so this many copies of it fail. */
  busy?: number;
  /** The most of a folder that is listed at once. */
  most?: number;
  /** Finder's tags, with its numbers for the colors. */
  tags?: { name: string; color: number }[];
};

export type SampleDisk = {
  home: string;
  places: { name: string; path: string; kind: string }[];
  root: SampleItem;
};

export const sampleFailure = (code: string, message = code) => Object.assign(new Error(message), { code });

const hours = (count: number) => Date.now() - count * 3_600_000;
const folder = (name: string, items: SampleItem[], age = 30): SampleItem => ({ name, items, size: 0, modifiedMs: hours(age) });
/** Contents from the Library's samples. */
const file = (name: string, id: string, age: number, more: Partial<SampleItem> = {}): SampleItem => {
  const version = libraryFiles.find((item) => item.id === id)?.versions.at(-1);
  // The one sample whose own entry has another size than its file.
  const bytes = id === "requests" ? 2_729 : (version?.size ?? 0);
  return { name, size: bytes, bytes, source: version?.source, modifiedMs: hours(age), ...more };
};
const text = (name: string, words: string, age: number, more: Partial<SampleItem> = {}): SampleItem => ({
  name, text: words, size: words.length, bytes: words.length, modifiedMs: hours(age), ...more,
});

const months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

const macbook = (): SampleDisk => ({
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
          file("Winter launch plan.docx", "plan", 2, { tags: [{ name: "Important", color: 6 }, { name: "Shop", color: 4 }] }),
          file("Launch review.pptx", "review", 20),
          file("Screenshot 2026-12-21 at 10.42.17 of the checkout page with the German prices, the discount and the shipping estimate.png", "palette", 26),
          file("Winter stock.xlsx", "stock", 5),
        ], 2),
        folder("Documents", [
          folder("Boards", [file("Checkout flow.canvas", "flow", 140), file("Homepage sketch.excalidraw", "sketch", 150)], 140),
          { ...folder("Contracts", [file("Lease.pdf", "postage", 900), file("Supplier agreement.docx", "returns", 700)], 700), tags: [{ name: "Green", color: 2 }] },
          folder("Empty folder", [], 48),
          folder("Invoices", months.map((month, index) => file(`${index + 1} ${month}.pdf`, "postage", (12 - index) * 720)), 28),
          text("Meeting notes.md", "# Monday\n\nThe German prices are wrong on the last page. Lena looks into it.\n\n- Ask Marcus about the stock\n- Move the photo day to Thursday\n", 3, { restless: true }),
          { ...folder("Receipts", Array.from({ length: 900 }, (_, index) => file(`Receipt ${index + 1}.pdf`, "postage", 60 + index)), 60), most: 400 },
          file("Release notes.md", "notes", 23),
          file("Restock requests.csv", "requests", 99),
          file("Returns policy.docx", "returns", 220),
          file("Size guide.docx", "sizes", 290),
        ], 3),
        folder("Downloads", [
          { name: "Fonts.zip", size: 48_300_000, bytes: 0, text: "", modifiedMs: hours(52), busy: 1 },
          file("December postage.pdf", "postage", 28),
          file("order-20391.json", "order", 95),
          { name: "Printer driver 14.2.dmg", size: 312_000_000, bytes: 0, text: "", modifiedMs: hours(1200) },
        ], 28),
        folder("Movies", [
          file("Blanket close-ups.mp4", "blankets", 50),
          file("Photo day, all of it.mp4", "blankets", 74, { size: 3_840_000_000 }),
        ], 50),
        folder("Pictures", [
          folder("Site photos", Array.from({ length: 2000 }, (_, index) => file(`IMG_${String(index + 1).padStart(4, "0")}.jpg`, "palette", 74 + index / 40)), 74),
          file("Winter palette.jpg", "palette", 74),
        ], 74),
        folder("Private", [], 400),
        text(".zshrc", "alias shop=\"cd ~/Projects/storefront\"\n", 700),
        folder("Projects", [
          folder("storefront", [
            folder("src", [
              text("cart.ts", "import { taxFor } from \"./tax\";\n\nexport type Line = { price: number; count: number };\n\n/** What the customer pays, with tax taken before the discount. */\nexport function total(lines: Line[], region: string, discount = 0) {\n  const sum = lines.reduce((all, line) => all + line.price * line.count, 0);\n  return (sum + taxFor(sum, region)) * (1 - discount);\n}\n", 6),
              text("tax.ts", "const rates: Record<string, number> = { de: 0.19, fr: 0.2, nl: 0.21 };\n\nexport const taxFor = (sum: number, region: string) => sum * (rates[region] ?? 0);\n", 6),
            ], 6),
            text(".env.example", "SHOP_NAME=storefront\n", 200),
            text("package.json", "{\n  \"name\": \"storefront\",\n  \"version\": \"2.4.0\",\n  \"private\": true\n}\n", 30),
            text("README.md", "# Storefront\n\nThe shop's website. Run `npm start` to see it on this computer.\n", 200),
          ], 6),
        ], 6),
      ], 2),
    ]),
    folder("Volumes", [folder("Backup drive", [folder("2025", [file("Photos 2025.mp4", "blankets", 8000, { size: 18_600_000_000 })], 8000)], 8000)]),
  ]),
});

const mini = (): SampleDisk => ({
  home: "/Users/you",
  places: [
    { name: "Home", path: "/Users/you", kind: "home" },
    { name: "Documents", path: "/Users/you/Documents", kind: "documents" },
  ],
  root: folder("", [
    folder("Users", [
      folder("you", [
        folder("Backups", [file("Winter stock, November.xlsx", "stock", 900)], 900),
        folder("Documents", [file("Ridge walk.docx", "ridge", 30), file("Winter palette.jpg", "palette", 74)], 30),
      ], 30),
    ]),
  ]),
});

const empty = (): SampleDisk => ({ home: "/", places: [], root: folder("", []) });

export function sampleDisk(id: string): SampleDisk {
  const disk = id === "mbp" ? macbook() : id === "mini" ? mini() : empty();
  const secret = id === "mbp" ? find(disk, "/Users/you/Private") : undefined;
  if (secret) secret.closed = true;
  return disk;
}

const partsOf = (path: string) => path.split("/").filter(Boolean);

export const nameOf = (path: string) => partsOf(path).at(-1) ?? "/";
export const parentOf = (path: string) => `/${partsOf(path).slice(0, -1).join("/")}`;
export const childOf = (path: string, name: string) => `/${[...partsOf(path), name].join("/")}`;

function find(disk: SampleDisk, path: string): SampleItem | undefined {
  let at: SampleItem | undefined = disk.root;
  for (const name of partsOf(path)) at = at?.items?.find((item) => item.name === name);
  return at;
}

export function itemAt(disk: SampleDisk, path: string): SampleItem {
  const found = find(disk, path);
  if (!found) throw sampleFailure("failed", `“${nameOf(path)}” isn't there any more.`);
  return found;
}

export function itemsIn(disk: SampleDisk, path: string): SampleItem[] {
  const { items, closed } = itemAt(disk, path);
  if (closed) throw sampleFailure("failed", "macOS keeps this folder closed to Misty.");
  if (!items) throw sampleFailure("failed", `“${nameOf(path)}” isn't a folder.`);
  return items;
}

export const entryOf = (item: SampleItem, path: string) => ({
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

/** Every item under a folder, with its path. */
export function* under(item: SampleItem, path: string): Generator<[SampleItem, string]> {
  if (item.closed) return;
  for (const child of item.items ?? []) {
    const at = childOf(path, child.name);
    yield [child, at];
    yield* under(child, at);
  }
}

export const weigh = (item: SampleItem): number => [...under(item, "")].reduce((sum, [child]) => sum + child.size, item.size);

const copyOf = (item: SampleItem): SampleItem => ({ ...item, items: item.items?.map(copyOf) });

/** "Plan copy.docx", then "Plan copy 2.docx", as a computer names a copy beside its original. */
export function copyName(name: string, taken: ReadonlySet<string>, folder: boolean) {
  const [, stem = name, extension = ""] = (folder ? undefined : /^(.+?)(\.[^.]+)?$/.exec(name)) ?? [];
  let free = `${stem} copy${extension}`;
  for (let count = 2; taken.has(free); count++) free = `${stem} copy ${count}${extension}`;
  return free;
}

/**
 * Puts an item in a folder by the rules of copying, and answers with its full path, or nothing if it was left out.
 * What it replaces is handed to `toTrash`.
 */
export function putIn(disk: SampleDisk, into: string, item: SampleItem, conflict: string, toTrash?: (old: SampleItem, path: string) => void): string | undefined {
  const items = itemsIn(disk, into);
  const same = items.findIndex((other) => other.name === item.name);
  if (same >= 0 && conflict === "skip") return undefined;
  if (same >= 0 && conflict === "replace") items.splice(same, 1).forEach((old) => toTrash?.(old, childOf(into, old.name)));
  const name = freeName(item.name, new Set(items.map((other) => other.name)), Boolean(item.items));
  items.push({ ...copyOf(item), name });
  return childOf(into, name);
}

export function takeOut(disk: SampleDisk, path: string): SampleItem {
  const item = itemAt(disk, path);
  const items = itemsIn(disk, parentOf(path));
  items.splice(items.indexOf(item), 1);
  return item;
}
