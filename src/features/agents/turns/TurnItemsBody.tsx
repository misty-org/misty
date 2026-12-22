import { useContext, useMemo, useState, type ReactNode } from "react";
import type { ToolCallVisibility } from "@/features/settings/chat_options";
import {
  visibleActivity,
  visibleSegments,
} from "@/features/agents/conversations/view/chat_activity";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { useTurnWorkingFile } from "./use_turn_working_file";
import { ReviewDraftContext, turnReviewFiles } from "./turn_review";
import { Button, Text, TurnChanges, TurnReviewDialog } from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { AgentProgress, runningOutput } from "@/features/agents/progress/AgentProgress";
import { countEditLines } from "@/features/agents/progress/payload/edit_line_stats";
import { turnPhrase } from "@/features/agents/progress/turn_model";
import { EngineThinking } from "@/features/agents/conversations/view/engine/EngineThinking";
import { EngineTasks } from "@/features/agents/conversations/view/engine/EngineTodos";
import { LiveStatus } from "@/features/agents/conversations/view/status/LiveStatus";
import { visibleConversationContent } from "@/features/agents/conversations/view/conversation_turns";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import type { Item } from "./turn_item_types";
import {
  changedFiles,
  itemsToProgress,
  reasoningOf,
  todosOf,
  turnSegments,
  waitingApprovals,
} from "./turn_items";
import { TurnApprovalCard } from "./TurnApprovalCard";
import type { TurnView } from "./turn_view";

export function useTurnItemsView(
  items: readonly Item[],
  visibility: ToolCallVisibility = "showAll",
  completed = false,
) {
  return useMemo(
    () => ({
      segments: visibleSegments(turnSegments(items), visibility, completed).flatMap((segment) => {
        if (segment.kind === "steps") return [segment];
        const text =
          segment.kind === "text"
            ? visibleConversationContent(segment.text ?? "", "assistant")
            : segment.text;
        return text ? [{ ...segment, text }] : [];
      }),
      cards: items.filter(
        (item) =>
          item.type === "compaction" ||
          item.type === "checkpoint" ||
          item.type === "notice" ||
          item.type === "html_render" ||
          item.type === "secret_card" ||
          item.type === "citation" ||
          item.type === "handoff",
      ),
      progress: visibleActivity(itemsToProgress(items), visibility),
      thinking: visibility === "zen" ? "" : reasoningOf(items),
      todos: todosOf(items),
      approvals: waitingApprovals(items),
      changes: changedFiles(items, countEditLines),
      items,
    }),
    [items, visibility, completed],
  );
}

export function TurnItemsBody(props: {
  runId: string;
  conversationId?: string;
  view: ReturnType<typeof useTurnItemsView>;
  live: boolean;
  engine?: TurnView;
  runBy?: string;
  tokens?: number;
  helpers?: ReactNode;
  asks?: ReactNode;
  extras?: ReactNode;
}) {
  const { live, view } = props;
  const answering = props.engine ? props.engine.answering || !live : true;
  const steps = view.segments.filter((segment) => segment.kind === "steps");
  const lastSteps = steps[steps.length - 1];
  const writing = view.segments[view.segments.length - 1]?.kind === "text";
  const status = turnPhrase({ progress: view.progress, engine: props.engine, writing });
  const waiting = view.approvals.length > 0 || status.waiting;
  const phrase = view.approvals.length ? "Waiting for you" : status.phrase;
  return (
    <>
      {!steps.length && view.thinking ? (
        <EngineThinking text={view.thinking} answering={answering} />
      ) : null}
      {view.segments.map((segment) =>
        segment.kind === "said" ? (
          <Text key={segment.key} as="p" bare size="meta" tone="muted" wrap className="mt-3">
            {segment.text}
          </Text>
        ) : segment.kind === "text" ? (
          <Text
            key={segment.key}
            data-assistant-citation-source={segment.key}
            bare
            as="div"
            tone="default"
            className="mt-3 first:mt-0"
          >
            <MistyMarkdown size="body">{segment.text ?? ""}</MistyMarkdown>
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
        <div className="my-3 grid gap-2.5">
          {view.approvals.map((item) => (
            <TurnApprovalCard key={item.id} runId={props.runId} item={item} />
          ))}
        </div>
      ) : null}
      {props.asks}
      {view.cards.map((item) => {
        if (item.type === "compaction") {
          return (
            <div key={item.id} className="my-2 border-y border-edge py-1.5">
              <Text as="p" bare size="meta" tone="muted">
                Compacted context
                {item.beforeTokens && item.afterTokens
                  ? ` (${item.beforeTokens.toLocaleString()} → ${item.afterTokens.toLocaleString()} tokens)`
                  : ""}
              </Text>
            </div>
          );
        }
        if (item.type === "checkpoint") {
          return (
            <div key={item.id} className="my-2 border-y border-edge py-1.5">
              <Text as="p" bare size="meta" tone="muted">
                Checkpoint {item.checkpointId} ({item.files.length} files)
              </Text>
            </div>
          );
        }
        if (item.type === "notice") {
          return (
            <div key={item.id} className="my-2 rounded-md border border-edge px-3 py-2">
              <Text as="p" bare size="meta" tone={item.level === "error" ? "danger" : "muted"}>
                {item.message}
              </Text>
            </div>
          );
        }
        if (item.type === "html_render") {
          return (
            <div key={item.id} className="my-3 overflow-hidden rounded-lg border border-edge">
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
              className="my-2 flex items-center justify-between rounded-md border border-edge px-3 py-2"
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
            <blockquote key={item.id} className="my-2 border-l-2 border-edge pl-3">
              <Text as="p" bare size="meta" tone="muted">
                “{item.quote}”{item.location ? ` — ${item.location}` : ""}
              </Text>
            </blockquote>
          );
        }
        if (item.type === "handoff") {
          return (
            <div key={item.id} className="my-2 border-y border-edge py-1.5">
              <Text as="p" bare size="meta" tone="muted">
                Switched engine from {item.fromEngine} to {item.toEngine}: {item.summary}
              </Text>
            </div>
          );
        }
        return null;
      })}
      {props.extras}
      {view.todos.todos.length ? (
        <EngineTasks todos={view.todos.todos} note={view.todos.note} live={live} />
      ) : null}
      {live && (!status.talking || waiting) ? (
        <LiveStatus
          phrase={props.runBy ? `${phrase} on ${props.runBy}'s device` : phrase}
          waiting={waiting}
          retrying={Boolean(props.engine?.retry)}
          since={status.since}
          tokens={props.tokens}
          output={runningOutput(view.progress)}
        />
      ) : null}
      {!live && view.changes.length ? (
        <ReviewableChanges
          key={props.runId}
          runId={props.runId}
          conversationId={props.conversationId}
          view={view}
        />
      ) : null}
    </>
  );
}

interface ReviewProps {
  view: ReturnType<typeof useTurnItemsView>;
  runId: string;
  conversationId?: string;
}

function ReviewableChanges({ view, conversationId, runId }: ReviewProps) {
  const [selected, setSelected] = useState("");
  return (
    <>
      <TurnChanges
        files={view.changes.map((file) => ({ ...file, onOpen: () => setSelected(file.path) }))}
        action={
          <Button size="sm" onClick={() => useSidePanel.getState().open("changes")}>
            Review changes
          </Button>
        }
      />
      {selected && (
        <SelectedReview
          selected={selected}
          view={view}
          runId={runId}
          conversationId={conversationId}
          onClose={() => setSelected("")}
        />
      )}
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
  const onDraft = useContext(ReviewDraftContext);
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
