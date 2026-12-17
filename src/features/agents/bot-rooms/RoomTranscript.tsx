import { Fragment, useMemo, useRef, useLayoutEffect, useState } from "react";
import { BotGroupTurn, Text, type RoomBot } from "@misty/ui";
import { usePrivateOutput } from "@/features/agents/channel-threads/PrivateFileReview";
import type { FileReviewState } from "@/features/agents/channel-threads/private_file_run";
import type { DraftOwner } from "@/features/agents/conversations/ask/draft_records";
import { priorQuotes } from "./room_context";
import type { Room } from "./room_records";
import { replying, roomAgents } from "./room_runs";
import type { useRoomTurn } from "./use_room_turn";

type Controller = ReturnType<typeof useRoomTurn>;

function BotOutput({
  owner,
  controller,
  id,
  state,
}: {
  owner: DraftOwner;
  controller: Controller;
  id: string;
  state: FileReviewState;
}) {
  const [error, setError] = useState("");
  const mounted = useRef(false);
  const current = useRef(state);
  useLayoutEffect(() => {
    mounted.current = true;
    current.current = state;
    return () => {
      mounted.current = false;
    };
  }, [state]);
  const check = (run: string) => {
    controller.check();
    roomAgents(owner, [id]);
    if (
      !mounted.current ||
      !run ||
      current.current.runId !== run ||
      current.current.phase !== "running"
    )
      throw Error("This run has ended.");
  };
  const { content } = usePrivateOutput(
    state,
    state.phase === "running",
    check,
    () => mounted.current,
    setError,
    true,
  );
  return (
    <>
      {content}
      {(error || state.error) && (
        <Text size="meta" wrap role="alert" tone="danger">
          {error || state.error}
        </Text>
      )}
    </>
  );
}

export function RoomTranscript({
  room,
  owner,
  controller,
  members,
}: {
  room: Room;
  owner: DraftOwner;
  controller: Controller;
  members: RoomBot[];
}) {
  const { live, busy, setDraft, setMode, draft, stop } = controller;
  const history = useMemo(() => priorQuotes(room), [room]);
  return (
    <>
      {room.turns.map((turn, index) => (
        <Fragment key={turn.id}>
          <BotGroupTurn
            label="You"
            quotedHistory={history[index]}
            detail={
              turn.history?.length
                ? "Included " +
                  turn.history.length +
                  " earlier group " +
                  (turn.history.length === 1 ? "message" : "messages")
                : undefined
            }
          >
            {turn.prompt}
          </BotGroupTurn>
          {turn.replies.map((reply) => {
            const member = members.find((m) => m.id === reply.id);
            const state = turn.id === live?.id ? live.states.get(reply.id) : undefined;
            const detail =
              state?.phase ??
              (replying(reply) ? "Interrupted or running in another window" : reply.phase);
            return (
              <BotGroupTurn
                key={reply.id}
                label={reply.name}
                avatar={member?.avatar}
                detail={(reply.engine === "claude" ? "Claude Code" : "Codex") + " / " + detail}
                onStop={state && replying(state) ? () => stop(reply.id) : undefined}
                onHandoff={
                  !busy &&
                  !live &&
                  reply.phase === "completed" &&
                  reply.text.trim() &&
                  member &&
                  members.length > 1 &&
                  members.every((m) => !m.unavailable)
                    ? () => controller.setHistory({ source: { turnId: turn.id, botId: reply.id } })
                    : undefined
                }
                onReply={
                  !busy && !live && reply.text && member && !member.unavailable
                    ? () => {
                        setMode("bot:" + reply.id);
                        const quote = reply.text
                          .split(/\r\n?|\n/)
                          .map((line) => "> " + line)
                          .join("\n");
                        setDraft(quote + "\n\n" + draft);
                      }
                    : undefined
                }
              >
                {state ? (
                  <BotOutput owner={owner} controller={controller} id={reply.id} state={state} />
                ) : (
                  reply.text ||
                  (reply.phase === "failed" ? "The local CLI could not finish this request." : "")
                )}
              </BotGroupTurn>
            );
          })}
        </Fragment>
      ))}
    </>
  );
}
