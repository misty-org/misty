import { pathOf, start } from "./index";
import { followed } from "./storage";

/** Something in a zip. `modified` is year, month, day, hour, minute and second, in no time zone. */
export type ZippedItem = { path: string; kind: "folder" | "file"; size: number; modified: [number, number, number, number, number, number] | null; locked: boolean };
export type ZipLook = { items: ZippedItem[]; /** How many Files won't unpack. */ leftOut: number; cut: boolean };
/** What goes into a zip or came out of one. `at` is the address of a file's contents on this phone. */
export type ZipEntry = { path: string; folder: boolean; at?: string };

type Told = (done: number, total: number) => void;

const ask = async <Value>(what: Record<string, unknown>, signal?: AbortSignal) => (await start<{ result: Value }>({ do: "archive", ...what }, signal)).result;
const addressOf = (path: string) => `file://${path.split("/").map(encodeURIComponent).join("/")}`;

export const lookInZip = (from: string, signal?: AbortSignal) => ask<ZipLook>({ ask: "look", from: pathOf(from) }, signal);

/** Unpacks a zip into a folder of the app's own, or only some of what is in it. */
export async function unpackZip(from: string, into: string, items?: readonly string[], progress?: Told, signal?: AbortSignal) {
  const { entries, leftOut } = await followed(
    (transfer) => ask<{ entries: ZipEntry[]; leftOut: number }>({ ask: "unpack", from: pathOf(from), into: pathOf(into), items, transfer }, signal),
    progress,
  );
  return { entries: entries.map((entry) => ({ ...entry, ...(entry.at ? { at: addressOf(entry.at) } : {}) })), leftOut };
}

export const packZip = (entries: readonly ZipEntry[], to: string, progress?: Told, signal?: AbortSignal) =>
  followed(
    (transfer) => ask<{ size: number }>({ ask: "pack", entries: entries.map((entry) => ({ ...entry, at: pathOf(entry.at) })), to: pathOf(to), transfer }, signal),
    progress,
  );

/** The SHA-256 of a file on this phone. */
export const sumOf = (from: string, signal?: AbortSignal) => ask<string>({ ask: "sum", from: pathOf(from) }, signal);
