import { useLayoutEffect, useRef, useState } from "react";
import type { FileReviewState } from "@/features/agents/channel-threads/private_file_run";
import {
  assertDraftOwner,
  type DraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import type { RoomReview } from "./room_context";
import { botRooms, type Room, type RoomReference } from "./room_records";
import { botAnswer, launchRoomBot, prepareRoomTurn, replying } from "./room_runs";

type Live = { id: string; states: Map<string, FileReviewState> };

// Each bot has its own supervised CLI, approvals and cancellation handle. An
// answer can be quoted by a person, but cannot initiate another turn.
export function useRoomTurn(
  owner: DraftOwner,
  room: Room | undefined,
  publish: (room: Room) => void,
) {
  const mounted = useRef(false);
  const stops = useRef(new Map<string, () => Promise<void>>());
  const pending = useRef(false);
  const [live, setLive] = useState<Live>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [draft, setDraft] = useState("");
  const [history, setHistory] = useState<{ source?: RoomReference }>();
  const [review, setReview] = useState<RoomReview>();
  const [mode, setMode] = useState<string>();
  const selected = mode ?? room?.mode ?? "mentions";
  function stop(id?: string) {
    for (const [key, cancel] of stops.current) if (!id || key === id) void cancel();
  }
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      stop();
    };
  }, []);
  const check = () => {
    if (!mounted.current) throw Error("This group is closed.");
    assertDraftOwner(owner);
  };
  const send = async (ids: string[]) => {
    if (!room || pending.current || live || history) return;
    pending.current = true;
    setBusy(true);
    setError("");
    const finish = () => {
      pending.current = false;
      if (mounted.current) setBusy(false);
    };
    try {
      const { saved, turn, targets, request } = await prepareRoomTurn(
        owner,
        room,
        selected,
        draft,
        ids,
        check,
        review,
      );
      check();
      publish(saved);
      setDraft("");
      setReview(undefined);
      const states = new Map<string, FileReviewState>();
      const persist = async () => {
        try {
          check();
          const replies = turn.replies.map((reply) => {
            const state = states.get(reply.id)!;
            return { ...reply, phase: state.phase, text: botAnswer(state) };
          });
          const next = await botRooms.save(
            owner,
            { ...saved, turns: [...saved.turns.slice(0, -1), { ...turn, replies }] },
            saved,
          );
          check();
          publish(next);
          setLive(undefined);
        } catch (reason) {
          if (mounted.current)
            setError(
              "Replies are only visible in this tab. " +
                (reason instanceof Error ? reason.message : "Couldn’t save replies."),
            );
        } finally {
          finish();
        }
      };
      for (const { agent } of targets) {
        const cancel = launchRoomBot(owner, agent, request, check, (state) => {
          if (!mounted.current) return;
          states.set(agent.id, state);
          setLive({ id: turn.id, states: new Map(states) });
          if (!replying(state)) stops.current.delete(agent.id);
          if (states.size === targets.length && ![...states.values()].some(replying))
            void persist();
        });
        stops.current.set(agent.id, cancel);
      }
    } catch (reason) {
      stop();
      if (mounted.current)
        setError(reason instanceof Error ? reason.message : "Couldn’t start the selected bots.");
      finish();
    }
  };
  const running = !!live && [...live.states.values()].some(replying);
  return {
    live,
    running,
    busy,
    error,
    draft,
    setDraft,
    history,
    setHistory,
    review,
    setReview,
    mode: selected,
    setMode,
    stop,
    send,
    check,
    setError,
  };
}
