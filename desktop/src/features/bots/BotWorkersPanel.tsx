import { useCallback, useEffect, useMemo, useState } from "react";
import { ExternalLink, RefreshCw, Square, Users } from "lucide-react";
import {
  Badge,
  BotIcon,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Button,
  EmptyState,
  IconButton,
  ListRow,
  PaneLoading,
  Text,
  notify,
} from "@misty-ui/desktop";
import { recordedFactsOf } from "@misty/agent-kit/bots/botChange";
import { createBotJobsApi } from "@misty/agent-kit/bots/botJobsApi";
import { factsWith, type BotFactData, type BotJobState } from "@misty/agent-kit/bots/botJobTypes";
import { apiRequest } from "@api/client/request";
import { engineDisplayName } from "@features/agents/engineCatalog";
import { useBotsStore, type StoredBotRecord } from "@features/agents/sessions";
import {
  backgroundWorkList,
  backgroundWorkStop,
  type BackgroundStopKind,
} from "@api/native/backgroundWork";
import { openRouteInNewWindow } from "@app/windows";
import { showAgentChat, showChatOf } from "./agentChat";
import { botsPath } from "./botChats";

type WorkerStatus = "running" | "completed" | "failed" | "stopped";

interface BotWorkerItem {
  id: string;
  key: string;
  label: string;
  description: string;
  status: WorkerStatus;
  stoppable: boolean;
  stopKind?: BackgroundStopKind;
  childSessionId?: string;
  agentChat?: {
    workspaceId: string;
    sessionId: string;
    title: string;
    engine: string;
  };
}

interface BotWithWorkers {
  bot: StoredBotRecord;
  workers: BotWorkerItem[];
}

function statusFromJobState(state: BotJobState): WorkerStatus {
  if (state === "running" || state === "queued" || state === "waiting") return "running";
  if (state === "completed") return "completed";
  if (state === "failed" || state === "stuck") return "failed";
  return "stopped";
}

function statusFromWakeState(state: string): WorkerStatus {
  const lower = state.toLowerCase();
  if (lower === "pending" || lower === "waiting" || lower === "running" || lower === "active") {
    return "running";
  }
  if (lower === "completed" || lower === "done" || lower === "fired") return "completed";
  if (lower === "failed" || lower === "error") return "failed";
  return "stopped";
}

