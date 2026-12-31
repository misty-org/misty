import { useCallback, useState, type ReactNode } from "react";
import { MessageSquare } from "lucide-react";
import { Button, IconButton, PlacedIn, SidePanel, Surface } from "@misty-ui/desktop";
import { useArtifactReviewDraft } from "@/features/spaces/artifacts/ArtifactReviewActions";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { useLibraryChrome } from "@/features/spaces/library/LibraryProvider";
import { roomTitle } from "@/features/spaces/rooms/RoomBar";
import {
  useArtifactComments,
  type ArtifactCommentAnchor,
  type ArtifactCommentKind,
} from "./artifactCommentsApi";
import { ArtifactCommentsDrawer } from "./ArtifactCommentsDrawer";

/** Standard Comments toolbar button with live open thread counter. */
export function ArtifactCommentsTrigger({
  openCount,
  pressed,
  onClick,
}: {
  openCount: number;
  pressed: boolean;
  onClick(): void;
}) {
  if (openCount > 0) {
    return (
      <Button
        variant="quiet"
        icon={MessageSquare}
        aria-label={`Comments, ${openCount} open`}
        aria-pressed={pressed}
        onClick={onClick}
      >
        {String(openCount)}
      </Button>
    );
  }
  return (
    <IconButton label="Comments" aria-pressed={pressed} onClick={onClick}>
      <MessageSquare />
    </IconButton>
  );
}

/**
 * Connects Docs, Sheets, and Slides editors to the Library top bar and side panel when inside
 * LibraryChrome, or renders a lightweight standalone side panel when opened on its own.
 */
export function ArtifactCommentsHost({
  artifact,
  artifactType,
  readAnchor,
  children,
}: {
  artifact: Artifact;
  artifactType: ArtifactCommentKind;
  readAnchor?(): ArtifactCommentAnchor | null;
  children: ReactNode;
}) {
  const chrome = useLibraryChrome();
  const [standaloneOpen, setStandaloneOpen] = useState(false);
  const [pendingAnchor, setPendingAnchor] = useState<ArtifactCommentAnchor | null>(null);
  const { openCount } = useArtifactComments(artifact.space_id, artifact.id, { quiet: true });

  const isOpen = chrome ? chrome.panel === "comments" : standaloneOpen;
  const toggle = () => {
    const nextOpen = !isOpen;
    if (nextOpen && readAnchor) {
      const captured = readAnchor();
      if (captured) setPendingAnchor(captured);
    }
    if (chrome) chrome.setPanel(nextOpen ? "comments" : null);
    else setStandaloneOpen(nextOpen);
  };

  const close = () => {
    if (chrome) chrome.setPanel(null);
    else setStandaloneOpen(false);
  };

  const title = roomTitle(artifact.name);
  const readPassage = useCallback(() => {
    const selected = typeof window !== "undefined" ? window.getSelection()?.toString().trim() : "";
    if (selected) return { excerpt: selected, selectionOnly: true };
    const anchor = readAnchor?.();
    if (anchor?.kind === "text" && anchor.quote) {
      return { excerpt: anchor.quote, selectionOnly: true };
    }
    return { excerpt: "", selectionOnly: false };
  }, [readAnchor]);
  const artifactDraft = useArtifactReviewDraft({
    artifact,
    title,
    kind: artifactType,
    readPassage,
  });

  const panel = isOpen ? (
    <SidePanel
      key="comments"
      label={`Comments of ${title}`}
      name="Comments"
      icon={MessageSquare}
      onClose={close}
    >
      <ArtifactCommentsDrawer
        spaceId={artifact.space_id}
        artifactId={artifact.id}
        artifactTitle={title}
        artifactType={artifactType}
        pendingAnchor={pendingAnchor}
        onClearPendingAnchor={() => setPendingAnchor(null)}
      />
    </SidePanel>
  ) : null;

  if (chrome) {
    return (
      <>
        <PlacedIn place={chrome.bar}>
          {artifactDraft.tools}
          <ArtifactCommentsTrigger openCount={openCount} pressed={isOpen} onClick={toggle} />
        </PlacedIn>
        <PlacedIn place={chrome.side}>{panel}</PlacedIn>
        {children}
        {artifactDraft.dialog}
      </>
    );
  }

  return (
    <div className="relative flex size-full min-h-0 overflow-hidden">
      <div className="relative min-h-0 min-w-0 flex-1">
        {children}
        {!isOpen ? (
          <div className="pointer-events-auto absolute top-2 right-3 z-30">
            <Surface
              tone="card"
              edge="hairline"
              radius="md"
              className="flex items-center gap-0.5 p-0.5"
            >
              {artifactDraft.tools}
              <ArtifactCommentsTrigger openCount={openCount} pressed={false} onClick={toggle} />
            </Surface>
          </div>
        ) : null}
      </div>
      {isOpen ? <div className="h-full w-80 shrink-0 border-l">{panel}</div> : null}
      {artifactDraft.dialog}
    </div>
  );
}
