import { typeOfName } from "@misty/work/files/file_kinds";
import { libraryFailures } from "@misty/work/files/library_list";
import { Directory, File, Paths } from "expo-file-system";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { currentUserId } from "./chat_store";
import { sha256Hex } from "./crypto_hash";
import { keptOnPhone } from "./kept";
import type { FileVersion, LibraryFile, LibraryPlace } from "./library_types";
import { server as ask, ServerError } from "./server";
import { bytesOf, download, putBytes, type UploadTarget } from "./space_files";

const MOST_PAGES = 50;
const MOST_TRIES = 3;

type ServerArtifact = {
  id: string;
  space_id: string;
  name: string;
  mime?: string;
  size?: number;
  current_version?: number;
  last_version?: number;
  version_count?: number;
  project_id?: string;
  path?: string;
  created_by?: string;
  updated_by?: string;
  created_at?: string;
  updated_at?: string;
  notebook?: boolean;
  notebook_id?: string;
  icon?: string;
  position?: number;
  shared?: boolean;
  open?: boolean;
};

type ServerArtifactVersion = {
  version: number;
  size: number;
  sha256?: string;
  saved_by_user_id?: string;
  created_at?: string;
};

type UploadStartResponse = {
  upload_id: string;
  present?: boolean;
  single?: UploadTarget;
  multipart?: {
    part_size: number;
    parts: Array<{ number: number; url: string }>;
  };
};

/** The version people see. After a restore it can be older than the newest. */
export const latest = (file: LibraryFile): FileVersion =>
  file.versions.find((item) => item.version === file.currentVersion) ?? file.versions[file.versions.length - 1]!;

export const changedAt = (file: LibraryFile) => file.updatedAt ?? latest(file).at;
export const versionCount = (file: LibraryFile) => file.versionCount ?? file.versions.length;

/** The server says some of its reasons only as a code. */
const server: typeof ask = async (path, init) => {
  try {
    return await ask(path, init);
  } catch (reason) {
    const words = reason instanceof ServerError && reason.code ? libraryFailures[reason.code] : undefined;
    throw words ? new ServerError(words, (reason as ServerError).status, (reason as ServerError).code) : reason;
  }
};

const spacePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
const artifactPath = (spaceId: string, id: string) => `${spacePath(spaceId)}/${encodeURIComponent(id)}`;

const timeMs = (iso?: string) => {
  const parsed = iso ? Date.parse(iso) : NaN;
  return Number.isFinite(parsed) ? parsed : Date.now();
};

const wirePlace = (place: LibraryPlace) => ({
  ...(place.notebook ? { notebook: true } : {}),
  ...(place.notebookId === undefined ? {} : { notebook_id: place.notebookId }),
  ...(place.shared === undefined ? {} : { shared: place.shared }),
  ...(place.icon === undefined ? {} : { icon: place.icon }),
  ...(place.pageId === undefined ? {} : { page_id: place.pageId }),
});

const randomArtifactId = () => `art_${globalThis.crypto.randomUUID!()}`;

function cacheDirectory(): Directory {
  const dir = new Directory(Paths.cache, "artifacts");
  if (!dir.exists) dir.create({ intermediates: true });
  return dir;
}

function cachedArtifactFile(id: string, version: number, name: string): File {
  const extension = /\.[^./\\]+$/.exec(name)?.[0] ?? "";
  const safeId = id.replace(/[^A-Za-z0-9_-]/g, "_");
  return new File(cacheDirectory(), `${safeId}-v${version}${extension}`);
}

function mapServerArtifact(wire: ServerArtifact, previous?: LibraryFile, localSource?: string): LibraryFile {
  const currentVersion = Math.max(1, wire.current_version ?? 1);
  const lastVersion = Math.max(currentVersion, wire.last_version ?? currentVersion);
  const updatedAt = timeMs(wire.updated_at || wire.created_at);
  const updatedBy = wire.updated_by || wire.created_by || currentUserId();
  const versionCount = wire.version_count ?? Math.max(1, previous?.versionCount ?? 1);
  const known = previous?.versions ?? [];
  const before = known.find((item) => item.version === currentVersion);
  const current: FileVersion = {
    savedBy: updatedBy,
    at: updatedAt,
    ...before,
    version: currentVersion,
    size: wire.size ?? before?.size ?? 0,
    ...(localSource ? { source: localSource } : {}),
  };
  const others = known.filter((item) => item.version !== currentVersion);
  return {
    id: wire.id,
    spaceId: wire.space_id || previous?.spaceId || "",
    name: wire.name,
    mime: wire.mime || previous?.mime,
    projectId: wire.project_id ?? previous?.projectId,
    notebook: wire.notebook === true,
    notebookId: wire.notebook_id || undefined,
    icon: wire.icon || undefined,
    position: wire.position,
    createdAt: wire.created_at ? timeMs(wire.created_at) : previous?.createdAt,
    shared: wire.shared === true,
    open: wire.open === true,
    createdBy: wire.created_by || previous?.createdBy || updatedBy,
    updatedBy,
    updatedAt,
    currentVersion,
    lastVersion,
    versionCount,
    // Someone deleted a version, and this doesn't say which. The history is read again when it is opened.
    versions: others.length >= versionCount ? [current] : [...others, current].sort((a, b) => a.version - b.version),
  };
}

