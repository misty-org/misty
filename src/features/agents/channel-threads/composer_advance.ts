// T3 Code useComposerSend.ts, advanceToNextThread.ts and Sidebar.tsx at
// 3230a8a3 (MIT © 2026 T3 Tools Inc.). Plan the destination before any write.
import { readDeviceHeaders } from "@/api/client/device_headers";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { threadDraftKey } from "@/features/agents/conversations/composer/prompt_stash";
import { useBrowserAttachment } from "@/features/agents/conversations/composer/controls/composer_choices";
import { composeReply } from "@/features/agents/conversations/view/reply_quote";
import type { SideChatTarget } from "@/features/agents/conversations/view/side_chat_drafts";
import { panelIdentity, panelThread } from "@/features/agents/context-panel/panes/panel_thread";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import {
  channelHostingAPI,
  resolveChannelDevice,
  useChannelDevicesStore,
  type ChannelDevicesResult,
} from "./channel_hosting";
import { privateAgentChannel } from "./private_agent_channel";
import { createThread } from "./thread_actions";
import { threadAPI } from "./thread_api";
import { useThreadStore } from "./thread_store";
import type { AgentThreadRow } from "./thread_types";
import { turnEnded } from "./turn_reducer";
import type { ReviewedSend, useThreadSubmit } from "./use_thread_submit";

export type SendReviewed = (
  review?: ReviewedSend,
) => ReturnType<ReturnType<typeof useThreadSubmit>>;
export type SendCommand =
  "composer.sendBackground" | "composer.sendAndNewThread" | "composer.sendAndNextThread";

function owned(row: AgentThreadRow | undefined, target: SideChatTarget) {
  return !!(
    row?.id &&
    // A versioned environment requires the separate host-only protocol.
    !target.origin.channelId.startsWith("personal_agent_") &&
    (!("environment_revision" in row) || row.environment_revision === 0) &&
    !row.importing &&
    !row.imported &&
    row.space_id === target.origin.spaceId &&
    row.conversation_id === target.origin.channelId &&
    row.maker_user_id === target.account &&
    Array.isArray(row.members) &&
    row.members.every((member) => member === target.account)
  );
}
function idle(row: AgentThreadRow | undefined) {
  return !!row && !row.lease_user_id && !row.run_message_id && row.queued === 0;
}

export function isFirstDraft(thread: AgentThreadRow | undefined) {
  // Misty allocates a private empty child before placing a linked prompt.
  return !!thread && thread.main === false && thread.last_seq === 0 && idle(thread);
}

function getNext(target: SideChatTarget, current: AgentThreadRow) {
  const rows = useThreadStore
    .getState()
    .channels[target.origin.channelId].threads.filter((row) => !row.main && owned(row, target))
    .sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  const index = current.main ? -1 : rows.findIndex((item) => item.id === current.id);
  if (!current.main && index < 0) throw Error();
  const next = rows[index + 1];
  if (next) return { id: next.id, title: next.title?.trim() || "New thread" };
}

function localDevice(
  account: string,
  engine: string,
  here: string | undefined,
  result: ChannelDevicesResult | undefined,
  picked?: string,
) {
  if (!here || !result || result.engine_id !== engine || (picked && picked !== here)) return;
  const route = resolveChannelDevice(result, picked, here);
  if (route.status !== "selected") return;
  const device = route.device;
  if (
    device.id === here &&
    device.ready &&
    device.online &&
    device.is_own &&
    device.owner_user_id === account &&
    result.devices.filter((d) => d.id === here).length === 1
  )
    return here;
}

function reviewContext(
  target: SideChatTarget,
  engine: string,
  destination?: { id: string; title: string },
) {
  const { account, origin } = target;
  const { spaceId, channelId, threadId, agentId, projectId } = origin;
  const identity = panelIdentity();
  const scope = threadDraftKey(account, origin);
  const state = useMistyDraftAttachments.getState();
  const generation = state.generation;
  const validOwner = () => {
    const agents = usePersonalAgentsStore.getState();
    const agent = agents.agents.find((a) => a.id === agentId && a.space_id === spaceId);
    return !!(
      target.single &&
      target.writable &&
      target.openThread &&
      agents.accountId === account &&
      agent?.enabled &&
      agent.owner_user_id === account &&
      agent.engine === engine &&
      OFFERED_ENGINES.some((name) => name === engine) &&
      useMistyStore.getState().accountId === account &&
      useMistyDraftAttachments.getState().generation === generation &&
      owned(panelThread(target, threadId, identity), target)
    );
  };
  const checkChannel = async (check: () => void) => {
    check();
    const { conversations } = await spacesGateway.get().conversations(spaceId);
    check();
    const found = conversations.filter((c) => c.id === channelId);
    if (
      found.length !== 1 ||
      !privateAgentChannel(found[0], spaceId, account) ||
      found[0].agent_id !== agentId ||
      (found[0].project_id ?? "") !== projectId
    )
      throw Error();
  };
  const checkRows = async (check: () => void, signal: AbortSignal) => {
    check();
    const { threads } = await threadAPI.list(spaceId, channelId, undefined, signal);
    check();
    const lookup = (id: string) => {
      const rows = threads.filter((row) => row.id === id);
      if (rows.length !== 1 || !owned(rows[0], target)) throw Error();
      return rows[0];
    };
    const row = lookup(threadId);
    if (destination) {
      const next = lookup(destination.id);
      if (
        next.main ||
        next.id === threadId ||
        (next.title?.trim() || "New thread") !== destination.title
      )
        throw Error();
    }
    return row;
  };
  return { identity, scope, validOwner, checkChannel, checkRows };
}

