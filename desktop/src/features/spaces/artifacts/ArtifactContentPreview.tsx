import { useEffect, useState } from "react";
import {
  ArtifactHtmlPreview,
  CodeText,
  MenuItem,
  PaneLoading,
  PlaceholderIcon,
  Text,
  ZoomControl,
  notify,
  type ArtifactHtmlVersionOption,
} from "@misty-ui/desktop";
import {
  CanvasCommentOverlay,
  type ArtifactCommentAnchor,
  type ArtifactCommentThread,
} from "@/features/spaces/comments";
import { artifactKind, artifactKindIcons, htmlArtifact, type ArtifactKind } from "./artifactKinds";
import type { Artifact } from "./artifactTypes";
import { readOwnArtifactText } from "./artifactTextFindStore";
import { ArtifactTextView } from "./ArtifactTextView";
import { useArtifactContent } from "./useArtifactContent";

export const previewKinds = new Set<ArtifactKind>([
  "image",
  "video",
  "audio",
  "text",
  "data",
  "sheet",
]);
const textKinds = new Set<ArtifactKind>(["text", "data", "sheet"]);

export interface HtmlCommentOverlayControls {
  threads: readonly ArtifactCommentThread[];
  pinMode: boolean;
  onPinModeChange(active: boolean): void;
  selectedThreadId?: string | null;
  onSelectThread(thread: ArtifactCommentThread): void;
  onCreatePin(anchor: ArtifactCommentAnchor): void;
  pendingAnchor?: ArtifactCommentAnchor | null;
  onSourceLoaded?(text: string): void;
}

