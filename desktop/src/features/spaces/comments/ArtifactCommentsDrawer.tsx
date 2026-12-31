import { useMemo, useState } from "react";
import { MapPin, MessageSquare } from "lucide-react";
import {
  ChoiceGroup,
  EmptyState,
  ErrorState,
  IconButton,
  OptionSelect,
  PaneLoading,
  Surface,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import {
  extractHtmlSourceAnchors,
  useArtifactComments,
  type AgentCommentPayload,
  type ArtifactCommentAnchor,
  type ArtifactCommentFilter,
  type ArtifactCommentKind,
  type ArtifactCommentThread,
} from "./artifactCommentsApi";
import { CommentComposer } from "./CommentComposer";
import { CommentThreadCard, personDisplayName } from "./CommentThreadCard";
import { SendCommentToAgentDialog } from "./SendCommentToAgentDialog";

export interface ArtifactCommentsDrawerProps {
  spaceId: string;
  artifactId: string;
  artifactTitle: string;
  artifactType: ArtifactCommentKind;
  /** Optional anchor captured from the editor, canvas click, or HTML pin. */
  pendingAnchor?: ArtifactCommentAnchor | null;
  onClearPendingAnchor?(): void;
  /** Optional static HTML source for picking an element selector when commenting on HTML. */
  htmlSource?: string;
  /** Optional selected thread ID (synced with canvas/HTML pins). */
  selectedThreadId?: string | null;
  onSelectThread?(thread: ArtifactCommentThread | null): void;
  /** Optional callback to start pin placement mode on canvas/HTML. */
  pinMode?: boolean;
  onTogglePinMode?(): void;
  readOnly?: boolean;
}

export function ArtifactCommentsDrawer({
  spaceId,
  artifactId,
  artifactTitle,
  artifactType,
  pendingAnchor,
  onClearPendingAnchor,
  htmlSource,
  selectedThreadId,
  onSelectThread,
  pinMode,
  onTogglePinMode,
  readOnly = false,
}: ArtifactCommentsDrawerProps) {
  const people = useTaskPeople(spaceId);
  const {
    threads,
    loading,
    loaded,
    error,
    openCount,
    resolvedCount,
    reload,
    createThread,
    reply,
    setStatus,
    removeThread,
  } = useArtifactComments(spaceId, artifactId);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const [filter, setFilter] = useState<ArtifactCommentFilter>("open");
  const [localSelectedId, setLocalSelectedId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [htmlSelector, setHtmlSelector] = useState<string>("");
  const [sendingPayload, setSendingPayload] = useState<AgentCommentPayload | null>(null);

  const activeThreadId = selectedThreadId !== undefined ? selectedThreadId : localSelectedId;
  const htmlCandidates = useMemo(
    () => (artifactType === "html" && htmlSource ? extractHtmlSourceAnchors(htmlSource) : []),
    [artifactType, htmlSource],
  );

  // Assign stable 1-based pin numbers for threads carrying canvas/HTML coordinates.
  const pinNumbers = useMemo(() => {
    const map = new Map<string, number>();
    let next = 1;
    for (const thread of threads) {
      if (
        (thread.anchor.kind === "canvas" || thread.anchor.kind === "html") &&
        thread.anchor.x !== undefined &&
        thread.anchor.y !== undefined
      ) {
        map.set(thread.id, next);
        next += 1;
      }
    }
    return map;
  }, [threads]);

  const visibleThreads = useMemo(() => {
    if (filter === "all") return threads;
    return threads.filter((item) => item.status === filter || item.id === activeThreadId);
  }, [activeThreadId, filter, threads]);

  const selectThread = (thread: ArtifactCommentThread | null) => {
    setLocalSelectedId(thread?.id ?? null);
    onSelectThread?.(thread);
  };

  const effectiveAnchor = useMemo<ArtifactCommentAnchor>(() => {
    if (pendingAnchor) {
      if (pendingAnchor.kind === "html" && htmlSelector) {
        const matched = htmlCandidates.find((item) => item.selector === htmlSelector);
        return {
          ...pendingAnchor,
          selector: htmlSelector,
          ...(matched?.quote ? { quote: matched.quote } : {}),
          ...(matched?.tag ? { tag: matched.tag } : {}),
        };
      }
      return pendingAnchor;
    }
    if (artifactType === "html" && htmlSelector) {
      const matched = htmlCandidates.find((item) => item.selector === htmlSelector);
      return {
        kind: "html",
        selector: htmlSelector,
        ...(matched?.quote ? { quote: matched.quote } : {}),
        ...(matched?.tag ? { tag: matched.tag } : {}),
      };
    }
    if (artifactType === "doc") return { kind: "text" };
    if (artifactType === "sheet") return { kind: "cell" };
    if (artifactType === "slide") return { kind: "slide", slideIndex: 1 };
    return { kind: "general" };
  }, [artifactType, htmlCandidates, htmlSelector, pendingAnchor]);

  const handleCreate = async (body: string, mentions: string[]) => {
    setCreating(true);
    try {
      const created = await createThread({
        artifact_type: artifactType,
        anchor: effectiveAnchor,
        body,
        mentions,
      });
      setHtmlSelector("");
      onClearPendingAnchor?.();
      selectThread(created);
      if (filter === "resolved") setFilter("open");
    } catch (cause) {
      notify({
        tone: "error",
        message:
          cause instanceof Error && cause.message ? cause.message : "Comment couldn't be posted.",
      });
    } finally {
      setCreating(false);
    }
  };

  const handleReply = async (thread: ArtifactCommentThread, body: string, mentions: string[]) => {
    setBusyId(thread.id);
    try {
      await reply(thread.id, { body, mentions });
    } catch (cause) {
      notify({
        tone: "error",
        message:
          cause instanceof Error && cause.message ? cause.message : "Reply couldn't be posted.",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleToggleResolve = async (thread: ArtifactCommentThread) => {
    const nextStatus = thread.status === "resolved" ? "open" : "resolved";
    setBusyId(thread.id);
    try {
      await setStatus(thread.id, nextStatus);
      notify({
        message: nextStatus === "resolved" ? "Thread resolved" : "Thread reopened",
        action: {
          label: "Undo",
          onSelect: () => {
            void setStatus(thread.id, thread.status);
          },
        },
      });
    } catch (cause) {
      notify({
        tone: "error",
        message:
          cause instanceof Error && cause.message ? cause.message : "Couldn't update thread.",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleDelete = async (thread: ArtifactCommentThread) => {
    const confirmed = await confirm({
      title: "Delete comment thread?",
      what: "This removes the thread and all of its replies.",
      onConfirm: () => removeThread(thread.id),
    });
    if (confirmed && activeThreadId === thread.id) selectThread(null);
  };

  const openSendToAgent = (thread: ArtifactCommentThread) => {
    setSendingPayload({
      spaceId,
      artifactId,
      artifactTitle,
      artifactType: thread.artifact_type,
      threadId: thread.id,
      status: thread.status,
      anchor: thread.anchor,
      messages: [
        {
          author: personDisplayName(thread.author_user_id, thread.author_name, people),
          body: thread.body,
          createdAt: thread.created_at,
        },
        ...thread.replies.map((item) => ({
          author: personDisplayName(item.author_user_id, item.author_name, people),
          body: item.body,
          createdAt: item.created_at,
        })),
      ],
    });
  };

  const filterOptions = [
    { value: "open" as const, label: openCount ? `Open (${openCount})` : "Open" },
    {
      value: "resolved" as const,
      label: resolvedCount ? `Resolved (${resolvedCount})` : "Resolved",
    },
    { value: "all" as const, label: threads.length ? `All (${threads.length})` : "All" },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between gap-1.5 border-b px-2.5 py-2">
        <ChoiceGroup
          label="Filter comments"
          size="sm"
          value={filter}
          onChange={setFilter}
          options={filterOptions}
        />
        {onTogglePinMode && !readOnly ? (
          <IconButton
            label={pinMode ? "Exit pin mode" : "Pin a comment"}
            aria-pressed={pinMode}
            onClick={onTogglePinMode}
          >
            <MapPin className={pinMode ? "text-tone-blue" : undefined} />
          </IconButton>
        ) : null}
      </div>

      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-2.5">
        {!readOnly ? (
          <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-2 p-2.5">
            {artifactType === "html" && htmlCandidates.length ? (
              <OptionSelect
                aria-label="HTML element"
                value={htmlSelector}
                placeholder="Attach to an HTML element (optional)"
                onValueChange={setHtmlSelector}
                options={[
                  { value: "", label: "Whole preview or pinned spot" },
                  ...htmlCandidates.map((item) => ({
                    value: item.selector,
                    label: item.quote
                      ? `${item.selector} — ${item.quote.slice(0, 42)}`
                      : item.selector,
                  })),
                ]}
              />
            ) : null}
            <CommentComposer
              spaceId={spaceId}
              placeholder={
                pendingAnchor ? "Write a comment for this pin…" : "Start a comment thread…"
              }
              submitLabel="Comment"
              autoFocus={Boolean(pendingAnchor)}
              busy={creating}
              anchor={pendingAnchor ?? (htmlSelector ? effectiveAnchor : null)}
              onClearAnchor={
                pendingAnchor || htmlSelector
                  ? () => {
                      setHtmlSelector("");
                      onClearPendingAnchor?.();
                    }
                  : undefined
              }
              onSubmit={handleCreate}
            />
          </Surface>
        ) : null}

        {loading && !loaded ? (
          <PaneLoading inline label="Loading comments" what="comments" />
        ) : error ? (
          <ErrorState
            title="Comments couldn't load"
            line={error}
            action={{ label: "Try again", onClick: () => void reload() }}
          />
        ) : visibleThreads.length ? (
          visibleThreads.map((thread) => (
            <CommentThreadCard
              key={thread.id}
              thread={thread}
              pinNumber={pinNumbers.get(thread.id)}
              selected={thread.id === activeThreadId}
              people={people}
              busy={busyId === thread.id}
              onSelect={() => selectThread(thread.id === activeThreadId ? null : thread)}
              onReply={(body, mentions) => handleReply(thread, body, mentions)}
              onToggleResolve={() => handleToggleResolve(thread)}
              onDelete={() => handleDelete(thread)}
              onSendToAgent={() => openSendToAgent(thread)}
            />
          ))
        ) : (
          <EmptyState
            icon={MessageSquare}
            title={
              filter === "resolved"
                ? "Nothing resolved yet"
                : filter === "open"
                  ? "No open comments"
                  : "No comments yet"
            }
            line={
              onTogglePinMode
                ? "Write a comment above or click the pin button to place a marker."
                : "Write a comment above to start a thread."
            }
          />
        )}
      </div>

      {confirmDialog}
      {sendingPayload ? (
        <SendCommentToAgentDialog
          payload={sendingPayload}
          onClose={() => setSendingPayload(null)}
        />
      ) : null}
    </div>
  );
}
