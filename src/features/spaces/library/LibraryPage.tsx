import { ArtifactsPage } from "@/features/spaces/artifacts/ArtifactsPage";

/** The Library: every document, canvas, whiteboard, sheet and deck in this Space. */
export function LibraryPage({ spaceId }: { spaceId: string }) {
  return <ArtifactsPage spaceId={spaceId} />;
}
