// Orca BotGroup turns, dispatched only from an explicit human request. No
// automatic follow-ups. Only a person can quote group history in their prompt.
import { botGroupAudience } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import {
  assertDraftOwner,
  type DraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { listEngines } from "@/features/agents/engines/engines_api";
import {
  runPrivateTurn,
  type FileReviewState,
} from "@/features/agents/channel-threads/private_file_run";
import { turnView } from "@/features/agents/turns/turn_view";
import { answerOf } from "@/features/agents/turns/turn_items";
import { reviewedPrompt, type RoomReview } from "./room_context";
import { botRooms, type BotReply, type Room } from "./room_records";

export function ownRoomBot(owner: DraftOwner, bot: AgentProfile) {
  return (
    !!owner.account &&
    !!owner.spaceId &&
    bot.owner_user_id === owner.account &&
    bot.space_id === owner.spaceId &&
    bot.enabled &&
    !bot.system_managed &&
    (bot.engine === "codex" || bot.engine === "claude")
  );
}
export function roomAgents(owner: DraftOwner, ids: string[]) {
  assertDraftOwner(owner);
  const roster = usePersonalAgentsStore.getState();
  if (
    owner.account !== agentAccountId() ||
    roster.accountId !== owner.account ||
    new Set(ids).size !== ids.length
  )
    throw Error("Reopen this group in its original account.");
  return ids.map((id) => {
    const agent = roster.agents.find((bot) => bot.id === id);
    if (
      !agent ||
      !ownRoomBot(owner, agent) ||
      (agent.engine !== "codex" && agent.engine !== "claude")
    )
      throw Error("A group member is no longer available. Check the group members.");
    return { agent, engine: agent.engine as BotReply["engine"] };
  });
}
const changed = "The selected bots changed. Review who replies and try again.";
export function checkRoomAgent(owner: DraftOwner, agent: AgentProfile) {
  const current = roomAgents(owner, [agent.id])[0].agent;
  if (
    current.revision !== agent.revision ||
    current.name !== agent.name ||
    current.engine !== agent.engine ||
    current.instructions !== agent.instructions ||
    current.role !== agent.role
  )
    throw Error(changed);
}

export async function prepareRoomTurn(
  owner: DraftOwner,
  room: Room,
  mode: string,
  prompt: string,
  ids: string[],
  check: () => void,
  review?: RoomReview,
) {
  const text = prompt.trim();
  if (!text || text.startsWith("/") || !ids.length)
    throw Error("Write a request and choose who replies.");
  const members = roomAgents(owner, room.botIds);
  const verify = () => {
    check();
    for (const { agent } of members) checkRoomAgent(owner, agent);
    for (const agent of review?.agents ?? []) checkRoomAgent(owner, agent);
    const audience = botGroupAudience(
      text,
      members.map(({ agent }) => agent),
      mode,
    );
    if (
      audience.error ||
      ids.length !== audience.ids.length ||
      ids.some((id, i) => id !== audience.ids[i])
    )
      throw Error(changed);
  };
  verify();
  const request = review ? reviewedPrompt(room, review, ids, text) : text;
  const targets = roomAgents(owner, ids);
  const engines = await listEngines();
  verify();
  if (
    targets.some(
      ({ engine }) =>
        !engines.some(
          (item) => item.id === engine && item.installed && item.supportsPrivateScratch === true,
        ),
    )
  )
    throw Error(
      "Check that Misty is updated and the selected CLIs are installed on this computer.",
    );
  const replies: BotReply[] = targets.map(({ agent, engine }) => ({
    id: agent.id,
    name: agent.name,
    engine,
    phase: "preparing",
    text: "",
  }));
  const turn = {
    id: crypto.randomUUID(),
    prompt: text,
    replies,
    ...(review && { history: review.references }),
  };
  // The pre-launch compare-and-swap prevents an older window from running a
  // stale room. A failed write leaves the entire prompt in the composer.
  const saved = await botRooms.save(owner, { ...room, mode, turns: [...room.turns, turn] }, room);
  verify();
  return { saved, targets, turn, request };
}

export function launchRoomBot(
  owner: DraftOwner,
  agent: AgentProfile,
  prompt: string,
  check: () => void,
  update: (state: FileReviewState) => void,
) {
  const verify = () => {
    check();
    checkRoomAgent(owner, agent);
  };
  return runPrivateTurn(verify, update, async (ensureLive) => {
    ensureLive();
    return {
      agentId: agent.id,
      agentDefinition: agent,
      engineId: agent.engine,
      mode: "drawer",
      trigger: "message",
      executionMode: "user",
      surfaceId: "global",
      permissionMode: "supervised",
      collaborationMode: "act",
      context: [],
      prompt,
      privateScratchRun: { accountId: owner.account, verify: ensureLive },
      idempotencyKey: "private-room:" + crypto.randomUUID(),
    };
  });
}

export function botAnswer(state: FileReviewState) {
  const view = turnView(state.items);
  return [answerOf(view?.items ?? []) || state.message.content, view?.plan?.markdown]
    .filter(Boolean)
    .join("\n\n");
}
export function replying(state: Pick<FileReviewState, "phase">) {
  return state.phase === "preparing" || state.phase === "running";
}
