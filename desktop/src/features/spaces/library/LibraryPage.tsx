import { useEffect, useRef, useState, type ReactNode } from "react";
import { FileSearch } from "lucide-react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  EmptyState,
  FramedBar,
  FramedPage,
  OverflowFadeText,
  PaneLoading,
  Portal,
  SidePanel,
  Text,
} from "@misty-ui/desktop";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { ArtifactDetails } from "@/features/spaces/artifacts/ArtifactDetails";
import { getPendingArtifact } from "@/features/spaces/artifacts/artifactHandoff";
import { libraryTarget, spaceArtifactsPath } from "@/features/spaces/artifacts/artifactsRoute";
import { useArtifactNames } from "@/features/spaces/artifacts/useArtifactNames";
import { libraryItemPath } from "@/features/spaces/rooms/roomKinds";
import { LibraryHome } from "./LibraryHome";
import { LibraryHomeBar } from "./LibraryHomeBar";
import { useHomeView } from "./libraryHomeView";
import { LibraryItemBar } from "./LibraryItemBar";
import {
  LibraryChromeProvider,
  LibraryProvider,
  useChromeState,
  useLibrary,
} from "./LibraryProvider";
import { LibrarySidebar, type LibraryPlace } from "./LibrarySidebar";
import { useLibrarySidebarHost } from "./librarySidebarHost";
import { LibraryTrash } from "./LibraryTrash";
import { warmLibraryAll } from "./libraryWarmup";

interface LibraryPageProps {
  spaceId: string;
  /** The open notebook, page or file; without one, the Library's home. */
  itemId?: string;
  /** The editor for it, given the id it was opened under. */
  editor?(id: string): ReactNode;
  /**
   * When true, Library claims the shell's unified WorkspaceSidebar via portal instead of rendering
   * a second inline sidebar under the tab strip.
   */
  externalSidebar?: boolean;
}

