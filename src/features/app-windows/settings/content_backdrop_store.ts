import { create } from "zustand";

export type BackdropKind = "image" | "video";

interface BackdropMeta {
  kind: BackdropKind | null;
  name: string | null;
  opacity: number;
}

interface ContentBackdropState {
  url: string | null;
  kind: BackdropKind | null;
  name: string | null;
  opacity: number;
  hydrated: boolean;
}

const META_KEY = "misty.content-backdrop.meta.v1";
const DB_NAME = "misty-content-backdrop";
const STORE_NAME = "media";
const BLOB_KEY = "current";
const DEFAULT_OPACITY = 0.25;

function clampOpacity(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_OPACITY;
  return Math.min(1, Math.max(0, Math.round(value * 100) / 100));
}

function readMeta(): BackdropMeta {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(META_KEY) : null;
    if (!raw) return { kind: null, name: null, opacity: DEFAULT_OPACITY };
    const parsed = JSON.parse(raw) as Partial<BackdropMeta>;
    return {
      kind: parsed.kind === "image" || parsed.kind === "video" ? parsed.kind : null,
      name: typeof parsed.name === "string" ? parsed.name : null,
      opacity: clampOpacity(typeof parsed.opacity === "number" ? parsed.opacity : DEFAULT_OPACITY),
    };
  } catch {
    return { kind: null, name: null, opacity: DEFAULT_OPACITY };
  }
}

function writeMeta(meta: BackdropMeta) {
  try {
    if (typeof localStorage !== "undefined") localStorage.setItem(META_KEY, JSON.stringify(meta));
  } catch {
    return;
  }
}

function openDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    try {
      const req = indexedDB.open(DB_NAME, 1);
      req.onupgradeneeded = () => {
        if (!req.result.objectStoreNames.contains(STORE_NAME)) {
          req.result.createObjectStore(STORE_NAME);
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

async function readBlob(): Promise<Blob | null> {
  const db = await openDb();
  if (!db) return null;
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).get(BLOB_KEY);
      req.onsuccess = () => resolve(req.result instanceof Blob ? req.result : null);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

async function writeBlob(blob: Blob | null): Promise<void> {
  const db = await openDb();
  if (!db) return;
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, "readwrite");
      const store = tx.objectStore(STORE_NAME);
      if (blob) store.put(blob, BLOB_KEY);
      else store.delete(BLOB_KEY);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    } catch {
      resolve();
    }
  });
}

const initialMeta = readMeta();

export const useContentBackdrop = create<ContentBackdropState>(() => ({
  url: null,
  kind: initialMeta.kind,
  name: initialMeta.name,
  opacity: initialMeta.opacity,
  hydrated: false,
}));

let hydratePromise: Promise<void> | null = null;

export function hydrateContentBackdrop(): Promise<void> {
  if (useContentBackdrop.getState().hydrated) return Promise.resolve();
  hydratePromise ??= (async () => {
    const meta = readMeta();
    const blob = meta.kind ? await readBlob() : null;
    if (blob && meta.kind) {
      const url = URL.createObjectURL(blob);
      useContentBackdrop.setState({
        url,
        kind: meta.kind,
        name: meta.name,
        opacity: meta.opacity,
        hydrated: true,
      });
    } else {
      useContentBackdrop.setState({
        url: null,
        kind: null,
        name: null,
        opacity: meta.opacity,
        hydrated: true,
      });
    }
  })();
  return hydratePromise;
}

export async function setContentBackdropFile(file: File): Promise<void> {
  const kind: BackdropKind =
    file.type.startsWith("video/") || /\.(mp4|webm|mov|m4v|ogv)$/i.test(file.name)
      ? "video"
      : "image";
  const prevUrl = useContentBackdrop.getState().url;
  const opacity = useContentBackdrop.getState().opacity;
  const url = URL.createObjectURL(file);
  writeMeta({ kind, name: file.name, opacity });
  useContentBackdrop.setState({ url, kind, name: file.name, opacity, hydrated: true });
  if (prevUrl) URL.revokeObjectURL(prevUrl);
  await writeBlob(file);
}

export function setContentBackdropOpacity(opacity: number): void {
  const clamped = clampOpacity(opacity);
  const { kind, name } = useContentBackdrop.getState();
  writeMeta({ kind, name, opacity: clamped });
  useContentBackdrop.setState({ opacity: clamped });
}

export async function clearContentBackdrop(): Promise<void> {
  const prevUrl = useContentBackdrop.getState().url;
  const opacity = useContentBackdrop.getState().opacity;
  writeMeta({ kind: null, name: null, opacity });
  useContentBackdrop.setState({ url: null, kind: null, name: null, opacity, hydrated: true });
  if (prevUrl) URL.revokeObjectURL(prevUrl);
  await writeBlob(null);
}