async function uploadArtifactBytes(
  spaceId: string,
  sourceUri: string,
): Promise<{ uploadId: string; sha256: string; size: number }> {
  const bytes = await bytesOf(sourceUri);
  const sha256 = await sha256Hex(bytes);
  const started = await server<UploadStartResponse>(`${spacePath(spaceId)}/uploads`, {
    method: "POST",
    body: JSON.stringify({ sha256, size: bytes.byteLength }),
  });
  if (started.present) {
    return { uploadId: started.upload_id, sha256, size: bytes.byteLength };
  }
  const parts: Array<{ number: number; etag: string }> = [];
  if (started.single) {
    await putBytes(started.single, bytes);
  } else if (started.multipart) {
    const partSize = started.multipart.part_size;
    for (const part of started.multipart.parts) {
      const start = (part.number - 1) * partSize;
      if (start >= bytes.byteLength) continue;
      const slice = bytes.slice(start, Math.min(bytes.byteLength, start + partSize));
      const etag = await putBytes({ url: part.url }, slice);
      parts.push({ number: part.number, etag });
    }
  } else {
    throw new Error("The server returned an upload target Misty cannot use.");
  }
  await server(`${spacePath(spaceId)}/uploads/${encodeURIComponent(started.upload_id)}/complete`, {
    method: "POST",
    body: JSON.stringify(parts.length ? { parts } : {}),
  });
  return { uploadId: started.upload_id, sha256, size: bytes.byteLength };
}

type Store = {
  files: LibraryFile[];
  layout: "list" | "grid";
  /** The notebooks whose pages show in the list. */
  unfolded: Record<string, boolean>;
  loadingSpaceId?: string;
  problem?: string;
  setLayout: (layout: "list" | "grid") => void;
  unfold: (id: string, on: boolean) => void;
  /** Lists all artifacts for a Space from `GET /spaces/{spaceId}/artifacts`. */
  load: (spaceId: string) => Promise<void>;
  /** Loads full version history from `GET /spaces/{spaceId}/artifacts/{id}/versions`. */
  loadVersions: (id: string) => Promise<FileVersion[]>;
  /** Downloads content from `GET /spaces/{spaceId}/artifacts/{id}/content` and caches it locally. */
  downloadContent: (spaceId: string, id: string, version: number, name: string) => Promise<string>;
  /** Uploads a local file and creates a Space artifact via `POST /spaces/{spaceId}/artifacts`. It is private unless `place` says more. */
  add: (spaceId: string, name: string, source: string, size: number, place?: LibraryPlace) => Promise<string>;
  /** Moves it, or changes its emoji or who can see it. */
  place: (id: string, change: LibraryPlace) => Promise<void>;
  /** Moves it to Trash, a notebook with its pages. */
  trash: (id: string) => Promise<void>;
  loadTrash: (spaceId: string) => Promise<LibraryFile[]>;
  putBack: (file: LibraryFile) => Promise<void>;
  /** A file inside a page, which is in no list. */
  attached: (spaceId: string, id: string) => Promise<LibraryFile>;
  /** Renames an artifact via `PATCH /spaces/{spaceId}/artifacts/{id}`. */
  rename: (id: string, name: string) => Promise<void>;
  /** Deletes what is in Trash for good, with all its versions. */
  remove: (file: Pick<LibraryFile, "id" | "spaceId">) => Promise<void>;
  /** Uploads a new version via `POST /spaces/{spaceId}/artifacts/{id}/versions`. `onSaved` hears of it before the list does. */
  save: (id: string, source: string, size: number, version: number, onSaved?: (version: number) => void) => Promise<LibraryFile>;
  /** Restores an older version via `POST /spaces/{spaceId}/artifacts/{id}/versions/{version}/restore`. */
  restore: (id: string, version: number) => Promise<LibraryFile>;
  /** Deletes one older version for everyone via `DELETE /spaces/{spaceId}/artifacts/{id}/versions/{version}`. */
  removeVersion: (id: string, version: number) => Promise<void>;
};

const activeDownloads = new Map<string, Promise<string>>();

