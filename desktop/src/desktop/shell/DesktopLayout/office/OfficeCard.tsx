import { useEffect, useMemo, useState } from "react";
import {
  approvalChoices,
  ApprovalActions,
  ApprovalWarnings,
  BotIcon,
  Button,
  FieldError,
  OverflowFadeText,
  PopoverActions,
  PopoverBody,
  PopoverHeader,
  PopoverText,
  Text,
} from "@misty/ui";
import { answerHere } from "@/features/agents/transcript";
import { restoreTurnItems, useTurnItems } from "@/features/agents/transcript";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { errorText } from "@/shared/lib/format";
import { useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import { engineIcon } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceEngineIcon";
import type { OfficeWorker } from "./office_people";
import { lastSaid, openRequest, type OpenRequest } from "./office_words";

function Approval({
  runId,
  request,
  onOpen,
  onDone,
}: {
  runId: string;
  request: Extract<OpenRequest, { type: "approval_request" }>;
  onOpen(): void;
  onDone(): void;
}) {
  // Yes or no, for this once. Allowing it for longer is decided in the chat.
  const choices = useMemo(() => {
    const all = approvalChoices(request.options);
    return {
      ...all,
      actions: all.actions.filter(
        ({ decision }) => decision === "deny" || decision === "allow_once",
      ),
      extra: [],
    };
  }, [request.options]);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");
  return (
    <>
      <ApprovalWarnings choices={choices} />
      <FieldError message={error} />
      <PopoverActions>
        <Button variant="secondary" onClick={onOpen}>
          Open chat
        </Button>
        <ApprovalActions
          choices={choices}
          disabled={sending}
          onChoose={(decision) => {
            setSending(true);
            setError("");
            answerHere(runId, request.requestId, { decision }).then(onDone, (reason: unknown) => {
              setError(errorText(reason));
              setSending(false);
            });
          }}
        />
      </PopoverActions>
    </>
  );
}

/** Who was pressed in the office: what it last said, what it does or asks, and the way to its chat. */
export function OfficeCard({ worker, close }: { worker: OfficeWorker; close(): void }) {
  const { agent, route, where } = worker;
  const runId = useWorkspaceStructuredSessionStore((state) => {
    const live = state.sessions[agent.id];
    return live?.activeRunId ?? live?.runs.at(-1)?.run.id;
  });
  const botSaid = useBotChats((state) =>
    agent.bot
      ? state.chats.find(
          (chat) => `bot:${chat.bot_id}` === agent.id && !chat.group_id && chat.last_from === "bot",
        )?.last_text
      : undefined,
  );
  const turn = useTurnItems(runId);
  useEffect(() => {
    if (runId) void restoreTurnItems(runId);
  }, [runId]);
  const said = botSaid || lastSaid(turn);
  const request = agent.state === "needs_you" ? openRequest(turn) : undefined;
  const open = () => {
    close();
    requestOpenRoute(route);
  };
  const asks = request?.type === "approval_request" ? request.reason || request.prompt : agent.asks;
  return (
    <>
      <PopoverHeader
        title={
          <span className="inline-flex min-w-0 items-center gap-2">
            {agent.bot ? (
              <BotIcon
                seed={agent.id.replace(/^bot:/, "")}
                variant={agent.face}
                className="size-5"
              />
            ) : (
              engineIcon(agent.engine)
            )}
            <OverflowFadeText>{agent.name}</OverflowFadeText>
          </span>
        }
      />
      <PopoverText>{where}</PopoverText>
      <PopoverBody>
        {asks ? (
          <Text size="control" tone="bright" wrap className="max-h-40 overflow-y-auto">
            {asks}
          </Text>
        ) : said ? (
          <Text size="control" wrap className="max-h-32 overflow-y-auto">
            {said}
          </Text>
        ) : null}
        {agent.state === "needs_you" ? null : (
          <Text size="meta" tone="muted">
            {agent.doing}
          </Text>
        )}
      </PopoverBody>
      {request?.type === "approval_request" && runId ? (
        <Approval
          key={request.requestId}
          runId={runId}
          request={request}
          onOpen={open}
          onDone={close}
        />
      ) : (
        <PopoverActions>
          <Button variant="primary" onClick={open}>
            Open chat
          </Button>
        </PopoverActions>
      )}
    </>
  );
}
