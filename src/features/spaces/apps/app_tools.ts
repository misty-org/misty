import { LocalToolRejected } from "@/features/agents";
import type { LocalToolHandler } from "@/features/agents";
import { invoke } from "@/native";
import { AGENT_META, agentOfRun, noteAppAgent } from "./app_agents";
import { createAppMcpClient, McpRemoteError, McpUnreachable } from "./app_mcp_client";
import type { McpTool } from "./app_mcp_client";
import { registerAppTools, serveAppTools, unregisterAppTools } from "./app_tool_server";
import type { HostChannel } from "./host_channel";
import { ScreenRefused, useAppControl } from "./app_screen";
import type { ScreenChannel } from "./app_screen";

export interface ToolDefinition {
  name: string;
  title?: string;
  description: string;
  inputSchema: Record<string, unknown>;
  annotations?: { readOnlyHint?: boolean };
}

async function agentFiles(runId: string, paths: unknown) {
  if (!Array.isArray(paths) || !paths.length || !paths.every((path) => typeof path === "string"))
    throw new LocalToolRejected(
      "invalid_request",
      "Name files in your working folder, as a list of paths.",
    );
  let found: { name: string; data: string }[];
  try {
    found = await invoke<{ name: string; data: string }[]>("space_app_agent_files", {
      runId,
      paths,
    });
  } catch (error) {
    throw new LocalToolRejected("invalid_request", String(error));
  }
  return found.map(
    (file) =>
      new File(
        [Uint8Array.from(atob(file.data), (character) => character.charCodeAt(0))],
        file.name,
      ),
  );
}

export const appToolName = (appId: string, tool: string) =>
  `app.${appId}.${tool.replace(/[^A-Za-z0-9_-]/g, "_")}`;

const textOf = (content: unknown[] | undefined) =>
  (content ?? [])
    .map((part) =>
      part && typeof part === "object" ? (part as { text?: unknown }).text : undefined,
    )
    .filter((text): text is string => typeof text === "string")
    .join("\n");

const messageOf = (error: unknown) => (error instanceof Error ? error.message : String(error));

const PAGE_TOOL_LIMIT_MS = 120_000;
const CALL_LINGER_MS = 5000;
const FILE_FORMAT = "misty-file";

const schemaOf = (value: unknown) =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

function fileFields(tool: ToolDefinition) {
  const properties = schemaOf(schemaOf(tool.inputSchema)?.properties) ?? {};
  const fields: { name: string; many: boolean }[] = [];
  for (const [name, raw] of Object.entries(properties)) {
    const property = schemaOf(raw);
    if (property?.format === FILE_FORMAT) fields.push({ name, many: false });
    else if (schemaOf(property?.items)?.format === FILE_FORMAT) fields.push({ name, many: true });
  }
  return fields;
}

async function withFiles(
  tool: ToolDefinition,
  input: Record<string, unknown>,
  runId: string,
): Promise<Record<string, unknown>> {
  const fields = fileFields(tool);
  if (!fields.length) return input;
  const next = { ...input };
  for (const { name, many } of fields) {
    const value = input[name];
    if (value === undefined || value === null) continue;
    const files = await agentFiles(runId, many ? value : [value]);
    next[name] = many ? files : files[0];
  }
  return next;
}

const forAgents = (tool: McpTool) => {
  const visibility = schemaOf(schemaOf(tool._meta)?.ui)?.visibility;
  return !Array.isArray(visibility) || visibility.includes("model");
};

const maybeRan = (error: unknown) =>
  new Error(
    `${messageOf(error)} It may or may not have run in the app; check before doing it again.`,
  );

