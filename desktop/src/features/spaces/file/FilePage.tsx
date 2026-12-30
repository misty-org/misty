import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { MapPin, MessageSquare, Replace, Search } from "lucide-react";
import { EmptyState, IconButton, MenuItem, MenuSeparator, PaneLoading } from "@misty/ui";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { ArtifactVersion } from "@/features/spaces/artifacts/artifact_types";
import {
  ArtifactContentPreview,
  previewKinds,
  type HtmlCommentOverlayControls,
} from "@/features/spaces/artifacts/ArtifactContentPreview";
import { openArtifactTextFind } from "@/features/spaces/artifacts/artifact_text_find_store";
import { useArtifactReviewDraft } from "@/features/spaces/artifacts/ArtifactReviewActions";
import {
  artifactKind,
  artifactTypeLabel,
  htmlArtifact,
} from "@/features/spaces/artifacts/artifact_kinds";
import {
  ArtifactCommentsDrawer,
  ArtifactCommentsTrigger,
  useArtifactComments,
  type ArtifactCommentAnchor,
  type ArtifactCommentThread,
} from "@/features/spaces/comments";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useLibrary } from "@/features/spaces/library/LibraryProvider";
import { titleOf } from "@/features/spaces/library/library_shelf";
import { RoomFrame, useRoomPanel, type RoomSide } from "@/features/spaces/rooms/RoomBar";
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
  const previewRef = useRef<HTMLDivElement>(null);
  const [panel, setPanel] = useRoomPanel();
  const [pinMode, setPinMode] = useState(false);
  const [selectedThreadId, setSelectedThreadId] = useState<string | null>(null);
  const [pendingAnchor, setPendingAnchor] = useState<ArtifactCommentAnchor | null>(null);
  const [htmlSource, setHtmlSource] = useState("");
  const [selectedVersion, setSelectedVersion] = useState<number | null>(null);
  const [versions, setVersions] = useState<ArtifactVersion[]>([]);
  const { threads, openCount } = useArtifactComments(spaceId, artifactId);
  const label = item ? titleOf(item) : "File";
  useWorkspaceViewTitle(workspaceTabId, label);
  const readPassage = useCallback(() => {
    const selected = typeof window !== "undefined" ? window.getSelection()?.toString().trim() : "";
    if (selected) return { excerpt: selected, selectionOnly: true };
    const text = previewRef.current?.innerText?.trim() ?? "";
    return { excerpt: text, selectionOnly: false };
  }, []);
  const artifactDraft = useArtifactReviewDraft({
    artifact: { space_id: spaceId, current_version: item?.current_version ?? 1 },
    title: item?.name ?? label,
    kind: item ? artifactTypeLabel(item).toLowerCase() : "file",
    readPassage,
  });
  const canWrite = useSpaceCan(spaceId, "artifacts.write");

  const handleSelectThread = useCallback(
    (thread: ArtifactCommentThread | null) => {
      setSelectedThreadId(thread?.id ?? null);
      if (thread) setPanel("comments");
    },
    [setPanel],
  );

  const handleCreatePin = useCallback(
    (anchor: ArtifactCommentAnchor) => {
      setPendingAnchor(anchor);
      setPinMode(false);
      setPanel("comments");
    },
    [setPanel],
  );

  const isHtml = Boolean(item && htmlArtifact(item));
  const itemId = item?.id;
  const currentVersion = item?.current_version;
  useEffect(() => {
    setSelectedVersion(null);
    if (!isHtml || !itemId || !currentVersion) {
      setVersions([]);
      return;
    }
    let live = true;
    void artifactsAPI
      .versions(spaceId, itemId)
      .then((list) => {
        if (live) setVersions([...list].sort((a, b) => b.version - a.version));
      })
      .catch(() => {
        if (live) setVersions([]);
      });
    return () => {
      live = false;
    };
  }, [isHtml, currentVersion, itemId, spaceId]);
  const shownVersion = selectedVersion ?? item?.current_version ?? 1;
  const htmlVersionOptions = useMemo(
    () =>
      versions.map((v) => ({
        version: v.version,
        label:
          v.version === item?.current_version
            ? `Version ${v.version} (current)`
            : `Version ${v.version}`,
      })),
    [item?.current_version, versions],
  );
  const htmlComments = useMemo<HtmlCommentOverlayControls | undefined>(
    () =>
      isHtml
        ? {
            threads,
            pinMode,
            onPinModeChange: setPinMode,
            selectedThreadId,
            onSelectThread: (thread) => handleSelectThread(thread),
            onCreatePin: handleCreatePin,
            pendingAnchor,
            onSourceLoaded: setHtmlSource,
          }
        : undefined,
    [
      handleCreatePin,
      handleSelectThread,
      isHtml,
      pendingAnchor,
      pinMode,
      selectedThreadId,
      threads,
    ],
  );

  if (!item) return <PaneLoading label="Opening the file" what="the file" />;
  const kind = artifactKind(item);
  const pdf = kind === "pdf" || /\.pdf$/i.test(item.name);
  const textFindable = !pdf && (kind === "text" || kind === "data" || kind === "sheet");
  const canReplace = textFindable && canWrite && !item.trashed_at;

  const side: RoomSide | null =
    panel === "comments"
      ? {
          id: "comments",
          name: "Comments",
          icon: MessageSquare,
          content: (
            <ArtifactCommentsDrawer
              spaceId={spaceId}
              artifactId={item.id}
              artifactTitle={titleOf(item)}
              artifactType={isHtml ? "html" : "file"}
              pendingAnchor={pendingAnchor}
              onClearPendingAnchor={() => setPendingAnchor(null)}
              htmlSource={isHtml ? htmlSource : undefined}
              selectedThreadId={selectedThreadId}
              onSelectThread={handleSelectThread}
              pinMode={isHtml ? pinMode : undefined}
              onTogglePinMode={isHtml ? () => setPinMode((prev) => !prev) : undefined}
            />
          ),
        }
      : null;

  return (
    <RoomFrame
      spaceId={spaceId}
      name={item.name}
      item={item}
      people={[]}
      side={side}
      onCloseSide={() => setPanel(null)}
      tools={
        <>
          {artifactDraft.tools}
          {isHtml ? (
            <IconButton
              label={pinMode ? "Exit pin comment mode" : "Pin a comment on preview"}
              aria-pressed={pinMode}
              onClick={() => setPinMode((prev) => !prev)}
            >
              <MapPin />
            </IconButton>
          ) : null}
          <ArtifactCommentsTrigger
            openCount={openCount}
            pressed={panel === "comments"}
            onClick={() => setPanel(panel === "comments" ? null : "comments")}
          />
        </>
      }
      menu={
        textFindable || artifactDraft.menuItems
          ? () => (
              <>
                {textFindable ? (
                  <>
                    <MenuSeparator />
                    <MenuItem
                      icon={Search}
                      label="Find in file"
                      onSelect={() => openArtifactTextFind(spaceId, item.id, false)}
                    />
                    {canReplace ? (
                      <MenuItem
                        icon={Replace}
                        label="Find and replace"
                        onSelect={() => openArtifactTextFind(spaceId, item.id, true)}
                      />
                    ) : null}
                  </>
                ) : null}
                {artifactDraft.menuItems ? (
                  <>
                    <MenuSeparator />
                    {artifactDraft.menuItems}
                  </>
                ) : null}
              </>
            )
          : undefined
      }
    >
      {pdf ? (
        <PdfView artifact={item} />
      ) : previewKinds.has(kind) ? (
        <div className="h-full overflow-y-auto p-6">
          <div
            ref={previewRef}
            className={
              centered.has(kind)
                ? "grid size-full min-h-0 place-items-center"
                : "mx-auto max-w-4xl pb-12"
            }
          >
            <ArtifactContentPreview
              key={shownVersion}
              artifact={item}
              version={shownVersion}
              full
              htmlComments={htmlComments}
              htmlVersions={isHtml ? htmlVersionOptions : undefined}
              onSelectVersion={isHtml ? setSelectedVersion : undefined}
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
      {artifactDraft.dialog}
    </RoomFrame>
  );
}
