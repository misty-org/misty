import { createBotAutomationsApi, type SaveBotAutomationInput } from "@misty/work/bots/bot_automations_api";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import { cardAfterAlways, type BotAnswer } from "@misty/work/bots/bot_answers";
import type { BotCardSpec, BotCardVersionRecord, SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { isRaisingBotPowers } from "@misty/work/bots/bot_card_words";
import {
  listBotConversations,
  makeConversationId,
  readBotConversation,
  type BotConversation,
} from "@misty/work/bots/bot_conversations";
import { sayInBotGroup, sendBotToBot } from "@misty/work/bots/bot_errands";
import { createBotExchangesApi } from "@misty/work/bots/bot_exchanges_api";
import type { BotExchangeKind, BotExchangeRecord, BotGroupMessageRecord, BotGroupRecord } from "@misty/work/bots/bot_exchange_types";
import { botWorkspaceId } from "@misty/work/bots/bot_identity";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import type { BotApprovalQuestion, BotJobRecord, BotJobReport } from "@misty/work/bots/bot_job_types";
import { makeBotId } from "@misty/work/bots/bot_records";
import {
  confirmed,
  deleteServerBot,
  getServerBot,
  listCardVersions,
  listServerBots,
  restoreCardVersion,
  saveSignedBot,
} from "@misty/work/bots/bots_api";
import { listWaiting, seenWaiting, type WaitingItem } from "@misty/work/bots/waiting";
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
import { hostProvidersProbe, hostTransport } from "@misty/work/host/host_requests";
import type { HostProviderStatus } from "@misty/work/host/host_types";
import { listActiveRuns, stopRunFamily, type OwnerRun } from "@misty/work/runs/owner_runs";
import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { keptOnPhone } from "./kept";
import { requirePresenceStepUp, signQuietly, signWithPresence } from "./presence_lock";
import { useOnScreen } from "./on_screen";
import { ownerServer } from "./owner_server";
import { refusalInWords } from "./send_message";
import { server, ServerError, signHostProof } from "./server";
import { blankConversation, isBotThread, useStore, type Message } from "./store";
import { liveTurn } from "./turn_events";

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

export type SuggestedReply = NonNullable<BotJobReport["suggested_replies"]>[number];

/** What its owner changes about a Bot. `card` is only what differs. */
export type BotChange = { name?: string; avatar?: string; card?: Partial<BotCardSpec> };

/** What the server keeps beside the card, taken from it. */
const besideCard = (card: BotCardSpec) => ({
  provider: card.provider,
  model: card.model,
  instructions: card.job,
  default_device_id: card.default_device_id,
  usual_space_id: card.usual_space_id,
  permission_mode: card.permission_mode,
  daily_minutes_limit: card.daily_minutes_limit,
  daily_usd_limit_cents: card.daily_usd_limit_cents,
});

/** Signs a card. One that lets the Bot do more needs its owner's face, finger or code. */
async function signCard(botId: string, version: number, card: BotCardSpec, asks: boolean, reason: string) {
  const payload = botCardSignPayload(botId, version, card);
  const signed = await (asks ? signWithPresence(DOMAIN_BOT_CARD, payload, version, reason) : signQuietly(DOMAIN_BOT_CARD, payload, version));
  return { card_signature: signed.signature, signed_by_device_id: signed.signerDeviceId };
}

let saving: Promise<unknown> = Promise.resolve();
/** One change of a card at a time, each made on the one before it. */
function inTurn<T>(work: () => Promise<T>): Promise<T> {
  const mine = saving.then(work, work);
  saving = mine.catch(() => undefined);
  return mine;
}

type BotStore = {
  bots: SignedBotRecord[];
  /** The chat with each Bot, and what it does for its groups. */
  conversations: BotConversation[];
  /** Everything of any Bot or agent that the person should look at. */
  waiting: WaitingItem[];
  /** The agents and Bots that are at work now, on every computer. */
  runs: OwnerRun[];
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
  loadConversations: () => Promise<void>;
  loadWaiting: () => Promise<void>;
  loadRuns: () => Promise<void>;
  loadCardVersions: (botId: string) => Promise<BotCardVersionRecord[]>;
  /** Makes a Bot. One that only talks needs no confirmation. */
  createBot: (input: { name: string; avatar?: string; card: BotCardSpec }) => Promise<SignedBotRecord>;
  /** Saves a change to a Bot. Only one that lets it do more asks for the person's face, finger or code. */
  changeBot: (bot: SignedBotRecord, change: BotChange, reason?: string) => Promise<SignedBotRecord>;
  /** Restores a previous card version by issuing a new signed version. */
  restoreCardVersion: (bot: SignedBotRecord, version: BotCardVersionRecord) => Promise<SignedBotRecord>;
  /** Deletes a Bot with its schedules. What it answers with brings both back. */
  archiveBot: (bot: SignedBotRecord) => Promise<() => Promise<void>>;
  /** Takes the mark of something new off a conversation. */
  readConversation: (id: string) => Promise<void>;
  /** Says something to a Bot. */
  tell: (conversationId: string, message: Pick<Message, "text" | "attachments" | "interrupt">) => Promise<void>;
  /** Takes something finished or failed off the list. */
  markSeen: (item: WaitingItem) => void;
  /** Answers what a Bot or an agent asks, signed with the person's face, finger or code. */
  answerQuestion: (questionId: string, decision: BotAnswer) => Promise<void>;
  /** Stops a job and every agent it started, on every computer. */
  stopJob: (job: Pick<BotJobRecord, "id" | "bot_id">) => Promise<void>;
  /** Stops what works in a conversation, with everything it started. */
  stopConversation: (conversationId: string) => Promise<void>;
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

/** A Bot's chat, and what it does for a group, is something this phone can open, also before anything was said in it. */
function syncBotThreads(bots: readonly SignedBotRecord[], conversations: readonly BotConversation[]) {
  const rows = new Map(
    bots.flatMap((bot) => {
      const forGroups = conversations.filter((item) => item.bot_id === bot.id && item.group_id && !item.archived_at);
      return [{ id: bot.thread_id, title: "" }, ...forGroups].map(({ id, title }) => [id, { id, title, bot }] as const);
    }),
  );
  const { conversations: known } = useStore.getState();
  const there = new Set(known.map((item) => item.id));
  useStore.setState({
    conversations: [
      ...known.flatMap((item) => {
        const row = rows.get(item.id);
        if (row) return [{ ...item, title: row.title || item.title, device_id: row.bot.default_device_id ?? item.device_id }];
        const empty = isBotThread(item) && !item.revision && !item.turns.length;
        return empty ? [] : [item];
      }),
      ...[...rows.values()].flatMap(({ id, title, bot }) => (there.has(id) ? [] : [blankOf(bot, id, title)])),
    ],
  });
}

const blankOf = (bot: SignedBotRecord, id: string, title = "") =>
  blankConversation(id, botWorkspaceId(bot.id), bot.default_device_id ?? "", (bot.provider || "claude") as EngineId, title);

/** Asks for something beside the Bots themselves. When it can't be had, what was there stays and the reason is kept. */
async function orKept<T>(asked: Promise<T>, kept: T, failed: { reason?: unknown }): Promise<T> {
  try {
    return await asked;
  } catch (reason) {
    // An older server doesn't have all of it, which is no failure.
    if (!(reason instanceof ServerError && reason.status === 404)) failed.reason ??= reason;
    return kept;
  }
}

/** Sends something to a Bot's computer, and says a refusal so the person knows what to do about it. */
async function inWords<Result>(bot: SignedBotRecord | undefined, send: () => Promise<Result>): Promise<Result> {
  try {
    return await send();
  } catch (reason) {
    throw refusalInWords(reason, bot?.default_device_id ?? null);
  }
}

export const useBots = create<BotStore>()(
  persist(
    (set, get) => {
      const putBot = (saved: SignedBotRecord) =>
        set((state) => {
          const bots = state.bots.some((item) => item.id === saved.id) ? state.bots.map((item) => (item.id === saved.id ? saved : item)) : [saved, ...state.bots];
          syncBotThreads(bots, state.conversations);
          return { bots, problem: undefined };
        });
      const botOf = (id: string) => {
        const bot = get().bots.find((item) => item.id === id);
        if (!bot) throw new Error("This Bot was deleted.");
        return bot;
      };
      return {
        bots: [],
        conversations: [],
        waiting: [],
        runs: [],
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
            const [rows, conversations, waiting, runs, questions, automations, exchanges] = await Promise.all([
              listServerBots(ownerServer),
              orKept(listBotConversations(ownerServer), before.conversations, failed),
              orKept(listWaiting(ownerServer), before.waiting, failed),
              orKept(listActiveRuns(ownerServer), before.runs, failed),
              orKept(botJobsApi.listQuestions({ state: "pending" }), before.questions, failed),
              orKept(botAutomationsApi.list(), before.automations, failed),
              orKept(botExchangesApi.listExchanges({ limit: 30 }), before.exchanges, failed),
            ]);
            const activeBots = rows.filter((row) => !row.archived_at);
            syncBotThreads(activeBots, conversations);
            set({
              bots: activeBots,
              conversations,
              waiting,
              runs,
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
            orKept(botJobsApi.listJobs(botId, { limit: 50 }), before.jobsByBot[botId] ?? [], failed),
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

        loadConversations: async () => {
          const conversations = await listBotConversations(ownerServer);
          syncBotThreads(get().bots, conversations);
          set({ conversations });
        },

        loadWaiting: async () => {
          set({ waiting: await listWaiting(ownerServer) });
        },

        loadRuns: async () => {
          set({ runs: await listActiveRuns(ownerServer) });
        },

        loadCardVersions: async (botId) => {
          const versions = await listCardVersions(ownerServer, botId);
          set((state) => ({
            cardVersionsByBot: { ...state.cardVersionsByBot, [botId]: versions },
          }));
          return versions;
        },

        createBot: ({ name, avatar = "", card }) =>
          inTurn(async () => {
            const id = makeBotId("bot");
            const said = name.trim();
            const signed = await signCard(id, 1, card, isRaisingBotPowers(null, card), `Make ${said}`);
            const saved = await saveSignedBot(ownerServer, {
              id,
              thread_id: makeConversationId(),
              name: said,
              avatar,
              ...besideCard(card),
              card,
              card_version: 1,
              ...signed,
              expected_revision: 0,
            });
            putBot(saved);
            return saved;
          }),

        changeBot: (bot, change, reason) =>
          inTurn(async () => {
            const save = async () => {
              const now = get().bots.find((item) => item.id === bot.id) ?? bot;
              const card = { ...now.card, ...change.card };
              const version = Math.max(1, now.card_version + 1);
              const asks = now.requires_reconfirm || isRaisingBotPowers(now.card, card);
              const signed = await signCard(now.id, version, card, asks, reason ?? `Change ${now.name}`);
              return saveSignedBot(ownerServer, {
                id: now.id,
                thread_id: now.thread_id,
                name: change.name?.trim() || now.name,
                avatar: change.avatar ?? now.avatar,
                ...besideCard(card),
                card,
                card_version: version,
                ...signed,
                ...confirmed(now),
                expected_revision: now.revision,
              });
            };
            const saved = await save().catch(async (failure: unknown) => {
              // It was changed on another device meanwhile, so this goes on top of that.
              if (!(failure instanceof ServerError && failure.status === 409)) throw failure;
              await get().load();
              return save();
            });
            putBot(saved);
            return saved;
          }),

        restoreCardVersion: (bot, target) =>
          inTurn(async () => {
            const version = bot.card_version + 1;
            const asks = bot.requires_reconfirm || isRaisingBotPowers(bot.card, target.card);
            const signed = await signCard(bot.id, version, target.card, asks, `Restore ${bot.name} to card version ${target.card_version}`);
            const saved = await restoreCardVersion(ownerServer, bot.id, target.card_version, { card_json: target.card, ...signed });
            putBot(saved);
            return saved;
          }),

        archiveBot: async (bot) => {
          // Nothing may keep running for a Bot that is gone, so its automations go first.
          const schedules = (await botAutomationsApi.list({ botId: bot.id })).filter((item) => !item.deleted_at);
          for (const item of schedules) await botAutomationsApi.trash(item.id);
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
            conversations: state.conversations.filter((item) => item.bot_id !== bot.id),
            waiting: state.waiting.filter((item) => item.bot_id !== bot.id),
            automations: state.automations.filter((item) => item.bot_id !== bot.id),
          }));
          useStore.setState((state) => ({
            conversations: state.conversations.filter((item) => item.workspace_id !== botWorkspaceId(bot.id)),
          }));
          return () =>
            inTurn(async () => {
              const { revision, card_version } = await getServerBot(ownerServer, bot.id);
              const signed = await signCard(bot.id, card_version + 1, bot.card, bot.requires_reconfirm, `Bring back ${bot.name}`);
              const saved = await saveSignedBot(ownerServer, {
                id: bot.id,
                thread_id: bot.thread_id,
                name: bot.name,
                avatar: bot.avatar,
                ...besideCard(bot.card),
                card: bot.card,
                card_version: card_version + 1,
                ...signed,
                ...confirmed(bot),
                archived: false,
                expected_revision: revision,
              });
              putBot(saved);
              for (const item of schedules) await botAutomationsApi.restore(item.id);
              await get().load();
            });
        },

        readConversation: async (id) => {
          const done = (item: WaitingItem) => item.conversation_id === id && (item.kind === "finished" || item.kind === "failed");
          const { conversations, waiting } = get();
          if (!conversations.find((item) => item.id === id)?.unread && !waiting.some(done)) return;
          set({
            conversations: conversations.map((item) => (item.id === id ? { ...item, unread: false } : item)),
            waiting: waiting.filter((item) => !done(item)),
          });
          await readBotConversation(ownerServer, id);
        },

        tell: async (conversationId, message) => {
          await useStore.getState().send(conversationId, message);
        },

        markSeen: (item) => {
          set((state) => ({ waiting: state.waiting.filter(({ id }) => id !== item.id) }));
          void seenWaiting(ownerServer, item.id).catch(() => get().loadWaiting().catch(() => undefined));
        },

        answerQuestion: async (questionId, decision) => {
          const { questions, waiting, bots } = get();
          const question = questions.find((item) => item.id === questionId) ?? waiting.find((item) => item.question?.id === questionId)?.question;
          // "Always" is a power of the Bot, so it goes on its signed card. The answer alone would only cover this job.
          if (decision === "allowed_always") {
            const bot = bots.find((item) => item.id === question?.bot_id);
            if (!question || !bot) throw new Error("This Bot isn’t loaded yet, so Misty can’t change what it may always do. Try again, or allow it once.");
            const card = cardAfterAlways(bot.card, question);
            if (JSON.stringify(card) !== JSON.stringify(bot.card)) await get().changeBot(bot, { card }, `Always allow this for ${bot.name}`);
          }
          const payload = botApprovalSignPayload(questionId, decision);
          const what = question?.summary || question?.action || "what was asked";
          const signed = await signWithPresence(DOMAIN_BOT_APPROVAL, payload, 1, decision === "refused" ? `Don’t allow: ${what}` : `Allow: ${what}`);
          await botJobsApi.answerQuestion(questionId, {
            decision,
            device_id: signed.signerDeviceId,
            answer_signature: signed.signature,
            signed_payload: JSON.parse(payload) as Record<string, unknown>,
          });
          set((state) => ({
            questions: state.questions.filter((item) => item.id !== questionId),
            waiting: state.waiting.filter((item) => item.question?.id !== questionId),
          }));
        },

        stopJob: async ({ id, bot_id }) => {
          await stopRunFamily(ownerServer, id);
          set((state) => ({ runs: state.runs.filter((run) => run.id !== id) }));
          await get().loadBotDetails(bot_id);
        },

        stopConversation: async (conversationId) => {
          const run =
            get().runs.find((item) => item.session_id === conversationId)?.id ??
            liveTurn(useStore.getState().conversations.find((item) => item.id === conversationId)?.turns ?? [])?.run.id;
          if (run) await stopRunFamily(ownerServer, run);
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
          const from = botOf(fromBotId);
          await inWords(from, () => sendBotToBot(ownerServer, signHostProof, { kind, from, to: botOf(toBotId), text }));
          await get().loadConversations();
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
          const group = get().groups.find((item) => item.id === groupId);
          if (!group) throw new Error("This group was archived.");
          const bot = targetBotId ? botOf(targetBotId) : undefined;
          const sent = await inWords(bot, () => sayInBotGroup(ownerServer, signHostProof, { group, bot, text: body }));
          set((state) => ({
            groupMessages: { ...state.groupMessages, [groupId]: [...(state.groupMessages[groupId] ?? []).filter((item) => item.id !== sent.id), sent] },
          }));
        },
      };
    },
    {
      name: "bots-v2",
      storage: keptOnPhone(),
      version: 2,
      // Kept records from before miss the fields the server leaves out, so they are asked again.
      migrate: () => ({}) as BotStore,
      partialize: ({ bots, conversations, waiting, jobsByBot, questions, automations, exchanges, groups, postedReplies }) =>
        ({ bots, conversations, waiting, jobsByBot, questions, automations, exchanges, groups, postedReplies }),
    },
  ),
);

const noJobs: BotJobRecord[] = [];

/** A Bot, the computer it lives on, what it asks, and its jobs. */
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
    name: computer?.name ?? "",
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