export function offerAppTools(options: {
  appId: string;
  session: string;
  mcp: boolean;
  page?: ScreenChannel;
}) {
  const { appId, session } = options;
  let channel: HostChannel | undefined;
  let live = true;
  let offering: Promise<void> = Promise.resolve();
  let onError: (error: Error) => void = () => {};
  const stopServing = serveAppTools();
  const stopWatchingPage = options.page?.onTools(() => reoffer());
  const pageCalls = new Map<string, { runId: string; agentId: string; name: string }>();
  const settling = new Map<string, number>();
  const resting = new Set<string>();
  const settle = (agentId: string) => {
    window.clearTimeout(settling.get(agentId));
    settling.set(
      agentId,
      window.setTimeout(() => {
        settling.delete(agentId);
        const acting = [...pageCalls].some(
          ([callId, call]) => call.agentId === agentId && !resting.has(callId),
        );
        if (!live || acting) return;
        useAppControl.getState().callEnded(session, agentId);
      }, CALL_LINGER_MS),
    );
  };
  const stopPointing = options.page?.onPoint((spot) => {
    const call = pageCalls.get(spot.call);
    if (!call || !live) return;
    if (spot.rest) {
      resting.add(spot.call);
      return settle(call.agentId);
    }
    resting.delete(spot.call);
    window.clearTimeout(settling.get(call.agentId));
    settling.delete(call.agentId);
    useAppControl.getState().point(session, {
      agentId: call.agentId,
      name: call.name,
      runId: call.runId,
      x: spot.x,
      y: spot.y,
      doing: spot.doing,
    });
  });
  const client = createAppMcpClient((message) => channel?.sendMcp(message), {
    onToolsChanged: () => reoffer(),
  });

  const callerOf = async (runId: string) => {
    const agent = await agentOfRun(runId);
    noteAppAgent(session, agent);
    return agent;
  };

  const offer = async () => {
    const tools = options.mcp ? (await client.listTools()).filter(forAgents) : [];
    if (!live) return;
    const handlers: Record<string, LocalToolHandler> = {};
    for (const tool of tools) {
      handlers[appToolName(appId, tool.name)] = async ({ input, signal, runId }) => {
        const agent = await callerOf(runId);
        let result;
        try {
          result = await client.callTool(tool.name, input, signal, { [AGENT_META]: agent });
        } catch (error) {
          if (error instanceof McpRemoteError || error instanceof McpUnreachable)
            throw new LocalToolRejected("app_tool_failed", messageOf(error));
          throw maybeRan(error);
        }
        if (result.isError)
          throw new LocalToolRejected(
            "app_tool_error",
            textOf(result.content) || "The app's tool failed.",
          );
        return { content: result.content ?? [], structuredContent: result.structuredContent };
      };
    }
    const page = options.page;
    const fromMcp = new Set(tools.map((tool) => tool.name));
    const adapted = page
      ? ((await page.command<{ tools: ToolDefinition[] }>("tools.list")).tools ?? []).filter(
          (tool) =>
            typeof tool?.name === "string" &&
            /^[A-Za-z0-9_.-]{1,64}$/.test(tool.name) &&
            typeof tool.description === "string" &&
            !fromMcp.has(tool.name),
        )
      : [];
    if (!live) return;
    for (const tool of adapted) {
      handlers[appToolName(appId, tool.name)] = async ({ input, runId, callId, signal }) => {
        const agent = await callerOf(runId);
        const args = await withFiles(tool, input, runId);
        const cancel = () => {
          void page!.command("tools.cancel", { call: callId }).catch(() => {});
        };
        signal.addEventListener("abort", cancel, { once: true });
        pageCalls.set(callId, { runId, agentId: agent.id, name: agent.name });
        try {
          return await page!.command(
            "tools.call",
            {
              name: tool.name,
              args,
              agent,
              call: callId,
              quiet: tool.annotations?.readOnlyHint === true,
              title: tool.title,
              fast: useAppControl.getState().fast[session] === true,
            },
            { timeoutMs: PAGE_TOOL_LIMIT_MS },
          );
        } catch (error) {
          if (error instanceof ScreenRefused)
            throw new LocalToolRejected("app_tool_failed", messageOf(error));
          throw maybeRan(error);
        } finally {
          signal.removeEventListener("abort", cancel);
          pageCalls.delete(callId);
          resting.delete(callId);
          settle(agent.id);
        }
      };
    }
    tools.push(
      ...adapted.map((tool) => ({ ...tool, inputSchema: tool.inputSchema ?? { type: "object" } })),
    );
    registerAppTools(session, handlers);
    await invoke<number>("space_app_mcp_register", { session, tools });
  };

  function reoffer() {
    if (!live || !channel) return;
    offering = offering
      .then(() => (live ? offer() : undefined))
      .catch((error: unknown) => {
        if (live) onError(error instanceof Error ? error : new Error(String(error)));
      });
  }

  return {
    attach(next: HostChannel, failed: (error: Error) => void) {
      channel = next;
      onError = failed;
      reoffer();
    },
    receive: (message: unknown) => client.receive(message),
    dispose() {
      live = false;
      stopWatchingPage?.();
      stopPointing?.();
      pageCalls.clear();
      resting.clear();
      for (const timer of settling.values()) window.clearTimeout(timer);
      settling.clear();
      client.dispose();
      unregisterAppTools(session);
      stopServing();
      void invoke("space_app_mcp_unregister", { session }).catch(() => {});
    },
  };
}