/** Space Library backed by authenticated `/spaces/{spaceId}/artifacts` endpoints and persisted on phone. */
export const useLibrary = create<Store>()(
  persist(
    (set, get) => {
      const find = (id: string) => get().files.find((item) => item.id === id);
      const upsert = (next: LibraryFile) =>
        set((state) => ({
          files: [next, ...state.files.filter((item) => item.id !== next.id)],
          problem: undefined,
        }));

      return {
        files: [],
        layout: "list",
        unfolded: {},
        loadingSpaceId: undefined,
        problem: undefined,

        setLayout: (layout) => set({ layout }),
        unfold: (id, on) => set((state) => ({ unfolded: { ...state.unfolded, [id]: on } })),

        load: async (spaceId) => {
          if (!spaceId) return;
          set({ loadingSpaceId: spaceId, problem: undefined });
          try {
            const collected: ServerArtifact[] = [];
            let cursor = "";
            for (let page = 0; page < MOST_PAGES; page += 1) {
              const query = cursor
                ? `?limit=200&cursor=${encodeURIComponent(cursor)}`
                : "?limit=200";
              const answer = await server<{ artifacts?: ServerArtifact[]; next_cursor?: string }>(
                `${spacePath(spaceId)}${query}`,
              );
              collected.push(...(answer.artifacts ?? []));
              cursor = answer.next_cursor ?? "";
              if (!cursor) break;
            }
            const known = new Map(get().files.map((item) => [item.id, item]));
            const mapped = collected.map((wire) =>
              mapServerArtifact({ ...wire, space_id: wire.space_id || spaceId }, known.get(wire.id)),
            );
            set((state) => ({
              files: [...state.files.filter((item) => item.spaceId !== spaceId), ...mapped],
              loadingSpaceId: state.loadingSpaceId === spaceId ? undefined : state.loadingSpaceId,
              problem: undefined,
            }));
          } catch (reason) {
            set((state) => ({
              loadingSpaceId: state.loadingSpaceId === spaceId ? undefined : state.loadingSpaceId,
              problem: reasonOf(reason),
            }));
          }
        },

        loadVersions: async (id) => {
          const existing = find(id);
          if (!existing) return [];
          const res = await server<{ versions?: ServerArtifactVersion[] }>(
            `${artifactPath(existing.spaceId, id)}/versions`,
          );
          const prevByNum = new Map(existing.versions.map((item) => [item.version, item]));
          const mapped = (res.versions ?? [])
            .map((row): FileVersion => ({
              version: row.version,
              size: row.size,
              sha256: row.sha256,
              savedBy: row.saved_by_user_id || existing.createdBy,
              at: timeMs(row.created_at),
              ...(prevByNum.get(row.version)?.source ? { source: prevByNum.get(row.version)!.source } : {}),
            }))
            .sort((a, b) => a.version - b.version);
          if (mapped.length > 0) {
            upsert({ ...(find(id) ?? existing), versions: mapped, versionCount: mapped.length });
          }
          return mapped;
        },

        downloadContent: async (spaceId, id, version, name) => {
          const key = `${spaceId}:${id}:${version}`;
          const inflight = activeDownloads.get(key);
          if (inflight) return inflight;

          const work = (async () => {
            const target = cachedArtifactFile(id, version, name);
            if (!target.exists) {
              const query = version > 0 ? `?version=${encodeURIComponent(String(version))}` : "";
              await download(`${artifactPath(spaceId, id)}/content${query}`, target);
            }
            set((state) => ({
              files: state.files.map((item) =>
                item.id === id
                  ? {
                      ...item,
                      versions: item.versions.map((ver) =>
                        ver.version === version ? { ...ver, source: target.uri } : ver,
                      ),
                    }
                  : item,
              ),
            }));
            return target.uri;
          })().finally(() => {
            activeDownloads.delete(key);
          });

          activeDownloads.set(key, work);
          return work;
        },

        add: async (spaceId, name, source, _size, place = { shared: false }) => {
          const trimmed = name.trim();
          const { uploadId } = await uploadArtifactBytes(spaceId, source);
          const created = await server<ServerArtifact>(spacePath(spaceId), {
            method: "POST",
            body: JSON.stringify({
              id: randomArtifactId(),
              name: trimmed,
              mime: typeOfName(trimmed),
              path: "",
              upload_id: uploadId,
              ...wirePlace(place),
            }),
          });
          const file = mapServerArtifact({ ...created, space_id: created.space_id || spaceId }, undefined, source);
          // What is inside a page is in no list.
          if (!place.pageId) upsert(file);
          return file.id;
        },

        rename: async (id, name) => {
          const existing = find(id);
          if (!existing) return;
          const trimmed = name.trim();
          if (!trimmed || trimmed === existing.name) return;
          upsert({ ...existing, name: trimmed });
          try {
            const updated = await server<ServerArtifact>(artifactPath(existing.spaceId, id), {
              method: "PATCH",
              body: JSON.stringify({ name: trimmed }),
            });
            upsert(mapServerArtifact({ ...updated, space_id: updated.space_id || existing.spaceId }, existing));
          } catch (reason) {
            upsert(existing);
            throw reason;
          }
        },

        place: async (id, change) => {
          const existing = find(id);
          if (!existing) return;
          const updated = await server<ServerArtifact>(artifactPath(existing.spaceId, id), {
            method: "PATCH",
            body: JSON.stringify(wirePlace(change)),
          });
          upsert(mapServerArtifact({ ...updated, space_id: updated.space_id || existing.spaceId }, find(id) ?? existing));
          // The pages in a notebook open and close with it.
          if (existing.notebook && change.shared !== undefined) await get().load(existing.spaceId);
        },

        trash: async (id) => {
          const existing = find(id);
          if (!existing) return;
          await server<ServerArtifact>(artifactPath(existing.spaceId, id), { method: "PATCH", body: JSON.stringify({ trashed: true }) });
          set((state) => ({ files: state.files.filter((item) => item.id !== id && item.notebookId !== id), problem: undefined }));
        },

        loadTrash: async (spaceId) => {
          const answer = await server<{ artifacts?: ServerArtifact[] }>(`${spacePath(spaceId)}?trash=1&limit=200`);
          return (answer.artifacts ?? []).map((wire) => mapServerArtifact({ ...wire, space_id: wire.space_id || spaceId }));
        },

        putBack: async (file) => {
          await server<ServerArtifact>(artifactPath(file.spaceId, file.id), { method: "PATCH", body: JSON.stringify({ trashed: false }) });
          await get().load(file.spaceId);
        },

        attached: async (spaceId, id) => {
          const wire = await server<ServerArtifact>(artifactPath(spaceId, id));
          return mapServerArtifact({ ...wire, space_id: wire.space_id || spaceId });
        },

        remove: async ({ spaceId, id }) => {
          await server<void>(artifactPath(spaceId, id), { method: "DELETE" });
        },

        save: async (id, source, _size, requestedVersion, onSaved) => {
          const existing = find(id);
          if (!existing) throw new Error("This file is no longer in the library.");
          const path = artifactPath(existing.spaceId, id);
          for (let attempt = 1; ; attempt += 1) {
            const current = await server<ServerArtifact>(path);
            const { uploadId } = await uploadArtifactBytes(existing.spaceId, source);
            const nextVersion = Math.max(
              current.last_version ?? 0,
              current.current_version ?? 0,
              requestedVersion - 1,
            ) + 1;
            try {
              const saved = await server<ServerArtifact>(`${path}/versions`, {
                method: "POST",
                body: JSON.stringify({ upload_id: uploadId, version: nextVersion }),
              });
              const updated = mapServerArtifact(
                { ...saved, space_id: saved.space_id || existing.spaceId },
                existing,
                source,
              );
              onSaved?.(latest(updated).version);
              upsert(updated);
              return updated;
            } catch (reason) {
              const isConflict =
                (reason instanceof ServerError && reason.code === "version_conflict") ||
                (reason as { code?: string })?.code === "version_conflict";
              if (!isConflict || attempt >= MOST_TRIES) throw reason;
            }
          }
        },

        restore: async (id, version) => {
          const existing = find(id);
          if (!existing) throw new Error("This file is no longer in the library.");
          const restored = await server<ServerArtifact>(
            `${artifactPath(existing.spaceId, id)}/versions/${encodeURIComponent(String(version))}/restore`,
            { method: "POST", body: JSON.stringify({}) },
          );
          const updated = mapServerArtifact(
            { ...restored, space_id: restored.space_id || existing.spaceId },
            existing,
          );
          upsert(updated);
          void get().loadVersions(id).catch(() => undefined);
          return updated;
        },

        removeVersion: async (id, version) => {
          const existing = find(id);
          if (!existing) return;
          await server<void>(`${artifactPath(existing.spaceId, id)}/versions/${encodeURIComponent(String(version))}`, { method: "DELETE" });
          const now = find(id);
          if (!now) return;
          const versions = now.versions.filter((item) => item.version !== version);
          if (versions.length) upsert({ ...now, versions, versionCount: Math.max(1, versionCount(now) - 1) });
        },
      };
    },
    {
      name: "library",
      storage: keptOnPhone(),
      partialize: ({ files, layout, unfolded }) => ({ files, layout, unfolded }),
    },
  ),
);
