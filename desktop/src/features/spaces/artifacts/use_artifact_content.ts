import { useEffect, useRef, useState } from "react";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { cachedBlob, keepBlob } from "@/shared/lib/blob_cache";
import type { Artifact } from "./artifact_types";
import { coverKind, coverTheme, drawCover } from "./artifact_covers";

const RUNNING_AT_ONCE = 2;
const COVER_WAIT_MS = 45_000;
const thumbs = new Map<string, Promise<string>>();
const waiting: (() => void)[] = [];
let running = 0;

const thumbKey = (
  artifact: Pick<Artifact, "space_id" | "id" | "current_version" | "mime" | "name" | "size">,
) => {
  const base = `${artifact.space_id}:${artifact.id}:${artifact.current_version}`;
  const kind = coverKind(artifact);
  if (kind === "image") return base;
  return `${base}:${coverTheme()}:v2:${kind}:${artifact.name}`;
};

async function inTurn<T>(work: () => Promise<T>): Promise<T> {
  if (running >= RUNNING_AT_ONCE) await new Promise<void>((resolve) => waiting.push(resolve));
  running += 1;
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      work(),
      new Promise<never>((_, reject) => {
        timer = setTimeout(
          () => reject(new Error("The cover took too long to draw.")),
          COVER_WAIT_MS,
        );
      }),
    ]);
  } finally {
    clearTimeout(timer);
    running -= 1;
    waiting.shift()?.();
  }
}

async function thumbBlob(artifact: Artifact): Promise<Blob> {
  const kind = coverKind(artifact);
  if (!kind) throw new Error("No cover for this kind of file.");
  const stored = `artifact-thumb:${thumbKey(artifact)}`;
  const kept = await Promise.race([
    cachedBlob(stored),
    new Promise<undefined>((resolve) => setTimeout(() => resolve(undefined), 3_000)),
  ]);
  if (kept) return kept;
  return inTurn(async () => {
    const full = await artifactsAPI.content(
      artifact.space_id,
      artifact.id,
      artifact.current_version,
    );
    const thumb =
      kind === "image"
        ? await drawCover(kind, artifact, full).catch(() => full)
        : await drawCover(kind, artifact, full);
    void keepBlob(stored, thumb, `artifact-thumb:${artifact.space_id}:${artifact.id}:`);
    return thumb;
  });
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
    (artifact) => !artifact.id.startsWith("pending_") && coverKind(artifact) !== null,
  );
  const wantedKey = wanted.map(thumbKey).join("\n");
  const latest = useRef(wanted);
  useEffect(() => {
    latest.current = wanted;
  });
  useEffect(() => {
    let live = true;
    for (const artifact of latest.current) {
      const key = thumbKey(artifact);
      void thumbOf(artifact).then(
        (url) => {
          if (live)
            setUrls((current) => (current[key] === url ? current : { ...current, [key]: url }));
        },
        () => undefined,
      );
    }
    return () => {
      live = false;
    };
  }, [wantedKey]);
  const visible: Record<string, string> = {};
  for (const artifact of wanted) {
    const url = urls[thumbKey(artifact)];
    if (url) visible[artifact.id] = url;
  }
  return visible;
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
  asText: boolean | "html",
): ArtifactContent & { retry(): void } {
  const [content, setContent] = useState<ArtifactContent>({ state: "loading" });
  const [round, setRound] = useState(0);
  useEffect(() => {
    let live = true;
    let url = "";
    setContent({ state: "loading" });
    async function open() {
      try {
        const blob = await artifactsAPI.content(spaceId, artifactId, version);
        if (!live) return;
        if (asText !== "html") url = URL.createObjectURL(blob);
        const textLimit = asText === "html" ? 10 * 1024 * 1024 : TEXT_LIMIT;
        const text = asText && blob.size <= textLimit ? await blob.text() : undefined;
        if (live) setContent({ state: "ready", url, text });
      } catch (cause) {
        if (live)
          setContent({
            state: "failed",
            error:
              cause instanceof Error && cause.message
                ? cause.message
                : "The preview couldn't load.",
          });
      }
    }
    void open();
    return () => {
      live = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [spaceId, artifactId, version, asText, round]);
  return { ...content, retry: () => setRound((value) => value + 1) };
}