function unoccupied(threadId: string) {
  const entry = useThreadStore.getState().threads[threadId];
  return !!(
    entry?.loaded &&
    !entry.error &&
    !entry.queue.length &&
    !entry.pending.some((item) => !item.failed) &&
    !Object.values(entry.live).some((turn) => !turnEnded(turn.message))
  );
}

export function planComposerAdvance(
  target: SideChatTarget,
  engine: string,
  command: SendCommand,
  prompt: string,
) {
  const { account, origin } = target;
  const { spaceId, channelId, threadId } = origin;
  const identity = panelIdentity();
  const scope = threadDraftKey(account, origin);
  const state = useMistyDraftAttachments.getState();
  const reply = state.replies[scope];
  const devices = useChannelDevicesStore.getState();
  const picked = devices.pickedByChannel[channelId];
  const deviceId = localDevice(
    account,
    engine,
    devices.localDeviceId,
    devices.byChannel[channelId],
    picked,
  );
  if (!deviceId) throw Error("Choose this computer in the device menu before sending.");
  const first = command === "composer.sendBackground";
  const current = panelThread(target, threadId, identity);
  if (!current || !owned(current, target) || !idle(current) || first !== isFirstDraft(current))
    throw Error();
  const destination =
    command === "composer.sendAndNextThread" ? getNext(target, current) : undefined;
  const { validOwner, checkChannel, checkRows } = reviewContext(target, engine, destination);
  const valid = () => {
    if (!validOwner()) return false;
    const source = panelThread(target, threadId, identity);
    const draft = useMistyStore.getState();
    const attachments = useMistyDraftAttachments.getState();
    const browser = useBrowserAttachment.getState().attached;
    const live = useChannelDevicesStore.getState();
    const text = draft.threadDrafts?.[scope];
    return !!(
      text?.trim() &&
      (draft.queryScope || !draft.query) &&
      attachments.replies[scope] === reply &&
      composeReply(reply, text) === prompt &&
      !browser.draft &&
      !browser[threadId] &&
      !attachments.drafts[threadId]?.length &&
      source?.last_seq === current.last_seq &&
      idle(source) &&
      first === isFirstDraft(source) &&
      unoccupied(threadId) &&
      live.pickedByChannel[channelId] === picked &&
      localDevice(account, engine, live.localDeviceId, live.byChannel[channelId], picked) ===
        deviceId
    );
  };
  if (!prompt.trim() || !valid()) throw Error();
  return {
    first,
    destination,
    identity,
    scope,
    validOwner,
    valid,
    async prepare(signal: AbortSignal, sourceReady: () => boolean) {
      const ready = () => !signal.aborted && sourceReady() && valid();
      const check = () => {
        if (!ready()) throw Error();
      };
      await checkChannel(check);
      const row = await checkRows(check, signal);
      if (!idle(row) || row.last_seq !== current.last_seq || first !== isFirstDraft(row))
        throw Error();
      check();
      const [fresh, headers] = await Promise.all([
        channelHostingAPI.devices(spaceId, channelId),
        readDeviceHeaders(),
      ]);
      check();
      if (localDevice(account, engine, headers["X-Misty-Device"], fresh, picked) !== deviceId)
        throw Error();
      return { deviceId, prompt, valid: ready };
    },
    async advance(signal: AbortSignal, shown: () => boolean) {
      // Once accepted, never resend or restore this prompt if navigation fails.
      const active = () => {
        if (signal.aborted || !shown() || !validOwner()) return false;
        const store = useMistyStore.getState();
        const local = useMistyDraftAttachments.getState();
        return (
          !store.threadDrafts?.[scope] &&
          !(!store.queryScope && store.query) &&
          !local.replies[scope] &&
          !local.drafts[threadId]?.length
        );
      };
      const check = () => {
        if (!active()) throw Error();
      };
      await checkChannel(check);
      await checkRows(check, signal);
      check();
      let id = destination?.id;
      if (!id) {
        const made = await createThread(
          origin,
          { title: "", open: false, members: [account] },
          active,
        );
        check();
        if (!owned(made, target) || !isFirstDraft(made) || made.id === threadId) throw Error();
        id = made.id;
      }
      if (!owned(panelThread(target, id, identity), target)) throw Error();
      target.openThread?.(id);
    },
    openOriginal() {
      if (validOwner()) target.openThread?.(threadId);
    },
  };
}

