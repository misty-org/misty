import { useCallback, useContext, useMemo, useState, type ReactNode } from "react";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { useTurnWorkingFile } from "./use_turn_working_file";
import { ReviewDraftContext } from "./turn_review_context";
import { turnReviewFiles } from "@misty/work/turns/turn_review";
import { Badge, Button, Text, Tooltip, TurnChanges, TurnReviewDialog, notify } from "@misty/ui";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { turnUndoPreview, type TurnUndoPreview } from "@/native/turn_undo";
import { TurnUndoDialog } from "./TurnUndoDialog";
import { useTurnUndoStatus } from "./turn_undo_store";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { AgentProgress, runningOutput } from "@/features/agents/progress/AgentProgress";
import { ProjectFolder } from "@/features/agents/progress/project_folder";
import { projectPath } from "@misty/work/progress/tool_words";
import { turnPhrase } from "@misty/work/progress/turn_model";
import { EngineThinking } from "@/features/agents/conversations/view/engine/EngineThinking";
import { EngineTasks } from "@/features/agents/conversations/view/engine/EngineTodos";
import { LiveStatus } from "@/features/agents/conversations/view/status/LiveStatus";
import { openTool } from "@/features/agents/tool_host";
import { EngineMcpAppView } from "@/features/agents/connected-apps/EngineMcpAppView";
import type { Item, ItemOf } from "@misty/work/turns/turn_item_types";
import { cardLine, turnBody, type TurnBody } from "@misty/work/turns/turn_body";
import { TurnApprovalCard } from "./TurnApprovalCard";
import type { TurnView } from "@misty/work/turns/turn_view";

export const useTurnItemsView = (items: readonly Item[]) => useMemo(() => turnBody(items), [items]);

