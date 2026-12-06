import { useEffect, useRef, useState } from "react";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { cachedBlob, keepBlob } from "@/shared/lib/blob_cache";
import type { Artifact } from "./artifact_types";

const THUMB_LIMIT = 12_000_000;
const THUMB_EDGE = 640;
const thumbs = new Map<string, Promise<string>>();

const thumbKey = (artifact: Pick<Artifact, "space_id" | "id" | "current_version">) =>
  `${artifact.space_id}:${artifact.id}:${artifact.current_version}`;

async function shrunk(blob: Blob): Promise<Blob> {
  if (/^image\/(svg\+xml|gif)$/.test(blob.type) || typeof createImageBitmap !== "function") return blob;
  const bitmap = await createImageBitmap(blob);
  const scale = Math.min(1, THUMB_EDGE / Math.max(bitmap.width, bitmap.height));
  if (scale === 1) {
    bitmap.close();
    return blob;
  }
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bitmap.width * scale));
  canvas.height = Math.max(1, Math.round(bitmap.height * scale));
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  const small = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/webp", 0.85));
  return small && small.size < blob.size ? small : blob;
}

async function thumbBlob(artifact: Artifact): Promise<Blob> {
  const stored = `artifact-thumb:${thumbKey(artifact)}`;
  const kept = await cachedBlob(stored);
  if (kept) return kept;
  const full = await artifactsAPI.content(artifact.space_id, artifact.id, artifact.current_version);
  const thumb = await shrunk(full).catch(() => full);
  void keepBlob(stored, thumb, `artifact-thumb:${artifact.space_id}:${artifact.id}:`);
  return thumb;
}

function thumbOf(artifact: Artifact): Promise<string> {
  const key = thumbKey(artifact);
  let found = thumbs.get(key);
  if (!found) {
    found = thumbBlob(artifact).then((blob) => URL.createObjectURL(blob));
    found.catch(() => thumbs.delete(key));
    thumbs.set(key, found);
  }
  return found;
}

export function useArtifactThumbs(artifacts: Artifact[]): Record<string, string> {
  const [urls, setUrls] = useState<Record<string, string>>({});
  const wanted = artifacts.filter(
    (artifact) => artifact.mime.startsWith("image/") && artifact.size <= THUMB_LIMIT,
  );
  const wantedKey = wanted.map(thumbKey).join("\n");
  const latest = useRef(wanted);
  useEffect(() => {
    latest.current = wanted;
  });
  useEffect(() => {
    let live = true;
    for (const artifact of latest.current)
      void thumbOf(artifact).then(
        (url) => {
          if (live) setUrls((current) => (current[artifact.id] === url ? current : { ...current, [artifact.id]: url }));
        },
        () => undefined,
      );
    return () => {
      live = false;
    };
  }, [wantedKey]);
  return urls;
}

export type ArtifactContent =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; url: string; text?: string };

const TEXT_LIMIT = 200_000;

export function useArtifactContent(
  spaceId: string,
  artifactId: string,
  version: number,
  asText: boolean,
): ArtifactContent & { retry(): void } {
  const [content, setContent] = useState<ArtifactContent>({ state: "loading" });
  const [round, setRound] = useState(0);
  useEffect(() => {
    let live = true;
    let url = "";
    setContent({ state: "loading" });
    void artifactsAPI.content(spaceId, artifactId, version).then(
      async (blob) => {
        url = URL.createObjectURL(blob);
        const text = asText && blob.size <= TEXT_LIMIT ? await blob.text() : undefined;
        if (live) setContent({ state: "ready", url, text });
        else URL.revokeObjectURL(url);
      },
      (cause: unknown) => {
        if (live)
          setContent({
            state: "failed",
            error: cause instanceof Error && cause.message ? cause.message : "The preview couldn't load.",
          });
      },
    );
    return () => {
      live = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [spaceId, artifactId, version, asText, round]);
  return { ...content, retry: () => setRound((value) => value + 1) };
}
