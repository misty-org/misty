import {
  memberOf,
  orderAfterMove,
  type SharedTurn,
  type SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";
import { ActionSheet, GroupRow, IconButton, Notice, RowGroup, Spinner } from "@misty-ui/mobile";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpToLine,
  Ellipsis,
  MessageSquare,
  Square,
  X,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { useShared } from "@/state/sharedStore";
import { nameTo, usePersonOf } from "./people";

const none: SharedTurn[] = [];
const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();

/** What runs now and what runs next, from every chat of the workspace. Anyone who finished joining can change it. */
export function SharedQueue({
  workspace,
  chatId,
  onShowChat,
}: {
  workspace: SharedWorkspace;
  /** The chat it is shown in. */ chatId?: string;
  onShowChat: (chatId: string) => void;
}) {
  const queue = useShared((state) => state.queue[workspace.id]) ?? none;
  const personOf = usePersonOf();
  const { doing, problem, run } = useDoing();
  const [held, setHeld] = useState<SharedTurn>();
  const [open, setOpen] = useState(false);
  if (!queue.length) return null;
  const { order, cancel } = useShared.getState();
  const mayChange = Boolean(memberOf(workspace, me)?.ready) && !workspace.archived_at;
  const waiting = queue.filter((turn) => turn.state === "queued");
  const at = waiting.findIndex((turn) => turn.id === held?.id);
  const move = (to: number) => {
    const target = waiting[to];
    if (held && target)
      void run(held.id, () => order(workspace, orderAfterMove(queue, held.id, target.id, to > at)));
  };
  const running = held?.state === "running";
  return (
    <View className="gap-2">
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      <RowGroup>
        {queue.map((turn) => {
          const person = personOf(turn.user_id);
          const device = memberOf(workspace, turn.user_id)?.device_name;
          const mine = turn.user_id === me;
          const now = turn.state === "running";
          const line = now
            ? mine
              ? `Running for you${device ? ` on your ${device}` : ""}`
              : device
                ? `Running on ${person.name}’s ${device}`
                : `Running for ${person.name}`
            : mine
              ? "Waiting, from you"
              : `Waiting, from ${person.name}`;
          const acts = mayChange || turn.chat_id !== chatId;
          return (
            <GroupRow
              key={turn.id}
              face={<Face person={person} size="xs" />}
              label={oneLine(turn.text)}
              lines={1}
              line={line}
              end={
                doing === turn.id ? (
                  <Spinner />
                ) : now && mayChange ? (
                  <IconButton
                    label="Stop run"
                    icon={Square}
                    disabled={Boolean(doing)}
                    onPress={() => void run(turn.id, () => cancel(workspace, turn.id))}
                  />
                ) : acts ? (
                  <IconButton
                    label={`Actions for the message of ${nameTo(person)}`}
                    icon={Ellipsis}
                    disabled={Boolean(doing)}
                    onPress={() => {
                      setHeld(turn);
                      setOpen(true);
                    }}
                  />
                ) : undefined
              }
            />
          );
        })}
      </RowGroup>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label="Queued message actions"
        rows={
          held
            ? [
                ...(held.chat_id !== chatId
                  ? [
                      {
                        label: "Show chat",
                        icon: MessageSquare,
                        onPress: () => onShowChat(held.chat_id),
                      },
                    ]
                  : []),
                ...(mayChange && !running && at > 1
                  ? [{ label: "Move to front", icon: ArrowUpToLine, onPress: () => move(0) }]
                  : []),
                ...(mayChange && !running && at > 0
                  ? [{ label: "Move up", icon: ArrowUp, onPress: () => move(at - 1) }]
                  : []),
                ...(mayChange && !running && at >= 0 && at < waiting.length - 1
                  ? [{ label: "Move down", icon: ArrowDown, onPress: () => move(at + 1) }]
                  : []),
                ...(mayChange
                  ? [
                      {
                        label: running ? "Stop run" : "Take out of the queue",
                        icon: running ? Square : X,
                        danger: true,
                        onPress: () => void run(held.id, () => cancel(workspace, held.id)),
                      },
                    ]
                  : []),
              ]
            : []
        }
      />
    </View>
  );
}
