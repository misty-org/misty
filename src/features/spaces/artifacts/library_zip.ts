// Adapted from Orca 298e0587 artifact-delete-batch. The same serial, stop-on-
// stale policy applies to read-only local export. Never publish or mutate rows.
import { libraryExportLimit, type LibraryExportItem } from "@misty/ui";
import {
  readAPIAccountId,
  readAPISessionGeneration,
  isAPISignedOut,
  isAPISessionTransitioning,
} from "@/api/client/session";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { libraryAPI } from "./personal_library";
import { spaceArtifactsNow } from "./use_space_artifacts";
import type { Artifact } from "./artifact_types";

export function exportScope() {
  return JSON.stringify([
    readAPISessionGeneration(),
    readAPIAccountId(),
    currentProfile().id,
    currentWindowId(),
    spaceWindow().spaceId,
  ]);
}

function unavailable(): never {
  throw new Error("File selection is no longer available.");
}

function entryName(raw: string, taken: Set<string>) {
  // Flat portable file names. No hidden entries, absolute paths, device
  // aliases, bidi controls, separators or collisions on case-folding volumes.
  const name =
    Array.from(
      raw
        .normalize("NFKC")
        .replace(/[<>:"/\\|?*\p{Cc}\p{Cf}]/gu, "_")
        .replace(/^[.\s]+|[.\s]+$/g, ""),
    )
      .slice(0, 56)
      .join("")
      .replace(/[.\s]+$/g, "") || "File";
  const dot = name.lastIndexOf(".");
  const ext = dot > 0 ? name.slice(dot) : "";
  const base = dot > 0 ? name.slice(0, dot) : name;
  const stem = /^(?:com[0-9]|lpt[0-9]|con|prn|aux|nul|clock\$)(?:\s*\.|\s*$)/i.test(name)
    ? "_" + base
    : base;
  let label = stem + ext;
  for (let i = 2; taken.has(label.toLowerCase()); i++) label = stem + " (" + i + ")" + ext;
  taken.add(label.toLowerCase());
  return label;
}

function matches(
  row: LibraryExportItem,
  source: Artifact | undefined,
  space?: string,
): source is Artifact {
  return (
    !!source &&
    source.id === row.id &&
    source.name === row.name &&
    source.current_version === row.version &&
    source.size === row.size &&
    (space ? source.space_id === space : !source.space_id) &&
    !("pinned" in source)
  );
}

export async function downloadLibraryZip(options: {
  space?: string;
  owner: string;
  rows: LibraryExportItem[];
  current(): Map<string, Artifact> | undefined;
  signal: AbortSignal;
  progress(done: number): void;
}) {
  const { space, rows, signal, owner, progress } = options;
  if (
    !rows.length ||
    rows.length > libraryExportLimit.count ||
    new Set(rows.map((r) => r.id)).size !== rows.length ||
    rows.some(
      (r) =>
        !/^[-a-zA-Z0-9_]{1,180}$/.test(r.id) ||
        r.id.startsWith("pending_") ||
        !Number.isSafeInteger(r.version) ||
        r.version < 1 ||
        !Number.isSafeInteger(r.size) ||
        r.size < 0,
    ) ||
    rows.reduce((n, r) => n + r.size, 0) > libraryExportLimit.bytes
  )
    unavailable();
  const check = () => {
    if (
      signal.aborted ||
      document.hidden ||
      owner !== exportScope() ||
      isAPISignedOut() ||
      isAPISessionTransitioning() ||
      (space && spaceWindow().spaceId !== space)
    )
      unavailable();
    const current = options.current();
    if (!current || rows.some((row) => !matches(row, current.get(row.id), space))) unavailable();
    if (space) {
      const now = spaceArtifactsNow(space);
      if (!now.loaded || now.error) unavailable();
      const all = new Map(now.artifacts.map((file) => [file.id, file]));
      if (rows.some((row) => !matches(row, all.get(row.id), space))) unavailable();
    }
    return current;
  };
  check();
  const Zip = (await import("jszip")).default;
  const zip = new Zip();
  const used = new Set<string>();
  let completed = 0;
  for (const item of rows) {
    const file = check().get(item.id)!;
    let data: Uint8Array;
    if (space) {
      const live = await artifactsAPI.get(space, item.id);
      check();
      if (!matches(item, live, space)) unavailable();
      data = await artifactsAPI.bytes(space, item.id, item.version);
    } else {
      const blob = await libraryAPI.content(file, item.version, signal);
      check();
      if (blob.size !== item.size) unavailable();
      data = new Uint8Array(await blob.arrayBuffer());
    }
    check();
    if (data.byteLength !== item.size) unavailable();
    zip.file(entryName(item.name, used), data, { createFolders: false });
    progress(++completed);
  }
  const result = await zip.generateAsync({ type: "arraybuffer", compression: "STORE" });
  check();
  const url = URL.createObjectURL(new Blob([result], { type: "application/zip" }));
  try {
    const link = document.createElement("a");
    link.href = url;
    link.download = "Misty Library.zip";
    link.rel = "noopener";
    link.click();
  } finally {
    window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
  }
}