export function TurnItemsBody(props: {
  runId: string;
  conversationId?: string;
  view: TurnBody;
  live: boolean;
  working?: boolean;
  startedAt?: number;
  engine?: TurnView;
  runBy?: string;
  tokens?: number;
  helpers?: ReactNode;
  asks?: ReactNode;
}) {
  const { live, view } = props;
  const answering = props.engine ? props.engine.answering || !live : true;
  const steps = view.segments.filter((segment) => segment.kind === "steps");
  const lastSteps = steps[steps.length - 1];
  const writing = view.segments[view.segments.length - 1]?.kind === "text";
  const folder = useContext(ProjectFolder);
  const status = turnPhrase({ progress: view.progress, engine: props.engine, writing, folder });
  const waiting = view.approvals.length > 0 || status.waiting;
  const phrase = view.approvals.length ? "Waiting for you" : status.phrase;
  const mcpApps = useMemo(
    () => view.items.filter((item): item is ItemOf<"mcp_app"> => item.type === "mcp_app"),
    [view.items],
  );
  const toolById = useMemo(() => {
    const map = new Map<string, ItemOf<"tool">>();
    for (const item of view.items) {
      if (item.type === "tool") map.set(item.id, item);
    }
    return map;
  }, [view.items]);
  return (
    <div className="flex min-w-0 flex-col gap-3">
      {!steps.length && view.thinking ? (
        <EngineThinking text={view.thinking} answering={answering} />
      ) : null}
      {view.segments.map((segment, index) =>
        segment.kind === "said" ? (
          <Text key={segment.key} as="p" bare size="meta" tone="muted" wrap>
            {segment.text}
          </Text>
        ) : segment.kind === "text" ? (
          <Text
            key={segment.key}
            data-assistant-citation-source={segment.key}
            bare
            as="div"
            tone="default"
          >
            <MistyMarkdown size="body" streaming={live && index === view.segments.length - 1}>
              {segment.text ?? ""}
            </MistyMarkdown>
          </Text>
        ) : (
          <AgentProgress
            key={segment.key}
            items={segment.steps ?? []}
            live={live && segment === lastSteps}
            thinking={
              segment === steps[0] && view.thinking ? { text: view.thinking, answering } : undefined
            }
          />
        ),
      )}
      {props.helpers}
      {live && view.approvals.length ? (
        <div className="grid gap-3">
          {view.approvals.map((item) => (
            <TurnApprovalCard key={item.id} runId={props.runId} item={item} />
          ))}
        </div>
      ) : null}
      {props.asks}
      {view.cards.map((item) => {
        if (item.type === "compaction" || item.type === "checkpoint" || item.type === "handoff") {
          return (
            <div key={item.id} className="border-y border-edge py-1.5">
              <Text as="p" bare size="meta" tone="muted">
                {cardLine(item)}
              </Text>
            </div>
          );
        }
        if (item.type === "notice") {
          return (
            <div key={item.id} className="rounded-md border border-edge px-3 py-2">
              <Text as="p" bare size="meta" tone={item.level === "error" ? "danger" : "muted"}>
                {item.message}
              </Text>
            </div>
          );
        }
        if (item.type === "html_render") {
          return (
            <div key={item.id} className="overflow-hidden rounded-lg border border-edge">
              {item.title ? (
                <div className="border-b border-edge px-3 py-1.5">
                  <Text as="span" bare size="meta" tone="muted">
                    {item.title}
                  </Text>
                </div>
              ) : null}
              <iframe
                title={item.title ?? "Inline render"}
                sandbox="allow-scripts"
                srcDoc={item.html}
                style={{ height: item.height ?? 280 }}
                className="w-full border-0 bg-transparent"
              />
            </div>
          );
        }
        if (item.type === "secret_card") {
          return (
            <div
              key={item.id}
              className="flex items-center justify-between rounded-md border border-edge px-3 py-2"
            >
              <Text as="span" bare size="meta">
                {item.label}
              </Text>
              <Text as="span" bare size="meta" tone="muted">
                {item.redacted ? "••••••••" : item.reference} ({item.provider})
              </Text>
            </div>
          );
        }
        if (item.type === "citation") {
          return (
            <blockquote key={item.id} className="border-l-2 border-edge pl-3">
              <Text as="p" bare size="meta" tone="muted">
                {cardLine(item)}
              </Text>
            </blockquote>
          );
        }
        return null;
      })}
      {mcpApps.map((app) => {
        const parentTool = app.parentId ? toolById.get(app.parentId) : undefined;
        return (
          <EngineMcpAppView
            key={app.id}
            item={app}
            toolInput={parentTool?.input}
            toolResult={parentTool?.output}
          />
        );
      })}
      {view.todos.todos.length ? (
        <EngineTasks todos={view.todos.todos} note={view.todos.note} live={live} />
      ) : null}
      {live && (!status.talking || waiting) ? (
        <LiveStatus
          phrase={props.runBy ? `${phrase} on ${props.runBy}'s device` : phrase}
          kind={waiting ? "question" : status.kind}
          waiting={waiting}
          retrying={Boolean(props.engine?.retry)}
          since={status.since ?? props.startedAt}
          tokens={props.tokens}
          output={runningOutput(view.progress)}
        />
      ) : null}
      {!live ? (
        <ReviewableChanges
          key={props.runId}
          runId={props.runId}
          conversationId={props.conversationId}
          working={Boolean(props.working)}
          view={view}
        />
      ) : null}
    </div>
  );
}

interface ReviewProps {
  view: TurnBody;
  runId: string;
  conversationId?: string;
  working?: boolean;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Couldn't inspect this turn's changes.";
}

