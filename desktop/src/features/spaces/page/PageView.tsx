import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  FileDown,
  FileUp,
  History,
  Info,
  MessageSquare,
  MoveHorizontal,
  Search,
} from "lucide-react";
import { useLocation } from "react-router-dom";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import {
  Button,
  ErrorState,
  IconButton,
  LibraryItemIcon,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  PaneLoading,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import {
  PageComments,
  PageEditor,
  PageHistory,
  pageFromState,
  putBack,
  useOpenThreads,
  type PageApi,
  type PageVersion,
} from "@misty/ui/page";
import { useAuth } from "@/features/account";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { useLibrary } from "@/features/spaces/library/LibraryProvider";
import { toggleWidePage, useWidePage } from "@/features/spaces/library/library_memory";
import { titleOf } from "@/features/spaces/library/library_shelf";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { RoomFrame, roomTitle, useRoomPanel, type RoomSide } from "@/features/spaces/rooms/RoomBar";
import { useRoomPresence } from "@/features/spaces/rooms/room_presence";
import { useJsonRoom } from "@/features/spaces/rooms/use_json_room";
import { personColor } from "@/shared/lib/person_tone";
import { blocksOf, reconcileNotebook } from "./notebook_blocks";
import { pageExportPort } from "./page_api";
import { pageCodec, pageMeta } from "./page_codec";
import type { PageExportFormat } from "./page_export";
import { pageHistory } from "./page_history";
import { importInto } from "./page_import";
import { fateOf } from "./page_missing";
import { usePageTitle } from "./page_title";
import { PageUnder } from "./PageUnder";
import { usePageHost } from "./PageHost";

const exports: readonly [PageExportFormat, string][] = [
  ["pdf", "PDF"],
  ["docx", "Word"],
  ["md", "Markdown"],
  ["html", "Web page"],
];

interface PageViewProps {
  artifact: Artifact;
  onRename(name: string): Promise<void>;
}

export function PageView({ artifact, onRename }: PageViewProps) {
  const opened = useJsonRoom(artifact, "page", pageCodec);
  if (opened.state === "loading") return <PaneLoading label="Opening the page" what="the page" />;
  if (opened.state === "failed")
    return (
      <ErrorState
        title={`${roomTitle(artifact.name)} couldn't open`}
        line={opened.error}
        action={{ label: "Try again", onClick: opened.retry }}
      />
    );
  return (
    <OpenPage
      artifact={artifact}
      onRename={onRename}
      doc={opened.doc}
      awareness={opened.awareness}
      editable={opened.editable}
    />
  );
}

/** A link to a block opens the page at it. */
function useBlockFromAddress(api: PageApi | null) {
  const { hash, key } = useLocation();
  const block = new URLSearchParams(hash.replace(/^#/, "")).get("block");
  useEffect(() => {
    if (!api || !block || block.length > 128) return;
    const frame = requestAnimationFrame(() => {
      if (!api.showBlock(block)) notify({ message: "That part of the page is gone." });
    });
    return () => cancelAnimationFrame(frame);
  }, [api, block, key]);
}

/** Keeps the blocks on a notebook's own page in step with the pages in it. */
function useNotebookBlocks(doc: Y.Doc, notebook: Artifact, editable: boolean) {
  const { spaceId, shelf, loaded } = useLibrary();
  const active = notebook.notebook === true && editable && loaded;
  useEffect(() => {
    if (!active) return;
    let live = true;
    const open = shelf
      .pagesIn(notebook.id)
      .filter((page) => page.shared && !page.id.startsWith("pending_"))
      .map((page) => page.id);
    const left = (id: string) => {
      const page = shelf.find(id);
      return page ? page.notebook_id !== notebook.id || !page.shared : false;
    };
    reconcileNotebook(doc, open, left);
    for (const id of blocksOf(doc)) {
      if (shelf.find(id)) continue;
      // Deleted, or private to someone else. In Trash it keeps its place until it is restored.
      void fateOf(spaceId, id).then((fate) => {
        if (live && fate === null)
          reconcileNotebook(doc, open, (gone) => gone === id || left(gone));
      });
    }
    return () => {
      live = false;
    };
  }, [active, doc, notebook.id, shelf, spaceId]);
}

interface Looking {
  version: PageVersion;
  state: Uint8Array;
  doc: Y.Doc;
}

function useLooking() {
  const [looking, setLooking] = useState<Looking | null>(null);
  const look = useCallback((version: PageVersion | null, state?: Uint8Array) => {
    setLooking(version && state ? { version, state, doc: pageFromState(state) } : null);
  }, []);
  const old = looking?.doc;
  useEffect(() => () => old?.destroy(), [old]);
  return [looking, look] as const;
}

function OpenPage({
  artifact,
  doc,
  awareness,
  editable,
  onRename,
}: PageViewProps & { doc: Y.Doc; awareness: Awareness | null; editable: boolean }) {
  const { user } = useAuth();
  const { shelf, nameOf, setIcon } = useLibrary();
  const id = user?.id ?? "me";
  const me = { id, name: user?.username ?? "You", color: personColor(id) };
  const people = useRoomPresence(awareness, user?.id);
  const [api, setApi] = useState<PageApi | null>(null);
  const [panel, setPanel] = useRoomPanel();
  const [looking, look] = useLooking();
  const comments = useOpenThreads(doc);
  const wide = useWidePage(artifact.id);
  const host = usePageHost({ artifact, doc, me, editable });

  usePageTitle(doc, artifact, editable, onRename);
  useNotebookBlocks(doc, artifact, editable);
  useBlockFromAddress(api);

  const latest = useRef({ artifact, nameOf });
  latest.current = { artifact, nameOf };
  const history = useMemo(
    () =>
      pageHistory({
        artifact: () => latest.current.artifact,
        doc,
        me: id,
        nameOf: (userId) => latest.current.nameOf(userId),
      }),
    [doc, id],
  );
  useEffect(() => {
    if (panel !== "history") look(null);
  }, [panel, look]);

  const toggle = (next: "comments" | "history") => setPanel(panel === next ? null : next);
  const exporter = pageExportPort.maybe();
  const exportAs = (format: PageExportFormat) => {
    const title = String(pageMeta(doc).get("title") ?? "").trim() || roomTitle(artifact.name);
    const file = (item: string) => {
      const found = shelf.find(item);
      return found ? titleOf(found) : "Page";
    };
    void exporter?.(format, doc, title, { file }).catch(() =>
      notify({ message: "The page couldn't be exported.", tone: "error" }),
    );
  };

  const side: RoomSide | null =
    panel === "comments" && api
      ? {
          id: "comments",
          name: "Comments",
          icon: MessageSquare,
          content: <PageComments editor={api.editor} doc={doc} user={me} />,
        }
      : panel === "history"
        ? {
            id: "history",
            name: "History",
            icon: History,
            content: (
              <PageHistory
                doc={doc}
                host={history}
                editable={editable}
                looking={looking?.version ?? null}
                onLook={look}
              />
            ),
          }
        : null;

  return (
    <RoomFrame
      spaceId={artifact.space_id}
      name={artifact.name}
      item={artifact}
      onRename={editable ? onRename : undefined}
      people={people}
      side={side}
      onCloseSide={() => setPanel(null)}
      tools={
        comments ? (
          <Button
            variant="quiet"
            icon={MessageSquare}
            aria-label={`Comments, ${comments} open`}
            aria-pressed={panel === "comments"}
            onClick={() => toggle("comments")}
          >
            {String(comments)}
          </Button>
        ) : (
          <IconButton
            label="Comments"
            aria-pressed={panel === "comments"}
            onClick={() => toggle("comments")}
          >
            <MessageSquare />
          </IconButton>
        )
      }
      menu={() => (
        <>
          <MenuSeparator />
          <MenuItem icon={Search} label="Find on this page" onSelect={() => api?.find()} />
          <MenuCheckItem
            icon={MoveHorizontal}
            label="Full width"
            checked={wide}
            onCheckedChange={() => toggleWidePage(artifact.id)}
          />
          <MenuItem icon={History} label="History" onSelect={() => toggle("history")} />
          <MenuItem
            icon={Info}
            label={panel === "details" ? "Hide details" : "Details"}
            onSelect={() => setPanel(panel === "details" ? null : "details")}
          />
          <MenuSeparator />
          {editable ? (
            <MenuItem icon={FileUp} label="Import" onSelect={() => api && importInto(api)} />
          ) : null}
          {exporter ? (
            <MenuSubmenu icon={FileDown} label="Export">
              {exports.map(([format, label]) => (
                <MenuItem key={format} label={label} onSelect={() => exportAs(format)} />
              ))}
            </MenuSubmenu>
          ) : null}
        </>
      )}
    >
      <div className="relative flex size-full min-h-0 flex-col overflow-hidden">
        <OfficePresenceOverlay spaceId={artifact.space_id} artifactId={artifact.id} peers={[]} />
        {looking ? (
          <>
            <Surface tone="card" className="flex items-center gap-2 px-4 py-2">
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                {looking.version.name ??
                  `As it was on ${new Date(looking.version.at).toLocaleString(undefined, {
                    dateStyle: "medium",
                    timeStyle: "short",
                  })}`}
              </Text>
              <Button variant="quiet" size="sm" onClick={() => look(null)}>
                Back to now
              </Button>
              {editable ? (
                <Button
                  size="sm"
                  onClick={() => {
                    putBack(doc, looking.state);
                    look(null);
                  }}
                >
                  Put it back
                </Button>
              ) : null}
            </Surface>
            <div className="min-h-0 flex-1">
              <PageEditor
                key={looking.version.id}
                preview
                doc={looking.doc}
                user={me}
                editable={false}
                file={{ id: artifact.id, name: roomTitle(artifact.name) }}
                host={host}
                icon={artifact.icon}
                wide={wide}
              />
            </div>
          </>
        ) : (
          <div className="min-h-0 flex-1">
            <PageEditor
              doc={doc}
              awareness={awareness ?? undefined}
              user={me}
              editable={editable}
              file={{ id: artifact.id, name: roomTitle(artifact.name) }}
              host={host}
              icon={artifact.icon}
              onIcon={editable ? (emoji) => setIcon(artifact, emoji) : undefined}
              mark={<LibraryItemIcon kind={artifact.notebook ? "notebook" : "page"} />}
              under={<PageUnder doc={doc} artifact={artifact} />}
              wide={wide}
              onReady={setApi}
              onThread={() => setPanel("comments")}
            />
          </div>
        )}
      </div>
    </RoomFrame>
  );
}
