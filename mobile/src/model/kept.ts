import { Directory, File } from "expo-file-system";
import { AppState } from "react-native";
import { createJSONStorage } from "zustand/middleware";
import { privateFolder } from "@/model/private_folder";
import { accountFile, isKeeping } from "./account_folder";

const phoneFile = (name: string) => new File(new Directory(privateFolder, "kept"), `${name}.json`);

const PERSIST_DEBOUNCE_MS = 400;
const lastSerialized = new Map<string, string>();
const pendingWrites = new Map<string, { file: File; value: string; whose: "account" | "phone" }>();
const writeTimers = new Map<string, ReturnType<typeof setTimeout>>();
let flushBound = false;

function writeNow(cacheKey: string) {
  const timer = writeTimers.get(cacheKey);
  if (timer !== undefined) {
    clearTimeout(timer);
    writeTimers.delete(cacheKey);
  }
  const pending = pendingWrites.get(cacheKey);
  if (!pending) return;
  pendingWrites.delete(cacheKey);
  if (pending.whose === "account" && !isKeeping()) return;
  try {
    pending.file.parentDirectory.create({ intermediates: true, idempotent: true });
    pending.file.writeSync(pending.value);
  } catch {
    // Keep in-memory store intact if disk write fails transiently.
  }
}

export function flushKeptOnPhone() {
  for (const cacheKey of [...pendingWrites.keys()]) writeNow(cacheKey);
}

function ensureBackgroundFlush() {
  if (flushBound) return;
  flushBound = true;
  try {
    AppState.addEventListener("change", (next) => {
      if (next !== "active") flushKeptOnPhone();
    });
  } catch {
    // Ignore in non-RN test environments.
  }
}

/**
 * Keeps a store's plain values in the app's private folder, so they are still there after a restart. They are the open
 * account's, and out of sight in any other one, unless they are about the `phone` itself.
 */
export const keptOnPhone = <State>(whose: "account" | "phone" = "account") => {
  const fileOf = whose === "phone" ? phoneFile : accountFile;
  return createJSONStorage<State>(() => ({
    getItem: (name) => {
      const file = fileOf(name);
      const cacheKey = `${whose}:${file.uri}`;
      const pending = pendingWrites.get(cacheKey);
      if (pending) return pending.value;
      const raw = file.exists ? file.textSync() : null;
      if (raw !== null) lastSerialized.set(cacheKey, raw);
      return raw;
    },
    setItem: (name, value) => {
      if (whose === "account" && !isKeeping()) return;
      const file = fileOf(name);
      const cacheKey = `${whose}:${file.uri}`;
      // Skip disk writes when Zustand persist fires for non-partialized transient fields.
      if (lastSerialized.get(cacheKey) === value) return;
      lastSerialized.set(cacheKey, value);
      ensureBackgroundFlush();
      pendingWrites.set(cacheKey, { file, value, whose });
      const existing = writeTimers.get(cacheKey);
      if (existing !== undefined) clearTimeout(existing);
      writeTimers.set(
        cacheKey,
        setTimeout(() => writeNow(cacheKey), PERSIST_DEBOUNCE_MS),
      );
    },
    removeItem: (name) => {
      const file = fileOf(name);
      const cacheKey = `${whose}:${file.uri}`;
      const existing = writeTimers.get(cacheKey);
      if (existing !== undefined) {
        clearTimeout(existing);
        writeTimers.delete(cacheKey);
      }
      pendingWrites.delete(cacheKey);
      lastSerialized.delete(cacheKey);
      if (file.exists) file.delete();
    },
  }));
};
