import { useEffect, useMemo } from "react";
import { useShallow } from "zustand/react/shallow";
import { pickBotSprite, useNow, type OfficeAgent } from "@misty/ui";
import { botSummary } from "@misty/work/bots/bot_conversations";
import { engineName } from "@misty/work/engines/engine_names";
import { agoText } from "@misty/work/files/file_kinds";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import {
  computerDevicesOf,
  useCurrentDeviceId,
  useHostsStore,
} from "@/features/account/remote_devices";
import { useNotificationCenter } from "@/features/notifications";
import {
  classifySessionStatus,
  useBotsStore,
  useServerConversations,
  useSessionRegistry,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import { chatAgentStatus, useChatAgentsByParent } from "@/features/agents/transcript";
import { useTurnItemsStore } from "@/features/agents/transcript";
import { watchTurnItems } from "@/features/agents";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import {
  buildThreadPath,
  resolveBuildThreadHostState,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import {
  sessionNeedsApproval,
  useWorkspaceStructuredSessionStore,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import {
  botsRoom,
  planOffice,
  type OfficeComputer,
  type OfficeProject,
  type OfficeWorker,
} from "./office_people";
import { seatLounge, type Seats } from "./office_seats";
import {
  currentStep,
  idleText,
  openRequest,
  requestText,
  working,
  type AgentStep,
} from "./office_words";

/** This computer, until the account says what it is called. */
const here = "here";
const unnamed = "This computer";

const savedSeats = createDeviceSettingMap<Seats>({
  scope: "office.lounge.v1",
  normalize: (raw) =>
    Array.isArray(raw) ? raw.map((id) => (typeof id === "string" ? id : null)) : undefined,
});
const nobody: Seats = [];

/** What each running agent is doing, as text, so the page draws again only when the words change. */
function useSteps(runs: Readonly<Record<string, string>>) {
  useEffect(() => watchTurnItems(), []);
  const text = useTurnItemsStore(
    useShallow((state) => {
      const next: Record<string, string> = {};
      for (const [id, runId] of Object.entries(runs)) {
        const turn = state.byRun[runId];
        const request = openRequest(turn);
        next[id] = JSON.stringify([currentStep(turn), request ? requestText(request) : ""]);
      }
      return next;
    }),
  );
  return useMemo(() => {
    const steps = new Map<string, { step: AgentStep; asks: string }>();
    for (const [id, value] of Object.entries(text)) {
      const [step, asks] = JSON.parse(value) as [AgentStep, string];
      steps.set(id, { step, asks });
    }
    return steps;
  }, [text]);
}

/** Everyone who works for this person: their Build chats and their Bots, on all of their computers. */
export function useOffice(account: string, scope: string) {
  const now = useNow("minute");
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);
  const currentId = useCurrentDeviceId();
  const devices = useHostsStore((state) => state.devices);
  const loadDevices = useHostsStore((state) => state.load);
  const hydrateSessions = useSessionRegistry((state) => state.hydrate);
  useEffect(() => void loadDevices(), [loadDevices]);
  useEffect(() => void hydrateSessions(account || "local"), [account, hydrateSessions]);

  const runs = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, string> = {};
      for (const { id } of threads) {
        const runId = state.sessions[id]?.activeRunId;
        if (runId) next[id] = runId;
      }
      return next;
    }),
  );
  const asking = useWorkspaceStructuredSessionStore(
    useShallow((state) =>
      threads.flatMap(({ id }) => {
        const live = state.sessions[id];
        return live && sessionNeedsApproval(live) ? [id] : [];
      }),
    ),
  );
  const registry = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const { id } of threads) {
        const status = state.sessionsById[id]?.status;
        if (status && status !== "idle") next[id] = status;
      }
      return next;
    }),
  );
  const onServer = useServerConversations((state) =>
    state.account === account ? state.byId : null,
  );
  const steps = useSteps(runs);
  const news = useNotificationCenter((state) => state.value.items);
  const botsById = useBotsStore((state) => state.botsById);
  const botChats = useBotChats((state) => state.chats);
  const botWaiting = useBotChats((state) => state.waiting);
  const running = useMemo(() => Object.keys(runs), [runs]);
  const helpersByParent = useChatAgentsByParent(running);

  const computers = useMemo<OfficeComputer[]>(() => {
    const rows = computerDevicesOf(devices).filter((device) => !device.revoked_at);
    const own = rows.find((device) => device.id === currentId);
    const portable = (name: string) => /book|laptop|notebook|thinkpad|surface|xps/i.test(name);
    return [
      {
        id: own?.id ?? currentId ?? here,
        name: own?.name || unnamed,
        portable: portable(own?.name ?? ""),
        online: true,
      },
      ...rows
        .filter((device) => device !== own)
        .map((device) => ({
          id: device.id,
          name: device.name,
          portable: portable(device.name),
          online: Boolean(device.host_online ?? device.online) && device.remote_control !== false,
        })),
    ];
  }, [currentId, devices]);
  const thisId = computers[0]!.id;

  const workers = useMemo(() => {
    const nameOf = new Map(
      computers.map(({ id, name }) => [id, name === unnamed ? "this computer" : name]),
    );
    const repoName = new Map(repos.map((repo) => [repo.id, repo.name]));
    const askingNow = new Set(asking);
    const results = new Map<string, { failed: boolean; at: number }>();
    for (const item of news)
      if (!item.read && item.route && !results.has(item.route))
        if (item.severity === "done" || item.severity === "failure")
          results.set(item.route, { failed: item.severity === "failure", at: item.createdAt });

    const all: OfficeWorker[] = [];
    for (const thread of threads) {
      const row = onServer?.[thread.id];
      const live = steps.get(thread.id);
      const status: UnifiedSessionStatus =
        askingNow.has(thread.id) || live?.asks
          ? "needs_you"
          : live
            ? "working"
            : (registry[thread.id] ?? classifySessionStatus(row?.status));
      if (!thread.started && status === "idle") continue;
      const place = resolveBuildThreadHostState(thread, currentId, devices);
      const hostId = place.isRemote ? place.hostDeviceId! : thisId;
      // A computer that is no longer the person's has no building.
      if (!nameOf.has(hostId)) continue;
      const route = buildThreadPath(thread.id);
      const result = results.get(route);
      const roomName = repoName.get(thread.folderId) ?? thread.folderName ?? "Other";
      const engine = thread.engine ? engineName(thread.engine) : "Agent";
      const base = { id: thread.id, name: thread.title, engine: thread.engine };
      const at = Math.max(thread.updatedAt, result?.at ?? 0);
      const helpers = (helpersByParent[thread.id] ?? []).filter(
        (helper) =>
          chatAgentStatus(helper.state) === "working" &&
          !threads.some((item) => item.id === helper.id),
      ).length;
      const agent: OfficeAgent =
        status === "needs_you"
          ? {
              ...base,
              state: "needs_you",
              doing: "Waiting for you",
              asks: live?.asks || undefined,
              helpers,
            }
          : status === "working"
            ? { ...base, state: "working", ...(live?.step ?? working), helpers }
            : result
              ? {
                  ...base,
                  state: result.failed ? "failed" : "done",
                  doing: `${result.failed ? "Stopped" : "Finished"} ${agoText(result.at, now).toLowerCase()}`,
                }
              : { ...base, state: "idle", doing: idleText(at, now) };
      all.push({
        agent,
        hostId,
        roomId: thread.folderId,
        roomName,
        at,
        made: thread.createdAt,
        route,
        where: `${engine} in ${roomName}, on ${nameOf.get(hostId)}`,
        parentId: thread.parentThreadId,
      });
    }

    for (const bot of Object.values(botsById)) {
      if (bot.archived || bot.disabledAt) continue;
      const hostId = bot.deviceId || bot.defaultDeviceId || thisId;
      if (!nameOf.has(hostId)) continue;
      const { chat, state, unread } = botSummary(botChats, bot.botId);
      const waiting = botWaiting.find(
        (item) =>
          item.bot_id === bot.botId &&
          item.kind !== "finished" &&
          item.kind !== "failed" &&
          (!item.question ||
            (item.question.state === "pending" && Date.parse(item.question.expires_at) > now)),
      );
      const at = Date.parse(chat?.last_at ?? "") || 0;
      const base = {
        id: `bot:${bot.botId}`,
        name: bot.name,
        bot: true,
        engine: bot.provider,
        // Without a face of its own, a Bot has the one its id picks everywhere else in Misty.
        face: bot.avatar || pickBotSprite(bot.botId).id,
      };
      const agent: OfficeAgent =
        waiting || state === "waiting"
          ? {
              ...base,
              state: "needs_you",
              doing: "Waiting for you",
              asks: waiting
                ? waiting.kind === "sign_in"
                  ? "Needs a sign-in"
                  : waiting.detail || waiting.title || undefined
                : undefined,
            }
          : state === "working"
            ? { ...base, state: "working", ...working }
            : unread
              ? {
                  ...base,
                  state: state === "failed" ? "failed" : "done",
                  doing: `${state === "failed" ? "Stopped" : "Finished"} ${agoText(at, now).toLowerCase()}`,
                }
              : { ...base, state: "idle", doing: idleText(at, now) };
      all.push({
        agent,
        hostId,
        roomId: botsRoom,
        roomName: "Bots",
        at,
        made: bot.createdAt,
        route: botsPath({ bot: bot.botId, chat: waiting?.conversation_id || undefined }),
        where: `Bot on ${nameOf.get(hostId)}`,
      });
    }
    return all;
  }, [
    asking,
    botChats,
    botWaiting,
    botsById,
    computers,
    currentId,
    devices,
    helpersByParent,
    news,
    now,
    onServer,
    registry,
    repos,
    steps,
    thisId,
    threads,
  ]);

  const plan = useMemo(() => {
    const used = new Set(threads.map((thread) => thread.folderId));
    const listed = repos.filter((repo) => !repo.hidden);
    const known = new Set(listed.map((repo) => repo.id));
    const projects = listed.map((repo): OfficeProject => {
      const folder = parseRemoteFolder(repo.path);
      return {
        id: repo.id,
        name: repo.name,
        hostId: folder?.kind === "device" ? folder.name : thisId,
      };
    });
    // The project used last comes first where a desk is offered with nobody at work.
    const inUse = projects.filter((project) => used.has(project.id));
    return planOffice(workers, computers, inUse.length ? inUse : projects, (id) => known.has(id));
  }, [computers, repos, thisId, threads, workers]);

  const owner = JSON.stringify([account]);
  const before = savedSeats.useEntry(owner) ?? nobody;
  const seats = useMemo(() => seatLounge(before, plan.idle), [before, plan.idle]);
  const anyone = workers.length > 0;
  useEffect(() => {
    // Until the chats are read there is nobody, and that is no reason to clear the lounge.
    if (anyone && seats !== before) savedSeats.set(owner, [...seats]);
  }, [anyone, before, owner, seats]);
  const lounge = useMemo(
    () => seats.map((id) => (id ? (plan.workers.get(id)?.agent ?? null) : null)),
    [plan, seats],
  );

  return { ...plan, lounge, runs, anyone, hasProject: repos.length > 0 };
}