// T3 Code ChatView.tsx:1619,3315, 3230a8a3. Only cycle an unstarted
// draft. Never enable hosting, persist a channel default or run anything.
function nextComputer(
  account: string,
  engine: string,
  result: ChannelDevicesResult | undefined,
  picked: string | undefined,
  local: string | undefined,
) {
  if (!local || !result || result.engine_id !== engine) return;
  const current = resolveChannelDevice(result, picked, local);
  if (current.status !== "selected" || (picked && picked !== current.device.id)) return;
  const eligible = result.devices.filter(
    (d) => d.is_own && d.owner_user_id === account && d.online && d.ready && d.id && d.name?.trim(),
  );
  if (
    eligible.length < 2 ||
    result.devices.some((d, i, all) => all.findIndex((other) => other.id === d.id) !== i)
  )
    return;
  const index = eligible.findIndex((d) => d.id === current.device.id);
  if (index < 0) return;
  const next = eligible[(index + 1) % eligible.length];
  if (
    next.id !== local &&
    eligible.some((d) => d.id !== local && d.id !== next.id && d.name.trim() === next.name.trim())
  )
    return;
  return {
    id: next.id,
    name: next.name,
    local: next.id === local,
    from: current.device.name,
    fromId: current.device.id,
    fromLocal: current.device.id === local,
    platform: next.platform,
  };
}

export function planComposerDevice(target: SideChatTarget, engine: string) {
  const {
    account,
    origin: { spaceId, channelId, threadId },
  } = target;
  const { identity, scope, validOwner, checkChannel, checkRows } = reviewContext(target, engine);
  const devices = useChannelDevicesStore.getState();
  const local = devices.localDeviceId;
  const picked = devices.pickedByChannel[channelId];
  const choice = nextComputer(account, engine, devices.byChannel[channelId], picked, local);
  if (!choice) throw Error();
  const same = (result: ChannelDevicesResult | undefined) =>
    JSON.stringify(choice) === JSON.stringify(nextComputer(account, engine, result, picked, local));
  const valid = () => {
    const live = useChannelDevicesStore.getState();
    const browser = useBrowserAttachment.getState().attached;
    return (
      validOwner() &&
      isFirstDraft(panelThread(target, threadId, identity)) &&
      unoccupied(threadId) &&
      !useMistyDraftAttachments.getState().drafts[threadId]?.length &&
      !browser.draft &&
      !browser[threadId] &&
      live.localDeviceId === local &&
      live.pickedByChannel[channelId] === picked &&
      same(live.byChannel[channelId])
    );
  };
  if (!valid()) throw Error();
  return {
    choice,
    scope,
    identity,
    validOwner,
    async apply(signal: AbortSignal, shown: () => boolean) {
      const check = () => {
        if (signal.aborted || !shown() || !valid()) throw Error();
      };
      await checkChannel(check);
      if (!isFirstDraft(await checkRows(check, signal))) throw Error();
      check();
      const [fresh, headers] = await Promise.all([
        channelHostingAPI.devices(spaceId, channelId),
        readDeviceHeaders(),
      ]);
      check();
      if (headers["X-Misty-Device"] !== local || !same(fresh)) throw Error();
      // Channel readiness only covers the CLI and project membership. Remote
      // control is an independent, revocable grant from the account owner.
      if (!choice.local) {
        const { useRemoteDevicesStore } = await import("@/features/account");
        check();
        const remote = useRemoteDevicesStore.getState();
        await remote.load();
        check();
        const { devices, error, loaded } = useRemoteDevicesStore.getState();
        const entries = devices.filter((d) => d.id === choice.id);
        const row = entries[0];
        if (
          !loaded ||
          error ||
          entries.length !== 1 ||
          row.name !== choice.name ||
          row.platform !== choice.platform ||
          !["linux", "macos", "windows"].includes(row.platform) ||
          !row.online ||
          !row.remote_control
        )
          throw Error("Remote control is unavailable for that computer.");
      }
      useChannelDevicesStore.getState().setPicked(channelId, choice.id);
    },
  };
}
