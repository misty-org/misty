import { HostError, type ErrorCode } from "./protocol";
import { acceptsFile, type AppFileRef, type FileHost } from "./space_app_files";
import { appRoute } from "./app_routes";
import { SpaceRequestError } from "@/features/spaces/api/api";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import {
  loadSpaceArtifacts,
  spaceArtifactsNow,
} from "@/features/spaces/artifacts/use_space_artifacts";

type Call = (params: Record<string, unknown>) => Promise<unknown>;

const MAX_PAGE = 200;

export type AppFileChange =
  { kind: "added" | "changed"; file: AppFileRef } | { kind: "removed"; id: string };

export function artifactFileRef(artifact: Artifact): AppFileRef {
  return {
    id: artifact.id,
    name: artifact.name,
    mime: artifact.mime,
    size: Number.isFinite(artifact.size) ? artifact.size : 0,
    version: artifact.current_version,
    updated_at: artifact.updated_at,
  };
}

const messageOf = (cause: unknown) =>
  cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";

const codeByStatus: Record<number, ErrorCode> = {
  400: "invalid",
  403: "permission_denied",
  404: "not_found",
  409: "conflict",
  413: "invalid",
};

export function artifactHostError(cause: unknown): HostError {
  if (cause instanceof HostError) return cause;
  const message = messageOf(cause) || "Something went wrong with the Space's artifacts.";
  const code = cause instanceof SpaceRequestError ? codeByStatus[cause.status] : undefined;
  return new HostError(code ?? "internal", message);
}

const kindsOf = (accept: unknown) =>
  Array.isArray(accept) ? accept.filter((kind): kind is string => typeof kind === "string") : [];

async function bytesOf(value: unknown): Promise<Uint8Array> {
  if (value instanceof Blob) return new Uint8Array(await value.arrayBuffer());
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (ArrayBuffer.isView(value))
    return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  throw new HostError("invalid", "The file's bytes are missing.");
}

async function guard<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (cause) {
    throw artifactHostError(cause);
  }
}

export interface ArtifactFileCalls {
  calls: Record<string, Call>;
  watch(params: unknown, emit: (change: AppFileChange) => void): () => void;
}

export function createArtifactFileCalls(
  spaceId: string,
  appId: string,
  host: Pick<FileHost, "pickFiles" | "saved"> & { openRoute?(path: string): void },
): ArtifactFileCalls {
  const opened = new Map<string, Artifact>();
  let project = "";
  const remember = (artifact: Artifact) => {
    opened.set(artifact.name, artifact);
    project = artifact.project_id || project;
    return artifact;
  };

  const artifactOf = async (fileId: unknown): Promise<Artifact> => {
    if (typeof fileId !== "string" || !fileId)
      throw new HostError("invalid", "The file is missing.");
    try {
      return await artifactsAPI.get(spaceId, fileId);
    } catch (cause) {
      const error = artifactHostError(cause);
      if (error.code === "not_found")
        throw new HostError("not_found", "That file isn't in the Space's artifacts any more.");
      throw error;
    }
  };

  const nameOf = (value: unknown) => {
    if (typeof value !== "string" || !value.trim())
      throw new HostError("invalid", "The file needs a name.");
    const name = value.trim();
    if (name.includes("/") || name.includes("\\"))
      throw new HostError("invalid", "A file's name can't hold a slash.");
    return name;
  };

  const create = async (params: Record<string, unknown>) => {
    const name = nameOf(params.name);
    const bytes = await bytesOf(params.data);
    const mime = typeof params.mime === "string" && params.mime ? params.mime : undefined;
    const made = await guard(() =>
      artifactsAPI.create(spaceId, name, bytes, { mime, project_id: project || undefined }),
    );
    announceArtifact(made);
    return made;
  };

  const calls: Record<string, Call> = {
    "files.list": async ({ accept, limit, cursor }) => {
      await guard(() => loadSpaceArtifacts(spaceId));
      const kinds = kindsOf(accept);
      const all = spaceArtifactsNow(spaceId)
        .artifacts.map(artifactFileRef)
        .filter((file) => acceptsFile(kinds, file.mime, file.name));
      const start = typeof cursor === "string" && /^\d+$/.test(cursor) ? Number(cursor) : 0;
      const size = Math.min(typeof limit === "number" && limit > 0 ? limit : 100, MAX_PAGE);
      const files = all.slice(start, start + size);
      const next = start + size < all.length ? String(start + size) : undefined;
      return { files, next_cursor: next };
    },
    "files.upload": async (params) => artifactFileRef(await create(params)),
    "files.save": async (params) => {
      const name = nameOf(params.name);
      const base = opened.get(name);
      if (!base) {
        const made = remember(await create(params));
        const file = artifactFileRef(made);
        host.saved(file, "new");
        return file;
      }
      const bytes = await bytesOf(params.data);
      let saved: Artifact;
      try {
        saved = await artifactsAPI.saveVersion(spaceId, base.id, bytes);
      } catch (cause) {
        if (artifactHostError(cause).code !== "not_found") throw artifactHostError(cause);
        opened.delete(name);
        const made = remember(await create(params));
        const file = artifactFileRef(made);
        host.saved(file, "new");
        return file;
      }
      announceArtifact(remember(saved));
      const file = artifactFileRef(saved);
      host.saved(file, "version");
      return file;
    },
    "files.pick": async ({ accept, multiple }) => {
      const picked = await host.pickFiles({ accept: kindsOf(accept), multiple: multiple === true });
      for (const file of picked) {
        const known = spaceArtifactsNow(spaceId).artifacts.find((each) => each.id === file.id);
        if (known) remember(known);
      }
      return picked;
    },
    "files.download": async ({ file_id: fileId, version }) => {
      const artifact = await artifactOf(fileId);
      const wanted =
        typeof version === "number" && Number.isSafeInteger(version) && version > 0
          ? version
          : undefined;
      const blob = await guard(() => artifactsAPI.content(spaceId, artifact.id, wanted));
      remember(artifact);
      return { file: artifactFileRef(artifact), data: await blob.arrayBuffer() };
    },
    "files.open": async ({ file_id: fileId, app_id: otherApp }) => {
      const artifact = await artifactOf(fileId);
      if (typeof otherApp === "string" && otherApp && otherApp !== appId) {
        host.openRoute?.(
          `${appRoute(spaceId, otherApp)}?${new URLSearchParams({ file: artifact.id })}`,
        );
        return;
      }
      remember(artifact);
    },
  };

  return {
    calls,
    watch(params, emit) {
      const options = typeof params === "object" && params !== null ? params : {};
      const kinds = kindsOf((options as { accept?: unknown }).accept);
      const seen = new Set(spaceArtifactsNow(spaceId).artifacts.map((artifact) => artifact.id));
      void loadSpaceArtifacts(spaceId).then(() => {
        for (const artifact of spaceArtifactsNow(spaceId).artifacts) seen.add(artifact.id);
      });
      return onArtifactChange((change) => {
        if (change.spaceId !== spaceId) return;
        if (change.kind === "deleted") {
          if (!seen.delete(change.id)) return;
          emit({ kind: "removed", id: change.id });
          return;
        }
        const file = artifactFileRef(change.artifact);
        if (!acceptsFile(kinds, file.mime, file.name)) return;
        const known = seen.has(file.id);
        seen.add(file.id);
        emit({ kind: known ? "changed" : "added", file });
      });
    },
  };
}
