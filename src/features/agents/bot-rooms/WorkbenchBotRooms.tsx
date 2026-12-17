// Workbench counterpart of Orca's BotGroupPanel. There is no group feed on
// the server. The route contains only an opaque, owner-scoped local record ID.
import { useLayoutEffect, useRef, useState } from "react";
import {
  BotGroupRoom,
  BotGroupTurn,
  BotGroupMembersDialog,
  BotGroupComposer,
  Button,
  EmptyState,
  PaneLoading,
  Text,
  notify,
  useConfirmDelete,
  type RoomBot,
  type RoomMembers,
} from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import {
  currentDraftOwner,
  assertDraftOwner,
  type DraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { botRooms, type Room, type RoomSummary } from "./room_records";
import { ownRoomBot, roomAgents } from "./room_runs";
import { botRoomEngineLabel, recoverInterruptedRoomReplies } from "./provider_capabilities";
import { EngineSupportMatrix } from "./EngineSupportMatrix";
import { useRoomTurn } from "./use_room_turn";
import { RoomHistory } from "./RoomHistory";
import { RoomTranscript } from "./RoomTranscript";

type Page = {
  account: string;
  profile: string;
  spaceId: string;
  roomId: string;
  onOpen: (id: string) => void;
  onBusyChange: (busy: boolean) => void;
};

export function WorkbenchBotRooms(props: Page) {
  const [owner] = useState(currentDraftOwner);
  const [closed, setClosed] = useState(false);
  useLayoutEffect(() => {
    const close = () => setClosed(true);
    const leaveSpace = onSpaceWindowSwitch(close);
    const leaveProfile = useProfileWindowStore.subscribe((next, prior) => {
      if (next.profile.id !== prior.profile.id || next.windowId !== prior.windowId) close();
    });
    window.addEventListener(apiSessionInvalidEvent, close);
    return () => {
      leaveSpace();
      leaveProfile();
      window.removeEventListener(apiSessionInvalidEvent, close);
    };
  }, []);
  if (
    closed ||
    owner.account !== props.account ||
    owner.profile !== props.profile ||
    owner.spaceId !== props.spaceId ||
    !owner.spaceId ||
    !owner.profile ||
    !owner.account
  )
    return <EmptyState title="Reopen this group in its original Space" />;
  return <RoomPage key={props.roomId} owner={owner} {...props} />;
}

function RoomPage({ owner, roomId, onOpen, onBusyChange }: Page & { owner: DraftOwner }) {
  const [room, setRoom] = useState<Room>();
  const [rooms, setRooms] = useState<RoomSummary[]>();
  const [editing, setEditing] = useState<"new" | "edit">();
  const [opening, setOpening] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [recoveryNotice, setRecoveryNotice] = useState("");
  const mounted = useRef(false);
  const loading = usePersonalAgentsStore((state) => state.loading);
  const agents = usePersonalAgentsStore((state) =>
    state.accountId === owner.account ? state.agents : undefined,
  );
  const { confirm, dialog } = useConfirmDelete();
  const turn = useRoomTurn(owner, room, setRoom);
  const locked = turn.busy || busy;
  const dirty = !!turn.draft || !!turn.live || !!turn.review || !!turn.history;
  useLayoutEffect(() => {
    onBusyChange(locked || dirty);
    return () => onBusyChange(false);
  }, [onBusyChange, locked, dirty]);

  useLayoutEffect(() => {
    mounted.current = true;
    let valid = true;
    setRecoveryNotice("");
    void (async () => {
      try {
        assertDraftOwner(owner);
        void usePersonalAgentsStore.getState().load(owner.account);
        const list = await botRooms.list(owner);
        if (!valid) return;
        setRooms(list);
        if (roomId !== "list") {
          const selected = await botRooms.read(owner, roomId);
          if (!valid) return;
          if (selected) {
            const recovery = recoverInterruptedRoomReplies(selected);
            if (recovery.recoveredCount > 0) {
              let persisted = recovery.room;
              try {
                persisted = await botRooms.save(owner, recovery.room, selected);
              } catch (cause) {
                if (valid) setError(message(cause));
              }
              if (!valid) return;
              setRoom(persisted);
              const engines = recovery.recoveredEngines.map(botRoomEngineLabel).join(", ");
              const notice = `Recovered ${recovery.recoveredCount} interrupted ${
                recovery.recoveredCount === 1 ? "reply" : "replies"
              } (${engines}). Retry to continue.`;
              setRecoveryNotice(notice);
              notify({ message: notice });
            } else {
              setRoom(selected);
            }
          } else {
            setRoom(selected);
          }
        }
      } catch (reason) {
        if (valid) {
          setRooms((rows) => rows ?? []);
          setError(message(reason));
        }
      } finally {
        if (valid) setOpening(false);
      }
    })();
    return () => {
      mounted.current = false;
      valid = false;
    };
  }, [owner, roomId]);
  const bots: RoomBot[] = (agents ?? [])
    .filter((agent) => ownRoomBot(owner, agent))
    .map((agent) => ({
      id: agent.id,
      name: agent.name,
      engine: botRoomEngineLabel(agent.engine),
      avatar: <AgentAvatar agent={agent} compact />,
    }));
  const members = (room?.botIds ?? []).map(
    (id) =>
      bots.find((bot) => bot.id === id) ?? {
        id,
        name: "Unavailable bot",
        engine: "",
        unavailable: true,
      },
  );
  const edit = editing === "edit";
  const showEditor = (kind: "new" | "edit") => {
    setError("");
    setEditing(kind);
  };
  const change = (id: string) => {
    if (locked || !mounted.current) return;
    if (!dirty) {
      onOpen(id || "list");
      return;
    }
    void confirm({
      title: "Leave this group?",
      what: "This discards any unsent prompt or unsaved replies in this tab.",
      confirmLabel: "Leave group",
      onConfirm: () => {
        turn.check();
        onOpen(id || "list");
      },
    });
  };
  const save = async (details: RoomMembers, prior?: Room) => {
    if (locked || !mounted.current) return;
    setBusy(true);
    setError("");
    try {
      roomAgents(owner, details.botIds);
      const mode =
        prior?.mode &&
        (!prior.mode.startsWith("bot:") || details.botIds.includes(prior.mode.slice(4)))
          ? prior.mode
          : "mentions";
      const updated = await botRooms.save(
        owner,
        { ...details, mode, turns: prior?.turns ?? [] },
        prior,
      );
      if (!mounted.current) return;
      setEditing(undefined);
      if (prior) {
        setRoom(updated);
        setRooms((rows) => rows?.map((item) => (item.id === updated.id ? updated : item)));
        turn.setMode(mode);
        turn.setReview(undefined);
      } else onOpen(updated.id);
    } catch (reason) {
      if (mounted.current) setError(message(reason));
    } finally {
      if (mounted.current) setBusy(false);
    }
  };
  if (!rooms || opening) return <PaneLoading label="Opening bot groups" />;
  const current = room?.id;
  const actionsDisabled = locked || !!editing || !!turn.history;
  return (
    <>
      <BotGroupRoom
        rooms={rooms}
        current={current}
        disabled={actionsDisabled}
        onPick={change}
        onCreate={() => {
          if (!dirty) showEditor("new");
          else setError("Finish or clear the current draft before starting a group.");
        }}
        onEdit={() => showEditor("edit")}
        onThread={() => {
          if (!room) return;
          if (dirty) {
            setError("Finish or clear the current draft before starting a thread.");
            return;
          }
          void save({ name: room.name.slice(0, 50) + " (new thread)", botIds: room.botIds });
        }}
        onDelete={() => {
          if (room)
            void confirm({
              title: 'Delete "' + room.name + '"?',
              what: "This permanently removes the local group, its saved history and this draft. The bots stay in your Space.",
              onConfirm: async () => {
                turn.check();
                await botRooms.discard(owner, room);
                if (mounted.current) onOpen("list");
              },
            });
        }}
        scrollKey={room?.turns.at(-1)?.id}
        composer={
          <>
            {recoveryNotice && !editing && (
              <Text role="status" size="meta" tone="muted" className="px-3" wrap>
                {recoveryNotice}
              </Text>
            )}
            {(error || turn.error) && !editing && (
              <Text role="alert" size="meta" tone="danger" className="px-3" wrap>
                {error || turn.error}
              </Text>
            )}
            {room && (
              <BotGroupComposer
                members={members}
                mode={turn.mode}
                draft={turn.draft}
                onDraft={(value) => {
                  turn.setDraft(value);
                  setError("");
                }}
                onHistory={room.turns.length ? () => turn.setHistory({}) : undefined}
                history={
                  turn.review && {
                    count: turn.review.references.length,
                    ids: turn.review.ids,
                    recipients: turn.review.agents
                      .filter((bot) => turn.review?.ids.includes(bot.id))
                      .map((bot) => bot.name + " via " + botRoomEngineLabel(bot.engine))
                      .join(", "),
                    remove: () => {
                      turn.setReview(undefined);
                      turn.setError("");
                    },
                  }
                }
                onMode={turn.setMode}
                onRun={(ids) => void turn.send(ids)}
                disabled={actionsDisabled || !!turn.live}
                onStop={turn.running ? () => turn.stop() : undefined}
              />
            )}
          </>
        }
      >
        {room ? (
          <>
            {room.turns.length ? (
              <RoomTranscript room={room} owner={owner} controller={turn} members={members} />
            ) : (
              <EmptyState
                title={room.name}
                line="Use @name or @everyone to choose who replies, or pick a default below. Each request starts fresh."
              />
            )}
          </>
        ) : rooms.length ? (
          <>
            {rooms.map((row) => (
              <BotGroupTurn key={row.id} label={row.name} detail={row.botIds.length + " bots"}>
                <Button onClick={() => change(row.id)} disabled={actionsDisabled}>
                  Open group
                </Button>
              </BotGroupTurn>
            ))}
            <EngineSupportMatrix />
          </>
        ) : (
          <div className="flex flex-col gap-4">
            <EmptyState
              title="Bot groups"
              line="Ask several of your local agents in parallel. Only you can see your groups on this computer."
            />
            <EngineSupportMatrix />
          </div>
        )}
      </BotGroupRoom>
      {turn.history && room && (
        <RoomHistory
          room={room}
          owner={owner}
          controller={turn}
          members={members}
          agents={agents ?? []}
          source={turn.history.source}
        />
      )}
      {editing && (
        <BotGroupMembersDialog
          bots={edit ? [...bots, ...members.filter((m) => m.unavailable)] : bots}
          saved={edit ? room : undefined}
          busy={busy || loading}
          error={error}
          onClose={() => {
            setError("");
            setEditing(undefined);
          }}
          onSave={(details) => void save(details, edit ? room : undefined)}
        />
      )}
      {dialog}
    </>
  );
}
function message(reason: unknown) {
  return reason instanceof Error ? reason.message : "Couldn’t open this local bot group.";
}
