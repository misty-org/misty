import { createThread } from "@/features/agents/channel-threads/thread_actions";
import { readAPISessionGeneration } from "@/api/client/session";
import { readDeviceHeaders } from "@/api/client/device_headers";
import {
  channelHostingAPI,
  useChannelDevicesStore,
} from "@/features/agents/channel-threads/channel_hosting";
import { spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import {
  spacesGateway,
  spaceProjects,
  type SpaceChannelInfo,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import { privateAgentChannel } from "@/features/agents/channel-threads/private_agent_channel";
import { threadAPI } from "@/features/agents/channel-threads/thread_api";
import { threadPromptLengthError } from "@/features/agents/channel-threads/thread_body";
import { agentThreadPath } from "@/features/agents/channel-threads/thread_route";
import { threadDraftKey } from "@/features/agents/conversations/composer/prompt_stash";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { matchesPromptRepository, type PromptLinkRepository } from "@/shared/lib/prompt_links";
import { useComposerChoices } from "@/features/agents/conversations/composer/controls/composer_choices";
import { linkedPromptEngine, privatePromptModels } from "./linked_prompt_models";

export interface LocalAgentDraftTarget {
  spaceId: string;
  channelId: string;
  threadId: string;
  agentId: string;
  agentName: string;
  threadName: string;
}

function context(spaceId: string) {
  const account = agentAccountId();
  const session = readAPISessionGeneration();
  const guard = () => {
    if (
      !account ||
      account !== agentAccountId() ||
      session !== readAPISessionGeneration() ||
      useMistyStore.getState().accountId !== account
    )
      throw new Error("Your account changed. Reopen the agent picker.");
    if (!spaceId || spaceWindow().spaceId !== spaceId)
      throw new Error("Reopen the agent picker in the original Space.");
  };
  guard();
  return { account, guard };
}

type Context = ReturnType<typeof context>;
const verifyError = () =>
  new Error("Couldn’t verify private agent access. Check your connection and try again.");

function agentFor(ctx: Context, channel: SpaceChannelInfo) {
  const state = usePersonalAgentsStore.getState();
  if (state.accountId !== ctx.account) return;
  return state.agents.find(
    (agent) =>
      agent.id === channel.agent_id &&
      agent.enabled &&
      agent.space_id === channel.space_id &&
      agent.owner_user_id === ctx.account,
  );
}

async function privateChannels(ctx: Context, spaceId: string) {
  const agents = usePersonalAgentsStore.getState();
  if (agents.accountId !== ctx.account || !agents.agents.length) {
    await agents.load(ctx.account).catch(() => {
      throw verifyError();
    });
    ctx.guard();
  }
  const state = usePersonalAgentsStore.getState();
  if (state.accountId !== ctx.account || state.error) throw verifyError();
  const { conversations } = await spacesGateway
    .get()
    .conversations(spaceId)
    .catch(() => {
      throw verifyError();
    });
  ctx.guard();
  return conversations.filter(
    (channel) => privateAgentChannel(channel, spaceId, ctx.account) && agentFor(ctx, channel),
  );
}

async function privateThreads(
  ctx: Context,
  spaceId: string,
  channel: SpaceChannelInfo,
  projectId?: string,
): Promise<LocalAgentDraftTarget[]> {
  ctx.guard();
  const { threads } = await (
    projectId
      ? threadAPI.list(spaceId, channel.id, undefined, new AbortController().signal)
      : threadAPI.list(spaceId, channel.id)
  ).catch(() => {
    throw verifyError();
  });
  ctx.guard();
  const agent = agentFor(ctx, channel);
  if (!agent || (projectId && agent.project_id && agent.project_id !== projectId)) return [];
  return threads
    .filter(
      (thread) =>
        thread.id &&
        !thread.importing &&
        thread.maker_user_id === ctx.account &&
        thread.space_id === spaceId &&
        thread.conversation_id === channel.id &&
        Array.isArray(thread.members) &&
        thread.members.every((member) => member === ctx.account),
    )
    .map((thread) => ({
      spaceId,
      channelId: channel.id,
      threadId: thread.id,
      agentId: agent.id,
      agentName: agent.name,
      threadName: thread.title?.trim() || (thread.main ? channel.title : "Untitled thread"),
    }));
}

export async function listLocalAgentDraftTargets(
  spaceId: string,
  projectId?: string,
): Promise<LocalAgentDraftTarget[]> {
  const ctx = context(spaceId);
  const channels = (await privateChannels(ctx, spaceId)).filter(
    (channel) => projectId === undefined || (projectId && channel.project_id === projectId),
  );
  const targets: LocalAgentDraftTarget[] = [];
  for (let i = 0; i < channels.length; i += 4) {
    const group = await Promise.all(
      channels.slice(i, i + 4).map((channel) => privateThreads(ctx, spaceId, channel, projectId)),
    );
    targets.push(...group.flat());
  }
  ctx.guard();
  return targets;
}

export async function draftRequestForLocalAgent(
  target: LocalAgentDraftTarget,
  text: string,
  checkOwner?: () => void,
): Promise<void> {
  await placeDraft(target, text, checkOwner);
}

async function placeDraft(
  target: LocalAgentDraftTarget,
  text: string,
  checkOwner?: () => void,
  beforeOpen?: (destination: Awaited<ReturnType<typeof verifyLocalAgentTarget>>) => void,
) {
  if (!text.trim()) throw new Error("Write a message for the agent first.");
  const lengthIssue = threadPromptLengthError(text);
  if (lengthIssue) throw new Error(lengthIssue);
  const { agentId, spaceId, channelId, threadId } = target;
  const destination = await verifyLocalAgentTarget(target);
  const { ctx, channel } = destination;
  ctx.guard();
  checkOwner?.();
  const scope = threadDraftKey(ctx.account, {
    agentId,
    spaceId,
    channelId,
    threadId,
    projectId: channel.project_id || "",
  });
  const state = useMistyStore.getState();
  const attachments = useMistyDraftAttachments.getState();
  if (
    (!state.queryScope && state.query) ||
    (state.queryScope === scope && state.query && state.query !== text) ||
    (state.threadDrafts?.[scope] && state.threadDrafts[scope] !== text) ||
    attachments.replies[scope] ||
    attachments.drafts[threadId]?.length
  )
    throw new Error("Finish or stash the existing draft before opening this one.");
  const route = agentThreadPath(spaceId, channelId, threadId);
  beforeOpen?.(destination);
  // Leave the foreground query and every sibling pane alone. A target without
  // a thread id must never fall back to the main conversation or a different Space.
  useMistyStore.setState({ threadDrafts: { ...state.threadDrafts, [scope]: text } });
  requestOpenRoute(route, true);
}

/** Confirm the channel audience and current server membership before using a private destination. */
export async function verifyLocalAgentTarget({
  spaceId,
  channelId,
  threadId,
  agentId,
}: Pick<LocalAgentDraftTarget, "spaceId" | "channelId" | "threadId" | "agentId">) {
  const ctx = context(spaceId);
  const channels = await privateChannels(ctx, spaceId);
  const channel = channels.find((item) => item.id === channelId && item.agent_id === agentId);
  if (
    channel &&
    (await privateThreads(ctx, spaceId, channel)).some((item) => item.threadId === threadId)
  ) {
    ctx.guard();
    const agent = agentFor(ctx, channel);
    if (agent) return { ctx, channel, agent };
  }
  throw new Error(
    "This thread is no longer available as a private destination. Choose another thread.",
  );
}

export interface PrivateDraftChannel {
  spaceId: string;
  channelId: string;
  projectId: string;
  agentId: string;
  label: string;
  engine?: string;
  matchedRepository?: PromptLinkRepository;
}

async function matchingProjectIds(spaceId: string, repository: PromptLinkRepository) {
  // The only request is the active Space's normal authorized project list.
  // Neither the remote URL nor prompt data is sent to Misty.
  const { projects } = await spaceProjects(spaceId);
  return new Set(
    projects
      .filter(
        (project) =>
          project.id &&
          project.space_id === spaceId &&
          (project.role === "member" || project.role === "admin") &&
          !project.archived_at &&
          matchesPromptRepository(repository, project.repository_url),
      )
      .map((project) => project.id),
  );
}

export async function listPrivateDraftChannels(
  spaceId: string,
  repository?: PromptLinkRepository | null,
) {
  const ctx = context(spaceId);
  const channels = await privateChannels(ctx, spaceId);
  ctx.guard();
  const matched =
    repository && channels.some((channel) => channel.project_id)
      ? await matchingProjectIds(spaceId, repository).catch(() => undefined)
      : undefined;
  ctx.guard();
  const available = channels.flatMap((channel): PrivateDraftChannel[] => {
    const agent = agentFor(ctx, channel);
    if (!agent) return [];
    const names = [agent.name, channel.title, channel.project_name].filter(Boolean);
    return [
      {
        spaceId,
        channelId: channel.id,
        agentId: agent.id,
        projectId: channel.project_id || "",
        label: [...new Set(names)].join(" / "),
        engine: linkedPromptEngine(agent.engine),
        matchedRepository:
          repository && channel.project_id && matched?.has(channel.project_id)
            ? repository
            : undefined,
      },
    ];
  });
  return available.sort((a, b) => Number(!!b.matchedRepository) - Number(!!a.matchedRepository));
}

async function checkedChannel(ctx: Context, target: PrivateDraftChannel) {
  const { spaceId, channelId, agentId, projectId, engine } = target;
  const channels = await privateChannels(ctx, spaceId);
  const channel = channels.find(
    (entry) =>
      entry.id === channelId &&
      entry.agent_id === agentId &&
      (entry.project_id || "") === projectId,
  );
  const agent = channel && agentFor(ctx, channel);
  if (!agent || linkedPromptEngine(agent.engine) !== engine)
    throw new Error("The private agent has changed. Choose again.");
  return agent;
}

export async function listPrivateDraftModels(target: PrivateDraftChannel, checkOwner: () => void) {
  const ctx = context(target.spaceId);
  checkOwner();
  await checkedChannel(ctx, target);
  return privatePromptModels(target, ctx.account, () => {
    ctx.guard();
    checkOwner();
  });
}

// T3 Code _chat.index (3230a8a3, MIT © 2026 T3 Tools Inc.) prefers a connected
// environment. Misty offers only the owner's approved computers and only
// after an explicit request. Never pick one based on a link or past activity.
async function draftComputers(ctx: Context, target: PrivateDraftChannel, checkOwner: () => void) {
  ctx.guard();
  checkOwner();
  const engine = linkedPromptEngine(target.engine);
  if (!engine) throw Error("Choose a supported local CLI first.");
  const [result, headers] = await Promise.all([
    channelHostingAPI.devices(target.spaceId, target.channelId),
    readDeviceHeaders(),
  ]).catch(() => {
    throw Error("Couldn’t check your computers. Try again or choose one in the composer.");
  });
  ctx.guard();
  checkOwner();
  if (result?.engine_id !== engine || !Array.isArray(result.devices))
    throw Error("The agent’s CLI changed. Choose again.");
  const here = headers["X-Misty-Device"];
  const devices = result.devices.filter(
    (device) =>
      typeof device?.id === "string" &&
      device.id.trim() &&
      device.is_own === true &&
      device.owner_user_id === ctx.account &&
      ["macos", "linux", "windows"].includes(device.platform),
  );
  const options = devices
    .filter((device) => device.online === true && device.ready === true)
    .map((device) => ({
      value: device.id,
      label:
        (device.name?.trim() || device.platform) + (device.id === here ? " (this computer)" : ""),
    }));
  return { result: { ...result, devices }, options, here };
}

export async function listPrivateDraftComputers(
  target: PrivateDraftChannel,
  checkOwner: () => void,
) {
  const ctx = context(target.spaceId);
  checkOwner();
  await checkedChannel(ctx, target);
  return (await draftComputers(ctx, target, checkOwner)).options;
}

export async function createLinkedPromptDraft(
  target: PrivateDraftChannel,
  text: string,
  checkOwner: () => void,
  model?: string,
  computer?: string,
  localOnly = false,
) {
  const { spaceId, channelId, agentId, projectId } = target;
  const ctx = context(spaceId);
  checkOwner();
  if (!text.trim() || threadPromptLengthError(text)) throw new Error("Check the prompt length.");
  if (localOnly && !computer) throw Error("Choose this computer before opening the draft.");
  const verifyComputer = async () => {
    const devices = await draftComputers(ctx, target, checkOwner);
    if (
      (localOnly &&
        (devices.here !== computer ||
          devices.result.devices.filter((device) => device.id === computer).length !== 1)) ||
      !devices.options.some((device) => device.value === computer)
    )
      throw Error("That computer is no longer ready. Choose again.");
    return devices;
  };
  if (model && computer) throw Error("Choose the model in the composer on the selected computer.");
  if (model) {
    const models = await listPrivateDraftModels(target, checkOwner);
    if (!models.some((entry) => entry.id === model))
      throw new Error("This model is no longer available on this computer.");
    ctx.guard();
    checkOwner();
  }
  if (target.matchedRepository) {
    const matches = await matchingProjectIds(spaceId, target.matchedRepository);
    if (!matches.has(projectId)) throw new Error("The linked project changed. Choose again.");
    ctx.guard();
    checkOwner();
  }
  const agent = await checkedChannel(ctx, target);
  if (computer) await verifyComputer();
  if (!useMistyStore.getState().queryScope && useMistyStore.getState().query)
    throw new Error("Finish or stash the open draft first.");
  ctx.guard();
  checkOwner();
  // Create an empty thread only after confirmation. Keep all text out of the
  // server request, including the title. Re-read the channel audience below.
  const made = await createThread(
    { spaceId, channelId, projectId, agentId },
    { title: "", open: true, members: [] },
  );
  ctx.guard();
  checkOwner();
  if (
    !made.id ||
    made.main ||
    made.space_id !== spaceId ||
    made.conversation_id !== channelId ||
    made.maker_user_id !== ctx.account
  )
    throw new Error("Couldn’t verify the new private thread.");
  const devices = computer ? await verifyComputer() : undefined;
  await placeDraft(
    {
      spaceId,
      channelId,
      agentId,
      threadId: made.id,
      agentName: agent.name,
      threadName: "",
    },
    text,
    () => {
      ctx.guard();
      checkOwner();
    },
    ({ channel, agent }) => {
      if (
        (channel.project_id || "") !== projectId ||
        linkedPromptEngine(agent.engine) !== target.engine
      )
        throw new Error("The private agent changed while opening this thread.");
      // Only the freshly allocated thread gets this choice. Never let an
      // empty ID fall through to the composer's global draft defaults.
      if (model) useComposerChoices.getState().choose(ctx.account, made.id, { model, effort: "" });
      if (computer && devices) {
        // Same in-memory selection as the composer's Device menu. Never
        // enable hosting, change the channel default or start a run.
        useChannelDevicesStore.setState((state) => ({
          localDeviceId: devices.here,
          byChannel: { ...state.byChannel, [channelId]: devices.result },
          pickedByChannel: { ...state.pickedByChannel, [channelId]: computer },
        }));
      }
    },
  );
}
