import { typeOfName } from "@misty/work/files/file_kinds";
import { libraryFailures } from "@misty/work/files/library_list";
import { invoke } from "@tauri-apps/api/core";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { spaceRequest, SpaceRequestError } from "./api";
import type { SpaceRequestInit } from "./space_request_types";
import type {
  Artifact,
  ArtifactBytes,
  ArtifactPlace,
  ArtifactTags,
  ArtifactVersion,
} from "@/features/spaces/artifacts/artifact_types";
import { seedArtifact, seedArtifacts } from "@/features/spaces/artifacts/artifact_handoff";

const spacePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
const artifactPath = (spaceId: string, id: string) =>
  `${spacePath(spaceId)}/${encodeURIComponent(id)}`;

const knownFailures: Record<string, string> = {
  ...libraryFailures,
  public_artifacts_not_configured: "Public publishing is not configured on this server.",
  unsupported_artifact_type: "Only HTML and Markdown artifacts can be published.",
  in_trash: "That is in Trash. Restore it first.",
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

const patch = (spaceId: string, id: string, change: ArtifactPlace | { trashed: boolean }) =>
  request<unknown>(artifactPath(spaceId, id), {
    method: "PATCH",
    body: JSON.stringify(change),
  })
    .then(open)
    .then((item) => {
      seedArtifact(item);
      return item;
    });

export const artifactsAPI = {
  list: (spaceId: string): Promise<Artifact[]> =>
    native<Artifact[]>("project_artifacts_list", {
      spaceId,
    }).then((items) => {
      seedArtifacts(items);
      return items;
    }),
  trash: (spaceId: string): Promise<Artifact[]> =>
    native<Artifact[]>("project_artifacts_list", { spaceId, trash: true }),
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
    const mime = options.mime || (bytes instanceof Blob && bytes.type) || typeOfName(name);
    const raw = await bytesOf(bytes);
    const made = await native<Artifact>("project_artifact_create", raw, {
      headers: {
        "x-space": header(spaceId),
        "x-path": header(options.path),
        "x-name": header(name),
        "x-mime": header(mime),
        "x-place": header(options.place && JSON.stringify(options.place)),
      },
    });
    seedArtifact(made, raw);
    return made;
  },
  async saveVersion(spaceId: string, id: string, bytes: ArtifactBytes): Promise<Artifact> {
    const raw = await bytesOf(bytes);
    const saved = await native<Artifact>("project_artifact_save_version", raw, {
      headers: {
        "x-space": header(spaceId),
        "x-artifact": header(id),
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
  /** Moves it, or changes its icon or who can see it. */
  place: (spaceId: string, id: string, change: ArtifactPlace) => patch(spaceId, id, change),
  setTrashed: (spaceId: string, id: string, trashed: boolean) => patch(spaceId, id, { trashed }),
  /** Deletes it for good. */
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
  diskSync: (spaceId: string, workspaceDir: string, artifactIds?: string[]) =>
    native<DiskSyncResult>("artifact_disk_sync", {
      spaceId,
      workspaceDir,
      artifactIds: artifactIds ?? null,
    }),
  diskStatus: (spaceId: string, workspaceDir: string) =>
    native<DiskArtifactEntry[]>("artifact_disk_status", { spaceId, workspaceDir }),
  diskPush: (
    spaceId: string,
    workspaceDir: string,
    options?: {
      slugs?: string[];
      actorKind?: string;
      actorAgentLabel?: string;
      actorConversationId?: string;
    },
  ) =>
    native<DiskPushResult>("artifact_disk_push", {
      spaceId,
      workspaceDir,
      slugs: options?.slugs ?? null,
      actorKind: options?.actorKind ?? null,
      actorAgentLabel: options?.actorAgentLabel ?? null,
      actorConversationId: options?.actorConversationId ?? null,
    }),
};

export interface DiskArtifactEntry {
  slug: string;
  artifact_id: string | null;
  name: string;
  doc_type: string;
  file_path: string;
  status: "clean" | "modified" | "new";
  version: number;
}

export interface DiskSyncResult {
  mirror_dir: string;
  synced: DiskArtifactEntry[];
  skipped: number;
}

export interface DiskPushResult {
  pushed: DiskArtifactEntry[];
  errors: string[];
}
