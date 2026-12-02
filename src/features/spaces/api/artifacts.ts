import { readAPISessionGeneration } from "@/api/client/session";
import { invoke } from "@/shared/platform/native_invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { assertStableSpaceAccount, spaceRequest, SpaceRequestError } from "./api";
import { downloadProtectedFile, fetchProtectedBlob } from "./protected_download";
import type { SpaceRequestInit } from "./space_request_types";
import type {
  Artifact,
  ArtifactBytes,
  ArtifactTags,
  ArtifactVersion,
} from "@/features/spaces/artifacts/artifact_types";

interface UploadTarget {
  url: string;
  method?: string;
  headers?: Record<string, string>;
}

interface UploadStart {
  upload_id: string;
  present?: boolean;
  single?: UploadTarget;
  multipart?: { part_size: number; parts: { number: number; url: string }[] };
}

const PAGE = 200;

const spacePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
const artifactPath = (spaceId: string, id: string) =>
  `${spacePath(spaceId)}/${encodeURIComponent(id)}`;

let deviceHeaders: Promise<Record<string, string>> | null = null;

function readDeviceHeaders(): Promise<Record<string, string>> {
  if (!hasTauriInternals()) return Promise.resolve({});
  const found = (deviceHeaders ??= invoke<{ id: string; name: string } | null>(
    "server_device",
  ).then<Record<string, string>, Record<string, string>>(
    (device): Record<string, string> => {
      if (!device?.id) {
        deviceHeaders = null;
        return {};
      }
      return {
        "X-Misty-Device": device.id,
        "X-Misty-Device-Name": encodeURIComponent(device.name),
      };
    },
    () => {
      deviceHeaders = null;
      return {};
    },
  ));
  return found;
}

const knownFailures: Record<string, string> = {
  storage_limit: "This Space is out of storage. Delete some artifacts or versions to make room.",
  current_version: "The current version can't be deleted. Restore another version first.",
};

async function request<T>(path: string, init?: SpaceRequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  for (const [name, value] of Object.entries(await readDeviceHeaders())) headers.set(name, value);
  try {
    return await spaceRequest<T>(path, { ...init, headers });
  } catch (cause) {
    if (!(cause instanceof SpaceRequestError)) throw cause;
    const known = Object.keys(knownFailures).find(
      (code) => cause.code === code || cause.responseText.includes(`"${code}"`),
    );
    if (!known) throw cause;
    throw new SpaceRequestError(knownFailures[known], cause.status, known, cause.responseText);
  }
}

const json = (method: string, body: unknown): SpaceRequestInit => ({
  method,
  body: JSON.stringify(body),
  headers: { "Content-Type": "application/json" },
});

function blobOf(bytes: ArtifactBytes, mime = "application/octet-stream"): Blob {
  if (bytes instanceof Blob) return bytes;
  const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  return new Blob([view.slice().buffer as ArrayBuffer], { type: mime });
}

function hex(bytes: Uint8Array): string {
  return Array.from(bytes, (value) => value.toString(16).padStart(2, "0")).join("");
}

async function put(target: UploadTarget, body: Blob, generation: number): Promise<string> {
  assertStableSpaceAccount(generation);
  const headers = new Headers();
  for (const [name, value] of Object.entries(target.headers ?? {})) {
    if (!value || /^(host|content-length|connection|origin)$/i.test(name)) continue;
    headers.set(name, value);
  }
  const response = await fetch(target.url, {
    method: target.method || "PUT",
    headers,
    body,
    credentials: "omit",
  });
  assertStableSpaceAccount(generation);
  if (!response.ok)
    throw new SpaceRequestError("The upload didn't go through. Try again.", response.status);
  return (response.headers.get("ETag") ?? "").replace(/"/g, "");
}

async function upload(spaceId: string, blob: Blob): Promise<string> {
  if (blob.size === 0) throw new SpaceRequestError("An empty file can't be saved.", 400, "empty");
  const generation = readAPISessionGeneration();
  const digest = await crypto.subtle.digest("SHA-256", await blob.arrayBuffer());
  assertStableSpaceAccount(generation);
  const started = await request<UploadStart>(
    `${spacePath(spaceId)}/uploads`,
    json("POST", { sha256: hex(new Uint8Array(digest)), size: blob.size }),
  );
  if (started.present) return started.upload_id;
  const complete = `${spacePath(spaceId)}/uploads/${encodeURIComponent(started.upload_id)}/complete`;
  if (started.multipart) {
    const { part_size: size, parts } = started.multipart;
    const done: { number: number; etag: string }[] = [];
    for (const part of parts) {
      const start = (part.number - 1) * size;
      const etag = await put({ url: part.url }, blob.slice(start, start + size), generation);
      done.push({ number: part.number, etag });
    }
    await request(complete, json("POST", { parts: done }));
    return started.upload_id;
  }
  if (started.single) await put(started.single, blob, generation);
  await request(complete, json("POST", {}));
  return started.upload_id;
}

export function newArtifactId(): string {
  return `art_${crypto.randomUUID()}`;
}

export function mimeOfName(name: string): string {
  const extension = name.split(".").pop()?.toLowerCase() ?? "";
  return mimeByExtension[extension] ?? "application/octet-stream";
}

const mimeByExtension: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  heic: "image/heic",
  mp4: "video/mp4",
  mov: "video/quicktime",
  webm: "video/webm",
  mp3: "audio/mpeg",
  wav: "audio/wav",
  m4a: "audio/mp4",
  ogg: "audio/ogg",
  pdf: "application/pdf",
  json: "application/json",
  csv: "text/csv",
  md: "text/markdown",
  txt: "text/plain",
  html: "text/html",
  zip: "application/zip",
};

