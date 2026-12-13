import { describe, expect, it, vi } from "vitest";
import { CORE_TOOL_DEFINITIONS } from "@misty/sdk";
import { runCoreToolLoop, type CoreToolExecutorDeps } from "./core_tools";
import type { CoreChatMessage, CoreCompletionResult } from "./home_relay";

function makeDeps(overrides: Partial<CoreToolExecutorDeps> = {}): CoreToolExecutorDeps {
  return {
    spaceId: "space_1",
    requestedBy: "Ana",
    listChannels: vi.fn(async () => [
      { id: "ch_eng", title: "engineering", kind: "agent", agent_id: "ag_1" },
      { id: "ch_des", title: "design", kind: "agent", agent_id: "ag_2" },
    ]),
    channelDevices: vi.fn(async () => ({
      default: "dev_ana",
      devices: [{ id: "dev_ana", name: "MacBook", owner: "Ana", ready: true }],
    })),
    startRun: vi.fn(async (input) => ({
      taskId: "task_1",
      channelId: input.channelId,
      channelName: input.channelId === "ch_eng" ? "engineering" : "design",
      threadId: "thr_new_1",
      threadTitle: input.threadTitle ?? "Task",
      agentId: "ag_1",
      device: { id: "dev_ana", name: "MacBook", owner: "Ana" },
      status: "started" as const,
    })),
    runStatus: vi.fn(async () => ({ status: "running" })),
    runRead: vi.fn(async () => ({ messages: [] })),
    createAgentChannel: vi.fn(async (input) => ({ channelId: "ch_new", name: input.name })),
    listMemories: vi.fn(async () => []),
    saveMemory: vi.fn(async (input) => ({
      id: "mem_1",
      space_id: "space_1",
      title: input.title,
      content: input.content,
      category: input.category ?? "general",
      created_by_user_id: "u1",
      created_by_name: "Ana",
      created_at: new Date().toISOString(),
    })),
    ...overrides,
  };
}

describe("runCoreToolLoop", () => {
  it("runs a multi-tool loop (channels_list -> run_start) and stamps requestedBy from the app", async () => {
    const deps = makeDeps();
    const turns: CoreCompletionResult[] = [
      {
        text: "",
        toolCalls: [
          { id: "c1", type: "function", function: { name: "channels_list", arguments: "{}" } },
        ],
      },
      {
        text: "",
        toolCalls: [
          {
            id: "c2",
            type: "function",
            function: {
              name: "run_start",
              arguments: JSON.stringify({
                channelId: "ch_eng",
                prompt: "Audit the API",
                threadTitle: "API audit",
              }),
            },
          },
        ],
      },
      { text: "Started API audit in #engineering on Ana's MacBook.", toolCalls: [] },
    ];
    let idx = 0;
    const result = await runCoreToolLoop({
      model: "anthropic/claude-sonnet-4",
      messages: [{ role: "user", content: "Audit the API" }],
      tools: CORE_TOOL_DEFINITIONS,
      deps,
      complete: async () => turns[idx++]!,
    });

    expect(result.text).toBe("Started API audit in #engineering on Ana's MacBook.");
    expect(result.tasks).toHaveLength(1);
    expect(result.tasks[0]).toMatchObject({
      channelId: "ch_eng",
      threadId: "thr_new_1",
      status: "started",
      requestedBy: "Ana",
    });
    expect(deps.startRun).toHaveBeenCalledWith(
      expect.objectContaining({ requestedBy: "Ana", channelId: "ch_eng" }),
    );
  });

  it("pauses for explicit confirmation before creating a new agent channel", async () => {
    const deps = makeDeps();
    const result = await runCoreToolLoop({
      model: "anthropic/claude-sonnet-4",
      messages: [{ role: "user", content: "Make a QA channel" }],
      tools: CORE_TOOL_DEFINITIONS,
      deps,
      complete: async () => ({
        text: "I can create a #qa channel for you.",
        toolCalls: [
          {
            id: "c_create",
            type: "function",
            function: {
              name: "agent_channel_create",
              arguments: JSON.stringify({
                name: "qa",
                purpose: "Run end-to-end checks",
                engine: "claude",
              }),
            },
          },
        ],
      }),
    });

    expect(deps.createAgentChannel).not.toHaveBeenCalled();
    expect(result.pendingChannelCreate).toEqual({
      toolCallId: "c_create",
      name: "qa",
      purpose: "Run end-to-end checks",
      engine: "claude",
    });
  });

  it("pauses with a device picker when run_start returns needs_device", async () => {
    const readyDevices = [
      {
        id: "dev_ben",
        name: "Studio",
        owner_user_id: "u_ben",
        owner_name: "Ben",
        platform: "macos",
        online: true,
        take_runs: true,
        hosting_mode: "supervised" as const,
        ready: true,
        is_default: false,
        is_own: false,
      },
    ];
    const deps = makeDeps({
      startRun: vi.fn(async () => ({
        channelId: "ch_eng",
        channelName: "engineering",
        threadId: null,
        threadTitle: "Fix build",
        agentId: "ag_1",
        device: null,
        status: "needs_device" as const,
        readyDevices,
      })),
    });
    const result = await runCoreToolLoop({
      model: "anthropic/claude-sonnet-4",
      messages: [{ role: "user", content: "Fix the build" }],
      tools: CORE_TOOL_DEFINITIONS,
      deps,
      complete: async () => ({
        text: "",
        toolCalls: [
          {
            id: "c_run",
            type: "function",
            function: {
              name: "run_start",
              arguments: JSON.stringify({
                channelId: "ch_eng",
                prompt: "Fix the build",
                threadTitle: "Fix build",
              }),
            },
          },
        ],
      }),
    });

    expect(result.pendingDevicePick).toMatchObject({
      toolCallId: "c_run",
      channelId: "ch_eng",
      readyDevices,
    });
  });

  it("never exposes any delete tools in CORE_TOOL_DEFINITIONS", () => {
    const names = CORE_TOOL_DEFINITIONS.map((t) => t.function.name);
    expect(names.some((n) => n.includes("delete") || n.includes("remove"))).toBe(false);
    expect(names).toEqual([
      "channels_list",
      "channel_devices",
      "run_start",
      "run_status",
      "run_read",
      "agent_channel_create",
      "memory_list",
      "memory_save",
    ]);
  });

  it("records tool messages cleanly in conversation history", async () => {
    const seenMessages: CoreChatMessage[][] = [];
    const deps = makeDeps();
    let round = 0;
    await runCoreToolLoop({
      model: "anthropic/claude-sonnet-4",
      messages: [{ role: "user", content: "Remember our deploy day is Tuesday" }],
      tools: CORE_TOOL_DEFINITIONS,
      deps,
      complete: async (_m, msgs) => {
        seenMessages.push([...msgs]);
        if (round++ === 0) {
          return {
            text: "",
            toolCalls: [
              {
                id: "c_mem",
                type: "function",
                function: {
                  name: "memory_save",
                  arguments: JSON.stringify({
                    title: "Deploy day",
                    content: "We deploy on Tuesdays",
                    category: "decisions",
                  }),
                },
              },
            ],
          };
        }
        return { text: "Saved!", toolCalls: [] };
      },
    });
    expect(seenMessages).toHaveLength(2);
    expect(seenMessages[1]!.some((m) => m.role === "tool" && m.name === "memory_save")).toBe(true);
  });
});