export async function exportHtmlBundleZip(files: Record<string, string>, baseName: string) {
  try {
    const JSZip = (await import("jszip")).default;
    const zip = new JSZip();
    for (const [path, contents] of Object.entries(files)) {
      const clean = path.replace(/^\/+/, "").replace(/\.\./g, "_");
      if (clean) zip.file(clean, contents);
    }
    const raw = await zip.generateAsync({ type: "arraybuffer", compression: "DEFLATE" });
    const url = URL.createObjectURL(new Blob([raw], { type: "application/zip" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${baseName || "artifact"}.zip`;
    a.rel = "noopener";
    a.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 20_000);
  } catch (cause) {
    notify({
      message:
        cause instanceof Error && cause.message ? cause.message : "Could not export ZIP bundle.",
      tone: "error",
    });
  }
}

/** What a file holds. In a panel it stays small; a page of its own it fills. */
export function ArtifactContentPreview(props: {
  artifact: Artifact;
  version: number;
  full?: boolean;
  htmlComments?: HtmlCommentOverlayControls;
  htmlVersions?: readonly ArtifactHtmlVersionOption[];
  onSelectVersion?(version: number): void;
}) {
  const { artifact, version, full = false, htmlComments, htmlVersions, onSelectVersion } = props;
  const most = full ? "max-h-full" : "max-h-80";
  const kind = artifactKind(artifact);
  const asText = textKinds.has(kind);
  const html = htmlArtifact(artifact);
  const ownText =
    full && asText ? readOwnArtifactText(artifact.space_id, artifact.id, version) : undefined;
  const content = useArtifactContent(
    artifact.space_id,
    artifact.id,
    version,
    html ? "html" : asText,
  );
  const htmlOverlay =
    html && htmlComments ? (
      <CanvasCommentOverlay
        mode="html"
        threads={htmlComments.threads}
        pinMode={htmlComments.pinMode}
        onPinModeChange={htmlComments.onPinModeChange}
        selectedThreadId={htmlComments.selectedThreadId}
        onSelectThread={htmlComments.onSelectThread}
        onCreatePin={htmlComments.onCreatePin}
        pendingAnchor={htmlComments.pendingAnchor}
      />
    ) : null;

  useEffect(() => {
    if (html && content.state === "ready" && content.text !== undefined) {
      htmlComments?.onSourceLoaded?.(content.text);
    }
  }, [content, html, htmlComments]);

  if (!previewKinds.has(kind))
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (content.state !== "ready") {
    if (ownText !== undefined) {
      return (
        <ArtifactTextView
          artifact={artifact}
          version={version}
          kind={kind}
          html={html}
          initialText={ownText}
          htmlOverlay={htmlOverlay}
          onTextReady={htmlComments?.onSourceLoaded}
        />
      );
    }
    return (
      <div className="grid h-40 place-items-center">
        <PaneLoading
          inline
          label="Loading the preview"
          what="the preview"
          error={content.state === "failed" ? content.error : null}
          onRetry={content.retry}
        />
      </div>
    );
  }
  if (kind === "image")
    return <ArtifactImageZoom src={content.url} alt={artifact.name} full={full} most={most} />;
  if (kind === "video")
    return (
      <video
        src={content.url}
        controls
        preload="metadata"
        playsInline
        className={`${most} w-full rounded-[var(--radius-sm)]`}
      />
    );
  if (kind === "audio") return <audio src={content.url} controls className="w-full" />;
  if (html && content.text === undefined)
    return (
      <Text tone="muted" wrap>
        Download this file to read it. HTML previews support files up to 10 MB.
      </Text>
    );
  if (content.text === undefined)
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (full && asText)
    return (
      <ArtifactTextView
        artifact={artifact}
        version={version}
        kind={kind}
        html={html}
        initialText={ownText ?? content.text}
        htmlOverlay={htmlOverlay}
        htmlVersions={htmlVersions}
        onSelectVersion={onSelectVersion}
        onExportHtmlZip={exportHtmlBundleZip}
        onTextReady={htmlComments?.onSourceLoaded}
      />
    );
  if (html)
    return (
      <div className="relative">
        <ArtifactHtmlPreview
          name={artifact.name}
          text={content.text}
          defaultInteractive
          versions={htmlVersions}
          selectedVersion={version}
          onSelectVersion={onSelectVersion}
          onExportZip={exportHtmlBundleZip}
        />
        {htmlOverlay}
      </div>
    );
  if (kind === "text")
    return (
      <Text
        size="meta"
        wrap
        className={`${full ? "" : "max-h-80 overflow-y-auto"} whitespace-pre-wrap`}
      >
        {content.text}
      </Text>
    );
  return (
    <CodeText className={full ? undefined : "max-h-80 overflow-y-auto"}>{content.text}</CodeText>
  );
}

const ARTIFACT_IMAGE_ZOOMS = [0.5, 1, 1.5, 2, 3];

function ArtifactImageZoom({
  src,
  alt,
  full,
  most,
}: {
  src: string;
  alt: string;
  full: boolean;
  most: string;
}) {
  const [zoom, setZoom] = useState(1);
  if (!full) {
    return (
      <img src={src} alt={alt} className={`${most} w-full object-contain`} draggable={false} />
    );
  }
  return (
    <div className="flex h-full min-h-0 w-full flex-col gap-2">
      <div className="flex justify-end">
        <ZoomControl
          value={`${Math.round(zoom * 100)}%`}
          canZoomOut={zoom > 0.25}
          canZoomIn={zoom < 4}
          onZoomOut={() => setZoom((z) => Math.max(0.25, Math.round((z - 0.25) * 100) / 100))}
          onZoomIn={() => setZoom((z) => Math.min(4, Math.round((z + 0.25) * 100) / 100))}
        >
          {ARTIFACT_IMAGE_ZOOMS.map((level) => (
            <MenuItem
              key={level}
              label={`${Math.round(level * 100)}%`}
              onSelect={() => setZoom(level)}
            />
          ))}
        </ZoomControl>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto">
        <img
          src={src}
          alt={alt}
          style={{ transform: `scale(${zoom})` }}
          className={`${most} max-w-full object-contain transition-transform`}
          draggable={false}
        />
      </div>
    </div>
  );
}
