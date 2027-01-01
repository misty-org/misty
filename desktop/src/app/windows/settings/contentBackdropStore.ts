import { create } from "zustand";

export type BackdropKind = "image" | "video";

interface BackdropMeta {
  kind: BackdropKind | null;
  name: string | null;
  mimeType?: string | null;
  opacity: number;
  idlePauseSeconds: number;
}

interface ContentBackdropState {
  url: string | null;
  kind: BackdropKind | null;
  name: string | null;
  mimeType: string | null;
  opacity: number;
  idlePauseSeconds: number;
  previewNonce: number;
  hydrated: boolean;
}

const META_KEY = "misty.content-backdrop.meta.v1";
const DB_NAME = "misty-content-backdrop";
const STORE_NAME = "media";
const BLOB_KEY = "current";
const DEFAULT_OPACITY = 0.25;
export const DEFAULT_CONTENT_BACKDROP_IDLE_PAUSE_SECONDS = 900;

function clampOpacity(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_OPACITY;
  return Math.min(1, Math.max(0, Math.round(value * 100) / 100));
}

function clampIdlePauseSeconds(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_CONTENT_BACKDROP_IDLE_PAUSE_SECONDS;
  if (value <= 0) return 0;
  return Math.min(14_400, Math.max(900, Math.round(value)));
}

function inferMimeType(name: string | null | undefined, kind: BackdropKind | null): string | null {
  if (!name) return kind === "video" ? "video/mp4" : null;
  const lower = name.toLowerCase();
  if (lower.endsWith(".mp4") || lower.endsWith(".m4v")) return "video/mp4";
  if (lower.endsWith(".webm")) return "video/webm";
  if (lower.endsWith(".mov")) return "video/quicktime";
  if (lower.endsWith(".ogv")) return "video/ogg";
  if (lower.endsWith(".png")) return "image/png";
  if (lower.endsWith(".jpg") || lower.endsWith(".jpeg")) return "image/jpeg";
  if (lower.endsWith(".webp")) return "image/webp";
  if (lower.endsWith(".gif")) return "image/gif";
  return kind === "video" ? "video/mp4" : null;
}

function readMeta(): BackdropMeta {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(META_KEY) : null;
    if (!raw) {
      return {
        kind: null,
        name: null,
        mimeType: null,
        opacity: DEFAULT_OPACITY,
        idlePauseSeconds: DEFAULT_CONTENT_BACKDROP_IDLE_PAUSE_SECONDS,
      };
    }
    const parsed = JSON.parse(raw) as Partial<BackdropMeta>;
    const kind = parsed.kind === "image" || parsed.kind === "video" ? parsed.kind : null;
    const name = typeof parsed.name === "string" ? parsed.name : null;
    return {
      kind,
      name,
      mimeType:
        typeof parsed.mimeType === "string" && parsed.mimeType
          ? parsed.mimeType
          : inferMimeType(name, kind),
      opacity: clampOpacity(typeof parsed.opacity === "number" ? parsed.opacity : DEFAULT_OPACITY),
      idlePauseSeconds: clampIdlePauseSeconds(
        typeof parsed.idlePauseSeconds === "number"
          ? parsed.idlePauseSeconds
          : DEFAULT_CONTENT_BACKDROP_IDLE_PAUSE_SECONDS,
      ),
    };
  } catch {
    return {
      kind: null,
      name: null,
      mimeType: null,
      opacity: DEFAULT_OPACITY,
      idlePauseSeconds: DEFAULT_CONTENT_BACKDROP_IDLE_PAUSE_SECONDS,
    };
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
  mimeType: initialMeta.mimeType ?? null,
  opacity: initialMeta.opacity,
  idlePauseSeconds: initialMeta.idlePauseSeconds,
  previewNonce: 0,
  hydrated: false,
}));

export function triggerScreensaverPreview(): void {
  useContentBackdrop.setState((state) => ({ previewNonce: state.previewNonce + 1 }));
}

let hydratePromise: Promise<void> | null = null;

export function hydrateContentBackdrop(): Promise<void> {
  if (useContentBackdrop.getState().hydrated) return Promise.resolve();
  hydratePromise ??= (async () => {
    const meta = readMeta();
    const blob = meta.kind ? await readBlob() : null;
    if (blob && meta.kind) {
      const resolvedType = blob.type || meta.mimeType || inferMimeType(meta.name, meta.kind);
      const typedBlob =
        !blob.type && resolvedType ? new Blob([blob], { type: resolvedType }) : blob;
      const url = URL.createObjectURL(typedBlob);
      useContentBackdrop.setState({
        url,
        kind: meta.kind,
        name: meta.name,
        mimeType: resolvedType,
        opacity: meta.opacity,
        idlePauseSeconds: meta.idlePauseSeconds,
        hydrated: true,
      });
    } else {
      useContentBackdrop.setState({
        url: null,
        kind: null,
        name: null,
        mimeType: null,
        opacity: meta.opacity,
        idlePauseSeconds: meta.idlePauseSeconds,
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
  const mimeType = file.type || inferMimeType(file.name, kind);
  const { url: prevUrl, opacity, idlePauseSeconds } = useContentBackdrop.getState();
  const url = URL.createObjectURL(file);
  writeMeta({ kind, name: file.name, mimeType, opacity, idlePauseSeconds });
  useContentBackdrop.setState({
    url,
    kind,
    name: file.name,
    mimeType,
    opacity,
    idlePauseSeconds,
    hydrated: true,
  });
  if (prevUrl) URL.revokeObjectURL(prevUrl);
  await writeBlob(file);
}

export function setContentBackdropOpacity(opacity: number): void {
  const clamped = clampOpacity(opacity);
  const { kind, name, mimeType, idlePauseSeconds } = useContentBackdrop.getState();
  writeMeta({ kind, name, mimeType, opacity: clamped, idlePauseSeconds });
  useContentBackdrop.setState({ opacity: clamped });
}

export function setContentBackdropIdlePauseSeconds(seconds: number): void {
  const clamped = clampIdlePauseSeconds(seconds);
  const { kind, name, mimeType, opacity } = useContentBackdrop.getState();
  writeMeta({ kind, name, mimeType, opacity, idlePauseSeconds: clamped });
  useContentBackdrop.setState({ idlePauseSeconds: clamped });
}

export async function clearContentBackdrop(): Promise<void> {
  const { url: prevUrl, opacity, idlePauseSeconds } = useContentBackdrop.getState();
  writeMeta({ kind: null, name: null, mimeType: null, opacity, idlePauseSeconds });
  useContentBackdrop.setState({
    url: null,
    kind: null,
    name: null,
    mimeType: null,
    opacity,
    idlePauseSeconds,
    hydrated: true,
  });
  if (prevUrl) URL.revokeObjectURL(prevUrl);
  await writeBlob(null);
}