export const artifactsAPI = {
  async list(
    spaceId: string,
    filter: { agent_id?: string; thread_id?: string; project_id?: string } = {},
  ): Promise<Artifact[]> {
    const found: Artifact[] = [];
    let cursor = "";
    do {
      const query = new URLSearchParams({ limit: String(PAGE) });
      for (const [key, value] of Object.entries(filter)) if (value) query.set(key, value);
      if (cursor) query.set("cursor", cursor);
      const page = await request<{ artifacts: Artifact[]; next_cursor?: string }>(
        `${spacePath(spaceId)}?${query}`,
      );
      found.push(...page.artifacts);
      cursor = page.next_cursor ?? "";
    } while (cursor);
    return found;
  },
  get: (spaceId: string, id: string) => request<Artifact>(artifactPath(spaceId, id)),
  async create(
    spaceId: string,
    name: string,
    bytes: ArtifactBytes,
    options: ArtifactTags & { mime?: string; id?: string } = {},
  ): Promise<Artifact> {
    const { mime: givenMime, id, ...tags } = options;
    const mime = givenMime || (bytes instanceof Blob && bytes.type) || mimeOfName(name);
    const uploadId = await upload(spaceId, blobOf(bytes, mime));
    return request<Artifact>(
      spacePath(spaceId),
      json("POST", { id: id ?? newArtifactId(), name, mime, upload_id: uploadId, ...tags }),
    );
  },
  async saveVersion(
    spaceId: string,
    id: string,
    bytes: ArtifactBytes,
    tags: { agent_id?: string; thread_id?: string } = {},
  ): Promise<Artifact> {
    const uploadId = await upload(spaceId, blobOf(bytes));
    return request<Artifact>(
      `${artifactPath(spaceId, id)}/versions`,
      json("POST", { upload_id: uploadId, ...tags }),
    );
  },
  rename: (spaceId: string, id: string, name: string) =>
    request<Artifact>(artifactPath(spaceId, id), json("PATCH", { name })),
  remove: (spaceId: string, id: string) => request(artifactPath(spaceId, id), { method: "DELETE" }),
  versions: (spaceId: string, id: string) =>
    request<{ versions: ArtifactVersion[] }>(`${artifactPath(spaceId, id)}/versions`).then(
      (answer) => answer.versions,
    ),
  restoreVersion: (spaceId: string, id: string, version: number) =>
    request<Artifact>(`${artifactPath(spaceId, id)}/versions/${version}/restore`, {
      method: "POST",
    }),
  removeVersion: (spaceId: string, id: string, version: number) =>
    request(`${artifactPath(spaceId, id)}/versions/${version}`, { method: "DELETE" }),
  clearHistory: (spaceId: string, id: string) =>
    request<Artifact>(`${artifactPath(spaceId, id)}/versions/clear`, { method: "POST" }),
  contentPath: (spaceId: string, id: string, version?: number) =>
    `${artifactPath(spaceId, id)}/content${version ? `?version=${version}` : ""}`,
  content: (spaceId: string, id: string, version?: number) =>
    fetchProtectedBlob(artifactsAPI.contentPath(spaceId, id, version)),
  download: (spaceId: string, artifact: Pick<Artifact, "id" | "name">, version?: number) =>
    downloadProtectedFile(artifactsAPI.contentPath(spaceId, artifact.id, version), artifact.name),
};
