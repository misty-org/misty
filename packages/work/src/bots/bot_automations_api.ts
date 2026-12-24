import type { ServerRequest } from "../conversation/conversations_api";
import type { BotAutomationRecord, BotAutomationRunRecord } from "./bot_automation_types";
import { botAutomationOf, botAutomationRunOf } from "./bot_wire";

export interface SaveBotAutomationInput {
  id?: string;
  bot_id: string;
  device_id: string;
  name: string;
  cron_expr: string;
  timezone?: string;
  enabled?: boolean;
  prompt?: string;
  script_text?: string;
  script_tools?: string[];
  time_limit_seconds?: number;
  expected_revision?: number;
}

export interface ApproveAutomationScriptInput {
  device_id?: string;
  script_approval_sig: string;
}

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const parts = Object.entries(params)
    .filter(([, value]) => value !== undefined && value !== "" && value !== false)
    .map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

const basePath = "/me/automations";
const itemPath = (automationId: string) => `${basePath}/${encodeURIComponent(automationId)}`;

export function createBotAutomationsApi(request: ServerRequest) {
  return {
    list: async (params?: {
      botId?: string;
      includeDeleted?: boolean;
    }): Promise<BotAutomationRecord[]> => {
      const res = await request<{ automations?: unknown[] }>(
        `${basePath}${buildQuery({
          bot_id: params?.botId,
          include_deleted: params?.includeDeleted,
        })}`,
      );
      return (res.automations ?? []).map(botAutomationOf);
    },

    get: async (
      automationId: string,
    ): Promise<{ automation: BotAutomationRecord; runs: BotAutomationRunRecord[] }> => {
      const res = await request<{ automation?: unknown; runs?: unknown[] }>(itemPath(automationId));
      return {
        automation: botAutomationOf(res.automation),
        runs: (res.runs ?? []).map(botAutomationRunOf),
      };
    },

    save: async (input: SaveBotAutomationInput): Promise<BotAutomationRecord> => {
      const { id, bot_id, script_tools, prompt, ...rest } = input;
      const sharedBody = {
        ...rest,
        ...(prompt !== undefined ? { instructions: prompt } : {}),
        ...(script_tools !== undefined ? { script_tools_json: script_tools } : {}),
      };
      return botAutomationOf(
        id
          ? await request(itemPath(id), send("PATCH", sharedBody))
          : await request(basePath, send("POST", { bot_id, ...sharedBody })),
      );
    },

    setEnabled: async (automationId: string, enabled: boolean): Promise<BotAutomationRecord> =>
      botAutomationOf(
        await request(`${itemPath(automationId)}/enabled`, send("POST", { enabled })),
      ),

    approveScript: async (
      automationId: string,
      input: ApproveAutomationScriptInput,
    ): Promise<BotAutomationRecord> =>
      botAutomationOf(
        await request(`${itemPath(automationId)}/approve-script`, send("POST", input)),
      ),

    /** The server answers nothing. The automation can be restored for 30 days. */
    trash: async (automationId: string): Promise<void> => {
      await request(`${itemPath(automationId)}/trash`, send("POST", {}));
    },

    restore: async (automationId: string): Promise<BotAutomationRecord> =>
      botAutomationOf(await request(`${itemPath(automationId)}/restore`, send("POST", {}))),

    runNow: async (automationId: string): Promise<BotAutomationRunRecord> =>
      botAutomationRunOf(await request(`${itemPath(automationId)}/run-now`, send("POST", {}))),

    history: async (automationId: string, limit?: number): Promise<BotAutomationRunRecord[]> => {
      const res = await request<{ runs?: unknown[] }>(
        `${itemPath(automationId)}/runs${buildQuery({ limit })}`,
      );
      return (res.runs ?? []).map(botAutomationRunOf);
    },
  };
}

export type BotAutomationsApi = ReturnType<typeof createBotAutomationsApi>;
