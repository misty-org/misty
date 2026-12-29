import { useContext, useMemo, useState, type ReactNode } from "react";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { useTurnWorkingFile } from "./use_turn_working_file";
import { ReviewDraftContext } from "./turn_review_context";
import { turnReviewFiles } from "@misty/work/turns/turn_review";
import { Button, Text, TurnChanges, TurnReviewDialog } from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { AgentProgress, runningOutput } from "@/features/agents/progress/AgentProgress";
import { ProjectFolder } from "@/features/agents/progress/project_folder";
import { projectPath } from "@misty/work/progress/tool_words";
import { turnPhrase } from "@misty/work/progress/turn_model";
import { EngineThinking } from "@/features/agents/conversations/view/engine/EngineThinking";
import { EngineTasks } from "@/features/agents/conversations/view/engine/EngineTodos";
import { LiveStatus } from "@/features/agents/conversations/view/status/LiveStatus";
import { openTool } from "@/features/agents/tool_host";
import type { Item } from "@misty/work/turns/turn_item_types";
import { cardLine, turnBody, type TurnBody } from "@misty/work/turns/turn_body";
import { TurnApprovalCard } from "./TurnApprovalCard";
import type { TurnView } from "@misty/work/turns/turn_view";

export const useTurnItemsView = (items: readonly Item[]) => useMemo(() => turnBody(items), [items]);

export function TurnItemsBody(props: {
  runId: string;
  conversationId?: string;
  view: TurnBody;
  live: boolean;
  startedAt?: number;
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
  const folder = useContext(ProjectFolder);
  const status = turnPhrase({ progress: view.progress, engine: props.engine, writing, folder });
  const waiting = view.approvals.length > 0 || status.waiting;
  const phrase = view.approvals.length ? "Waiting for you" : status.phrase;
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
      {props.extras}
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
      {!live && view.changes.length ? (
        <ReviewableChanges
          key={props.runId}
          runId={props.runId}
          conversationId={props.conversationId}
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
}

function ReviewableChanges({ view, conversationId, runId }: ReviewProps) {
  const [selected, setSelected] = useState("");
  const folder = useContext(ProjectFolder);
  return (
    <>
      <TurnChanges
        files={view.changes.map((file) => ({
          ...file,
          shown: projectPath(file.path, folder),
          onOpen: () => setSelected(file.path),
        }))}
        action={
          <Button size="sm" onClick={() => openTool("changes")}>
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