/** Something just made opens under a stand-in id, and keeps it so its editor stays put. */
function useOpenId(itemId: string) {
  const pending = getPendingArtifact(itemId);
  const [, settled] = useState(0);
  const [madeHere, setMadeHere] = useState<{ pending: string; id: string } | null>(null);
  useEffect(() => {
    if (!pending) return;
    let current = true;
    void pending.promise.then(
      (made) => {
        if (!current) return;
        setMadeHere({ pending: itemId, id: made.id });
        settled((round) => round + 1);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [itemId, pending]);
  if (pending) return { id: pending.resolved?.id ?? itemId, editorId: itemId, making: pending };
  if (madeHere?.id === itemId) return { id: itemId, editorId: madeHere.pending, making: null };
  return { id: itemId, editorId: itemId, making: null };
}

function LibraryView({ itemId = "", editor, externalSidebar }: Omit<LibraryPageProps, "spaceId">) {
  const { spaceId, spaceName, shelf, loaded, manages, openHome } = useLibrary();
  const focused = useWorkspaceViewFocused();
  const shellHost = useLibrarySidebarHost((state) => state.host);
  const claimShellSidebar = Boolean(externalSidebar);
  const portalTarget = claimShellSidebar && focused ? shellHost : null;
  const navigate = useNavigate();
  const params = new URLSearchParams(useLocation().search);
  const target = libraryTarget(params);
  const home = useHomeView();
  const { id, editorId, making } = useOpenId(itemId);
  const item = shelf.find(id) ?? (making ? (making.resolved ?? making.placeholder) : undefined);
  const { chrome, setBar, setSide } = useChromeState(id);
  const names = useArtifactNames(spaceId);

  useEffect(() => warmLibraryAll(), []);

  // Links from chats and search name a file; it opens where it belongs.
  const linked = !itemId && target.id ? shelf.find(target.id) : undefined;
  const linkedVersion = target.version;
  useEffect(() => {
    if (!linked) return;
    const version = linkedVersion ? `?version=${linkedVersion}` : "";
    navigate(`${libraryItemPath(linked)}${version}`, { replace: true });
  }, [linked, linkedVersion, navigate]);

  useEffect(() => {
    if (making?.resolved) navigate(libraryItemPath(making.resolved), { replace: true });
  }, [making?.resolved, navigate]);

  const pinned = Number(params.get("version")) || undefined;
  const { setPanel } = chrome;
  useEffect(() => {
    if (pinned && id) setPanel("details");
    // Only when a link asks for it, not each time the panel changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pinned, id]);

  // What is open went to Trash, or its maker made it private: go up to its notebook or home.
  const last = useRef(item);
  useEffect(() => {
    if (item) {
      last.current = item;
      return;
    }
    const was = last.current;
    if (!itemId || !loaded || !was || was.id !== id) return;
    const book = shelf.find(was.notebook_id);
    last.current = undefined;
    navigate(book ? libraryItemPath(book) : spaceArtifactsPath(spaceId), { replace: true });
  }, [item, itemId, id, loaded, shelf, navigate, spaceId]);

  const place: LibraryPlace = itemId
    ? { at: "item", id }
    : params.get("trash")
      ? { at: "trash" }
      : { at: "home" };

  const body = itemId ? (
    item ? (
      <LibraryChromeProvider value={chrome}>{editor?.(editorId)}</LibraryChromeProvider>
    ) : !loaded ? (
      <PaneLoading label="Opening the page" />
    ) : (
      <EmptyState
        title="You can't open this"
        line="It may be private, in Trash, or deleted."
        action={{ label: "Go to the library", onClick: openHome }}
      />
    )
  ) : place.at === "trash" ? (
    <LibraryTrash />
  ) : (
    <LibraryHome home={home} />
  );
  const panel = item && chrome.panel;
  const pickedHomeItem = place.at === "home" ? shelf.find(home.picked) : undefined;
  const showHomeDetails =
    place.at === "home" && loaded && shelf.items.length > 0 && home.detailsShown;
  const sidebar = <LibrarySidebar place={place} />;
  return (
    <>
      {portalTarget ? <Portal container={portalTarget}>{sidebar}</Portal> : null}
      <FramedPage
        autoSaveId="library"
        headerLine={false}
        start={
          claimShellSidebar
            ? null
            : {
                id: "tree",
                label: "Resize the library sidebar",
                width: 264,
                minWidth: 210,
                maxWidth: 420,
                keep: true,
                header: (
                  <FramedBar
                    aria-label="Current Space"
                    size="main"
                    className="px-2"
                    start={
                      <Text
                        as="h1"
                        weight="semibold"
                        size="control"
                        className="min-w-0 pl-(--ui-icon-inset)"
                      >
                        <OverflowFadeText>{spaceName}</OverflowFadeText>
                      </Text>
                    }
                  />
                ),
                content: sidebar,
              }
        }
        end={
          panel
            ? {
                id: "panel",
                label: "Resize the side panel",
                width: 340,
                minWidth: 280,
                narrow: "cover",
                content:
                  panel === "details" ? (
                    <ArtifactDetails
                      key={item.id}
                      artifact={item}
                      version={pinned}
                      names={names}
                      manages={manages(item)}
                      onClose={() => chrome.setPanel(null)}
                    />
                  ) : (
                    <div ref={setSide} className="h-full min-h-0" />
                  ),
              }
            : showHomeDetails
              ? {
                  id: "details",
                  label: "Resize library details",
                  width: 340,
                  minWidth: 280,
                  narrow: pickedHomeItem ? "cover" : "hide",
                  content: pickedHomeItem ? (
                    <ArtifactDetails
                      key={pickedHomeItem.id}
                      artifact={pickedHomeItem}
                      names={names}
                      manages={manages(pickedHomeItem)}
                      onClose={() => home.setDetailsShown(false)}
                    />
                  ) : (
                    <SidePanel
                      label="Library details"
                      name="Details"
                      onClose={() => home.setDetailsShown(false)}
                    >
                      <EmptyState icon={FileSearch} line="Select an item" />
                    </SidePanel>
                  ),
                }
              : null
        }
        header={
          item && itemId ? (
            <LibraryItemBar key={item.id} item={item} chrome={chrome} toolsRef={setBar} />
          ) : place.at === "trash" ? (
            <FramedBar
              start={
                <Text size="page" weight="semibold" tone="bright">
                  Trash
                </Text>
              }
            />
          ) : (
            <LibraryHomeBar home={home} />
          )
        }
      >
        {body}
      </FramedPage>
    </>
  );
}

export function LibraryPage({ spaceId, itemId, editor, externalSidebar }: LibraryPageProps) {
  return (
    <LibraryProvider key={spaceId} spaceId={spaceId}>
      <LibraryView itemId={itemId} editor={editor} externalSidebar={externalSidebar} />
    </LibraryProvider>
  );
}
