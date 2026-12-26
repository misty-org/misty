import { ArtifactHtmlPreview, CodeText, PaneLoading, PlaceholderIcon, Text } from "@misty/ui";
import { artifactKind, artifactKindIcons, htmlArtifact, type ArtifactKind } from "./artifact_kinds";
import type { Artifact } from "./artifact_types";
import { useArtifactContent } from "./use_artifact_content";

export const previewKinds = new Set<ArtifactKind>([
  "image",
  "video",
  "audio",
  "text",
  "data",
  "sheet",
]);
const textKinds = new Set<ArtifactKind>(["text", "data", "sheet"]);

/** What a file holds. In a panel it stays small; a page of its own it fills. */
export function ArtifactContentPreview(props: {
  artifact: Artifact;
  version: number;
  full?: boolean;
}) {
  const { artifact, version, full = false } = props;
  const most = full ? "max-h-full" : "max-h-80";
  const kind = artifactKind(artifact);
  const asText = textKinds.has(kind);
  const html = htmlArtifact(artifact);
  const content = useArtifactContent(
    artifact.space_id,
    artifact.id,
    version,
    html ? "html" : asText,
  );
  if (!previewKinds.has(kind))
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (content.state !== "ready")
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
  if (kind === "image")
    return (
      <img
        src={content.url}
        alt={artifact.name}
        className={`${most} ${full ? "max-w-full" : "w-full"} object-contain`}
        draggable={false}
      />
    );
  if (kind === "video") return <video src={content.url} controls className={`${most} w-full`} />;
  if (kind === "audio") return <audio src={content.url} controls className="w-full" />;
  if (html && content.text === undefined)
    return (
      <Text tone="muted" wrap>
        Download this file to read it. HTML previews support files up to 1 MB.
      </Text>
    );
  if (content.text === undefined)
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (html) return <ArtifactHtmlPreview name={artifact.name} text={content.text} />;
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
