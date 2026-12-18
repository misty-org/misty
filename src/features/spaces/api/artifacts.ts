import { invoke } from "@tauri-apps/api/core";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { isMobileApp } from "@/shared/platform/mobile";
import { phoneArtifactCommand } from "./phone_artifacts";
import { spaceRequest, SpaceRequestError } from "./api";
import type { SpaceRequestInit } from "./space_request_types";
import type {
  Artifact,
  ArtifactBytes,
  ArtifactTags,
  ArtifactVersion,
  PublishedArtifact,
  PublishedArtifactsList,
} from "@/features/spaces/artifacts/artifact_types";
import { seedArtifact, seedArtifacts } from "@/features/spaces/artifacts/artifact_handoff";

const spacePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
const artifactPath = (spaceId: string, id: string) =>
  `${spacePath(spaceId)}/${encodeURIComponent(id)}`;

export { readDeviceHeaders };

const knownFailures: Record<string, string> = {
  storage_limit: "This Space is out of storage. Delete some artifacts or versions to make room.",
  current_version: "The current version can't be deleted. Restore another version first.",
  public_artifacts_not_configured: "Public publishing is not configured on this server.",
  unsupported_artifact_type: "Only HTML and Markdown artifacts can be published.",
  publication_limit: "Revoke an existing public link before creating another.",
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

type InvokeArgs = Parameters<typeof invoke>[1];
type InvokeOptions = Parameters<typeof invoke>[2];

async function native<T>(command: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  if (isMobileApp()) {
    const headers = options?.headers as Record<string, string> | undefined;
    return (await phoneArtifactCommand(request, command, args, headers)) as T;
  }
  try {
    return await (options ? invoke<T>(command, args, options) : invoke<T>(command, args));
  } catch (cause) {
    const message = typeof cause === "string" ? cause : cause instanceof Error ? cause.message : "";
    if (/no room left/.test(message))
      throw new SpaceRequestError(knownFailures.storage_limit, 413, "storage_limit");
    const missing = /isn't on the server any more/.test(message);
    throw new SpaceRequestError(
      message || "The artifact couldn't be reached.",
      missing ? 404 : 0,
      missing ? "not_found" : undefined,
    );
  }
}

async function bytesOf(bytes: ArtifactBytes): Promise<Uint8Array> {
  if (bytes instanceof Blob) return new Uint8Array(await bytes.arrayBuffer());
  return bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
}

const header = (value: string | undefined) => encodeURIComponent(value ?? "");

const open = (artifact: unknown) => native<Artifact>("project_artifact_open", { artifact });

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
  list: (
    spaceId: string,
    filter: { agent_id?: string; thread_id?: string } = {},
  ): Promise<Artifact[]> =>
    native<Artifact[]>("project_artifacts_list", {
      spaceId,
      agentId: filter.agent_id || null,
      threadId: filter.thread_id || null,
    }).then((items) => {
      seedArtifacts(items);
      return items;
    }),
  get: (spaceId: string, id: string) =>
    native<Artifact>("project_artifact_get", { spaceId, artifactId: id }).then((item) => {
      seedArtifact(item);
      return item;
    }),
  open,
  async create(
    spaceId: string,
    name: string,
    bytes: ArtifactBytes,
    options: ArtifactTags & { mime?: string } = {},
  ): Promise<Artifact> {
    const mime = options.mime || (bytes instanceof Blob && bytes.type) || mimeOfName(name);
    const raw = await bytesOf(bytes);
    const made = await native<Artifact>("project_artifact_create", raw, {
      headers: {
        "x-space": header(spaceId),
        "x-agent": header(options.agent_id),
        "x-thread": header(options.thread_id),
        "x-path": header(options.path),
        "x-name": header(name),
        "x-mime": header(mime),
      },
    });
    seedArtifact(made, raw);
    return made;
  },
  async saveVersion(
    spaceId: string,
    id: string,
    bytes: ArtifactBytes,
    tags: { agent_id?: string; thread_id?: string } = {},
  ): Promise<Artifact> {
    const raw = await bytesOf(bytes);
    const saved = await native<Artifact>("project_artifact_save_version", raw, {
      headers: {
        "x-space": header(spaceId),
        "x-artifact": header(id),
        "x-agent": header(tags.agent_id),
        "x-thread": header(tags.thread_id),
      },
    });
    seedArtifact(saved, raw);
    return saved;
  },
  rename: (spaceId: string, id: string, name: string) =>
    native<Artifact>("project_artifact_rename", { spaceId, artifactId: id, name }).then((item) => {
      seedArtifact(item);
      return item;
    }),
  remove: (spaceId: string, id: string) =>
    request<void>(artifactPath(spaceId, id), { method: "DELETE" }),
  versions: (spaceId: string, id: string) =>
    request<{ versions: ArtifactVersion[] }>(`${artifactPath(spaceId, id)}/versions`).then(
      (answer) => answer.versions,
    ),
  restoreVersion: (spaceId: string, id: string, version: number) =>
    request<unknown>(`${artifactPath(spaceId, id)}/versions/${version}/restore`, {
      method: "POST",
    }).then(open),
  removeVersion: (spaceId: string, id: string, version: number) =>
    request(`${artifactPath(spaceId, id)}/versions/${version}`, { method: "DELETE" }),
  clearHistory: (spaceId: string, id: string) =>
    request<unknown>(`${artifactPath(spaceId, id)}/versions/clear`, { method: "POST" }).then(open),
  listPublications: (spaceId: string, id: string) =>
    request<PublishedArtifactsList>(`${artifactPath(spaceId, id)}/publications`),
  publish: (spaceId: string, id: string, input: { version?: number; title?: string } = {}) =>
    request<{ publication: PublishedArtifact }>(`${artifactPath(spaceId, id)}/publications`, {
      method: "POST",
      body: JSON.stringify(input),
    }).then((answer) => answer.publication),
  revokePublication: (spaceId: string, id: string, slug: string) =>
    request<void>(`${artifactPath(spaceId, id)}/publications/${encodeURIComponent(slug)}`, {
      method: "DELETE",
    }),
  async bytes(spaceId: string, id: string, version?: number): Promise<Uint8Array> {
    const raw = await native<ArrayBuffer>("project_artifact_content", {
      spaceId,
      artifactId: id,
      version: version ?? null,
    });
    return new Uint8Array(raw);
  },
  async content(spaceId: string, id: string, version?: number): Promise<Blob> {
    const [artifact, bytes] = await Promise.all([
      artifactsAPI.get(spaceId, id),
      native<ArrayBuffer>("project_artifact_content", {
        spaceId,
        artifactId: id,
        version: version ?? null,
      }),
    ]);
    return new Blob([bytes], { type: artifact.mime || "application/octet-stream" });
  },
  async download(spaceId: string, artifact: Pick<Artifact, "id" | "name">, version?: number) {
    const blob = await artifactsAPI.content(spaceId, artifact.id, version);
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = artifact.name;
    anchor.rel = "noopener";
    anchor.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
  },
};
