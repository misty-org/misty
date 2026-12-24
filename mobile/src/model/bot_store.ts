import { createBotAutomationsApi, type SaveBotAutomationInput } from "@misty/work/bots/bot_automations_api";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import type {
  BotCardSpec,
  BotCardVersionRecord,
  BotPermissionMode,
  SignedBotRecord,
} from "@misty/work/bots/bot_card_types";
import { createBotExchangesApi } from "@misty/work/bots/bot_exchanges_api";
import type { BotExchangeKind, BotExchangeRecord, BotGroupMessageRecord, BotGroupRecord } from "@misty/work/bots/bot_exchange_types";
import { botWorkspaceId } from "@misty/work/bots/bot_identity";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import type { BotApprovalQuestion, BotJobRecord, BotJobReport } from "@misty/work/bots/bot_job_types";
import { makeBotId } from "@misty/work/bots/bot_records";
import {
  deleteServerBot,
  listCardVersions,
  listServerBots,
  restoreCardVersion,
  saveSignedBot,
} from "@misty/work/bots/bots_api";
import {
  DOMAIN_AUTOMATION_SCRIPT,
  DOMAIN_BOT_APPROVAL,
  DOMAIN_BOT_CARD,
  automationScriptSignPayload,
  botApprovalSignPayload,
  botCardSignPayload,
  computeAutomationScriptSha256,
} from "@misty/work/devices/signed_records";
import type { EngineId } from "@misty/work/engines/engine_names";
import { hostProvidersProbe, hostStopTurn, hostTransport } from "@misty/work/host/host_requests";
import type { HostProviderStatus } from "@misty/work/host/host_types";
import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { keptOnPhone } from "./kept";
import { requirePresenceStepUp, signWithPresence } from "./presence_lock";
import { useOnScreen } from "./on_screen";
import { ownerServer } from "./owner_server";
import { server } from "./server";
import { blankConversation, useStore } from "./store";

export const botJobsApi = createBotJobsApi(ownerServer);
export const botAutomationsApi = createBotAutomationsApi(ownerServer);
export const botExchangesApi = createBotExchangesApi(ownerServer);

export type BotWatchFrame = {
  bot_id: string;
  tab_id: string;
  url: string;
  title: string;
  is_signin_page: boolean;
  png_base64: string;
  captured_at: number;
};

export type ApprovalDecisionChoice = "allowed_once" | "allowed_run" | "allowed_always" | "refused";

export type SaveSignedBotDraft = {
  id: string;
  thread_id: string;
  name: string;
  avatar: string;
  provider: string;
  model: string;
  instructions: string;
  default_device_id: string | null;
  usual_space_id: string | null;
  permission_mode: BotPermissionMode;
  daily_minutes_limit: number;
  daily_usd_limit_cents: number;
  card: BotCardSpec;
  expected_revision?: number;
  current_card_version?: number;
};

export function emptyBotCardSpec(overrides: Partial<BotCardSpec> = {}): BotCardSpec {
  return {
    job: "",
    provider: "claude",
    model: "",
    usual_space_id: null,
    allowed_spaces: [],
    allowed_projects: [],
    sites: [],
    open_web_enabled: false,
    command_line_enabled: false,
    allowed_network_hosts: [],
    approved_actions: [],
    permission_mode: "ask",
    daily_minutes_limit: 60,
    // No cap until the owner sets one.
    daily_usd_limit_cents: 0,
    default_device_id: null,
    automations_summary: [],
    ...overrides,
  };
}

export function newSignedBotDraft(): SaveSignedBotDraft {
  const card = emptyBotCardSpec();
  return {
    id: makeBotId("bot"),
    thread_id: makeBotId("sess"),
    name: "",
    avatar: "",
    provider: card.provider,
    model: card.model,
    instructions: "",
    default_device_id: null,
    usual_space_id: null,
    permission_mode: card.permission_mode,
    daily_minutes_limit: card.daily_minutes_limit,
    daily_usd_limit_cents: card.daily_usd_limit_cents,
    card,
  };
}

export type SuggestedReply = NonNullable<BotJobReport["suggested_replies"]>[number];

