import { notify } from "@misty-ui/desktop";
import { setBotEventTriggers } from "@features/agents/bots/botEventTriggers";
import {
  addBotCustomMetric,
  type BotMetricFormula,
} from "@features/agents/bots/botResultsStore";
import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { mcpAPI } from "@features/agents/engine-config/mcp";
import { runBotSetupScript, saveBotSetupScript } from "@api/native/botComputer";
import { invoke } from "@api/native/invoke";
import { botSchedulePort } from "@shared/lib/botSchedulePort";
import { hasTauriInternals } from "@shared/platform/tauri";
import { useAgentProposalsStore, type AgentProposalItem } from "./agentProposalsStore";

const SKILL_HISTORY_KEY = "misty.skillStore.history.v1";

function recordLocalSkillSnapshot(skillId: string, content: string, note: string) {
  if (!content.trim()) return;
  try {
    const raw = window.localStorage.getItem(SKILL_HISTORY_KEY);
    const map = raw
      ? (JSON.parse(raw) as Record<
          string,
          Array<{ version: number; savedAt: number; note: string; content: string }>
        >)
      : {};
    const list = Array.isArray(map[skillId]) ? [...map[skillId]!] : [];
    if (list[0]?.content === content) return;
    const nextVersion = (list[0]?.version ?? 0) + 1;
    list.unshift({ version: nextVersion, savedAt: Date.now(), note, content });
    map[skillId] = list.slice(0, 30);
    window.localStorage.setItem(SKILL_HISTORY_KEY, JSON.stringify(map));
  } catch {}
}

/** Whether approving this proposal grants a capability, changes code/instructions, or configures automation. */
export function proposalGrantsPermission(item: AgentProposalItem): boolean {
  return item.kind !== "dashboard_metric";
}

/**
 * Performs the real underlying action for a proposal card, persists resolution in the host,
 * and sends the follow-up message. Used identically by both the Approve button and voice approval.
 */
