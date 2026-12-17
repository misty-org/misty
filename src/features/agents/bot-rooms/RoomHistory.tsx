import { useState } from "react";
import { BotGroupHistoryDialog, botGroupAudience, type RoomBot } from "@misty/ui";
import type { DraftOwner } from "@/features/agents/conversations/ask/draft_records";
import type { AgentProfile } from "@/shared/schemas";
import type { Room, RoomReference } from "./room_records";
import { historyKey, quoteHistory, roomHistory, staleHistory, unseenHistory } from "./room_context";
import { checkRoomAgent, roomAgents } from "./room_runs";
import type { useRoomTurn } from "./use_room_turn";

type Props = {
  room: Room;
  owner: DraftOwner;
  members: RoomBot[];
  agents: AgentProfile[];
  controller: ReturnType<typeof useRoomTurn>;
  source?: RoomReference;
};

function recipient(bot: RoomBot) {
  return { value: "bot:" + bot.id, label: bot.name + " via " + bot.engine };
}

export function RoomHistory({ room, owner, members, agents, controller, source }: Props) {
  // Keep the exact member definitions from the moment the person opened
  // the review, including the engine, through the final local launch.
  const [snapshot] = useState(() =>
    agents.filter((bot) => room.botIds.includes(bot.id)).map((bot) => ({ ...bot })),
  );
  const [error, setError] = useState("");
  const lines = roomHistory(room);
  const handoff = source && lines.find((line) => historyKey(line.ref) === historyKey(source));
  const current = !source ? controller.review : undefined;
  const target = source ?? current?.source;
  const options = members.filter((m) => !m.unavailable && m.id !== target?.botId).map(recipient);
  const addressed = botGroupAudience(controller.draft, members, "mentions").ids;
  if (!target && members.length > 1) options.push({ value: "all", label: "All bots" });
  if (addressed.length > 1 && !addressed.includes(target?.botId ?? ""))
    options.push({
      value: "mentions",
      label:
        "Mentioned " +
        members
          .filter((m) => addressed.includes(m.id))
          .map((m) => m.name)
          .join(", "),
    });

  const [mode, setMode] = useState(() => {
    // Like Orca's bot-group-mention-handoffs, ignore self and code or
    // quoted mentions. A name is a proposal only, never an invocation.
    const suggested = handoff
      ? botGroupAudience(handoff.text, members, "mentions").ids
      : (current?.ids ?? addressed);
    const allReviewed = !target && current && current.ids.length === members.length;
    const request = allReviewed
      ? "all"
      : suggested.length === 1
        ? "bot:" + suggested[0]
        : handoff
          ? ""
          : suggested.length > 1
            ? "mentions"
            : controller.mode;
    return (
      options.find((o) => o.value === request)?.value ??
      (options.length === 1 ? options[0].value : "")
    );
  });
  const [selected, setSelected] = useState(
    () => new Set(source ? [historyKey(source)] : (current?.references.map(historyKey) ?? [])),
  );
  const selectedLines = lines.filter((line) => selected.has(historyKey(line.ref)));
  const preview = quoteHistory(selectedLines);
  const ids = mode === "mentions" ? addressed : botGroupAudience("", members, mode).ids;
  const blocked =
    !!target && (!selected.has(historyKey(target)) || ids.includes(target.botId ?? ""));
  const unavailable =
    members.some((m) => m.unavailable) ||
    (!ids.length && !!mode) ||
    selectedLines.length !== selected.size;
  const close = () => controller.setHistory(undefined);
  function apply() {
    if (!preview || !ids.length || blocked || unavailable) return;
    try {
      controller.check();
      roomAgents(owner, room.botIds);
      if (snapshot.length !== room.botIds.length) throw Error(staleHistory);
      for (const agent of snapshot) checkRoomAgent(owner, agent);
      controller.setReview({
        roomId: room.id,
        revision: room.revision,
        references: selectedLines.map((line) => line.ref),
        text: preview,
        ids,
        agents: snapshot,
        source: target,
      });
      controller.setMode(mode);
      controller.setError("");
      close();
    } catch {
      setError(staleHistory);
    }
  }
  const required = target && historyKey(target);
  const sourceLine = target && lines.find((line) => historyKey(line.ref) === required);
  return (
    <BotGroupHistoryDialog
      source={sourceLine?.author}
      options={[{ value: "", label: "Choose a recipient" }, ...options]}
      mode={mode}
      preview={preview}
      lines={lines
        .map((line) => {
          const key = historyKey(line.ref);
          return {
            key,
            selected: selected.has(key),
            required: required === key,
            author: line.author,
            text: line.text,
            engine:
              line.engine === "claude" ? "Claude Code" : line.engine === "codex" ? "Codex" : "",
          };
        })
        .reverse()}
      error={blocked || unavailable ? staleHistory : error}
      canCatchUp={ids.length === 1}
      onMode={setMode}
      onCatchUp={() => {
        const next = unseenHistory(room, lines, ids[0]);
        if (required) next.add(required);
        setSelected(next);
      }}
      onToggle={(key) => {
        if (key === required) return;
        const next = new Set(selected);
        if (!next.delete(key)) next.add(key);
        setSelected(next);
      }}
      onClose={close}
      onApply={apply}
    />
  );
}