/** A Bot as it is now, to change and sign again. `change` goes on its card. */
export function draftOfBot(bot: SignedBotRecord, change: Partial<BotCardSpec> = {}): SaveSignedBotDraft {
  const card = { ...bot.card, ...change };
  return {
    id: bot.id,
    thread_id: bot.thread_id,
    name: bot.name,
    avatar: bot.avatar,
    provider: card.provider || bot.provider,
    model: card.model,
    instructions: bot.instructions,
    default_device_id: card.default_device_id,
    usual_space_id: card.usual_space_id,
    permission_mode: card.permission_mode,
    daily_minutes_limit: card.daily_minutes_limit,
    daily_usd_limit_cents: card.daily_usd_limit_cents,
    card,
    expected_revision: bot.revision,
    current_card_version: bot.card_version,
  };
}

type BotStore = {
  bots: SignedBotRecord[];
  jobsByBot: Record<string, BotJobRecord[]>;
  questions: BotApprovalQuestion[];
  automations: BotAutomationRecord[];
  exchanges: BotExchangeRecord[];
  /** Suggested replies that were posted from this phone, by the message's own mark. */
  postedReplies: Record<string, true>;
  groups: BotGroupRecord[];
  groupMessages: Record<string, BotGroupMessageRecord[]>;
  cardVersionsByBot: Record<string, BotCardVersionRecord[]>;
  watchFrames: Record<string, BotWatchFrame | null>;
  providers: Record<string, HostProviderStatus[]>;
  loaded: boolean;
  problem?: string;
  load: () => Promise<void>;
  loadBotDetails: (botId: string) => Promise<void>;
  loadQuestions: () => Promise<void>;
  loadCardVersions: (botId: string) => Promise<BotCardVersionRecord[]>;
  /** Signs the Bot card with Face ID / passcode and saves it to the server. */
  saveSignedCard: (draft: SaveSignedBotDraft) => Promise<SignedBotRecord>;
  /** Restores a previous card version by issuing a new signed version. */
  restoreCardVersion: (bot: SignedBotRecord, version: BotCardVersionRecord) => Promise<SignedBotRecord>;
  /** Changes a Bot's card and signs the new one. */
  changeCard: (bot: SignedBotRecord, change?: Partial<BotCardSpec>) => Promise<SignedBotRecord>;
  archiveBot: (bot: SignedBotRecord) => Promise<void>;
  /** Answers a live cross-device Bot approval question with a signed user-presence record. */
  answerQuestion: (questionId: string, decision: ApprovalDecisionChoice) => Promise<void>;
  /** Honestly stops an active Bot job on the server and its running computer. */
  stopJob: (job: BotJobRecord, reason?: string) => Promise<void>;
  /** Gives up on a job its computer was interrupted in, so the Bot is free for other work. */
  stopWaiting: (job: BotJobRecord) => Promise<void>;
  /** Captures a refreshing browser screenshot frame from a website Bot's computer. */
  refreshWatchFrame: (botId: string, deviceId: string) => Promise<BotWatchFrame | null>;
  probe: (computerId: string, refresh?: boolean) => Promise<void>;
  saveAutomation: (input: SaveBotAutomationInput) => Promise<BotAutomationRecord>;
  setAutomationEnabled: (automationId: string, enabled: boolean) => Promise<void>;
  approveAutomationScript: (automation: BotAutomationRecord) => Promise<void>;
  trashAutomation: (automationId: string) => Promise<void>;
  runAutomationNow: (automation: BotAutomationRecord) => Promise<void>;
  cancelExchange: (exchangeId: string) => Promise<void>;
  /** Posts a reply a report suggested, as the owner, who read it and pressed Post. */
  postReply: (reply: SuggestedReply, text: string) => Promise<void>;
  restoreAutomation: (automationId: string) => Promise<void>;
  /** One of my Bots asks another a question, or gives it a job. */
  startExchange: (input: { kind: BotExchangeKind; fromBotId: string; toBotId: string; text: string }) => Promise<void>;
  loadGroups: () => Promise<void>;
  /** Makes a group, or changes the one given. */
  saveGroup: (input: { name: string; botIds: string[] }, group?: BotGroupRecord) => Promise<BotGroupRecord>;
  archiveGroup: (group: BotGroupRecord) => Promise<void>;
  loadGroupMessages: (groupId: string) => Promise<void>;
  sendGroupMessage: (groupId: string, body: string, targetBotId?: string) => Promise<void>;
};

