import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ClipboardCheck,
  FileDown,
  FileUp,
  History,
  Info,
  ListChecks,
  MessageSquare,
  MoveHorizontal,
  Replace,
  Search,
} from "lucide-react";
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
  putBack,
  useOpenThreads,
  type PageApi,
  type PageCommentMentionEvent,
  type PageCommentThread,
  type PageVersion,
} from "@misty/ui/page";
import { useAuth } from "@/features/account";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { useArtifactReviewDraft } from "@/features/spaces/artifacts/ArtifactReviewActions";
import { ArtifactVersionDiffDialog } from "@/features/spaces/artifacts/ArtifactVersionDiffDialog";
import type { Artifact, ArtifactVersion } from "@/features/spaces/artifacts/artifact_types";
import { useReviewDraftController } from "@/features/spaces/code-review/ReviewDraftButtons";
import { WORKFLOW_SKILL_MAP } from "@misty/work/composer/workflow_skills";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  SendCommentToAgentDialog,
  artifactCommentsAPI,
  type AgentCommentPayload,
} from "@/features/spaces/comments";
import { useLibrary } from "@/features/spaces/library/LibraryProvider";
import { toggleWidePage, useWidePage } from "@/features/spaces/library/library_memory";
import { titleOf } from "@/features/spaces/library/library_shelf";
import { RoomFrame, roomTitle, useRoomPanel, type RoomSide } from "@/features/spaces/rooms/RoomBar";
import { useRoomPresence } from "@/features/spaces/rooms/room_presence";
import { useJsonRoom } from "@/features/spaces/rooms/use_json_room";
import { personColor } from "@/shared/lib/person_tone";
import { pageExportPort } from "./page_api";
import { pageCodec, pageMeta } from "./page_codec";
import type { PageExportFormat } from "./page_export";
import { pageHistory } from "./page_history";
import { importInto } from "./page_import";
import { usePageTitle } from "./page_title";
import { useBlockFromAddress, useLooking, useNotebookBlocks } from "./page_view_hooks";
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
  const [sendingComment, setSendingComment] = useState<AgentCommentPayload | null>(null);
  const [diffRequest, setDiffRequest] = useState<{
    target: number;
    base?: number;
    versions: ArtifactVersion[];
  } | null>(null);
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
  const pageTitle = String(pageMeta(doc).get("title") ?? "").trim() || roomTitle(artifact.name);
  const readPassage = useCallback(() => {
    const editor = api?.editor;
    if (editor && !editor.isDestroyed) {
      const { from, to, empty } = editor.state.selection;
      if (!empty) {
        const selected = editor.state.doc.textBetween(from, to, "\n\n").trim();
        if (selected) return { excerpt: selected, selectionOnly: true };
      }
    }
    const domSelected =
      typeof window !== "undefined" ? window.getSelection()?.toString().trim() : "";
    if (domSelected) return { excerpt: domSelected, selectionOnly: true };
    if (editor && !editor.isDestroyed) {
      const fullText = editor.state.doc
        .textBetween(0, editor.state.doc.content.size, "\n\n")
        .trim();
      if (fullText) return { excerpt: fullText, selectionOnly: false };
    }
    return { excerpt: "", selectionOnly: false };
  }, [api]);
  const artifactDraft = useArtifactReviewDraft({
    artifact,
    title: pageTitle,
    kind: artifact.notebook ? "notebook" : "page",
    readPassage,
  });
  const workflowDraft = useReviewDraftController({ spaceId: artifact.space_id });
  const runPlanToTickets = useCallback(() => {
    const prompt = WORKFLOW_SKILL_MAP["plan-to-tickets"]!.buildPrompt(pageTitle, {
      spaceId: artifact.space_id,
      artifactId: artifact.id,
      artifactTitle: pageTitle,
    });
    workflowDraft.start({
      mode: "send",
      title: `Split "${pageTitle}" into tickets`,
      prompt,
    });
  }, [artifact.id, artifact.space_id, pageTitle, workflowDraft]);
  const runDocumentReview = useCallback(() => {
    const prompt = WORKFLOW_SKILL_MAP.review!.buildPrompt(pageTitle, {
      spaceId: artifact.space_id,
      artifactId: artifact.id,
      artifactTitle: pageTitle,
    });
    workflowDraft.start({
      mode: "send",
      title: `Review "${pageTitle}"`,
      prompt,
    });
  }, [artifact.id, artifact.space_id, pageTitle, workflowDraft]);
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

  const handlePageCommentMention = useCallback(
    (event: PageCommentMentionEvent) => {
      if (!event.mentions.length || artifact.id.startsWith("pending_")) return;
      void artifactCommentsAPI
        .notifyPageMentions(artifact.space_id, artifact.id, {
          thread_id: event.threadId,
          reply_id: `msg_${Date.now().toString(36)}`,
          body: event.text,
          quote: event.quote,
          mentions: event.mentions,
        })
        .catch(() => undefined);
    },
    [artifact.id, artifact.space_id],
  );

  const handleSendPageCommentToAgent = useCallback(
    (thread: PageCommentThread) => {
      setSendingComment({
        spaceId: artifact.space_id,
        artifactId: artifact.id,
        artifactTitle: pageTitle,
        artifactType: "page",
        threadId: thread.id,
        status: thread.resolved ? "resolved" : "open",
        anchor: thread.quote ? { kind: "text", quote: thread.quote } : { kind: "general" },
        messages: thread.messages.map((msg) => ({
          author: nameOf(msg.user) || msg.name,
          body: msg.text,
          createdAt: msg.at ? new Date(msg.at).toISOString() : undefined,
        })),
      });
    },
    [artifact.id, artifact.space_id, nameOf, pageTitle],
  );

  const handleOpenVersionChat = useCallback((conversationId: string, botId?: string) => {
    if (botId) {
      requestOpenRoute(`/bots?bot=${encodeURIComponent(botId)}`);
      return;
    }
    if (conversationId) {
      requestOpenRoute(`/build?thread=${encodeURIComponent(conversationId)}`);
    }
  }, []);

  const handleCompareVersion = useCallback(
    async (version: PageVersion, parentVersion?: PageVersion) => {
      try {
        const list = await artifactsAPI.versions(artifact.space_id, artifact.id);
        setDiffRequest({
          target: Number(version.id),
          base: parentVersion ? Number(parentVersion.id) : undefined,
          versions: list,
        });
      } catch (cause) {
        notify({
          message:
            cause instanceof Error && cause.message
              ? cause.message
              : "Could not load versions to compare.",
          tone: "error",
        });
      }
    },
    [artifact.id, artifact.space_id],
  );

  const side: RoomSide | null =
    panel === "comments" && api
      ? {
          id: "comments",
          name: "Comments",
          icon: MessageSquare,
          content: (
            <PageComments
              editor={api.editor}
              doc={doc}
              user={me}
              onSendToAgent={handleSendPageCommentToAgent}
              onMention={handlePageCommentMention}
            />
          ),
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
                onOpenChat={handleOpenVersionChat}
                onCompare={(ver, parent) => void handleCompareVersion(ver, parent)}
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
        <>
          {artifactDraft.tools}
          {comments ? (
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
          )}
        </>
      }
      menu={() => (
        <>
          {artifactDraft.menuItems ? (
            <>
              <MenuSeparator />
              {artifactDraft.menuItems}
              <MenuItem icon={ListChecks} label="Split into tickets" onSelect={runPlanToTickets} />
              <MenuItem
                icon={ClipboardCheck}
                label="Review document (save Review)"
                onSelect={runDocumentReview}
              />
            </>
          ) : null}
          <MenuSeparator />
          <MenuItem icon={Search} label="Find on this page" onSelect={() => api?.find()} />
          {editable ? (
            <MenuItem icon={Replace} label="Find and replace" onSelect={() => api?.find(true)} />
          ) : null}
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
              onSendToAgent={artifactDraft.canDraft ? () => artifactDraft.send() : undefined}
            />
          </div>
        )}
      </div>
      {artifactDraft.dialog}
      {workflowDraft.dialog}
      {diffRequest ? (
        <ArtifactVersionDiffDialog
          open
          artifact={artifact}
          versions={diffRequest.versions}
          initialTargetVersion={diffRequest.target}
          initialBaseVersion={diffRequest.base}
          onClose={() => setDiffRequest(null)}
        />
      ) : null}
      {sendingComment ? (
        <SendCommentToAgentDialog
          payload={sendingComment}
          onClose={() => setSendingComment(null)}
        />
      ) : null}
    </RoomFrame>
  );
}