function ReviewableChanges({ view, conversationId, runId, working }: ReviewProps) {
  const [selected, setSelected] = useState("");
  const [undoOpen, setUndoOpen] = useState(false);
  const [undoLoading, setUndoLoading] = useState(false);
  const [undoError, setUndoError] = useState("");
  const [undoPreview, setUndoPreview] = useState<TurnUndoPreview | null>(null);
  const folder = useContext(ProjectFolder);
  const remote = Boolean(parseRemoteFolder(folder));
  const localCapable = Boolean(conversationId) && hasTauriInternals() && !remote;
  const undoStatus = useTurnUndoStatus(conversationId, runId, localCapable);

  const openUndo = useCallback(async () => {
    if (!conversationId || !localCapable) return;
    setUndoOpen(true);
    setUndoLoading(true);
    setUndoError("");
    setUndoPreview(null);
    try {
      const preview = await turnUndoPreview(conversationId, runId);
      setUndoPreview(preview);
    } catch (cause) {
      setUndoError(errorMessage(cause));
    } finally {
      setUndoLoading(false);
    }
  }, [conversationId, localCapable, runId]);

  const hasVisibleChanges = view.changes.length > 0;
  const hasSnapshotChanges = Boolean(
    undoStatus && (undoStatus.fileCount > 0 || undoStatus.artifactCount > 0),
  );
  if (!hasVisibleChanges && !hasSnapshotChanges) return null;

  const undoDisabledReason = working
    ? "Wait for the current turn to finish before undoing."
    : remote
      ? "Changes can be restored only on the computer that captured them."
      : !localCapable
        ? "Undo is available on the desktop app."
        : undefined;

  const undoControl = undoStatus?.revertedAtMs ? (
    <Badge tone="amber">Undone</Badge>
  ) : undoDisabledReason ? (
    <Tooltip content={undoDisabledReason}>
      <span>
        <Button size="sm" variant="quiet" disabled>
          Undo
        </Button>
      </span>
    </Tooltip>
  ) : (
    <Button size="sm" variant="quiet" onClick={() => void openUndo()}>
      Undo
    </Button>
  );

  const snapshotLabel = () => {
    const parts: string[] = [];
    if (undoStatus?.fileCount) {
      parts.push(undoStatus.fileCount === 1 ? "1 file" : `${undoStatus.fileCount} files`);
    }
    if (undoStatus?.artifactCount) {
      parts.push(
        undoStatus.artifactCount === 1 ? "1 artifact" : `${undoStatus.artifactCount} artifacts`,
      );
    }
    return parts.length ? `${parts.join(", ")} changed` : "Turn changes";
  };

  return (
    <>
      {hasVisibleChanges ? (
        <TurnChanges
          files={view.changes.map((file) => ({
            ...file,
            shown: projectPath(file.path, folder),
            onOpen: () => setSelected(file.path),
          }))}
          action={
            <div className="flex items-center gap-1.5">
              {undoControl}
              <Button size="sm" onClick={() => openTool("changes")}>
                Review changes
              </Button>
            </div>
          }
        />
      ) : (
        <div className="flex items-center justify-between gap-2 rounded-lg border border-edge px-3 py-2">
          <Text as="span" bare size="meta" tone="muted">
            {snapshotLabel()}
          </Text>
          <div className="flex items-center gap-1.5">{undoControl}</div>
        </div>
      )}
      {selected && (
        <SelectedReview
          selected={selected}
          view={view}
          runId={runId}
          conversationId={conversationId}
          onClose={() => setSelected("")}
        />
      )}
      {conversationId ? (
        <TurnUndoDialog
          open={undoOpen}
          onOpenChange={setUndoOpen}
          conversationId={conversationId}
          runId={runId}
          preview={undoPreview}
          loading={undoLoading}
          loadError={undoError}
        />
      ) : null}
    </>
  );
}

// Only an open dialog subscribes to device preferences. Long conversations
// can contain hundreds of completed turns.
function SelectedReview({
  selected,
  view,
  runId,
  conversationId,
  onClose,
}: ReviewProps & {
  selected: string;
  onClose(): void;
}) {
  const display = useDiffDisplay();
  const resolveWorkingFile = useTurnWorkingFile(conversationId, runId, view.items);
  const contextDraft = useContext(ReviewDraftContext);
  // If a Build thread view hasn't mounted ReviewDraftProvider directly, fall back
  // lazily to appending into the active non-archived Build thread's unsent draft.
  const fallbackDraft = useMemo(() => {
    if (contextDraft || !conversationId) return undefined;
    const port = workDraftPort.maybe();
    if (!port) return undefined;
    const targetId = `build-thread:${conversationId}`;
    const hasThread = port
      .targets()
      .some((target) => target.id === targetId || target.id === conversationId);
    if (!hasThread) return undefined;
    return (comment: string) => {
      const trimmed = comment.trim();
      if (!trimmed) return;
      try {
        if (port.append) port.append(targetId, trimmed);
        else port.open(targetId, trimmed);
        notify({ message: "Added review note to composer draft." });
      } catch (cause) {
        notify({
          tone: "error",
          message:
            cause instanceof Error && cause.message
              ? cause.message
              : "Couldn’t add review note to composer draft.",
        });
      }
    };
  }, [contextDraft, conversationId]);
  const onDraft = contextDraft ?? fallbackDraft;
  const files = useMemo(
    () => turnReviewFiles(view.changes, view.items),
    [view.changes, view.items],
  );
  return (
    <TurnReviewDialog
      initialPath={selected}
      display={display}
      files={files}
      resolveWorkingFile={resolveWorkingFile}
      onDraft={onDraft}
      onClose={onClose}
    />
  );
}