function syncBotThreads(bots: readonly SignedBotRecord[]) {
  const { conversations } = useStore.getState();
  const known = new Map(conversations.map((item) => [item.id, item]));
  const missing = bots.filter((bot) => !known.has(bot.thread_id));
  const byThread = new Map(bots.map((bot) => [bot.thread_id, bot]));
  useStore.setState({
    conversations: [
      ...conversations.map((item) => {
        const bot = byThread.get(item.id);
        return bot
          ? {
              ...item,
              title: bot.name,
              device_id: bot.default_device_id ?? item.device_id,
            }
          : item;
      }),
      ...missing.map((bot) => ({
        ...blankConversation(
          bot.thread_id,
          botWorkspaceId(bot.id),
          bot.default_device_id ?? "",
          (bot.provider || "claude") as EngineId,
          bot.name,
        ),
        loaded: true,
      })),
    ],
  });
}

/** Asks for something beside the Bots themselves. When it can't be had, what was there stays and the reason is kept. */
async function orKept<T>(asked: Promise<T>, kept: T, failed: { reason?: unknown }): Promise<T> {
  try {
    return await asked;
  } catch (reason) {
    failed.reason ??= reason;
    return kept;
  }
}

export const useBots = create<BotStore>()(
  persist(
    (set, get) => ({
      bots: [],
      jobsByBot: {},
      questions: [],
      automations: [],
      exchanges: [],
      groups: [],
      groupMessages: {},
      postedReplies: {},
      cardVersionsByBot: {},
      watchFrames: {},
      providers: {},
      loaded: false,
      problem: undefined,

      load: async () => {
        try {
          const failed: { reason?: unknown } = {};
          const before = get();
          const [rows, questions, automations, exchanges] = await Promise.all([
            listServerBots(ownerServer),
            orKept(botJobsApi.listQuestions({ state: "pending" }), before.questions, failed),
            orKept(botAutomationsApi.list(), before.automations, failed),
            orKept(botExchangesApi.listExchanges({ limit: 30 }), before.exchanges, failed),
          ]);
          const activeBots = rows.filter((row) => !row.archived_at);
          syncBotThreads(activeBots);
          set({
            bots: activeBots,
            questions,
            automations: automations.filter((item) => !item.deleted_at),
            exchanges,
            loaded: true,
            problem: failed.reason ? reasonOf(failed.reason) : undefined,
          });
        } catch (reason) {
          set({ problem: reasonOf(reason) });
        }
      },

      loadBotDetails: async (botId) => {
        const failed: { reason?: unknown } = {};
        const before = get();
        const ofBot = (item: BotExchangeRecord) => item.from_bot_id === botId || item.to_bot_id === botId;
        const [jobs, questions, automations, exchanges] = await Promise.all([
          orKept(botJobsApi.listJobs(botId, { limit: 20 }), before.jobsByBot[botId] ?? [], failed),
          orKept(botJobsApi.listQuestions({ state: "pending" }), before.questions, failed),
          orKept(botAutomationsApi.list({ botId }), before.automations.filter((item) => item.bot_id === botId), failed),
          orKept(botExchangesApi.listExchanges({ botId, limit: 30 }), before.exchanges.filter(ofBot), failed),
        ]);
        set((state) => ({
          jobsByBot: { ...state.jobsByBot, [botId]: jobs },
          questions,
          automations: [...state.automations.filter((item) => item.bot_id !== botId), ...automations.filter((item) => !item.deleted_at)],
          exchanges: [...state.exchanges.filter((item) => !ofBot(item)), ...exchanges],
          problem: failed.reason ? reasonOf(failed.reason) : undefined,
        }));
      },

      loadQuestions: async () => {
        try {
          const questions = await botJobsApi.listQuestions({ state: "pending" });
          set({ questions });
        } catch (reason) {
          set({ problem: reasonOf(reason) });
        }
      },

      loadCardVersions: async (botId) => {
        const versions = await listCardVersions(ownerServer, botId);
        set((state) => ({
          cardVersionsByBot: { ...state.cardVersionsByBot, [botId]: versions },
        }));
        return versions;
      },

      saveSignedCard: async (draft) => {
        const nextVersion = Math.max(1, (draft.current_card_version ?? 0) + 1);
        const cardPayload = botCardSignPayload(draft.id, nextVersion, draft.card);
        const signed = await signWithPresence(
          DOMAIN_BOT_CARD,
          cardPayload,
          nextVersion,
          `Confirm and sign ${draft.name.trim() || "Bot"} card (v${nextVersion})`,
        );
        const saved = await saveSignedBot(ownerServer, {
          id: draft.id,
          thread_id: draft.thread_id,
          name: draft.name.trim(),
          avatar: draft.avatar,
          provider: draft.provider,
          model: draft.model.trim(),
          instructions: draft.instructions.trim(),
          default_device_id: draft.default_device_id,
          usual_space_id: draft.usual_space_id,
          permission_mode: draft.permission_mode,
          daily_minutes_limit: draft.daily_minutes_limit,
          daily_usd_limit_cents: draft.daily_usd_limit_cents,
          card: draft.card,
          card_version: nextVersion,
          card_signature: signed.signature,
          signed_by_device_id: signed.signerDeviceId,
          expected_revision: draft.expected_revision,
          archived: false,
        });
        set((state) => {
          const nextBots = [saved, ...state.bots.filter((item) => item.id !== saved.id)];
          syncBotThreads(nextBots);
          return { bots: nextBots, problem: undefined };
        });
        return saved;
      },

      restoreCardVersion: async (bot, target) => {
        const nextVersion = bot.card_version + 1;
        const cardPayload = botCardSignPayload(bot.id, nextVersion, target.card);
        const signed = await signWithPresence(
          DOMAIN_BOT_CARD,
          cardPayload,
          nextVersion,
          `Restore ${bot.name} to card version ${target.card_version}`,
        );
        const saved = await restoreCardVersion(ownerServer, bot.id, target.card_version, {
          card_json: target.card,
          card_signature: signed.signature,
          signed_by_device_id: signed.signerDeviceId,
        });
        set((state) => {
          const nextBots = [saved, ...state.bots.filter((item) => item.id !== saved.id)];
          syncBotThreads(nextBots);
          return { bots: nextBots, problem: undefined };
        });
        return saved;
      },

      changeCard: (bot, change) => get().saveSignedCard(draftOfBot(bot, change)),

      archiveBot: async (bot) => {
        // Nothing may keep running for a Bot that is gone, so its automations go first.
        for (const item of await botAutomationsApi.list({ botId: bot.id })) {
          if (!item.deleted_at) await botAutomationsApi.trash(item.id);
        }
        await deleteServerBot(ownerServer, {
          botId: bot.id,
          account: "me",
          name: bot.name,
          avatar: bot.avatar || null,
          deviceId: bot.default_device_id,
          deviceName: bot.default_device_id ?? "",
          locationOverride: null,
          provider: bot.provider,
          model: bot.model,
          instructions: bot.instructions,
          sessionId: bot.thread_id,
          archived: true,
          createdAt: Date.parse(bot.created_at) || Date.now(),
          updatedAt: Date.now(),
        });
        set((state) => ({
          bots: state.bots.filter((item) => item.id !== bot.id),
          automations: state.automations.filter((item) => item.bot_id !== bot.id),
        }));
        useStore.setState((state) => ({
          conversations: state.conversations.filter((item) => item.id !== bot.thread_id),
        }));
      },

      answerQuestion: async (questionId, decision) => {
        const question = get().questions.find((item) => item.id === questionId);
        const bot = get().bots.find((item) => item.id === question?.bot_id);
        // "Always" is a power of the Bot, so it goes on its signed card. The answer alone would only cover this run.
        if (decision === "allowed_always") {
          if (!question || !bot) throw new Error("This Bot isn’t loaded yet, so Misty can’t change what it may always do. Try again, or allow it once.");
          if (!bot.card.approved_actions.includes(question.action)) await get().changeCard(bot, { approved_actions: [...bot.card.approved_actions, question.action] });
        }
        const payload = botApprovalSignPayload(questionId, decision);
        const signed = await signWithPresence(
          DOMAIN_BOT_APPROVAL,
          payload,
          1,
          decision === "refused"
            ? "Confirm refusing this Bot request"
            : "Confirm allowing this Bot action",
        );
        await botJobsApi.answerQuestion(questionId, {
          decision,
          device_id: signed.signerDeviceId,
          answer_signature: signed.signature,
          signed_payload: JSON.parse(payload) as Record<string, unknown>,
        });
        set((state) => ({
          questions: state.questions.filter((q) => q.id !== questionId),
        }));
      },

      stopJob: async (job, reason = "Stopped from phone") => {
        const stopped = await botJobsApi.stopJob(job.bot_id, job.id, reason);
        const computer = useStore.getState().computers.find((item) => item.id === job.device_id);
        if (computer?.online && job.session_id) {
          await hostStopTurn(job.device_id, { session: job.session_id }).catch(() => undefined);
        }
        set((state) => ({
          jobsByBot: {
            ...state.jobsByBot,
            [job.bot_id]: (state.jobsByBot[job.bot_id] ?? []).map((item) =>
              item.id === stopped.id ? stopped : item,
            ),
          },
        }));
      },

      stopWaiting: async (job) => {
        if (job.queue_entry_id) await botJobsApi.stopWaitingQueueEntry(job.queue_entry_id);
        else await botJobsApi.stopJob(job.bot_id, job.id, "owner_stopped_waiting");
        await get().loadBotDetails(job.bot_id);
      },

      refreshWatchFrame: async (botId, deviceId) => {
        const frame = await hostTransport().request<BotWatchFrame | null>(deviceId, "bot.watch.frame", { bot_id: botId });
        set((state) => ({ watchFrames: { ...state.watchFrames, [botId]: frame ?? null } }));
        return frame ?? null;
      },

      probe: async (computerId, refresh) => {
        if (!computerId) return;
        const { providers } = await hostProvidersProbe(computerId, refresh);
        set((state) => ({ providers: { ...state.providers, [computerId]: providers } }));
      },

      saveAutomation: async (input) => {
        const saved = await botAutomationsApi.save(input);
        set((state) => ({
          automations: [saved, ...state.automations.filter((item) => item.id !== saved.id)],
        }));
        return saved;
      },

      setAutomationEnabled: async (automationId, enabled) => {
        const saved = await botAutomationsApi.setEnabled(automationId, enabled);
        set((state) => ({
          automations: state.automations.map((item) => (item.id === saved.id ? saved : item)),
        }));
      },

      approveAutomationScript: async (automation) => {
        const scriptSource = automation.pending_script_text || automation.script_text;
        const sha =
          automation.pending_script_sha256 ||
          automation.script_sha256 ||
          (scriptSource
            ? await computeAutomationScriptSha256(scriptSource, automation.script_tools ?? [])
            : "");
        if (!sha) throw new Error("This automation has no script waiting for approval.");
        const payload = automationScriptSignPayload(sha);
        const signed = await signWithPresence(
          DOMAIN_AUTOMATION_SCRIPT,
          payload,
          1,
          `Approve automation script for ${automation.name}`,
        );
        const saved = await botAutomationsApi.approveScript(automation.id, {
          device_id: signed.signerDeviceId,
          script_approval_sig: signed.signature,
        });
        set((state) => ({
          automations: state.automations.map((item) => (item.id === saved.id ? saved : item)),
        }));
      },

      trashAutomation: async (automationId) => {
        await botAutomationsApi.trash(automationId);
        set((state) => ({
          automations: state.automations.filter((item) => item.id !== automationId),
        }));
      },

      runAutomationNow: async (automation) => {
        await botAutomationsApi.runNow(automation.id);
        await get().loadBotDetails(automation.bot_id);
      },

      cancelExchange: async (exchangeId) => {
        const updated = await botExchangesApi.cancelExchange(exchangeId);
        set((state) => ({
          exchanges: state.exchanges.map((item) => (item.id === updated.id ? updated : item)),
        }));
      },

      postReply: async (reply, text) => {
        await requirePresenceStepUp("Post this reply to the Space");
        const space = `/spaces/${encodeURIComponent(reply.space_id)}`;
        await server(`${space}${reply.channel_id ? `/conversations/${encodeURIComponent(reply.channel_id)}` : ""}/messages`, {
          method: "POST",
          body: JSON.stringify({
            content: [{ type: "text", text }],
            ...(reply.reply_to_message_id ? { thread_root_id: reply.reply_to_message_id } : {}),
            // The server takes one message with this mark, so posting again after a lost answer can't double it.
            client_nonce: `bot-reply-${reply.id}`,
          }),
        });
        set((state) => ({ postedReplies: { ...state.postedReplies, [reply.id]: true } }));
      },

      restoreAutomation: async (automationId) => {
        const saved = await botAutomationsApi.restore(automationId);
        set((state) => ({ automations: [saved, ...state.automations.filter((item) => item.id !== saved.id)] }));
      },

      startExchange: async ({ kind, fromBotId, toBotId, text }) => {
        const between = { from_bot_id: fromBotId, to_bot_id: toBotId };
        const created =
          kind === "ask" ? await botExchangesApi.askBot({ ...between, question: text }) : await botExchangesApi.delegateToBot({ ...between, prompt: text });
        set((state) => ({ exchanges: [created, ...state.exchanges.filter((item) => item.id !== created.id)] }));
      },

      loadGroups: async () => {
        const groups = await botExchangesApi.listGroups();
        set({ groups: groups.filter((group) => !group.archived_at) });
      },

      saveGroup: async ({ name, botIds }, group) => {
        const saved = group
          ? await botExchangesApi.updateGroup(group.id, { name, bot_ids: botIds, expected_revision: group.revision })
          : await botExchangesApi.createGroup({ name, bot_ids: botIds });
        set((state) => ({ groups: [saved, ...state.groups.filter((item) => item.id !== saved.id)] }));
        return saved;
      },

      archiveGroup: async (group) => {
        await botExchangesApi.archiveGroup(group.id, group.revision);
        set((state) => ({ groups: state.groups.filter((item) => item.id !== group.id) }));
      },

      loadGroupMessages: async (groupId) => {
        const messages = await botExchangesApi.listGroupMessages(groupId, { limit: 50 });
        set((state) => ({ groupMessages: { ...state.groupMessages, [groupId]: messages } }));
      },

      sendGroupMessage: async (groupId, body, targetBotId) => {
        const sent = await botExchangesApi.sendGroupMessage(groupId, { body, ...(targetBotId ? { target_bot_id: targetBotId } : {}) });
        set((state) => ({
          groupMessages: { ...state.groupMessages, [groupId]: [...(state.groupMessages[groupId] ?? []).filter((item) => item.id !== sent.id), sent] },
        }));
      },
    }),
    {
      name: "bots-v2",
      storage: keptOnPhone(),
      version: 1,
      // Kept records from before miss the fields the server leaves out, so they are asked again.
      migrate: () => ({}) as BotStore,
      partialize: ({ bots, jobsByBot, questions, automations, exchanges, groups, postedReplies }) => ({ bots, jobsByBot, questions, automations, exchanges, groups, postedReplies }),
    },
  ),
);

