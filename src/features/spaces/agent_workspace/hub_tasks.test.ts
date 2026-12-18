import { describe, expect, it } from "vitest";
import { canStopHubTask, collectHubTasks, findIdleHubChannels } from "./hub_tasks";
import type { SpaceHubMessage } from "./hub_api";

describe("Multi-user agent workspace tasks", () => {
  it("tracks three concurrent orders from three people without losing or overwriting any", () => {
    const messages: SpaceHubMessage[] = [
      {
        id: "m1",
        space_id: "sp1",
        role: "assistant",
        sender_user_id: "u_ana",
        content: "Started Ana's task",
        created_at: "2026-12-13T10:00:00Z",
        meta: {
          tasks: [
            {
              taskId: "task_ana",
              channelId: "ch_eng",
              channelName: "engineering",
              threadId: "thr_1",
              threadTitle: "Fix auth",
              device: { id: "dev_1", name: "MacBook", owner: "Ana" },
              status: "started",
              requestedBy: "Ana",
            },
          ],
        },
      },
      {
        id: "m2",
        space_id: "sp1",
        role: "assistant",
        sender_user_id: "u_ben",
        content: "Started Ben's task",
        created_at: "2026-12-13T10:00:05Z",
        meta: {
          tasks: [
            {
              taskId: "task_ben",
              channelId: "ch_des",
              channelName: "design",
              threadId: "thr_2",
              threadTitle: "Header spacing",
              device: { id: "dev_1", name: "MacBook", owner: "Ana" },
              status: "started",
              requestedBy: "Ben",
            },
          ],
        },
      },
      {
        id: "m3",
        space_id: "sp1",
        role: "assistant",
        sender_user_id: "u_claire",
        content: "Queued Claire's task",
        created_at: "2026-12-13T10:00:10Z",
        meta: {
          tasks: [
            {
              taskId: "task_claire",
              channelId: "ch_eng",
              channelName: "engineering",
              threadId: "thr_3",
              threadTitle: "Release notes",
              device: { id: "dev_1", name: "MacBook", owner: "Ana" },
              status: "queued",
              requestedBy: "Claire",
            },
          ],
        },
      },
      {
        id: "m4",
        space_id: "sp1",
        role: "assistant",
        content: "Task finished (done): Auth fixed.",
        created_at: "2026-12-13T10:01:00Z",
        meta: {
          report: {
            taskId: "task_ana",
            channelId: "ch_eng",
            threadId: "thr_1",
            outcome: "done",
            requestedBy: "Ana",
          },
        },
      },
    ];

    const tasks = collectHubTasks(messages);
    expect(tasks).toHaveLength(3);
    expect(tasks.find((t) => t.taskId === "task_ana")?.state).toBe("done");
    expect(tasks.find((t) => t.taskId === "task_ben")?.state).toBe("started");
    expect(tasks.find((t) => t.taskId === "task_claire")?.state).toBe("queued");
  });

  it("lets requesters stop their own active tasks and hosts stop any on their computer", () => {
    const activeTask = {
      taskId: "t1",
      channelId: "ch1",
      channelName: "eng",
      threadId: "thr_hosted",
      threadTitle: "Audit",
      requestedBy: "Ben",
      requesterUserId: "u_ben",
      state: "started" as const,
      createdAt: "2026-12-13T10:00:00Z",
    };

    // Ben (requester) can stop his own task.
    expect(canStopHubTask(activeTask, "u_ben", "Ben", new Set())).toBe(true);
    // Ana (host) can stop any task running on her computer.
    expect(canStopHubTask(activeTask, "u_ana", "Ana", new Set(["thr_hosted"]))).toBe(true);
    // Claire (neither requester nor host) cannot stop it.
    expect(canStopHubTask(activeTask, "u_claire", "Claire", new Set())).toBe(false);
    // Completed tasks cannot be stopped.
    expect(
      canStopHubTask({ ...activeTask, state: "done" }, "u_ben", "Ben", new Set(["thr_hosted"])),
    ).toBe(false);
  });

  it("suggests archiving agent channels idle for 30+ days", () => {
    const now = Date.parse("2026-12-13T00:00:00Z");
    const idle = findIdleHubChannels(
      [
        {
          id: "c1",
          title: "old-research",
          kind: "agent",
          archived_at: null,
          updated_at: "2026-11-01T00:00:00Z",
          created_at: "2026-10-01T00:00:00Z",
        },
        {
          id: "c2",
          title: "active-eng",
          kind: "agent",
          archived_at: null,
          updated_at: "2026-12-10T00:00:00Z",
          created_at: "2026-10-01T00:00:00Z",
        },
        {
          id: "c3",
          title: "already-archived",
          kind: "agent",
          archived_at: "2026-12-01T00:00:00Z",
          updated_at: "2026-10-01T00:00:00Z",
          created_at: "2026-10-01T00:00:00Z",
        },
      ],
      now,
    );
    expect(idle).toEqual([{ id: "c1", title: "old-research", idleDays: 42 }]);
  });
});

describe("who asked for a Hub task", () => {
  it("is the person who asked Hub, not the computer that ran it", () => {
    const [task] = collectHubTasks([
      {
        id: "m1",
        space_id: "sp1",
        role: "assistant",
        run_by_user_id: "user_host",
        content: "Started a task.",
        created_at: "2026-01-01T00:00:00Z",
        meta: {
          tasks: [
            {
              taskId: "t1",
              channelId: "ch1",
              threadId: "thr1",
              status: "started",
              requestedBy: "ana",
              requestedByUserId: "user_ana",
            },
          ],
        },
      },
    ]);
    expect(canStopHubTask(task!, "user_ana", "", new Set())).toBe(true);
    expect(canStopHubTask(task!, "user_host", "", new Set())).toBe(false);
  });
});
