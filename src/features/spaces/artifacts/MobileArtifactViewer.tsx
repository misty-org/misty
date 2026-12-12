import { useEffect, useState } from "react";
import {
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  OverflowFadeText,
  PaneLoading,
  Prose,
  Text,
} from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";

export function MobileArtifactViewer({
  spaceId,
  artifactId,
}: {
  spaceId: string;
  artifactId: string;
}) {
  const [artifact, setArtifact] = useState<Artifact | null>(null);
  const [text, setText] = useState<string | null>(null);
  const [imageUrl, setImageUrl] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    let revokedUrl = "";
    setLoading(true);
    setError("");
    void (async () => {
      try {
        const meta = await artifactsAPI.get(spaceId, artifactId);
        if (!active) return;
        setArtifact(meta);
        const bytes = await artifactsAPI.bytes(spaceId, artifactId);
        if (!active) return;
        const mime = meta.mime ?? "";
        if (mime.startsWith("image/") || /\.(png|jpe?g|gif|webp|svg)$/i.test(meta.name)) {
          revokedUrl = URL.createObjectURL(
            new Blob([new Uint8Array(bytes)], { type: mime || "image/png" }),
          );
          setImageUrl(revokedUrl);
        } else if (
          mime.startsWith("text/") ||
          mime.includes("json") ||
          mime.includes("markdown") ||
          /\.(md|txt|json|csv|ts|tsx|js|rs|go|py)$/i.test(meta.name)
        ) {
          const body = new TextDecoder().decode(bytes);
          if (active) setText(body);
        }
      } catch (err) {
        if (active) setError(err instanceof Error ? err.message : "Could not open artifact");
      } finally {
        if (active) setLoading(false);
      }
    })();
    return () => {
      active = false;
      if (revokedUrl) URL.revokeObjectURL(revokedUrl);
    };
  }, [spaceId, artifactId]);

  const title = artifact?.name ?? "Artifact";
  return (
    <FramedPage
      header={
        <FramedBar
          start={
            <div className="flex min-w-0 items-center gap-1.5">
              <MobileBackSlot />
              <Text size="control" weight="semibold" tone="bright" className="min-w-0">
                <OverflowFadeText>{title}</OverflowFadeText>
              </Text>
            </div>
          }
        />
      }
    >
      {loading ? (
        <PaneLoading label="Loading artifact" />
      ) : error ? (
        <ErrorState title="Artifact couldn’t open" line={error} />
      ) : imageUrl ? (
        <div className="flex h-full items-center justify-center p-4">
          <img
            src={imageUrl}
            alt={title}
            className="max-h-full max-w-full rounded-xl object-contain"
          />
        </div>
      ) : text !== null ? (
        <div className="overflow-y-auto px-4 pt-3 pb-8">
          <Prose>
            <pre className="whitespace-pre-wrap break-words font-sans text-body">{text}</pre>
          </Prose>
        </div>
      ) : (
        <EmptyState
          title={title}
          line="Open this file on desktop to edit with the full native editor."
        />
      )}
    </FramedPage>
  );
}