const noJobs: BotJobRecord[] = [];

/** A Bot, its optional default computer, pending questions, and active jobs. */
export function useBot(id: string) {
  const bot = useBots((state) => state.bots.find((item) => item.id === id));
  const computer = useStore((state) =>
    bot?.default_device_id ? state.computers.find((item) => item.id === bot.default_device_id) : undefined,
  );
  const agent = useBots((state) =>
    bot?.default_device_id
      ? state.providers[bot.default_device_id]?.find((item) => item.id === bot.provider)
      : undefined,
  );
  // Lists are picked here and not in the selectors: a new list each time would draw the page forever.
  const asked = useBots((state) => state.questions);
  const questions = asked.filter((question) => question.bot_id === id && question.state === "pending");
  const jobs = useBots((state) => state.jobsByBot[id]) ?? noJobs;
  return {
    bot,
    computer,
    agent,
    questions,
    jobs,
    name: computer?.name ?? (bot?.default_device_id ? bot.default_device_id : "Choose per run"),
  };
}

/** Loads server-backed jobs, automations, exchanges, and provider status when a Bot opens. */
export function useBotSync(id: string) {
  const { bot, computer } = useBot(id);
  const online = Boolean(computer?.online);
  const deviceId = bot?.default_device_id ?? "";
  useOnScreen("bot", id);
  useEffect(() => {
    void useBots.getState().loadBotDetails(id);
    if (online && deviceId) {
      void useBots.getState().probe(deviceId).catch(() => undefined);
    }
  }, [deviceId, id, online]);
}
