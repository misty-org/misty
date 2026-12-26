import { EmptyState, PaneLoading } from "@misty/ui";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import {
  ArtifactContentPreview,
  previewKinds,
} from "@/features/spaces/artifacts/ArtifactContentPreview";
import { artifactKind } from "@/features/spaces/artifacts/artifact_kinds";
import { useLibrary } from "@/features/spaces/library/LibraryProvider";
import { titleOf } from "@/features/spaces/library/library_shelf";
import { RoomFrame } from "@/features/spaces/rooms/RoomBar";
import { PdfView } from "./PdfView";

const centered = new Set(["image", "video", "audio"]);

/** A file Misty shows but doesn't edit: a picture, a video, a PDF, some text. */
export function FilePage({
  spaceId,
  artifactId,
  workspaceTabId,
}: {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}) {
  const { shelf, download } = useLibrary();
  const item = shelf.find(artifactId);
  useWorkspaceViewTitle(workspaceTabId, item ? titleOf(item) : "File");
  if (!item) return <PaneLoading label="Opening the file" what="the file" />;
  const kind = artifactKind(item);
  const pdf = kind === "pdf" || /\.pdf$/i.test(item.name);
  return (
    <RoomFrame spaceId={spaceId} name={item.name} item={item} people={[]}>
      {pdf ? (
        <PdfView artifact={item} />
      ) : previewKinds.has(kind) ? (
        <div className="h-full overflow-y-auto p-6">
          <div
            className={
              centered.has(kind)
                ? "grid size-full min-h-0 place-items-center"
                : "mx-auto max-w-4xl pb-12"
            }
          >
            <ArtifactContentPreview
              key={item.current_version}
              artifact={item}
              version={item.current_version}
              full
            />
          </div>
        </div>
      ) : (
        <EmptyState
          title={titleOf(item)}
          line="Misty can't show this kind of file."
          action={{ label: "Download", onClick: () => download(item) }}
        />
      )}
    </RoomFrame>
  );
}
