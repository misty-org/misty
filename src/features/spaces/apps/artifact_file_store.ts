import { FILE_TEXT, type FileEntry, type FileStore } from "@misty/sdk";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { artifactFileRef, artifactHostError } from "./artifact_app_files";

const LIVE_TEXT_EXTENSIONS = new Set([
  ".txt",
  ".text",
  ".md",
  ".markdown",
  ".mdx",
  ".rst",
  ".adoc",
  ".csv",
  ".tsv",
  ".log",
  ".ini",
  ".cfg",
  ".conf",
  ".toml",
  ".yaml",
  ".yml",
  ".json",
  ".jsonc",
  ".xml",
  ".html",
  ".htm",
  ".css",
  ".scss",
  ".less",
  ".js",
  ".mjs",
  ".cjs",
  ".jsx",
  ".ts",
  ".tsx",
  ".py",
  ".rb",
  ".go",
  ".rs",
  ".java",
  ".kt",
  ".swift",
  ".c",
  ".h",
  ".cc",
  ".cpp",
  ".hpp",
  ".cs",
  ".php",
  ".sh",
  ".bash",
  ".zsh",
  ".fish",
  ".sql",
  ".lua",
  ".r",
  ".tex",
  ".vue",
  ".svelte",
  ".graphql",
  ".proto",
]);

export function liveTextName(entry: Pick<FileEntry, "name">): string | null {
  const dot = entry.name.lastIndexOf(".");
  const extension = dot >= 0 ? entry.name.slice(dot).toLowerCase() : "";
  return LIVE_TEXT_EXTENSIONS.has(extension) ? FILE_TEXT : null;
}

export function artifactEntry(artifact: Artifact): FileEntry {
  const at = Date.parse(artifact.updated_at);
  return {
    id: artifact.id,
    path: `/${artifact.name}`,
    name: artifact.name,
    kind: "file",
    size: artifact.size,
    mtime_ms: Number.isFinite(at) ? at : 0,
    state: "downloaded",
    version: artifact.current_version,
    content_version: artifact.current_version,
  };
}

async function guard<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (cause) {
    throw artifactHostError(cause);
  }
}

export function artifactFileStore(spaceId: string): FileStore {
  const known = new Map<string, Artifact>();
  const keep = (artifact: Artifact) => {
    known.set(artifact.id, artifact);
    return artifactEntry(artifact);
  };
  return {
    entry: (fileId) =>
      guard(() => artifactsAPI.get(spaceId, fileId)).then(keep, (cause: unknown) => {
        if (artifactHostError(cause).code === "not_found") return null;
        throw cause;
      }),
    read: (entry) =>
      guard(() => artifactsAPI.content(spaceId, entry.id)).then((blob) => blob.arrayBuffer()),
    write: async (entry, data) => {
      const saved = await guard(() => artifactsAPI.saveVersion(spaceId, entry.id, data));
      announceArtifact(saved);
      return keep(saved);
    },
    copy: async (entry, name, data) => {
      const mime = known.get(entry.id)?.mime;
      const made = await guard(() => artifactsAPI.create(spaceId, name, data, { mime }));
      announceArtifact(made);
      return keep(made);
    },
    watch: (listener) =>
      onArtifactChange((change) => {
        if (change.spaceId !== spaceId) return;
        if (change.kind === "deleted") {
          known.delete(change.id);
          listener({ items: [], removed: [change.id] });
          return;
        }
        listener({ items: [keep(change.artifact)] });
      }),
    async versions(fileId) {
      const artifact = known.get(fileId) ?? (await guard(() => artifactsAPI.get(spaceId, fileId)));
      return { version: artifact.current_version, content_version: artifact.current_version };
    },
    ref: (entry) => {
      const artifact = known.get(entry.id);
      return artifact
        ? artifactFileRef(artifact)
        : {
            id: entry.id,
            name: entry.name,
            mime: "application/octet-stream",
            size: entry.size,
            version: entry.version,
            updated_at: new Date(entry.mtime_ms).toISOString(),
          };
    },
  };
}