export async function executeApproveProposal(
  item: AgentProposalItem,
  opts?: { botId?: string; onSendFollowup?: (message: string) => void },
): Promise<boolean> {
  const payload = item.payload ?? {};
  const targetBotId = String(payload.botId ?? item.botId ?? opts?.botId ?? "").trim();

  try {
    switch (item.kind) {
      case "skill_change": {
        const name = String(payload.name ?? "").trim();
        const instructions = String(payload.instructions ?? payload.content ?? "").trim();
        if (!name || !instructions) {
          throw new Error("Skill proposal is missing name or instructions.");
        }
        const saved = await invoke<{ skillId?: string }>("skills_save_custom", {
          skillId: payload.skillId ? String(payload.skillId) : null,
          name,
          description: String(payload.description ?? item.summary),
          instructions,
          overwrite: true,
          fromAgent: true,
        });
        recordLocalSkillSnapshot(
          saved?.skillId || String(payload.skillId || `managed-skill:${name}`),
          instructions,
          `Approved agent proposal: ${item.title}`,
        );
        break;
      }

      case "connector": {
        const name = String(payload.name ?? "").trim();
        const url = String(payload.url ?? "").trim();
        const command = String(payload.command ?? "").trim();
        if (!name || (!url && !command)) {
          throw new Error("MCP connector proposal is missing a name and URL or command.");
        }
        const transport = url ? (payload.transport === "sse" ? "sse" : "http") : "stdio";
        const rawArgs = Array.isArray(payload.args) ? payload.args.map(String) : [];
        const rawHeaders =
          payload.headers && typeof payload.headers === "object"
            ? Object.entries(payload.headers as Record<string, unknown>).map(([key, val]) => ({
                key,
                value: String(val ?? ""),
              }))
            : [];
        const engines =
          Array.isArray(payload.engines) && payload.engines.length > 0
            ? payload.engines.map(String)
            : [...OFFERED_ENGINES];
        await mcpAPI.save({
          name,
          transport,
          url: url || null,
          command: command || null,
          args: rawArgs,
          env: [],
          headers: rawHeaders,
          authMode: rawHeaders.length > 0 ? "headers" : "none",
          engines,
          enabled: true,
        });
        break;
      }

      case "sandbox_setup": {
        const script = String(payload.script ?? "").trim();
        if (!script) {
          throw new Error("Setup script proposal is missing script content.");
        }
        if (!targetBotId) {
          throw new Error("Bot computer setup proposals must belong to a Bot.");
        }
        const repo = String(payload.repo ?? "default").trim() || "default";
        const note = String(payload.note ?? item.title).trim();
        await saveBotSetupScript(targetBotId, { repo, script, note });
        if (payload.runNow === true) {
          await runBotSetupScript(targetBotId);
        }
        break;
      }

      case "trigger": {
        const cronExpr = String(payload.cronExpr ?? payload.cron_expr ?? payload.cron ?? "").trim();
        const eventType = String(payload.eventType ?? "").trim();
        const validEventType =
          eventType === "ownNotification" ||
          eventType === "workDelivered" ||
          eventType === "newTask";

        if (!cronExpr && !validEventType) {
          throw new Error(
            "Trigger proposal must specify a cronExpr schedule or supported eventType (ownNotification, workDelivered, or newTask).",
          );
        }
        if (!targetBotId) {
          throw new Error("Bot trigger proposals must belong to a Bot.");
        }
        if (cronExpr) {
          const timezone =
            String(payload.timezone ?? "").trim() ||
            Intl.DateTimeFormat().resolvedOptions().timeZone ||
            "UTC";
          await botSchedulePort.get().create({
            name: String(payload.name ?? item.title).trim() || item.title,
            botId: targetBotId,
            cron: cronExpr,
            timezone,
            enabled: payload.enabled !== false,
            prompt:
              String(payload.prompt ?? payload.instructions ?? item.summary).trim() || item.summary,
          });
        }
        if (validEventType) {
          setBotEventTriggers(targetBotId, { [eventType]: true });
        }
        break;
      }

      case "dashboard_metric": {
        const metricName = String(payload.name ?? item.title).trim();
        const formula = String(payload.formula ?? "").trim() as BotMetricFormula;
        if (
          !metricName ||
          (formula !== "clean_rate" &&
            formula !== "defects_per_delivery" &&
            formula !== "revisions_per_delivery" &&
            formula !== "cost_per_delivery")
        ) {
          throw new Error("Dashboard metric proposal has an invalid name or formula.");
        }
        addBotCustomMetric(metricName, formula, String(payload.targetLabel ?? "Agent proposed"));
        break;
      }
    }
  } catch (cause) {
    notify({
      tone: "error",
      message: cause instanceof Error ? cause.message : String(cause),
    });
    return false;
  }

  if (hasTauriInternals()) {
    await invoke("agent_proposal_resolve", {
      id: item.id,
      kind: "proposal",
      status: "approved",
    }).catch(() => undefined);
  }
  useAgentProposalsStore.getState().resolveProposal(item.id, "approved");
  notify({ message: `Approved and applied: ${item.title}` });
  opts?.onSendFollowup?.(`Approved and applied proposal "${item.title}" (${item.kind}).`);
  return true;
}

export async function executeDeclineProposal(
  item: AgentProposalItem,
  opts?: { onSendFollowup?: (message: string) => void },
): Promise<void> {
  if (hasTauriInternals()) {
    await invoke("agent_proposal_resolve", {
      id: item.id,
      kind: "proposal",
      status: "declined",
    }).catch(() => undefined);
  }
  useAgentProposalsStore.getState().resolveProposal(item.id, "declined");
  notify({ message: `Declined: ${item.title}` });
  opts?.onSendFollowup?.(`Declined proposal "${item.title}". Do not apply it.`);
}