export function BotWorkersOverviewDialog({
  open,
  focusBotId,
  onClose,
}: {
  open: boolean;
  focusBotId?: string;
  onClose(): void;
}) {
  const botsById = useBotsStore((state) => state.botsById);
  const jobsApi = useMemo(() => createBotJobsApi(apiRequest), []);
  const [rows, setRows] = useState<BotWithWorkers[]>([]);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    const targetBots = Object.values(botsById).filter(
      (b) => !b.archived && (!focusBotId || b.botId === focusBotId),
    );
    setLoading(true);
    try {
      const results = await Promise.all(
        targetBots.map(async (bot): Promise<BotWithWorkers> => {
          const [snapRes, jobsRes] = await Promise.allSettled([
            bot.sessionId ? backgroundWorkList(bot.sessionId) : Promise.resolve(null),
            jobsApi.listJobs(bot.botId, { limit: 50 }),
          ]);

          const workers: BotWorkerItem[] = [];
          const seenSessions = new Set<string>();
          const seenRunIds = new Set<string>();
          const jobAgentsBySession = new Map<string, BotFactData["agent"]>();

          if (jobsRes.status === "fulfilled") {
            for (const job of jobsRes.value) {
              for (const { data } of factsWith(recordedFactsOf(job), "agent")) {
                if (data.session_id) jobAgentsBySession.set(data.session_id, data);
              }
            }
          }

          if (snapRes.status === "fulfilled" && snapRes.value) {
            for (const sub of snapRes.value.subagents ?? []) {
              const matched = sub.childSessionId
                ? jobAgentsBySession.get(sub.childSessionId)
                : undefined;
              if (sub.childSessionId) seenSessions.add(sub.childSessionId);
              if (matched?.run_id) seenRunIds.add(matched.run_id);
              workers.push({
                id: sub.id,
                key: `sub:${sub.id}`,
                label: sub.label,
                description: sub.outputTail?.trim().slice(0, 140) || sub.agentType || "Worker",
                status: sub.status,
                stoppable: sub.status === "running" && sub.stoppable,
                stopKind: "subagent",
                childSessionId: sub.childSessionId,
                agentChat: matched
                  ? {
                      workspaceId: matched.workspace_id,
                      sessionId: matched.session_id,
                      title: matched.title,
                      engine: matched.engine_id,
                    }
                  : undefined,
              });
            }

            for (const wake of snapRes.value.wakes ?? []) {
              const status = statusFromWakeState(wake.state);
              workers.push({
                id: wake.id,
                key: `wake:${wake.id}`,
                label: wake.family
                  ? `${wake.kind}, ${wake.family}`
                  : wake.kind || "Background wake",
                description:
                  wake.facts?.trim().slice(0, 140) || (wake.runId ? `Run ${wake.runId}` : "Wake"),
                status,
                stoppable: status === "running",
                stopKind: "wake",
              });
            }
          }

          if (jobsRes.status === "fulfilled") {
            for (const job of jobsRes.value) {
              const status = statusFromJobState(job.state);
              for (const { fact, data } of factsWith(recordedFactsOf(job), "agent")) {
                if (
                  (data.run_id && seenRunIds.has(data.run_id)) ||
                  (data.session_id && seenSessions.has(data.session_id))
                ) {
                  continue;
                }
                if (data.run_id) seenRunIds.add(data.run_id);
                if (data.session_id) seenSessions.add(data.session_id);
                workers.push({
                  id: data.run_id || data.session_id || `${job.id}:${fact.at}`,
                  key: `job-agent:${job.id}:${data.run_id || data.session_id || fact.at}`,
                  label: data.title || fact.summary || "Started agent",
                  description:
                    [
                      data.project,
                      data.reason || (data.engine_id ? engineDisplayName(data.engine_id) : ""),
                    ]
                      .filter(Boolean)
                      .join(", ") || "Bot job worker",
                  status,
                  stoppable: false,
                  childSessionId: data.session_id || undefined,
                  agentChat:
                    data.workspace_id && data.session_id
                      ? {
                          workspaceId: data.workspace_id,
                          sessionId: data.session_id,
                          title: data.title,
                          engine: data.engine_id,
                        }
                      : undefined,
                });
              }
            }
          }

          return { bot, workers };
        }),
      );
      setRows(results);
    } finally {
      setLoading(false);
    }
  }, [botsById, focusBotId, jobsApi]);

  useEffect(() => {
    if (!open) return;
    void load();
    const timer = window.setInterval(() => void load(), 3000);
    return () => window.clearInterval(timer);
  }, [load, open]);

  const stopWorker = async (bot: StoredBotRecord, worker: BotWorkerItem) => {
    if (!bot.sessionId || !worker.stopKind) return;
    try {
      await backgroundWorkStop(bot.sessionId, worker.stopKind, worker.id);
      notify({ message: `Stopped ${worker.label}.` });
      void load();
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    }
  };

  const openWorkerInNewWindow = (bot: StoredBotRecord, worker: BotWorkerItem) => {
    let route = botsPath({ bot: bot.botId });
    if (worker.agentChat) {
      route = showAgentChat(worker.agentChat);
    } else if (worker.childSessionId) {
      route =
        showChatOf(worker.childSessionId) ??
        `/build?thread=${encodeURIComponent(worker.childSessionId)}`;
    }
    void openRouteInNewWindow(route);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Bots and running workers</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <div className="flex items-center justify-between gap-2">
              <Text size="meta" tone="muted" wrap>
                Every helper and worker agent started by your Bots, with live status and quick
                actions.
              </Text>
              <IconButton label="Refresh workers" disabled={loading} onClick={() => void load()}>
                <RefreshCw className={loading ? "animate-spin" : undefined} />
              </IconButton>
            </div>
            {loading && rows.length === 0 ? (
              <PaneLoading label="Checking Bot workers" />
            ) : rows.length === 0 ? (
              <EmptyState icon={Users} title="No Bots found" />
            ) : (
              rows.map(({ bot, workers }) => (
                <div
                  key={bot.botId}
                  className="flex flex-col gap-1.5 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] p-3"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <BotIcon
                        state={workers.some((w) => w.status === "running") ? "working" : "idle"}
                        seed={bot.botId}
                        variant={bot.avatar || undefined}
                        className="size-6"
                      />
                      <Text size="meta" weight="medium">
                        {bot.name}
                      </Text>
                      <Badge
                        tone={workers.some((w) => w.status === "running") ? "blue" : undefined}
                      >
                        {workers.length} {workers.length === 1 ? "worker" : "workers"}
                      </Badge>
                    </div>
                    <IconButton
                      label={`Open ${bot.name} in new window`}
                      onClick={() => void openRouteInNewWindow(botsPath({ bot: bot.botId }))}
                    >
                      <ExternalLink />
                    </IconButton>
                  </div>
                  {workers.length === 0 ? (
                    <Text size="caption" tone="muted" wrap className="pl-8">
                      No active or recent helper workers.
                    </Text>
                  ) : (
                    <div className="flex flex-col gap-1 pl-6">
                      {workers.map((worker) => (
                        <ListRow
                          key={worker.key}
                          label={worker.label}
                          description={worker.description}
                          trailing={
                            <div className="flex items-center gap-1.5">
                              <Badge
                                tone={
                                  worker.status === "running"
                                    ? "blue"
                                    : worker.status === "failed"
                                      ? "red"
                                      : worker.status === "completed"
                                        ? "green"
                                        : undefined
                                }
                              >
                                {worker.status}
                              </Badge>
                              <IconButton
                                label={`Open ${worker.label} in new window`}
                                onClick={() => openWorkerInNewWindow(bot, worker)}
                              >
                                <ExternalLink />
                              </IconButton>
                              {worker.status === "running" && worker.stoppable ? (
                                <IconButton
                                  label={`Stop ${worker.label}`}
                                  variant="danger"
                                  onClick={() => void stopWorker(bot, worker)}
                                >
                                  <Square />
                                </IconButton>
                              ) : null}
                            </div>
                          }
                        />
                      ))}
                    </div>
                  )}
                </div>
              ))
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
